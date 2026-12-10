/// What the report says about the machine and the build, read once at start.
pub struct Machine {
    pub target: &'static str,
    pub cpu: String,
    pub cores: usize,
    pub ram_gib: Option<f64>,
    pub simd: Vec<&'static str>,
}

impl Machine {
    pub fn detect() -> Self {
        let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        Self {
            target: env!("IMGALIFIER_TARGET"),
            cpu: cpu_name(&cpuinfo),
            cores: std::thread::available_parallelism().map_or(1, usize::from),
            ram_gib: ram_gib(),
            simd: simd(&cpuinfo),
        }
    }

    pub fn line(&self) -> String {
        let ram = self.ram_gib.map_or_else(|| "?".to_owned(), |g| format!("{g:.1}G"));
        let simd = if self.simd.is_empty() {
            "none".to_owned()
        } else {
            self.simd.join(",")
        };
        format!(
            "target={} cpu=\"{}\" cores={} ram={ram} simd={simd}",
            self.target, self.cpu, self.cores
        )
    }
}

fn field<'a>(cpuinfo: &'a str, key: &str) -> Option<&'a str> {
    cpuinfo.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key && !v.trim().is_empty()).then(|| v.trim())
    })
}

fn cpu_name(cpuinfo: &str) -> String {
    let model = field(cpuinfo, "model name").or_else(|| field(cpuinfo, "Processor"));
    let board = field(cpuinfo, "Hardware").or_else(|| field(cpuinfo, "Model"));
    let part = field(cpuinfo, "CPU part");
    let name = match (model, board) {
        (Some(m), Some(b)) => format!("{m} / {b}"),
        (Some(m), None) => m.to_owned(),
        (None, Some(b)) => b.to_owned(),
        (None, None) => part.map_or_else(|| "unknown".to_owned(), |p| format!("CPU part {p}")),
    };
    name.replace('"', "'")
}

fn ram_gib() -> Option<f64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kib: f64 = field(&meminfo, "MemTotal")?.split_whitespace().next()?.parse().ok()?;
    Some(kib / 1024.0 / 1024.0)
}

/// SIMD the binary can use: detected at run time on x86, compiled in on ARM (plus whether the CPU itself has NEON).
fn simd(
    #[cfg_attr(any(target_arch = "x86", target_arch = "x86_64"), allow(unused_variables))] cpuinfo: &str,
) -> Vec<&'static str> {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let found = [
        ("sse4.1", std::arch::is_x86_feature_detected!("sse4.1")),
        ("avx2", std::arch::is_x86_feature_detected!("avx2")),
        ("avx512f", std::arch::is_x86_feature_detected!("avx512f")),
    ];
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let found = [
        ("neon", cfg!(any(target_arch = "aarch64", target_feature = "neon"))),
        (
            "cpu-neon",
            field(cpuinfo, "Features").is_some_and(|f| f.split_whitespace().any(|w| w == "neon" || w == "asimd")),
        ),
    ];
    found.into_iter().filter_map(|(name, on)| on.then_some(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arm_cpuinfo_names_core_and_board() {
        let info = "processor\t: 0\nmodel name\t: ARMv7 Processor rev 10 (v7l)\nHardware\t: Freescale i.MX6 Quad\n";
        assert_eq!(cpu_name(info), "ARMv7 Processor rev 10 (v7l) / Freescale i.MX6 Quad");
    }
}
