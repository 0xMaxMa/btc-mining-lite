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
        let ram = 100.0 * used_memory(sys) as f32 / sys.total_memory().max(1) as f32;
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
        used_memory(sys) as f64 / GIB,
        sys.total_memory() as f64 / GIB
    )
}

/// RAM in use in bytes. On macOS this is active + wired pages, the same figure htop shows; it leaves out
/// inactive pages and memory held by the compressor, so it reads lower than Activity Monitor's "Memory Used".
fn used_memory(sys: &System) -> u64 {
    #[cfg(target_os = "macos")]
    if let Some(bytes) = mac::active_wired_bytes() {
        return bytes;
    }
    sys.used_memory()
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::OnceLock;

    // Declared here because the libc bindings are deprecated in favour of the mach2 crate.
    unsafe extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
        fn host_statistics64(
            host: libc::mach_port_t,
            flavor: libc::host_flavor_t,
            info: *mut libc::integer_t,
            count: *mut libc::mach_msg_type_number_t,
        ) -> libc::kern_return_t;
    }

    pub fn active_wired_bytes() -> Option<u64> {
        // Keep one host port for the process: each mach_host_self() call adds a send right.
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: mach_host_self has no preconditions.
        let host = *HOST.get_or_init(|| unsafe { mach_host_self() });
        let mut stat = std::mem::MaybeUninit::<libc::vm_statistics64>::zeroed();
        let mut count = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: stat holds HOST_VM_INFO64_COUNT integers and count says so; only read it on success.
        let stat = unsafe {
            if host_statistics64(
                host,
                libc::HOST_VM_INFO64,
                stat.as_mut_ptr().cast(),
                &mut count,
            ) != libc::KERN_SUCCESS
            {
                return None;
            }
            stat.assume_init()
        };
        // SAFETY: sysconf has no preconditions.
        let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        Some((u64::from(stat.active_count) + u64::from(stat.wire_count)) * page)
    }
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use sysinfo::{MemoryRefreshKind, System};

    #[test]
    fn active_wired_fits_in_ram() {
        let mut sys = System::new().unwrap();
        sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let used = super::mac::active_wired_bytes().unwrap();
        assert!(
            used > 0 && used <= sys.total_memory(),
            "{used} of {}",
            sys.total_memory()
        );
        eprintln!("active+wired {:.2} GiB", used as f64 / (1u64 << 30) as f64);
    }
}
