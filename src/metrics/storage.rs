//! Storage metrics without full-disk scans.
//!
//! Mounted filesystems come from `/proc/self/mounts` and `statvfs(3)`; I/O
//! throughput comes from `/proc/diskstats`; physical device descriptions come
//! from sysfs. None of this walks a filesystem tree or opens block devices.

#[cfg(unix)]
use std::collections::{HashMap, HashSet};
#[cfg(unix)]
use std::ffi::CString;
#[cfg(unix)]
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct FilesystemInfo {
    pub device: String,
    pub mount_point: String,
    pub filesystem_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
}

impl FilesystemInfo {
    /// Match the convention used by `df`: used space divided by the space
    /// visible to unprivileged users (used + available), not total blocks.
    pub fn used_percent(&self) -> f64 {
        let denominator = self.used_bytes.saturating_add(self.available_bytes);
        if denominator == 0 {
            0.0
        } else {
            self.used_bytes as f64 / denominator as f64 * 100.0
        }
    }
}

#[derive(Debug, Clone)]
pub struct BlockDeviceInfo {
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
    pub rotational: bool,
    pub removable: bool,
}

impl BlockDeviceInfo {
    pub fn media_kind(&self) -> &'static str {
        if self.removable {
            "Removable"
        } else if self.rotational {
            "HDD"
        } else {
            "SSD"
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StorageMetrics {
    pub primary: Option<FilesystemInfo>,
    pub filesystems: Vec<FilesystemInfo>,
    pub devices: Vec<BlockDeviceInfo>,
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub io_available: bool,
}

#[cfg(unix)]
#[derive(Debug, Clone)]
pub struct MountEntry {
    device: String,
    mount_point: String,
    filesystem_type: String,
}

#[cfg(unix)]
#[derive(Debug, Default)]
pub struct DiskCounters {
    read_bytes: u64,
    write_bytes: u64,
}

pub struct StorageCollector {
    previous_io: Option<(Instant, u64, u64)>,
    last_read_bps: f64,
    last_write_bps: f64,
    io_available: bool,
}

impl StorageCollector {
    pub fn new() -> Self {
        let (read_bytes, write_bytes, available) = read_disk_bytes();
        Self {
            previous_io: Some((Instant::now(), read_bytes, write_bytes)),
            last_read_bps: 0.0,
            last_write_bps: 0.0,
            io_available: available,
        }
    }

    pub fn sample(&mut self) -> StorageMetrics {
        let filesystems = collect_filesystems();
        let primary = choose_primary(&filesystems);

        let (read_bytes, write_bytes, available) = read_disk_bytes();
        self.io_available = available;
        if let Some((previous_time, previous_read, previous_write)) = self.previous_io {
            let dt = previous_time.elapsed().as_secs_f64();
            if dt > 0.001 {
                self.last_read_bps = read_bytes.saturating_sub(previous_read) as f64 / dt;
                self.last_write_bps = write_bytes.saturating_sub(previous_write) as f64 / dt;
            }
        }
        self.previous_io = Some((Instant::now(), read_bytes, write_bytes));

        StorageMetrics {
            primary,
            filesystems,
            devices: collect_block_devices(),
            read_bytes_per_sec: self.last_read_bps,
            write_bytes_per_sec: self.last_write_bps,
            io_available: self.io_available,
        }
    }
}

impl Default for StorageCollector {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse `/proc/self/mounts`. Virtual kernels filesystems are deliberately
/// excluded from the user-facing list; the filesystem an app cares about is
/// backed by a device, not by procfs or a cgroup namespace.
#[cfg(unix)]
pub fn parse_mounts(content: &str) -> Vec<MountEntry> {
    let mut seen = HashSet::new();
    let mut mounts = Vec::new();
    for line in content.lines() {
        let mut fields = line.split_whitespace();
        let Some(device) = fields.next() else {
            continue;
        };
        let Some(mount_point) = fields.next() else {
            continue;
        };
        let Some(fs_type) = fields.next() else {
            continue;
        };
        let device = unescape_mount_field(device);
        let mount_point = unescape_mount_field(mount_point);
        if !is_real_filesystem(fs_type, &mount_point) {
            continue;
        }
        if mount_point.starts_with("/proc")
            || mount_point.starts_with("/sys")
            || mount_point.starts_with("/dev")
        {
            continue;
        }
        if !seen.insert((device.clone(), mount_point.clone())) {
            continue;
        }
        mounts.push(MountEntry {
            device,
            mount_point,
            filesystem_type: fs_type.to_owned(),
        });
    }
    mounts.sort_by(|a, b| mount_sort_key(&a.mount_point).cmp(&mount_sort_key(&b.mount_point)));
    mounts
}

#[cfg(unix)]
fn mount_sort_key(mount: &str) -> (u8, &str) {
    (if mount == "/" { 0 } else { 1 }, mount)
}

#[cfg(unix)]
fn is_real_filesystem(fs_type: &str, mount_point: &str) -> bool {
    const REAL: &[&str] = &[
        "ext2", "ext3", "ext4", "xfs", "btrfs", "bcachefs", "f2fs", "vfat", "fat", "exfat", "ntfs",
        "ntfs3", "fuseblk", "udf", "iso9660", "hfs", "hfsplus", "ufs", "zfs", "apfs", "cifs",
        "smb3", "nfs", "nfs4", "fusefs", "9p",
    ];
    if REAL.contains(&fs_type) {
        return true;
    }
    // Containers and ostree systems sometimes expose the root itself as
    // overlay. Keep only the root mount; overlay snapshots elsewhere are noise.
    fs_type == "overlay" && mount_point == "/"
}

#[cfg(unix)]
fn unescape_mount_field(field: &str) -> String {
    // /proc/mounts uses octal escapes for whitespace and backslashes.
    let bytes = field.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            let chunk = &field[index + 1..index + 4];
            if let Ok(value) = u8::from_str_radix(chunk, 8) {
                output.push(value);
                index += 4;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

#[cfg(unix)]
pub fn collect_filesystems() -> Vec<FilesystemInfo> {
    let content = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    parse_mounts(&content)
        .into_iter()
        .filter_map(|mount| {
            let (total, used, available) = statvfs(&mount.mount_point)?;
            Some(FilesystemInfo {
                device: mount.device,
                mount_point: mount.mount_point,
                filesystem_type: mount.filesystem_type,
                total_bytes: total,
                used_bytes: used,
                available_bytes: available,
            })
        })
        .collect()
}

#[cfg(not(unix))]
pub fn collect_filesystems() -> Vec<FilesystemInfo> {
    // Windows (and other non-Unix targets) do not expose `/proc/self/mounts`;
    // `sysinfo` enumerates mounted volumes through the native APIs instead.
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut filesystems: Vec<FilesystemInfo> = disks
        .list()
        .iter()
        .filter(|disk| disk.total_space() > 0)
        .map(|disk| {
            let total = disk.total_space();
            let available = disk.available_space().min(total);
            FilesystemInfo {
                device: disk.name().to_string_lossy().to_string(),
                mount_point: disk.mount_point().to_string_lossy().to_string(),
                filesystem_type: disk.file_system().to_string_lossy().to_string(),
                total_bytes: total,
                used_bytes: total.saturating_sub(available),
                available_bytes: available,
            }
        })
        .collect();
    filesystems.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    filesystems
}

#[cfg(unix)]
fn statvfs(path: &str) -> Option<(u64, u64, u64)> {
    let path = CString::new(path).ok()?;
    // SAFETY: the path is NUL-terminated and the buffer is initialized by
    // statvfs on success. No pointers outlive this function.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::statvfs(path.as_ptr(), &mut stats) };
    if result != 0 {
        return None;
    }
    let fragment = if stats.f_frsize > 0 {
        stats.f_frsize as u64
    } else {
        stats.f_bsize as u64
    };
    let total = (stats.f_blocks as u64).saturating_mul(fragment);
    let free = (stats.f_bfree as u64).saturating_mul(fragment);
    let available = (stats.f_bavail as u64).saturating_mul(fragment);
    Some((total, total.saturating_sub(free), available))
}

pub fn choose_primary(filesystems: &[FilesystemInfo]) -> Option<FilesystemInfo> {
    if let Some(root) = filesystems.iter().find(|f| f.mount_point == "/") {
        return Some(root.clone());
    }
    let home_dir = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(home) = home_dir {
        let home = home.to_string_lossy();
        if let Some(best) = filesystems
            .iter()
            .filter(|f| home.starts_with(&f.mount_point))
            .max_by_key(|f| f.mount_point.len())
        {
            return Some(best.clone());
        }
    }
    filesystems.iter().max_by_key(|f| f.total_bytes).cloned()
}

/// Aggregate read/write bytes for physical whole disks.
#[cfg(unix)]
pub fn read_disk_bytes() -> (u64, u64, bool) {
    let content = std::fs::read_to_string("/proc/diskstats").unwrap_or_default();
    let devices = parse_diskstats(&content);
    let mut read = 0u64;
    let mut write = 0u64;
    let mut available = false;
    for (name, counters) in devices {
        if !is_whole_disk(&name) {
            continue;
        }
        available = true;
        read = read.saturating_add(counters.read_bytes);
        write = write.saturating_add(counters.write_bytes);
    }
    if !available {
        // Nested/VM environments may only expose device-mapper or md devices.
        for (name, counters) in parse_diskstats(&content) {
            if name.starts_with("loop") || name.starts_with("ram") || name.starts_with("zram") {
                continue;
            }
            available = true;
            read = read.saturating_add(counters.read_bytes);
            write = write.saturating_add(counters.write_bytes);
        }
    }
    (read, write, available)
}

#[cfg(not(unix))]
pub fn read_disk_bytes() -> (u64, u64, bool) {
    (0, 0, false)
}

#[cfg(not(unix))]
pub fn collect_block_devices() -> Vec<BlockDeviceInfo> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut devices: Vec<BlockDeviceInfo> = disks
        .list()
        .iter()
        .map(|disk| {
            let name = disk.mount_point().to_string_lossy().to_string();
            let model = disk.name().to_string_lossy().to_string();
            let rotational = matches!(disk.kind(), sysinfo::DiskKind::HDD);
            BlockDeviceInfo {
                name: if name.is_empty() { model.clone() } else { name },
                model: if model.is_empty() {
                    "Disk".to_owned()
                } else {
                    model
                },
                size_bytes: disk.total_space(),
                rotational,
                removable: disk.is_removable(),
            }
        })
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

#[cfg(unix)]
fn is_whole_disk(name: &str) -> bool {
    if name.starts_with("loop")
        || name.starts_with("ram")
        || name.starts_with("zram")
        || name.starts_with("sr")
        || name.starts_with("dm-")
    {
        return false;
    }
    if name.starts_with("nvme") {
        // nvme0n1 is a whole disk; nvme0n1p1 is a partition.
        return !name.contains('p');
    }
    if name.starts_with("mmcblk") {
        return !name.contains('p');
    }
    if name.starts_with("sd")
        || name.starts_with("vd")
        || name.starts_with("xvd")
        || name.starts_with("hd")
    {
        return !name
            .chars()
            .last()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
    }
    name.starts_with("md")
}

#[cfg(unix)]
pub fn parse_diskstats(content: &str) -> HashMap<String, DiskCounters> {
    let mut devices = HashMap::new();
    for line in content.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let name = fields[2].to_owned();
        let sectors_read = fields[5].parse::<u64>().unwrap_or(0);
        let sectors_written = fields[9].parse::<u64>().unwrap_or(0);
        devices.insert(
            name,
            DiskCounters {
                read_bytes: sectors_read.saturating_mul(512),
                write_bytes: sectors_written.saturating_mul(512),
            },
        );
    }
    devices
}

/// Enumerate physical block devices from sysfs. Only metadata is read.
#[cfg(unix)]
pub fn collect_block_devices() -> Vec<BlockDeviceInfo> {
    let root = Path::new("/sys/block");
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut devices: Vec<BlockDeviceInfo> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_whole_disk(&name) {
                return None;
            }
            let path = entry.path();
            let sectors = read_number(&path.join("size"))?;
            let model = read_text(&path.join("device/model"))
                .or_else(|| read_text(&path.join("device/name")))
                .unwrap_or_else(|| name.clone());
            let rotational = read_number(&path.join("queue/rotational")).unwrap_or(1) != 0;
            let removable = read_number(&path.join("removable")).unwrap_or(0) != 0;
            Some(BlockDeviceInfo {
                name,
                model,
                size_bytes: sectors.saturating_mul(512),
                rotational,
                removable,
            })
        })
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

#[cfg(unix)]
fn read_number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(unix)]
fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const MOUNTS: &str = "\
/dev/mapper/root / btrfs rw,relatime 0 0
proc /proc proc rw,nosuid 0 0
sysfs /sys sysfs rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/sda1 /boot vfat rw 0 0
/dev/mapper/root /home btrfs rw,subvol=/@home 0 0
server:/export /mnt/nfs nfs4 rw 0 0
/dev/sdb1 /media/My\\040Disk exfat rw 0 0
";

    #[test]
    fn filters_virtual_filesystems_and_unescapes_mounts() {
        let mounts = parse_mounts(MOUNTS);
        let points: Vec<&str> = mounts.iter().map(|m| m.mount_point.as_str()).collect();
        assert!(points.contains(&"/"));
        assert!(points.contains(&"/boot"));
        assert!(points.contains(&"/home"));
        assert!(points.contains(&"/mnt/nfs"));
        assert!(points.contains(&"/media/My Disk"));
        assert!(!points.contains(&"/proc"));
        assert!(!points.contains(&"/run"));
        assert_eq!(mounts[0].mount_point, "/");
    }

    #[test]
    fn df_style_percent_uses_available_space() {
        let fs = FilesystemInfo {
            device: "/dev/x".into(),
            mount_point: "/".into(),
            filesystem_type: "ext4".into(),
            total_bytes: 1000,
            used_bytes: 400,
            available_bytes: 600,
        };
        assert_eq!(fs.used_percent(), 40.0);
    }

    #[test]
    fn parses_diskstats_sectors_as_512_byte_units() {
        let stats = parse_diskstats(
            "   8       0 sda 10 0 100 0 20 0 200 0 0 0 0\n\
             259       0 nvme0n1 5 0 50 0 6 0 60 0 0 0 0\n\
             259       1 nvme0n1p1 5 0 50 0 6 0 60 0 0 0 0\n",
        );
        assert_eq!(stats["sda"].read_bytes, 100 * 512);
        assert_eq!(stats["sda"].write_bytes, 200 * 512);
        assert!(is_whole_disk("sda"));
        assert!(!is_whole_disk("sda1"));
        assert!(is_whole_disk("nvme0n1"));
        assert!(!is_whole_disk("nvme0n1p1"));
    }

    #[test]
    fn primary_is_root_when_present() {
        let filesystems = vec![
            FilesystemInfo {
                device: "/dev/a".into(),
                mount_point: "/home".into(),
                filesystem_type: "ext4".into(),
                total_bytes: 9000,
                used_bytes: 0,
                available_bytes: 9000,
            },
            FilesystemInfo {
                device: "/dev/b".into(),
                mount_point: "/".into(),
                filesystem_type: "btrfs".into(),
                total_bytes: 1000,
                used_bytes: 0,
                available_bytes: 1000,
            },
        ];
        assert_eq!(choose_primary(&filesystems).unwrap().mount_point, "/");
    }
}
