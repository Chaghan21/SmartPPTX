//! Listar flyttbara enheter (USB-minnen) med namn, filsystem och ledigt utrymme.

use std::path::PathBuf;

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::core::PCWSTR;

const DRIVE_REMOVABLE: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub root: PathBuf,
    pub label: String,
    pub fs: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

impl Drive {
    pub fn display(&self) -> String {
        let letter = self.root.display().to_string();
        let name = if self.label.is_empty() { "USB-enhet" } else { &self.label };
        format!(
            "{} ({}) · {} · {} ledigt av {}",
            name,
            letter.trim_end_matches('\\'),
            self.fs,
            human_bytes(self.free_bytes),
            human_bytes(self.total_bytes)
        )
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn removable() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let w = wide(&root);
        let p = PCWSTR(w.as_ptr());
        if unsafe { GetDriveTypeW(p) } != DRIVE_REMOVABLE {
            continue;
        }
        let mut label = [0u16; 261];
        let mut fs = [0u16; 261];
        if unsafe { GetVolumeInformationW(p, Some(&mut label), None, None, None, Some(&mut fs)) }.is_err() {
            continue; // t.ex. kortläsare utan kort
        }
        let (mut free, mut total) = (0u64, 0u64);
        let _ = unsafe { GetDiskFreeSpaceExW(p, Some(&mut free), Some(&mut total), None) };
        out.push(Drive {
            root: PathBuf::from(&root),
            label: from_wide(&label),
            fs: from_wide(&fs),
            free_bytes: free,
            total_bytes: total,
        });
    }
    out
}

/// Filsystem för mappen `path` (t.ex. "FAT32"), om det går att avgöra.
pub fn filesystem_of(path: &std::path::Path) -> Option<String> {
    let abs = std::path::absolute(path).ok()?;
    let s = abs.to_string_lossy();
    let root = s.get(..3)?;
    if !root.ends_with(":\\") {
        return None;
    }
    let w = wide(root);
    let mut fs = [0u16; 261];
    unsafe { GetVolumeInformationW(PCWSTR(w.as_ptr()), None, None, None, None, Some(&mut fs)) }.ok()?;
    Some(from_wide(&fs))
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn human_bytes(b: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = b as f64;
    if b >= GB { format!("{:.1} GB", b / GB) } else { format!("{:.0} MB", b / MB) }
}
