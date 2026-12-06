use crate::rpc::Credentials;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use url::{Host, Url};

#[derive(Default, Clone, Copy)]
pub struct Usage {
    ram_kib: Option<u64>,
    disk_kib: Option<u64>,
}

impl Usage {
    pub fn line(self) -> String {
        fn size(kib: Option<u64>) -> String {
            match kib {
                Some(k) if k >= 1024 * 1024 => format!("{:.1} GiB", k as f64 / 1048576.0),
                Some(k) => format!("{:.1} MiB", k as f64 / 1024.0),
                None => "n/a".into(),
            }
        }
        format!("RAM {} · Disk {}", size(self.ram_kib), size(self.disk_kib))
    }
}

pub fn compose_miner() -> bool {
    std::env::var("BTC_COMPOSE_MINER").as_deref() == Ok("1")
}

pub struct Source {
    dir: PathBuf,
    compose: bool,
    disk_sample: Option<(Instant, Option<u64>)>,
}

impl Source {
    pub fn for_rpc(url: &Url, credentials: &Credentials) -> Option<Self> {
        let compose = compose_miner() && url.host_str() == Some("node");
        let local = match url.host()? {
            Host::Domain(name) => name == "localhost",
            Host::Ipv4(ip) => ip.is_loopback(),
            Host::Ipv6(ip) => ip.is_loopback(),
        };
        let Credentials::Cookie(cookie) = credentials else {
            return None;
        };
        if !(local || compose) || cookie.file_name()? != ".cookie" {
            return None;
        }
        let dir = cookie.parent()?.to_owned();
        Some(Self {
            dir,
            compose,
            disk_sample: None,
        })
    }

    pub fn sample(&mut self) -> Usage {
        if !self.dir.join("chainstate").is_dir() || !self.dir.join("blocks").is_dir() {
            return Usage::default();
        }
        let ram_kib = if self.compose {
            published_ram(Path::new("/data/node/.miner-anon-kib"))
        } else {
            native_ram(&self.dir)
        };
        if self
            .disk_sample
            .is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(120))
        {
            let disk = Command::new("du")
                .arg("-sk")
                .arg(&self.dir)
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| {
                    String::from_utf8_lossy(&out.stdout)
                        .split_whitespace()
                        .next()?
                        .parse()
                        .ok()
                });
            self.disk_sample = Some((Instant::now(), disk));
        }
        Usage {
            ram_kib,
            disk_kib: self.disk_sample.and_then(|(_, size)| size),
        }
    }
}

fn published_ram(path: &Path) -> Option<u64> {
    let age = fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()?;
    if age > Duration::from_secs(45) {
        return None;
    }
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn native_ram(dir: &Path) -> Option<u64> {
    let pid: u32 = fs::read_to_string(dir.join("bitcoind.pid"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    process_ram(pid)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn core_process(name: &str) -> bool {
    matches!(
        name,
        "bitcoind" | "bitcoin-node" | "bitcoin-qt" | "Bitcoin-Qt"
    )
}

#[cfg(target_os = "linux")]
fn process_ram(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let field = |key| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
    };
    if !core_process(field("Name:")?) {
        return None;
    }
    field("RssAnon:")?.strip_suffix(" kB")?.trim().parse().ok()
}

#[cfg(target_os = "macos")]
fn process_ram(pid: u32) -> Option<u64> {
    let pid = i32::try_from(pid).ok().filter(|p| *p > 0)?;
    let output = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()?;
    let command = std::str::from_utf8(&output.stdout).ok()?.trim();
    if !output.status.success() || !core_process(Path::new(command).file_name()?.to_str()?) {
        return None;
    }
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v0>::uninit();
    // SAFETY: V0 selects the matching output layout; only read it on success.
    unsafe {
        if libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V0, usage.as_mut_ptr().cast()) != 0 {
            return None;
        }
        Some(usage.assume_init().ri_phys_footprint / 1024)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn process_ram(_pid: u32) -> Option<u64> {
    None
}
