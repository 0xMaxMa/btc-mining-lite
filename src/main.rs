mod budget;
mod dashboard;
mod display;
mod explorer;
mod gpu;
mod host;
mod mining;
mod node_usage;
mod rpc;
mod wallet;

use anyhow::{Context, Result, bail};
use bitcoin::{Address, Network, ScriptBuf};
use clap::{Parser, Subcommand, ValueEnum};
use display::{Display, LogFile, Update};
use mining::{Job, Shared, Solution, Template};
use rpc::{Credentials, Rpc};
use serde::Deserialize;
use serde_json::json;
use std::{
    env,
    path::PathBuf,
    str::FromStr,
    sync::{
        Arc,
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
use url::Url;

const HISTORY_ROWS: usize = 5;

#[derive(Clone, Copy, ValueEnum)]
enum Chain {
    Mainnet,
    Testnet,
    Testnet4,
    Regtest,
}
impl Chain {
    fn info(self) -> (Network, &'static str, u16, &'static str) {
        match self {
            Self::Mainnet => (Network::Bitcoin, "main", 8332, ""),
            Self::Testnet => (Network::Testnet, "test", 18332, "testnet3"),
            Self::Testnet4 => (Network::Testnet4, "testnet4", 48332, "testnet4"),
            Self::Regtest => (Network::Regtest, "regtest", 18443, "regtest"),
        }
    }
}

#[derive(Parser)]
#[command(
    version,
    subcommand_negates_reqs = true,
    args_conflicts_with_subcommands = true,
    about = "Solo-mine Bitcoin Core templates with a limited CPU budget"
)]
struct Args {
    #[command(subcommand)]
    command: Option<Action>,
    /// Bitcoin address to receive the block subsidy and fees
    #[arg(long, required = true)]
    address: Option<String>,
    /// Number of hashing workers (one logical CPU per worker at full load)
    #[arg(long)]
    cores: Option<usize>,
    /// Target CPU duty cycle per worker (1-100)
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
    cpu_percent: Option<u8>,
    /// Enable GPU hashing alongside CPU workers
    #[arg(long, num_args = 0..=1, default_missing_value = "true")]
    gpu: Option<bool>,
    /// Logical nonce attempts per GPU dispatch
    #[arg(long, alias = "gpu-threads")]
    gpu_batch_size: Option<u32>,
    /// GPU dispatch duty cycle (1-100)
    #[arg(long)]
    gpu_percent: Option<u8>,
    /// Miner budget configuration (default: STATE_DIR/miner.json, with STATE_DIR defaulting to ./datadir)
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Chain::Mainnet)]
    network: Chain,
    /// Bitcoin Core HTTP(S) endpoint (default: loopback, network-specific port)
    #[arg(long)]
    rpc_url: Option<Url>,
    /// Bitcoin Core auth cookie (default: network's standard data directory)
    #[arg(long)]
    cookie: Option<PathBuf>,
    /// Seconds between block template requests
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u64).range(1..=600))]
    refresh_secs: u64,
    /// Disable the live terminal dashboard
    #[arg(long)]
    plain: bool,
    /// Detach from the terminal and write a rotating log (Unix)
    #[cfg(unix)]
    #[arg(long)]
    background: bool,
    /// Append events and periodic status to this file (background default: btc-mining-lite.log)
    #[arg(long)]
    log_file: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Action {
    /// Generate an offline BIP39 wallet and its first native SegWit address
    CreateWallet {
        #[arg(long, value_enum, default_value_t = Chain::Mainnet)]
        network: Chain,
        /// New file in an existing directory, containing the recovery phrase
        #[arg(long)]
        output: PathBuf,
    },
}

fn credentials(args: &Args, subdir: &str) -> Result<Credentials> {
    if let Some(path) = &args.cookie {
        return Ok(Credentials::Cookie(path.clone()));
    }
    match (env::var("BTC_RPC_USER"), env::var("BTC_RPC_PASSWORD")) {
        (Ok(user), Ok(pass)) => return Ok(Credentials::Login(user, pass)),
        (Err(env::VarError::NotPresent), Err(env::VarError::NotPresent)) => (),
        _ => bail!("set both BTC_RPC_USER and BTC_RPC_PASSWORD"),
    }
    #[cfg(any(target_os = "macos", windows))]
    let root = dirs::data_dir()
        .context("cannot locate Bitcoin directory; use --cookie")?
        .join("Bitcoin");
    #[cfg(not(any(target_os = "macos", windows)))]
    let root = dirs::home_dir()
        .context("cannot locate home directory; use --cookie")?
        .join(".bitcoin");
    Ok(Credentials::Cookie(root.join(subdir).join(".cookie")))
}

#[cfg(unix)]
fn detach(args: &Args) -> Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    let path = args
        .log_file
        .clone()
        .unwrap_or_else(|| PathBuf::from("btc-mining-lite.log"));
    LogFile::open(&path)?;
    let stderr = std::fs::OpenOptions::new().append(true).open(&path)?;
    let mut cmd = Command::new(env::current_exe()?);
    cmd.args(env::args_os().skip(1).filter(|a| a != "--background"));
    if args.log_file.is_none() {
        cmd.arg("--log-file").arg(&path);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    // SAFETY: setsid is async-signal-safe and the hook accesses no shared Rust state.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let child = cmd.spawn().context("starting detached miner")?;
    println!(
        "Miner PID {}\nLog: {}\nStop: kill -TERM {}",
        child.id(),
        path.display(),
        child.id()
    );
    Ok(())
}

fn backoff(failures: &mut u32) -> Duration {
    let seconds = (1u64 << (*failures).min(5)).min(30);
    *failures = failures.saturating_add(1);
    Duration::from_secs(seconds)
}

#[derive(Deserialize)]
struct BlockchainInfo {
    chain: String,
    blocks: u32,
    headers: u32,
    bestblockhash: bitcoin::BlockHash,
    verificationprogress: f64,
    initialblockdownload: bool,
}

fn coordinate(
    args: &Args,
    rpc: &Rpc,
    payout: &ScriptBuf,
    shared: &Shared,
    results: Receiver<Solution>,
    updates: mpsc::Sender<Update>,
    explorer: mpsc::SyncSender<(u32, bitcoin::BlockHash)>,
) -> Result<()> {
    let mut next = Instant::now();
    let mut next_stats = Instant::now();
    let mut syncing = false;
    let mut failures = 0;
    let mut connected = false;
    let mut pending: Option<Solution> = None;
    let mut tip = None;
    let chain = args.network.info().1;
    while !shared.stopping.load(Relaxed) {
        if pending.is_none()
            && let Ok(solution) = results.try_recv()
        {
            updates.send(Update::Found(format!(
                "#{} {}",
                solution.height, solution.hash
            )))?;
            pending = Some(solution);
            *shared.job.lock().unwrap() = None;
            next = Instant::now();
        }
        if Instant::now() >= next {
            let attempt: Result<Duration> = (|| {
                if !connected || syncing {
                    let info: BlockchainInfo = rpc.call("getblockchaininfo", json!([]))?;
                    if info.chain != chain {
                        // A configuration mismatch requires an operator change.
                        shared.stopping.store(true, Relaxed);
                        bail!("node chain is {}, expected {chain}", info.chain);
                    }
                    if !connected {
                        updates.send(Update::Connected(chain))?;
                    }
                    connected = true;
                    syncing = info.initialblockdownload && chain != "regtest";
                    if syncing {
                        #[derive(Deserialize)]
                        struct Peer {
                            presynced_headers: Option<i64>,
                        }
                        let peers: Vec<Peer> =
                            rpc.call("getpeerinfo", json!([])).unwrap_or_default();
                        updates.send(Update::Sync(dashboard::SyncProgress {
                            blocks: info.blocks,
                            headers: info.headers,
                            verified: 100.0 * info.verificationprogress,
                            peers: peers.len(),
                            presync: peers
                                .iter()
                                .filter_map(|p| p.presynced_headers)
                                .max()
                                .unwrap_or(0),
                        }))?;
                        let _ = explorer.try_send((info.blocks + 1, info.bestblockhash));
                        return Ok(Duration::from_secs(15));
                    }
                }
                if let Some(solution) = &pending {
                    let reply: Option<String> = rpc.call("submitblock", json!([solution.block]))?;
                    let delay = match reply.as_deref() {
                        None => {
                            updates.send(Update::Accepted(format!(
                                "#{} {}",
                                solution.height, solution.hash
                            )))?;
                            Duration::ZERO
                        }
                        Some("duplicate") => {
                            updates.send(Update::Known(format!(
                                "#{} {} already recorded",
                                solution.height, solution.hash
                            )))?;
                            Duration::ZERO
                        }
                        Some(reason) => {
                            updates
                                .send(Update::Rejected(format!("#{} {reason}", solution.height)))?;
                            Duration::from_secs(1)
                        }
                    };
                    pending = None;
                    return Ok(delay);
                }
                let template: Template =
                    rpc.call("getblocktemplate", json!([{"rules":["segwit"]}]))?;
                let job = Job::new(template, payout)?;
                updates.send(Update::Mining {
                    candidate: job.candidate,
                    new_tip: tip != Some(job.previous),
                })?;
                if Instant::now() >= next_stats {
                    let _ = explorer.try_send((job.height, job.previous));
                    next_stats = Instant::now() + Duration::from_secs(5);
                }
                tip = Some(job.previous);
                *shared.job.lock().unwrap() = Some(Arc::new(job));
                Ok(Duration::from_secs(args.refresh_secs))
            })();
            let delay = match attempt {
                Ok(delay) => {
                    failures = 0;
                    delay
                }
                Err(e) if shared.stopping.load(Relaxed) => return Err(e),
                Err(e) => {
                    *shared.job.lock().unwrap() = None;
                    connected = false;
                    let delay = backoff(&mut failures);
                    updates.send(Update::Retry(format!(
                        "{e:#} · retry in {}s",
                        delay.as_secs()
                    )))?;
                    delay
                }
            };
            next = Instant::now() + delay;
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(Action::CreateWallet { network, output }) = &args.command {
        let address = wallet::create(network.info().0, output)?;
        println!(
            "Receiving address: {address}\nWallet backup: {} (plaintext, 24 words)",
            output.display()
        );
        return Ok(());
    }
    let address = args.address.as_deref().context("specify --address")?;
    let (cores, cpu_percent, gpu_budget) = budget::resolve(
        args.config.as_deref(),
        args.cores,
        args.cpu_percent,
        args.gpu,
        args.gpu_batch_size,
        args.gpu_percent,
    )?;
    let (network, chain, port, subdir) = args.network.info();
    let payout = Address::from_str(address)?
        .require_network(network)?
        .script_pubkey();
    let url = args
        .rpc_url
        .clone()
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}").parse().unwrap());
    let credentials = credentials(&args, subdir)?;
    let node_usage = node_usage::Source::for_rpc(&url, &credentials);
    let rpc = Rpc::new(url, credentials)?;
    #[cfg(unix)]
    if args.background {
        return detach(&args);
    }
    let log = args.log_file.as_deref().map(LogFile::open).transpose()?;
    let settings = format!("{cores} × {cpu_percent}% CPU");
    let mut ui = Display::new(args.plain, log, settings.clone(), chain);
    let gpu_device = if let Some(budget) = gpu_budget {
        match gpu::open() {
            Ok(device) => {
                ui.set_gpu_status(true, &format!("{} · {budget}", device.name))?;
                Some((device, budget))
            }
            Err(error) => {
                ui.set_gpu_status(false, &format!("{error:#}"))?;
                None
            }
        }
    } else {
        None
    };
    let shared = Arc::new(Shared::new());
    let signal = shared.clone();
    ctrlc::set_handler(move || signal.stopping.store(true, Relaxed))?;
    ui.event(
        "START",
        &format!(
            "pid={} · {chain} · {settings} · payout {}",
            std::process::id(),
            address
        ),
    )?;
    let (tx, rx) = mpsc::channel();
    let result = thread::scope(|scope| {
        for _ in 0..cores {
            let (shared, tx, cpu) = (&*shared, tx.clone(), cpu_percent);
            scope.spawn(move || mining::worker(shared, cpu, tx));
        }
        let (updates, events) = mpsc::channel();
        let gpu_active = gpu_device.is_some();
        if let Some((device, budget)) = gpu_device {
            let (shared, tx, updates) = (&*shared, tx.clone(), updates.clone());
            scope.spawn(move || {
                if let Err(error) = mining::gpu_worker(shared, device, budget, tx) {
                    let _ = updates.send(Update::GpuStopped(format!("{error:#}")));
                }
            });
        }
        let (stats_tx, stats_rx) = mpsc::sync_channel(1);
        let stats_updates = updates.clone();
        scope.spawn(|| {
            explorer::observe(&rpc, node_usage, stats_rx, stats_updates, &shared.stopping)
        });
        let coordinator =
            scope.spawn(|| coordinate(&args, &rpc, &payout, &shared, rx, updates, stats_tx));
        let displayed = ui.monitor(
            events,
            &shared.hashes,
            gpu_active.then_some(&shared.gpu_hashes),
        );
        shared.stopping.store(true, Relaxed);
        let coordinated = coordinator.join().expect("RPC coordinator panicked");
        displayed.and(coordinated)
    });
    if let Err(e) = &result {
        ui.event("ERROR", &format!("{e:#}"))?;
    }
    ui.event(
        "STOP",
        &format!(
            "{} hashes · {} accepted · {} rejected",
            shared.hashes.load(Relaxed) + shared.gpu_hashes.load(Relaxed),
            ui.accepted,
            ui.rejected
        ),
    )?;
    result
}
