//! Lecture de /proc et /sys. Aucun droit administrateur nécessaire.

use std::collections::{HashMap, VecDeque};
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Points gardés par courbe : 2 minutes à une lecture toutes les 2 secondes.
pub const HISTORY: usize = 60;

/// Les valeurs lentes à changer, ou coûteuses à lire, ne sont relues qu'une
/// lecture sur trois (toutes les 6 secondes) : la puce de la carte mère passe par l'ACPI (environ 2 ms)
/// et le SSD doit répondre à une commande.
const SLOW_EVERY: u32 = 3;

fn read(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_owned())
}

fn num(p: impl AsRef<Path>) -> Option<f64> {
    read(p)?.parse().ok()
}

/// Températures hwmon, exprimées en millièmes de degré.
fn temp(dir: &Option<PathBuf>, n: u32) -> Option<f32> {
    num(dir.as_ref()?.join(format!("temp{n}_input"))).map(|v| (v / 1000.0) as f32)
}

fn hwmon(name: &str) -> Option<PathBuf> {
    fs::read_dir("/sys/class/hwmon")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| read(p.join("name")).as_deref() == Some(name))
}

/// (temps total, temps inactif) d'une ligne "cpu" de /proc/stat.
fn cpu_times(line: &str) -> (u64, u64) {
    // guest et guest_nice (colonnes 9 et 10) sont déjà comptés dans user et nice.
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|x| x.parse().ok())
        .collect();
    let idle = v.get(3).unwrap_or(&0) + v.get(4).unwrap_or(&0);
    (v.iter().sum(), idle)
}

fn busy(prev: (u64, u64), now: (u64, u64)) -> f32 {
    let total = now.0.saturating_sub(prev.0);
    if total == 0 {
        return 0.0;
    }
    let idle = now.1.saturating_sub(prev.1).min(total);
    100.0 * (total - idle) as f32 / total as f32
}

/// Octets reçus et envoyés par les interfaces physiques.
fn net_bytes() -> (u64, u64) {
    let Ok(dir) = fs::read_dir("/sys/class/net") else {
        return (0, 0);
    };
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| p.join("device").exists())
        .fold((0, 0), |(rx, tx), p| {
            let get = |f| num(p.join("statistics").join(f)).unwrap_or(0.0) as u64;
            (rx + get("rx_bytes"), tx + get("tx_bytes"))
        })
}

/// Octets lus et écrits sur les disques physiques.
fn disk_bytes() -> (u64, u64) {
    let Ok(dir) = fs::read_dir("/sys/block") else {
        return (0, 0);
    };
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| p.join("device").exists())
        .fold((0, 0), |(r, w), p| {
            let stat = read(p.join("stat")).unwrap_or_default();
            let v: Vec<u64> = stat
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            // Les secteurs de /sys/block font toujours 512 octets.
            let get = |i: usize| v.get(i).unwrap_or(&0) * 512;
            (r + get(2), w + get(6))
        })
}

/// (utilisé, total) en octets du système de fichiers contenant `path`.
fn fs_usage(path: &str) -> Option<(u64, u64)> {
    let c = CString::new(path).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let unit = s.f_frsize as u64;
    let total = s.f_blocks as u64 * unit;
    let free = s.f_bavail as u64 * unit;
    Some((total.saturating_sub(free), total))
}

#[derive(Default)]
pub struct History(pub VecDeque<f32>);

impl History {
    fn push(&mut self, v: f32) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub cpu_usage: f32,
    pub cores: Vec<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_ghz: Option<f32>,

    pub gpu_usage: Option<f32>,
    pub gpu_edge: Option<f32>,
    pub gpu_junction: Option<f32>,
    pub gpu_mem_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_fan: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub vram: Option<(u64, u64)>,

    pub ram: (u64, u64),
    pub swap: (u64, u64),

    pub nvme_temp: Option<f32>,
    pub disk: Option<(u64, u64)>,
    pub disk_read: f32,
    pub disk_write: f32,

    pub net_down: f32,
    pub net_up: f32,
    pub net_temps: Vec<(&'static str, f32)>,
    /// (numéro de sonde, température)
    pub board_temps: Vec<(u32, f32)>,
}

/// Une sonde de température et ses seuils orange et rouge.
pub struct Probe {
    pub key: String,
    pub label: String,
    pub temp: f32,
    pub warm: f32,
    pub hot: f32,
}

impl Snapshot {
    pub fn probes(&self) -> Vec<Probe> {
        let mut all = Vec::new();
        let mut add = |key: &str, label: &str, temp: Option<f32>, warm, hot| {
            if let Some(temp) = temp {
                all.push(Probe {
                    key: key.to_owned(),
                    label: label.to_owned(),
                    temp,
                    warm,
                    hot,
                });
            }
        };
        add("cpu", "CPU", self.cpu_temp, 70.0, 85.0);
        add("gpu", "GPU", self.gpu_edge, 70.0, 85.0);
        add(
            "junction",
            "Point chaud (junction)",
            self.gpu_junction,
            85.0,
            100.0,
        );
        add("vram", "Mémoire vidéo", self.gpu_mem_temp, 80.0, 95.0);
        add("nvme", "SSD NVMe", self.nvme_temp, 65.0, 80.0);
        for (name, t) in &self.net_temps {
            add(name, &format!("Puce {name}"), Some(*t), 70.0, 90.0);
        }
        // La puce Gigabyte ne nomme pas ses sondes : on les numérote.
        for (n, t) in &self.board_temps {
            add(
                &format!("carte{n}"),
                &format!("Carte mère, sonde {n}"),
                Some(*t),
                70.0,
                85.0,
            );
        }
        all
    }
}

/// Minimum et maximum observés par sonde depuis le lancement.
#[derive(Default)]
pub struct Ranges(HashMap<String, (f32, f32)>);

impl Ranges {
    pub fn record(&mut self, probes: &[Probe]) {
        for p in probes {
            let r = self.0.entry(p.key.clone()).or_insert((p.temp, p.temp));
            *r = (r.0.min(p.temp), r.1.max(p.temp));
        }
    }

    pub fn get(&self, key: &str) -> Option<(f32, f32)> {
        self.0.get(key).copied()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

pub struct Monitor {
    pub now: Snapshot,
    pub cpu_hist: History,
    pub gpu_hist: History,
    pub cpu_temp_hist: History,
    pub gpu_temp_hist: History,
    pub ram_hist: History,
    pub cpu_name: String,

    /// Fichiers de fréquence, un par cœur, repérés une fois pour toutes.
    cpufreq: Vec<PathBuf>,

    coretemp: Option<PathBuf>,
    amdgpu: Option<PathBuf>,
    nvme: Option<PathBuf>,
    board: Option<PathBuf>,
    ethernet: Option<PathBuf>,
    wifi: Option<PathBuf>,

    prev_cpu: Vec<(u64, u64)>,
    prev_net: (u64, u64),
    prev_disk: (u64, u64),
    last: Instant,
    /// Nombre de lectures faites, pour espacer les capteurs lents.
    ticks: u32,
}

impl Monitor {
    pub fn new() -> Self {
        let cpu_name = read("/proc/cpuinfo")
            .and_then(|s| {
                let line = s.lines().find(|l| l.starts_with("model name"))?;
                Some(line.split_once(':')?.1.trim().to_owned())
            })
            .unwrap_or_else(|| "Processeur".into());
        // Les noms des puces réseau varient avec le port PCI : on cherche par préfixe.
        let by_prefix = |prefix: &str| {
            fs::read_dir("/sys/class/hwmon")
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| read(p.join("name")).is_some_and(|n| n.starts_with(prefix)))
        };
        let mut m = Self {
            now: Snapshot::default(),
            cpu_hist: History::default(),
            gpu_hist: History::default(),
            cpu_temp_hist: History::default(),
            gpu_temp_hist: History::default(),
            ram_hist: History::default(),
            cpu_name,
            cpufreq: fs::read_dir("/sys/devices/system/cpu")
                .map(|d| {
                    d.flatten()
                        .map(|e| e.path().join("cpufreq/scaling_cur_freq"))
                        .filter(|p| p.exists())
                        .collect()
                })
                .unwrap_or_default(),
            coretemp: hwmon("coretemp").or_else(|| hwmon("k10temp")),
            amdgpu: hwmon("amdgpu"),
            nvme: hwmon("nvme"),
            board: hwmon("gigabyte_wmi"),
            ethernet: by_prefix("r8169"),
            wifi: by_prefix("mt7921"),
            prev_cpu: Vec::new(),
            prev_net: net_bytes(),
            prev_disk: disk_bytes(),
            last: Instant::now(),
            ticks: 0,
        };
        m.refresh();
        m
    }

    pub fn refresh(&mut self) {
        let secs = self.last.elapsed().as_secs_f32().max(0.001);
        self.last = Instant::now();
        let slow = self.ticks.is_multiple_of(SLOW_EVERY);
        self.ticks = self.ticks.wrapping_add(1);
        // On repart des valeurs précédentes pour celles qu'on ne relit pas.
        let mut s = self.now.clone();

        let stat = read("/proc/stat").unwrap_or_default();
        let cpus: Vec<(u64, u64)> = stat
            .lines()
            .take_while(|l| l.starts_with("cpu"))
            .map(cpu_times)
            .collect();
        if self.prev_cpu.len() == cpus.len() {
            let mut usage = self.prev_cpu.iter().zip(&cpus).map(|(p, n)| busy(*p, *n));
            s.cpu_usage = usage.next().unwrap_or(0.0);
            s.cores = usage.collect();
        }
        self.prev_cpu = cpus;

        s.cpu_temp = temp(&self.coretemp, 1);
        // Fréquence du cœur le plus rapide à cet instant.
        s.cpu_ghz = self
            .cpufreq
            .iter()
            .filter_map(num)
            .reduce(f64::max)
            .map(|khz| (khz / 1e6) as f32);

        if let Some(h) = &self.amdgpu {
            let dev = h.join("device");
            s.gpu_usage = num(dev.join("gpu_busy_percent")).map(|v| v as f32);
            s.gpu_watts = num(h.join("power1_average")).map(|v| (v / 1e6) as f32);
            s.gpu_fan = num(h.join("fan1_input")).map(|v| v as f32);
            s.gpu_mhz = num(h.join("freq1_input")).map(|v| (v / 1e6) as f32);
            s.vram = num(dev.join("mem_info_vram_used"))
                .zip(num(dev.join("mem_info_vram_total")))
                .map(|(u, t)| (u as u64, t as u64));
        }
        s.gpu_edge = temp(&self.amdgpu, 1);
        s.gpu_junction = temp(&self.amdgpu, 2);
        s.gpu_mem_temp = temp(&self.amdgpu, 3);

        let mem = read("/proc/meminfo").unwrap_or_default();
        let kib = |key: &str| {
            mem.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
                .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
                .unwrap_or(0)
                * 1024
        };
        s.ram = (
            kib("MemTotal").saturating_sub(kib("MemAvailable")),
            kib("MemTotal"),
        );
        s.swap = (
            kib("SwapTotal").saturating_sub(kib("SwapFree")),
            kib("SwapTotal"),
        );

        let disk = disk_bytes();
        s.disk_read = disk.0.saturating_sub(self.prev_disk.0) as f32 / secs;
        s.disk_write = disk.1.saturating_sub(self.prev_disk.1) as f32 / secs;
        self.prev_disk = disk;

        let net = net_bytes();
        s.net_down = net.0.saturating_sub(self.prev_net.0) as f32 / secs;
        s.net_up = net.1.saturating_sub(self.prev_net.1) as f32 / secs;
        self.prev_net = net;
        if slow {
            s.nvme_temp = temp(&self.nvme, 1);
            // Sur Fedora, / et /home partagent le même volume btrfs.
            s.disk = fs_usage("/home");
            s.net_temps = [("Ethernet", &self.ethernet), ("Wi-Fi", &self.wifi)]
                .into_iter()
                .filter_map(|(label, dir)| Some((label, temp(dir, 1)?)))
                .collect();
            s.board_temps = (1..=6)
                .filter_map(|n| Some((n, temp(&self.board, n)?)))
                .collect();
        }

        self.cpu_hist.push(s.cpu_usage);
        self.gpu_hist.push(s.gpu_usage.unwrap_or(0.0));
        if let Some(t) = s.cpu_temp {
            self.cpu_temp_hist.push(t);
        }
        if let Some(t) = s.gpu_junction {
            self.gpu_temp_hist.push(t);
        }
        self.ram_hist
            .push(100.0 * s.ram.0 as f32 / s.ram.1.max(1) as f32);
        self.now = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_usage_from_two_samples() {
        let a = cpu_times("cpu 100 0 100 700 100 0 0 0 50 0");
        let b = cpu_times("cpu 150 0 150 750 150 0 0 0 90 0");
        assert_eq!(a, (1000, 800));
        assert_eq!(busy(a, b), 50.0);
        assert_eq!(busy(b, b), 0.0);
    }

    #[test]
    fn ranges_keep_extremes() {
        let mut s = Snapshot::default();
        let mut r = Ranges::default();
        for t in [50.0, 40.0, 70.0, 60.0] {
            s.cpu_temp = Some(t);
            r.record(&s.probes());
        }
        assert_eq!(r.get("cpu"), Some((40.0, 70.0)));
        r.clear();
        assert_eq!(r.get("cpu"), None);
    }

    /// Mesure le coût d'une lecture complète des capteurs sur cette machine.
    /// À lancer avec : cargo test --release perf -- --ignored --nocapture
    #[test]
    #[ignore = "mesure de performance, dépend de la machine"]
    fn perf_refresh() {
        let mut m = Monitor::new();
        let mut run = |label: &str, slow: bool| {
            let mut times: Vec<f64> = (0..20)
                .map(|_| {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    m.ticks = u32::from(!slow);
                    let start = Instant::now();
                    m.refresh();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            println!(
                "{label} : médiane {:.2} ms, pire {:.2} ms",
                times[10], times[19]
            );
        };
        run("lecture complète", true);
        run("lecture courante", false);
    }

    #[test]
    fn history_is_bounded() {
        let mut h = History::default();
        (0..HISTORY + 5).for_each(|i| h.push(i as f32));
        assert_eq!(h.0.len(), HISTORY);
        assert_eq!(h.0.front(), Some(&5.0));
    }
}
