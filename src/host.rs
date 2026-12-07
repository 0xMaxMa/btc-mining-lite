use console::style;
use sysinfo::{MemoryRefreshKind, System};

pub struct Host {
    system: Option<System>,
    gpu: String,
}

impl Host {
    pub fn new() -> Self {
        let mut system = System::new().ok();
        if let Some(sys) = &mut system {
            // CPU utilization is computed from two samples of the OS counters.
            sys.refresh_cpu_usage();
        }
        Self {
            system,
            gpu: crate::gpu::inventory(),
        }
    }

    pub fn refresh(&mut self) {
        if let Some(sys) = &mut self.system {
            sys.refresh_cpu_usage();
            sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        }
    }

    pub fn scope(&self) -> &'static str {
        if crate::node_usage::compose_miner() {
            "DOCKER LINUX"
        } else if cfg!(target_os = "macos") {
            "macOS"
        } else {
            std::env::consts::OS
        }
    }

    pub fn summary(&self) -> String {
        let Some(sys) = &self.system else {
            return "host metrics unavailable".into();
        };
        format!(
            "{} CPU {:.1}% | RAM {}",
            self.scope(),
            sys.global_cpu_usage(),
            memory(sys)
        )
    }

    pub fn panel(&self, available: usize, rows: usize) -> Vec<String> {
        let Some(sys) = &self.system else {
            return vec![self.summary(), format!("GPU  {}", self.gpu)];
        };
        let cpu = sys.global_cpu_usage();
        let ram = 100.0 * sys.used_memory() as f32 / sys.total_memory().max(1) as f32;
        let width = available.saturating_sub(27).clamp(4, 30);
        let mut lines = vec![format!("CPU  {} {:5.1}%", meter(cpu, width, false), cpu)];
        // Five spaces of indent, 13 columns per core, three spaces between cells.
        let columns = (available.saturating_sub(2) / 16).clamp(1, 8);
        let capacity = columns * rows.saturating_sub(3);
        let mut entries: Vec<_> = sys.cpus().iter().enumerate().collect();
        if entries.len() > capacity {
            entries.sort_by(|a, b| b.1.usage().total_cmp(&a.1.usage()));
            entries.truncate(capacity);
            entries.sort_by_key(|entry| entry.0);
            if capacity > 0 {
                lines[0].push_str(" · busiest");
            }
        }
        for row in entries.chunks(columns) {
            let cells: Vec<_> = row
                .iter()
                .map(|(id, cpu)| {
                    let usage = cpu.usage();
                    format!("{id:>2} {} {:3.0}%", meter(usage, 5, false), usage)
                })
                .collect();
            lines.push(format!("     {}", cells.join("   ")));
        }
        lines.push(format!("RAM  {} {}", meter(ram, width, true), memory(sys)));
        lines.push(format!("GPU  {}", self.gpu));
        lines
    }
}

fn memory(sys: &System) -> String {
    const GIB: f64 = (1u64 << 30) as f64;
    format!(
        "{:.1} / {:.1} GiB",
        sys.used_memory() as f64 / GIB,
        sys.total_memory() as f64 / GIB
    )
}

pub fn meter(pct: f32, width: usize, ram: bool) -> String {
    let filled = (pct.clamp(0.0, 100.0) * width as f32 / 100.0).round() as usize;
    let on = style("▰".repeat(filled)).for_stderr();
    let on = if ram {
        on.cyan()
    } else if pct >= 85.0 {
        on.red()
    } else if pct >= 60.0 {
        on.yellow()
    } else {
        on.green()
    };
    format!(
        "{}{}",
        on,
        style("·".repeat(width - filled)).for_stderr().dim()
    )
}
