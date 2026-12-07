use anyhow::{Context, Result, ensure};
use bitcoin::{
    Amount, BlockHash, CompactTarget, OutPoint, ScriptBuf, Sequence, Target, Transaction, TxIn,
    TxOut, Txid, VarInt, Witness, absolute,
    consensus::serialize,
    hashes::{Hash, sha256d},
    script::Builder,
    transaction,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    str::FromStr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
pub struct Template {
    version: u32,
    previousblockhash: BlockHash,
    pub height: u32,
    curtime: u32,
    bits: String,
    target: String,
    rules: Vec<String>,
    noncerange: String,
    coinbasevalue: u64,
    #[serde(default)]
    coinbaseaux: BTreeMap<String, String>,
    default_witness_commitment: Option<String>,
    transactions: Vec<TemplateTx>,
}

#[derive(Deserialize)]
struct TemplateTx {
    fee: Option<u64>,
    txid: String,
    data: String,
}

type HashBytes = [u8; 32];

fn pair(left: HashBytes, right: HashBytes) -> HashBytes {
    let mut bytes = [0; 64];
    bytes[..32].copy_from_slice(&left);
    bytes[32..].copy_from_slice(&right);
    sha256d::Hash::hash(&bytes).to_byte_array()
}

// Only the leftmost leaf (coinbase) changes when a worker rolls its extra nonce.
fn coinbase_branch(mut leaves: Vec<HashBytes>) -> Vec<HashBytes> {
    let mut branch = Vec::new();
    while leaves.len() > 1 {
        if !leaves.len().is_multiple_of(2) {
            leaves.push(*leaves.last().unwrap());
        }
        branch.push(leaves[1]);
        leaves = leaves.chunks_exact(2).map(|p| pair(p[0], p[1])).collect();
    }
    branch
}

pub struct Job {
    pub candidate: crate::explorer::Candidate,
    pub height: u32,
    pub count: usize,
    pub previous: BlockHash,
    header: [u8; 80],
    target: HashBytes,
    first: u32,
    last: u32,
    coinbase: Transaction,
    script_prefix: Vec<u8>,
    branch: Vec<HashBytes>,
    transactions: Vec<u8>,
    solved: AtomicBool,
}

impl Job {
    pub fn new(t: Template, payout: &ScriptBuf) -> Result<Self> {
        ensure!(
            t.rules
                .iter()
                .all(|r| !r.starts_with('!') || r == "!segwit"),
            "unsupported mandatory template rule"
        );
        let bits = u32::from_str_radix(&t.bits, 16)?;
        let mut target = [0; 32];
        hex::decode_to_slice(t.target, &mut target)?;
        ensure!(
            Target::from_compact(CompactTarget::from_consensus(bits)).to_be_bytes() == target
                && target != [0; 32],
            "template target disagrees with nBits"
        );
        let range: [u8; 8] = hex::decode(t.noncerange)?
            .try_into()
            .ok()
            .context("invalid nonce range")?;
        let first = u32::from_be_bytes(range[..4].try_into()?);
        let last = u32::from_be_bytes(range[4..].try_into()?);
        ensure!(first <= last, "empty nonce range");

        let mut header = [0; 80];
        header[..4].copy_from_slice(&t.version.to_le_bytes());
        header[4..36].copy_from_slice(&t.previousblockhash.to_byte_array());
        header[68..72].copy_from_slice(&t.curtime.to_le_bytes());
        header[72..76].copy_from_slice(&bits.to_le_bytes());
        let mut prefix = Builder::new()
            .push_int(i64::from(t.height))
            .into_script()
            .into_bytes();
        for data in t.coinbaseaux.values() {
            prefix.extend(hex::decode(data)?);
        }
        prefix.push(8); // OP_PUSHBYTES_8 for the extra nonce.
        ensure!(
            prefix.len() + 8 <= 100,
            "coinbase script exceeds consensus size limit"
        );

        let mut input = TxIn {
            previous_output: OutPoint::null(),
            script_sig: ScriptBuf::new(),
            sequence: Sequence::MAX,
            witness: Witness::default(),
        };
        let mut outputs = vec![TxOut {
            value: Amount::from_sat(t.coinbasevalue),
            script_pubkey: payout.clone(),
        }];
        if let Some(commitment) = t.default_witness_commitment {
            input.witness.push([0; 32]);
            outputs.push(TxOut {
                value: Amount::ZERO,
                script_pubkey: ScriptBuf::from_bytes(hex::decode(commitment)?),
            });
        }
        let coinbase = Transaction {
            version: transaction::Version::TWO,
            lock_time: absolute::LockTime::ZERO,
            input: vec![input],
            output: outputs,
        };
        let fees: Option<u64> = t.transactions.iter().map(|tx| tx.fee).sum();
        let count = t.transactions.len();
        let mut leaves = Vec::with_capacity(count + 1);
        leaves.push([0; 32]);
        let mut transactions = Vec::new();
        for tx in t.transactions {
            leaves.push(Txid::from_str(&tx.txid)?.to_byte_array());
            transactions.extend(hex::decode(tx.data)?);
        }
        Ok(Self {
            candidate: crate::explorer::Candidate {
                height: t.height,
                txs: count + 1,
                size: 80
                    + VarInt(count as u64 + 1).size()
                    + transactions.len()
                    + coinbase.total_size()
                    + prefix.len()
                    + 8,
                reward: t.coinbasevalue,
                fees,
            },
            height: t.height,
            count,
            previous: t.previousblockhash,
            header,
            target,
            first,
            last,
            coinbase,
            script_prefix: prefix,
            branch: coinbase_branch(leaves),
            transactions,
            solved: AtomicBool::new(false),
        })
    }

    fn cursor(&self, extra: u64) -> Cursor {
        let mut script = self.script_prefix.clone();
        script.extend(extra.to_le_bytes());
        let mut coinbase = self.coinbase.clone();
        coinbase.input[0].script_sig = ScriptBuf::from_bytes(script);
        let root = self
            .branch
            .iter()
            .fold(coinbase.compute_txid().to_byte_array(), |left, right| {
                pair(left, *right)
            });
        let mut header = self.header;
        header[36..68].copy_from_slice(&root);
        let midstate = Sha256::new().chain_update(&header[..64]);
        Cursor {
            header,
            coinbase,
            midstate,
            next: u64::from(self.first),
        }
    }
}

struct Cursor {
    header: [u8; 80],
    coinbase: Transaction,
    midstate: Sha256,
    next: u64,
}

pub struct Solution {
    pub height: u32,
    pub hash: BlockHash,
    pub block: String,
}

impl Cursor {
    fn attempt(&mut self, job: &Job) -> Option<Solution> {
        self.header[76..].copy_from_slice(&(self.next as u32).to_le_bytes());
        self.next += 1;
        let first = self
            .midstate
            .clone()
            .chain_update(&self.header[64..])
            .finalize();
        let hash: HashBytes = Sha256::digest(first).into();
        if hash.iter().rev().cmp(job.target.iter()).is_gt() || job.solved.swap(true, Relaxed) {
            return None;
        }
        let mut block = self.header.to_vec();
        block.extend(serialize(&VarInt(job.count as u64 + 1)));
        block.extend(serialize(&self.coinbase));
        block.extend_from_slice(&job.transactions);
        Some(Solution {
            height: job.height,
            hash: BlockHash::from_byte_array(hash),
            block: hex::encode(block),
        })
    }
}

pub struct Shared {
    pub job: Mutex<Option<Arc<Job>>>,
    pub hashes: AtomicU64,
    pub gpu_hashes: AtomicU64,
    pub stopping: AtomicBool,
    extra: AtomicU64,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            job: Mutex::default(),
            hashes: AtomicU64::new(0),
            gpu_hashes: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            extra: AtomicU64::new(rand::random()),
        }
    }
}

pub fn worker(shared: &Shared, cpu: u8, results: Sender<Solution>) {
    const WINDOW: Duration = Duration::from_millis(50);
    let budget = WINDOW.mul_f64(f64::from(cpu) / 100.0);
    let mut current: Option<(Arc<Job>, Cursor)> = None;
    while !shared.stopping.load(Relaxed) {
        let start = Instant::now();
        let job = shared.job.lock().unwrap().clone();
        let Some(job) = job.filter(|j| !j.solved.load(Relaxed)) else {
            current = None;
            thread::sleep(WINDOW);
            continue;
        };
        if current
            .as_ref()
            .is_none_or(|(old, _)| !Arc::ptr_eq(old, &job))
        {
            current = Some((job.clone(), job.cursor(shared.extra.fetch_add(1, Relaxed))));
        }
        let (_, cursor) = current.as_mut().unwrap();
        let mut hashes = 0;
        while start.elapsed() < budget
            && !job.solved.load(Relaxed)
            && !shared.stopping.load(Relaxed)
        {
            if cursor.next > u64::from(job.last) {
                *cursor = job.cursor(shared.extra.fetch_add(1, Relaxed));
            }
            let batch = (u64::from(job.last) + 1 - cursor.next).min(64);
            for _ in 0..batch {
                hashes += 1;
                if let Some(solution) = cursor.attempt(&job) {
                    let _ = results.send(solution);
                    break;
                }
            }
        }
        shared.hashes.fetch_add(hashes, Relaxed);
        // Account for the last batch overrunning its time budget.
        let rest = start
            .elapsed()
            .mul_f64(f64::from(100 - cpu) / f64::from(cpu));
        thread::sleep(rest);
    }
}

pub fn gpu_worker(
    shared: &Shared,
    mut device: crate::gpu::Device,
    budget: crate::budget::GpuBudget,
    results: Sender<Solution>,
) -> Result<()> {
    let mut current: Option<(Arc<Job>, Cursor)> = None;
    while !shared.stopping.load(Relaxed) {
        let job = shared.job.lock().unwrap().clone();
        let Some(job) = job.filter(|j| !j.solved.load(Relaxed)) else {
            current = None;
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if current.as_ref().is_none_or(|(old, cursor)| {
            !Arc::ptr_eq(old, &job) || cursor.next > u64::from(job.last)
        }) {
            current = Some((job.clone(), job.cursor(shared.extra.fetch_add(1, Relaxed))));
        }
        let (_, cursor) = current.as_mut().unwrap();
        let start = cursor.next;
        let count = (u64::from(job.last) + 1 - start).min(u64::from(budget.batch_size)) as u32;
        let input = crate::gpu::input(&cursor.header, &job.target, start as u32, count);
        let began = Instant::now();
        let hit = device.search(&input)?;
        shared.gpu_hashes.fetch_add(u64::from(count), Relaxed);
        if let Some(offset) = hit {
            ensure!(offset < count, "GPU returned an out-of-range nonce");
            if shared
                .job
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|j| Arc::ptr_eq(j, &job))
            {
                // Use the same CPU verification and single-winner flag as CPU workers.
                cursor.next = start + u64::from(offset);
                if let Some(solution) = cursor.attempt(&job) {
                    results.send(solution)?;
                } else {
                    ensure!(
                        job.solved.load(Relaxed),
                        "GPU returned an invalid proof of work"
                    );
                }
            }
        }
        cursor.next = start + u64::from(count);
        let rest = began
            .elapsed()
            .mul_f64(f64::from(100 - budget.percent) / f64::from(budget.percent));
        let deadline = Instant::now() + rest;
        while Instant::now() < deadline && !shared.stopping.load(Relaxed) {
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(50)),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitcoin::{Network, blockdata::constants::genesis_block};

    #[test]
    fn coinbase_branches_match_full_tree_for_odd_and_even_blocks() {
        for count in 1..20 {
            let leaves: Vec<_> = (0..count).map(|i| sha256d::Hash::hash(&[i])).collect();
            let hashes: Vec<_> = leaves.iter().map(|h| h.to_byte_array()).collect();
            let branch = coinbase_branch(hashes.clone());
            let root = branch.into_iter().fold(hashes[0], pair);
            assert_eq!(
                root,
                bitcoin::merkle_tree::calculate_root(leaves.into_iter())
                    .unwrap()
                    .to_byte_array()
            );
        }
    }

    #[test]
    fn nonce_search_recognizes_and_serializes_mainnet_genesis() {
        let genesis = genesis_block(Network::Bitcoin);
        let header: [u8; 80] = serialize(&genesis.header).try_into().unwrap();
        let start = genesis.header.nonce - 1;
        let data = serde_json::json!({
            "version":1,"previousblockhash":genesis.header.prev_blockhash,
            "height":1,"curtime":genesis.header.time,"bits":"1d00ffff","target":hex::encode(genesis.header.target().to_be_bytes()),
            "rules":[],"noncerange":"00000000ffffffff","coinbasevalue":5000000000u64,"transactions":[]
        });
        let job = Job::new(serde_json::from_value(data).unwrap(), &ScriptBuf::new()).unwrap();
        let mut cursor = Cursor {
            header,
            coinbase: genesis.txdata[0].clone(),
            midstate: Sha256::new().chain_update(&header[..64]),
            next: start.into(),
        };
        assert!(cursor.attempt(&job).is_none());
        let solution = cursor.attempt(&job).unwrap();
        assert_eq!(solution.hash, genesis.block_hash());
        assert_eq!(solution.block, hex::encode(serialize(&genesis)));
    }
}
