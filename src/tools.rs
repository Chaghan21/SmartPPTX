//! Hittar externa verktyg. Inget buntas i onödan: PowerPoint och LibreOffice
//! används bara om de redan finns installerade.

use std::path::{Path, PathBuf};

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

/// ffmpeg letas upp i ordningen: `SMARTPPTX_FFMPEG`, bredvid exe-filen,
/// `tools/` i exe-mappen eller någon föräldramapp (utveckling), sist PATH.
pub fn ffmpeg() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SMARTPPTX_FFMPEG").map(PathBuf::from) {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(dir) = exe_dir() {
        for d in dir.ancestors() {
            for cand in [d.join("ffmpeg.exe"), d.join("tools").join("ffmpeg.exe")] {
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    in_path("ffmpeg.exe")
}

pub fn powerpoint_installed() -> bool {
    // PowerPoint registrerar COM-klassen PowerPoint.Application.
    use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, RegCloseKey, RegOpenKeyExW, KEY_READ};
    use windows::core::w;
    let mut key = HKEY::default();
    let ok = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, w!("PowerPoint.Application\\CLSID"), None, KEY_READ, &mut key) };
    if ok.is_ok() {
        unsafe {
            let _ = RegCloseKey(key);
        }
        true
    } else {
        false
    }
}

pub fn soffice() -> Option<PathBuf> {
    for base in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(base) {
            let p = PathBuf::from(pf).join("LibreOffice").join("program").join("soffice.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    in_path("soffice.exe")
}

/// Kan presentationer läsas på den här datorn (PowerPoint eller LibreOffice)?
/// `SMARTPPTX_NO_OFFICE=1` låtsas att inget finns (för test).
pub fn office_available() -> bool {
    if std::env::var_os("SMARTPPTX_NO_OFFICE").is_some_and(|v| v == "1") {
        return false;
    }
    powerpoint_installed() || soffice().is_some()
}
