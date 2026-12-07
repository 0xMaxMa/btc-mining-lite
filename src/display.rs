use crate::dashboard::{Dashboard, SyncProgress};
use crate::{
    explorer::{Candidate, Explorer},
    host::Host,
};
use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use std::sync::{
    atomic::{AtomicU64, Ordering::Relaxed},
    mpsc::{Receiver, RecvTimeoutError},
};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn uptime(seconds: u64) -> String {
    let days = seconds / 86400;
    let clock = format!(
        "{:02}h {:02}m {:02}s",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    );
    if days == 0 {
        clock
    } else {
        format!("{days}d {clock}")
    }
}

pub struct LogFile {
    path: PathBuf,
    file: File,
    size: u64,
}

impl LogFile {
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .with_context(|| format!("opening log {}", path.display()))?;
        Ok(Self {
            path: path.to_owned(),
            size: file.metadata()?.len(),
            file,
        })
    }

    fn line(&mut self, message: &str) -> Result<()> {
        if self.size > 8 * 1024 * 1024 {
            let mut backup = self.path.as_os_str().to_owned();
            backup.push(".1");
            fs::rename(&self.path, backup)?;
            *self = Self::open(&self.path)?;
        }
        writeln!(self.file, "{message}")?;
        self.size += message.len() as u64 + 1;
        Ok(())
    }
}

pub enum Update {
    Connected(&'static str),
    Sync(SyncProgress),
    Mining { candidate: Candidate, new_tip: bool },
    Found(String),
    Accepted(String),
    Known(String),
    Rejected(String),
    Retry(String),
    GpuStopped(String),
    Explorer(Explorer),
}

pub struct Display {
    panel: bool,
    host: Host,
    explorer: Explorer,
    activity: VecDeque<String>,
    network: String,
    sync: Option<SyncProgress>,
    log: Option<LogFile>,
    start: Instant,
    last_sample: Instant,
    last_print: Instant,
    last_total: u64,
    last_gpu: u64,
    history: VecDeque<f64>,
    settings: String,
    gpu_status: String,
    pub accepted: u64,
    pub rejected: u64,
}

impl Display {
    pub fn new(plain: bool, log: Option<LogFile>, settings: String, network: &str) -> Self {
        let panel =
            !plain && io::stderr().is_terminal() && std::env::var("TERM").as_deref() != Ok("dumb");
        if panel {
            eprint!("\x1b[?1049h\x1b[?25l\x1b[2J\x1b[H");
        }
        let now = Instant::now();
        Self {
            panel,
            host: Host::new(),
            explorer: Explorer::default(),
            activity: VecDeque::new(),
            network: network.to_owned(),
            sync: None,
            log,
            start: now,
            last_sample: now,
            last_print: now,
            last_total: 0,
            last_gpu: 0,
            history: VecDeque::new(),
            settings,
            gpu_status: "OFF · disabled in config".into(),
            accepted: 0,
            rejected: 0,
        }
    }
    pub fn event(&mut self, kind: &str, msg: &str) -> Result<()> {
        let time = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        let safe: String = msg.chars().filter(|c| !c.is_control()).take(1500).collect();
        let line = format!("{time}  {kind:<7} {safe}");
        if let Some(log) = &mut self.log {
            log.line(&line)?;
        }
        if self.panel {
            if kind == "STOP" || kind == "ERROR" {
                self.close_panel();
                eprintln!("{line}");
            } else if kind != "STATUS" {
                if self.activity.len() == crate::HISTORY_ROWS {
                    self.activity.pop_front();
                }
                self.activity
                    .push_back(format!("{}  {kind:<7} {safe}", &time[11..19]));
            }
        } else if self.log.is_none() {
            writeln!(io::stderr().lock(), "{line}")?;
        }
        Ok(())
    }
    pub fn set_gpu_status(&mut self, active: bool, message: &str) -> Result<()> {
        self.gpu_status = format!("{} · {message}", if active { "ON" } else { "OFF" });
        self.event(if active { "GPU" } else { "GPU OFF" }, message)
    }

    pub fn monitor(
        &mut self,
        events: Receiver<Update>,
        hashes: &AtomicU64,
        mut gpu: Option<&AtomicU64>,
    ) -> Result<()> {
        let mut state = "CONNECTING";
        let mut work = None;
        loop {
            let wait = Duration::from_secs(1).saturating_sub(self.last_sample.elapsed());
            match events.recv_timeout(wait) {
                Ok(Update::Connected(chain)) => {
                    self.event("RPC", &format!("Connected to Bitcoin Core · {chain}"))?
                }
                Ok(Update::Sync(progress)) => {
                    state = "SYNCING";
                    work = None;
                    self.sync = Some(progress);
                }
                Ok(Update::GpuStopped(reason)) => {
                    gpu = None;
                    self.set_gpu_status(false, &reason)?;
                }
                Ok(Update::Explorer(snapshot)) => self.explorer = snapshot,
                Ok(Update::Mining { candidate, new_tip }) => {
                    self.sync = None;
                    state = "MINING";
                    work = Some(candidate);
                    if new_tip {
                        self.event("WORK", &format!("Mining {}", candidate.summary()))?;
                    }
                }
                Ok(Update::Found(block)) => {
                    state = "SUBMITTING";
                    self.event("FOUND", &block)?;
                }
                Ok(Update::Accepted(block)) => {
                    self.accepted += 1;
                    self.event("ACCEPT", &block)?;
                }
                Ok(Update::Known(block)) => self.event("KNOWN", &block)?,
                Ok(Update::Rejected(reason)) => {
                    self.rejected += 1;
                    self.event("REJECT", &reason)?;
                }
                Ok(Update::Retry(reason)) => {
                    self.sync = None;
                    self.explorer.usage = Default::default();
                    state = "RETRYING";
                    work = None;
                    self.event("RETRY", &reason)?;
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.sample(
                hashes.load(Relaxed),
                gpu.map(|g| g.load(Relaxed)),
                state,
                work,
            )?;
        }
        Ok(())
    }

    fn sample(
        &mut self,
        total: u64,
        gpu: Option<u64>,
        state: &str,
        work: Option<Candidate>,
    ) -> Result<()> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_sample);
        if dt < Duration::from_secs(1) {
            return Ok(());
        }
        self.host.refresh();
        let cpu_rate = (total - self.last_total) as f64 / dt.as_secs_f64();
        let gpu_rate = gpu.map(|count| (count - self.last_gpu) as f64 / dt.as_secs_f64());
        self.last_gpu = gpu.unwrap_or_default();
        let rate = cpu_rate + gpu_rate.unwrap_or_default();
        self.last_total = total;
        self.last_sample = now;
        if self.history.len() == 24 {
            self.history.pop_front();
        }
        self.history.push_back(rate);
        let peak = self.history.iter().copied().fold(1.0, f64::max);
        let bars = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        let graph: String = self
            .history
            .iter()
            .map(|v| bars[(v / peak * 7.0).round() as usize])
            .collect();
        let uptime = uptime(self.start.elapsed().as_secs());
        let job = self
            .sync
            .as_ref()
            .map(SyncProgress::summary)
            .or_else(|| work.map(|c| c.summary()))
            .unwrap_or_else(|| "waiting".into());
        let format_rate = |rate: f64| {
            if rate >= 1e6 {
                format!("{:.2} MH/s", rate / 1e6)
            } else {
                format!("{:.2} kH/s", rate / 1e3)
            }
        };
        let speed = format_rate(rate);
        let split =
            gpu_rate.map(|g| format!("CPU {} · GPU {}", format_rate(cpu_rate), format_rate(g)));
        if self.panel {
            let (rows, cols) = console::Term::stderr().size();
            let dashboard = Dashboard {
                host: &self.host,
                explorer: &self.explorer,
                network: &self.network,
                state,
                speed: &speed,
                graph: &graph,
                split: split.as_deref(),
                gpu_status: &self.gpu_status,
                settings: &self.settings,
                uptime: &uptime,
                accepted: self.accepted,
                rejected: self.rejected,
                work,
                sync: self.sync.as_ref(),
                activity: &self.activity,
            };
            let frame = dashboard.frame(cols.into(), rows.into());
            let mut stderr = io::stderr().lock();
            write!(stderr, "\x1b[H{frame}\x1b[K\x1b[J")?;
            stderr.flush()?;
        }
        if (!self.panel || self.log.is_some())
            && (self.last_print == self.start
                || self.last_print.elapsed() >= Duration::from_secs(30))
        {
            self.last_print = now;
            self.event(
                "STATUS",
                &format!(
                    "{state} | {job} | {speed} | {} | {} | {} accepted · {} rejected | {uptime}",
                    split.as_ref().map_or_else(
                        || self.settings.clone(),
                        |s| format!("{} | {s}", self.settings)
                    ),
                    self.host.summary(),
                    self.accepted,
                    self.rejected
                ),
            )?;
        }
        Ok(())
    }
}

impl Display {
    fn close_panel(&mut self) {
        if self.panel {
            self.panel = false;
            let _ = write!(io::stderr().lock(), "\x1b[?25h\x1b[?1049l");
        }
    }
}
impl Drop for Display {
    fn drop(&mut self) {
        self.close_panel();
    }
}

#[cfg(test)]
mod tests {
    use super::uptime;

    #[test]
    fn uptime_wraps_hours_at_midnight() {
        assert_eq!(uptime(86399), "23h 59m 59s");
        assert_eq!(uptime(86400), "1d 00h 00m 00s");
        assert_eq!(uptime(10 * 86400 + 3661), "10d 01h 01m 01s");
    }
}
