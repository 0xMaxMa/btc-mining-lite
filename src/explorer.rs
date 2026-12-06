use crate::node_usage::{Source, Usage};
use crate::{display::Update, rpc::Rpc};
use bitcoin::BlockHash;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Receiver, Sender},
};

#[derive(Clone, Copy)]
pub struct Candidate {
    pub height: u32,
    pub txs: usize,
    pub size: usize,
    pub reward: u64,
    pub fees: Option<u64>,
}

impl Candidate {
    pub fn summary(&self) -> String {
        let fees = self
            .fees
            .map(|v| format!("{v} sat"))
            .unwrap_or_else(|| "n/a".into());
        format!(
            "#{} · {} tx · {:.1} kB · fees {fees}",
            self.height,
            self.txs,
            self.size as f64 / 1000.0
        )
    }
}

#[derive(Clone, Deserialize)]
pub struct BlockStats {
    height: u32,
    txs: u64,
    totalfee: u64,
    feerate_percentiles: [u64; 5],
    time: i64,
}
impl BlockStats {
    pub fn row(&self) -> String {
        let mins = (Utc::now().timestamp().saturating_sub(self.time) / 60).max(0);
        format!(
            "  #{:<9} {:>6} tx   {:>4} sat/vB   {:>11.8} BTC   {:>4}m",
            self.height,
            self.txs,
            self.feerate_percentiles[2],
            self.totalfee as f64 / 1e8,
            mins
        )
    }
}

#[derive(Deserialize)]
pub struct Mempool {
    size: u64,
    bytes: u64,
}

#[derive(Default)]
pub struct Explorer {
    recent: Vec<BlockStats>,
    pool: Option<Mempool>,
    pub usage: Usage,
}

impl Explorer {
    pub fn pool_line(&self) -> String {
        self.pool
            .as_ref()
            .map(|p| format!("{} pending tx · {:.2} MvB", p.size, p.bytes as f64 / 1e6))
            .unwrap_or_else(|| "unavailable".into())
    }

    pub fn recent_lines(&self) -> String {
        if self.recent.is_empty() {
            return "  Waiting for block statistics".into();
        }
        self.recent
            .iter()
            .map(BlockStats::row)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// Explorer requests have their own thread so a slow stats query never holds up submitblock.
pub fn observe(
    rpc: &Rpc,
    mut source: Option<Source>,
    requests: Receiver<(u32, BlockHash)>,
    updates: Sender<Update>,
    stopping: &AtomicBool,
) {
    let mut tip = None;
    let mut recent = Vec::new();
    while let Ok((height, hash)) = requests.recv() {
        if stopping.load(Relaxed) {
            break;
        }
        let count = height.min(crate::HISTORY_ROWS as u32);
        if tip != Some(hash) || recent.len() != count as usize {
            recent.clear();
            for depth in 0..count {
                if stopping.load(Relaxed) {
                    return;
                }
                let which = if depth == 0 {
                    json!(hash)
                } else {
                    json!(height - 1 - depth)
                };
                let fields = ["height", "txs", "totalfee", "feerate_percentiles", "time"];
                if let Ok(block) = rpc.call::<BlockStats>("getblockstats", json!([which, fields])) {
                    recent.push(block);
                }
            }
            tip = Some(hash);
        }
        if stopping.load(Relaxed) {
            break;
        }
        let pool = rpc.call("getmempoolinfo", json!([])).ok();
        if updates
            .send(Update::Explorer(Explorer {
                recent: recent.clone(),
                pool,
                usage: source.as_mut().map(Source::sample).unwrap_or_default(),
            }))
            .is_err()
        {
            break;
        }
    }
}
