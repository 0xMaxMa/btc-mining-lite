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
    gpu: Option<bool>,
    gpu_percent: Option<u8>,
    #[serde(alias = "GPU_THREADS")]
    gpu_batch_size: Option<u32>,
}

#[derive(Clone, Copy)]
pub struct GpuBudget {
    pub percent: u8,
    pub batch_size: u32,
}

impl std::fmt::Display for GpuBudget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.batch_size >= 1000 {
            write!(
                f,
                "{},{:03}",
                self.batch_size / 1000,
                self.batch_size % 1000
            )?;
        } else {
            write!(f, "{}", self.batch_size)?;
        }
        write!(f, " nonces/batch · {}% duty", self.percent)
    }
}

fn setting<T: std::str::FromStr + Copy>(
    flag: Option<T>,
    keys: &[&str],
    configured: Option<T>,
    default: T,
) -> Result<T> {
    if let Some(value) = flag {
        return Ok(value);
    }
    for &key in keys {
        match env::var(key) {
            Ok(s) if !s.is_empty() => {
                return s
                    .parse()
                    .ok()
                    .with_context(|| format!("invalid {key}: {s}"));
            }
            Err(env::VarError::NotUnicode(_)) => anyhow::bail!("invalid {key}"),
            _ => continue,
        }
    }
    Ok(configured.unwrap_or(default))
}

pub fn resolve(
    config: Option<&Path>,
    cores: Option<usize>,
    percent: Option<u8>,
    gpu: Option<bool>,
    gpu_batch_size: Option<u32>,
    gpu_percent: Option<u8>,
) -> Result<(usize, u8, Option<GpuBudget>)> {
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
    let cores = setting(cores, &["CORES"], budget.cores, 1)?;
    let percent = setting(percent, &["CPU_PERCENT"], budget.cpu_percent, 25)?;
    let available = thread::available_parallelism()?.get();
    ensure!(
        (1..=available).contains(&cores),
        "CORES must be between 1 and {available}"
    );
    ensure!(
        (1..=100).contains(&percent),
        "CPU_PERCENT must be between 1 and 100"
    );
    let enabled = setting(gpu, &["GPU"], budget.gpu, false)?;
    let batch_size = setting(
        gpu_batch_size,
        &["GPU_BATCH_SIZE", "GPU_THREADS"],
        budget.gpu_batch_size,
        4096,
    )?;
    let duty = setting(gpu_percent, &["GPU_PERCENT"], budget.gpu_percent, 10)?;
    ensure!(
        (1..=262144).contains(&batch_size),
        "GPU_BATCH_SIZE must be between 1 and 262144"
    );
    ensure!(
        (1..=100).contains(&duty),
        "GPU_PERCENT must be between 1 and 100"
    );
    Ok((
        cores,
        percent,
        enabled.then_some(GpuBudget {
            percent: duty,
            batch_size,
        }),
    ))
}
