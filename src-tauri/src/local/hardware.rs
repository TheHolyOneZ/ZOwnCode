use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sysinfo::{DiskKind, Disks, System};
use ts_rs::TS;

const GIB: u64 = 1 << 30;
const FOLDER: &str = "ZOwnCode";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GpuMaker {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Gpu {
    pub name: String,
    pub maker: GpuMaker,
    pub memory: u64,
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Hardware {
    pub cpu: String,
    pub threads: u32,
    pub memory: u64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Gpu>,
    pub room: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Fit {
    Fast,
    Slow,
    TooBig,
}

impl Hardware {
    pub fn fit(&self, needed: u64) -> Fit {
        let Some(gpu) = &self.gpu else {
            return if needed <= (4 * GIB).min(self.memory / 2) {
                Fit::Fast
            } else if needed <= self.memory * 6 / 10 {
                Fit::Slow
            } else {
                Fit::TooBig
            };
        };
        let spill = if gpu.shared {
            self.memory * 8 / 10
        } else {
            self.room + self.memory * 6 / 10
        };
        if needed <= self.room {
            Fit::Fast
        } else if needed <= spill {
            Fit::Slow
        } else {
            Fit::TooBig
        }
    }
}

fn room(gpu: &Gpu, memory: u64) -> u64 {
    if gpu.shared {
        memory * 7 / 10
    } else {
        gpu.memory.saturating_sub(GIB.max(gpu.memory / 10))
    }
}

pub fn look() -> Hardware {
    static SEEN: OnceLock<Hardware> = OnceLock::new();
    SEEN.get_or_init(|| {
        let mut sys = System::new().ok();
        if let Some(s) = &mut sys {
            s.refresh_memory();
            s.refresh_cpu_all();
        }
        let cpu = sys
            .as_ref()
            .and_then(|s| s.cpus().first())
            .map(|c| c.brand().split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "Unknown processor".into());
        let memory = sys.as_ref().map_or(8 * GIB, System::total_memory);
        let gpu = gpus(&cpu, memory)
            .into_iter()
            .max_by_key(|g| (!g.shared, g.memory));
        Hardware {
            threads: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
            room: gpu.as_ref().map_or(0, |g| room(g, memory)),
            cpu: tidy_cpu(&cpu),
            memory,
            gpu,
        }
    })
    .clone()
}

fn tidy_cpu(name: &str) -> String {
    let mut out = name.replace("(R)", "").replace("(TM)", "");
    for tail in [" with Radeon", " @ ", " CPU", " Processor"] {
        if let Some(i) = out.find(tail) {
            out.truncate(i);
        }
    }
    let words: Vec<&str> = out
        .split_whitespace()
        .filter(|w| !w.ends_with("-Core"))
        .collect();
    words.join(" ")
}

fn nvidia() -> Vec<Gpu> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| nvidia_list(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

fn nvidia_list(text: &str) -> Vec<Gpu> {
    text.lines()
        .filter_map(|l| {
            let (name, mib) = l.rsplit_once(',')?;
            Some(Gpu {
                name: name.trim().into(),
                maker: GpuMaker::Nvidia,
                memory: mib.trim().parse::<u64>().ok()? << 20,
                shared: false,
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn gpus(_cpu: &str, memory: u64) -> Vec<Gpu> {
    let mut out = nvidia();
    let Ok(cards) = std::fs::read_dir("/sys/class/drm") else {
        return out;
    };
    let ids = [
        "/usr/share/libdrm/amdgpu.ids",
        "/opt/amdgpu/share/libdrm/amdgpu.ids",
    ]
    .iter()
    .find_map(|p| std::fs::read_to_string(p).ok())
    .unwrap_or_default();
    for card in cards.flatten() {
        let name = card.file_name().to_string_lossy().into_owned();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dir = card.path().join("device");
        let read = |f: &str| {
            std::fs::read_to_string(dir.join(f))
                .map(|s| s.trim().trim_start_matches("0x").to_ascii_uppercase())
                .unwrap_or_default()
        };
        match read("vendor").as_str() {
            "1002" => {
                let size = read("mem_info_vram_total").parse::<u64>().unwrap_or(0);
                let shared = size < 3 * GIB;
                out.push(Gpu {
                    name: amd_name(&ids, &read("device"), &read("revision"))
                        .unwrap_or_else(|| "AMD graphics".into()),
                    maker: GpuMaker::Amd,
                    memory: if shared { memory / 2 } else { size },
                    shared,
                });
            }
            "8086" => out.push(Gpu {
                name: "Intel graphics".into(),
                maker: GpuMaker::Intel,
                memory: memory / 2,
                shared: true,
            }),
            _ => {}
        }
    }
    out
}

#[cfg(any(target_os = "linux", test))]
fn amd_name(ids: &str, device: &str, revision: &str) -> Option<String> {
    ids.lines().find_map(|l| {
        let mut parts = l.splitn(3, ',').map(str::trim);
        (parts.next()? == device && parts.next()? == revision)
            .then(|| parts.next())
            .flatten()
            .map(|n| n.trim_start_matches("AMD ").to_string())
    })
}

#[cfg(target_os = "macos")]
fn gpus(cpu: &str, memory: u64) -> Vec<Gpu> {
    if !cfg!(target_arch = "aarch64") {
        return nvidia();
    }
    vec![Gpu {
        name: cpu.to_string(),
        maker: GpuMaker::Apple,
        memory,
        shared: true,
    }]
}

#[cfg(windows)]
fn gpus(_cpu: &str, memory: u64) -> Vec<Gpu> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    const CLASS: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut out = nvidia();
    let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(CLASS) else {
        return out;
    };
    for key in class.enum_keys().flatten() {
        let Ok(card) = class.open_subkey(&key) else {
            continue;
        };
        let name: String = card.get_value("DriverDesc").unwrap_or_default();
        let size: u64 = card
            .get_value("HardwareInformation.qwMemorySize")
            .unwrap_or(0);
        let lower = name.to_ascii_lowercase();
        let maker = if lower.contains("nvidia") {
            GpuMaker::Nvidia
        } else if lower.contains("amd") || lower.contains("radeon") {
            GpuMaker::Amd
        } else if lower.contains("intel") {
            GpuMaker::Intel
        } else {
            continue;
        };
        if out.iter().any(|g| g.name == name) {
            continue;
        }
        let shared = size < 3 * GIB;
        out.push(Gpu {
            name: name.trim_start_matches("AMD ").to_string(),
            maker,
            memory: if shared { memory / 2 } else { size },
            shared,
        });
    }
    out
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn gpus(_cpu: &str, _memory: u64) -> Vec<Gpu> {
    nvidia()
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Place {
    pub name: String,
    pub folder: String,
    pub free: u64,
    pub total: u64,
    pub solid: bool,
    pub removable: bool,
    pub system: bool,
}

fn writable(dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(dir).is_ok_and(|m| !m.permissions().readonly())
    }
}

fn holds(mount: &Path, dir: &Path, mounts: &[PathBuf]) -> bool {
    mounts
        .iter()
        .filter(|m| dir.starts_with(m))
        .max_by_key(|m| m.components().count())
        .is_some_and(|m| m == mount)
}

fn label(mount: &Path, volume: &str, home: bool) -> String {
    if home {
        return "This computer's main disk".into();
    }
    let last = mount
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| mount.to_string_lossy().trim_end_matches('\\').to_string());
    let plain = |n: &str| {
        let hex = n.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        !n.is_empty() && !(hex && n.len() >= 8)
    };
    if cfg!(windows) {
        return if volume.is_empty() {
            format!("Disk {last}")
        } else {
            format!("{volume} ({last})")
        };
    }
    if plain(&last) {
        last
    } else if plain(volume) && !volume.starts_with('/') {
        volume.to_string()
    } else {
        "Second disk".into()
    }
}

pub fn places() -> Vec<Place> {
    const SKIP: &[&str] = &[
        "vfat",
        "fat32",
        "FAT32",
        "FAT",
        "msdos",
        "squashfs",
        "iso9660",
        "overlay",
        "tmpfs",
        "efivarfs",
        "fuse.portal",
    ];
    let home = dirs_home();
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mounts: Vec<PathBuf> = disks
        .iter()
        .map(|d| d.mount_point().to_path_buf())
        .collect();
    let mut out: Vec<(std::ffi::OsString, Place)> = Vec::new();
    for d in disks.iter() {
        let mount = d.mount_point();
        let fs = d.file_system().to_string_lossy();
        if SKIP.contains(&fs.as_ref()) || d.is_read_only() || d.total_space() < 8 * GIB {
            continue;
        }
        let at_home = home.as_deref().is_some_and(|h| holds(mount, h, &mounts));
        let base = if at_home {
            home.clone().unwrap_or_else(|| mount.to_path_buf())
        } else if writable(mount) && mount != Path::new("/") {
            mount.to_path_buf()
        } else {
            continue;
        };
        out.push((
            d.name().to_os_string(),
            Place {
                name: label(mount, &d.name().to_string_lossy(), at_home),
                folder: base
                    .join(FOLDER)
                    .join("Models")
                    .to_string_lossy()
                    .into_owned(),
                free: d.available_space(),
                total: d.total_space(),
                solid: d.kind() == DiskKind::SSD,
                removable: d.is_removable(),
                system: at_home,
            },
        ));
    }
    let mut seen = std::collections::HashSet::new();
    out.sort_by_key(|(_, p)| !p.system);
    out.retain(|(device, _)| device.is_empty() || seen.insert(device.clone()));
    let mut list: Vec<Place> = out.into_iter().map(|(_, p)| p).collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.free));
    list
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .and_then(|h| dunce::canonicalize(h).ok())
}

pub fn free_at(dir: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list().ok()?;
    let mounts: Vec<PathBuf> = disks
        .iter()
        .map(|d| d.mount_point().to_path_buf())
        .collect();
    let dir = dir.ancestors().find_map(|p| dunce::canonicalize(p).ok())?;
    disks
        .iter()
        .find(|d| holds(d.mount_point(), &dir, &mounts))
        .map(|d| d.available_space())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn card(gib: u64, ram: u64) -> Hardware {
        let gpu = Gpu {
            name: "Radeon RX 6700 XT".into(),
            maker: GpuMaker::Amd,
            memory: gib * GIB,
            shared: false,
        };
        Hardware {
            cpu: "AMD Ryzen 7 5700X".into(),
            threads: 16,
            memory: ram * GIB,
            room: room(&gpu, ram * GIB),
            gpu: Some(gpu),
        }
    }

    #[test]
    fn names_are_what_is_printed_on_the_box() {
        assert_eq!(
            tidy_cpu("AMD Ryzen 7 5700X 8-Core Processor"),
            "AMD Ryzen 7 5700X"
        );
        assert_eq!(
            tidy_cpu("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"),
            "Intel Core i7-9700K"
        );
        let ids = "73DF,\tC0,\tAMD Radeon RX 6750 XT\n73DF,\tC5,\tAMD Radeon RX 6700 XT\n";
        assert_eq!(amd_name(ids, "73DF", "C5").unwrap(), "Radeon RX 6700 XT");
        assert!(amd_name(ids, "73DF", "AA").is_none());
        let list = nvidia_list("NVIDIA GeForce RTX 4070, 12282\n");
        assert_eq!((list[0].memory >> 20, list[0].shared), (12_282, false));
    }

    #[test]
    fn says_what_fits() {
        let pc = card(12, 32);
        assert_eq!(pc.fit(8 * GIB), Fit::Fast);
        assert_eq!(pc.fit(18 * GIB), Fit::Slow);
        assert_eq!(pc.fit(60 * GIB), Fit::TooBig);
        let plain = Hardware {
            gpu: None,
            room: 0,
            ..pc
        };
        assert_eq!(plain.fit(3 * GIB), Fit::Fast);
        assert_eq!(plain.fit(10 * GIB), Fit::Slow);
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_shows_its_name_and_letter() {
        assert_eq!(label(Path::new("D:\\"), "Games", false), "Games (D:)");
        assert_eq!(label(Path::new("E:\\"), "", false), "Disk E:");
    }

    #[cfg(unix)]
    #[test]
    fn a_disk_without_a_name_gets_one() {
        assert_eq!(
            label(Path::new("/run/media/me/DiskTwo"), "/dev/sdb1", false),
            "DiskTwo"
        );
        assert_eq!(
            label(
                Path::new("/run/media/me/641AECEB1AECBAE6"),
                "/dev/sdc1",
                false
            ),
            "Second disk"
        );
        let mounts = [PathBuf::from("/"), PathBuf::from("/home")];
        assert!(holds(Path::new("/home"), Path::new("/home/me"), &mounts));
        assert!(!holds(Path::new("/"), Path::new("/home/me"), &mounts));
    }
}
