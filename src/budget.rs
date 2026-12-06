use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    thread,
};

#[derive(Default, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]
struct Budget {
    cores: Option<usize>,
    cpu_percent: Option<u8>,
}

fn setting<T: std::str::FromStr + Copy>(
    flag: Option<T>,
    key: &str,
    configured: Option<T>,
    default: T,
) -> Result<T> {
    if let Some(value) = flag {
        return Ok(value);
    }
    match env::var(key) {
        Ok(s) if !s.is_empty() => s
            .parse()
            .ok()
            .with_context(|| format!("invalid {key}: {s}")),
        Err(env::VarError::NotUnicode(_)) => anyhow::bail!("invalid {key}"),
        _ => Ok(configured.unwrap_or(default)),
    }
}

pub fn resolve(
    config: Option<&Path>,
    cores: Option<usize>,
    percent: Option<u8>,
) -> Result<(usize, u8)> {
    let path = config.map(Path::to_owned).unwrap_or_else(|| {
        PathBuf::from(env::var_os("STATE_DIR").unwrap_or_else(|| "datadir".into()))
            .join("miner.json")
    });
    let budget: Budget = match fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).with_context(|| format!("invalid {}", path.display()))?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound && config.is_none() => Budget::default(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let cores = setting(cores, "CORES", budget.cores, 1)?;
    let percent = setting(percent, "CPU_PERCENT", budget.cpu_percent, 25)?;
    let available = thread::available_parallelism()?.get();
    ensure!(
        (1..=available).contains(&cores),
        "CORES must be between 1 and {available}"
    );
    ensure!(
        (1..=100).contains(&percent),
        "CPU_PERCENT must be between 1 and 100"
    );
    Ok((cores, percent))
}
