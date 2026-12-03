//! Säker utmatning av USB-minnet (samma som "Mata ut" i Utforskaren).
//!
//! Enhetsbokstav -> disknummer (IOCTL_STORAGE_GET_DEVICE_NUMBER) -> diskens
//! enhetsnod (SetupAPI) -> dess förälder, själva USB-enheten -> utmatning med
//! CM_Request_Device_EjectW. Windows tömmer skrivcachen och avmonterar
//! filsystemet, eller vägrar (veto) om något program har filer öppna där.

use std::path::Path;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Parent, CM_Request_Device_EjectW, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, PNP_VETO_TYPE,
    PNP_VetoOutstandingOpen, PNP_VetoPendingClose, PNP_VetoWindowsApp, PNP_VetoWindowsService, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};
use windows::core::{HSTRING, PCWSTR};

/// Matar ut enheten som `root` (t.ex. `E:\`) ligger på.
pub fn eject(root: &Path) -> Result<()> {
    let target = device_of(root)?;

    // Ett nyss skrivet filmklipp kan hållas öppet en kort stund (t.ex. av
    // virusskyddet eller Utforskaren), så försök några gånger.
    let mut last = String::new();
    for attempt in 0..6 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(700));
        }
        let mut veto = PNP_VETO_TYPE(0);
        let mut name = [0u16; 260];
        let cr = unsafe { CM_Request_Device_EjectW(target, Some(&mut veto), Some(&mut name), 0) };
        if cr == CR_SUCCESS && veto.0 == 0 {
            return Ok(());
        }
        last = veto_text(veto, &name);
    }
    bail!("{last}")
}

/// Enhetsnoden som ska matas ut för `root`: förälder till disken (USB-enheten).
fn device_of(root: &Path) -> Result<u32> {
    let letter = root
        .to_string_lossy()
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .ok_or_else(|| anyhow!("Ingen enhetsbokstav: {}", root.display()))?;
    let volume = device_number(&format!(r"\\.\{letter}:")).ok_or_else(|| anyhow!("Hittar inte enheten {letter}:"))?;
    let disk = disk_devinst(volume).ok_or_else(|| anyhow!("Hittar inte USB-enheten för {letter}:"))?;
    let mut parent = 0u32;
    Ok(if unsafe { CM_Get_Parent(&mut parent, disk, 0) } == CR_SUCCESS { parent } else { disk })
}

fn veto_text(veto: PNP_VETO_TYPE, name: &[u16]) -> String {
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let who = String::from_utf16_lossy(&name[..end]);
    // Namnet är ofta en hel sökväg; programmets filnamn räcker.
    let who = who.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    let by_program = veto == PNP_VetoWindowsApp || veto == PNP_VetoWindowsService;
    let open_files = by_program || veto == PNP_VetoOutstandingOpen || veto == PNP_VetoPendingClose;
    match () {
        _ if by_program && !who.is_empty() => {
            format!("USB-minnet används av {who}. Stäng programmet (eller fönster som visar minnet) och försök igen.")
        }
        _ if open_files => "Ett program har filer öppna på USB-minnet. Stäng det och försök igen.".into(),
        _ => format!("Windows tillät inte att USB-minnet matades ut (kod {}).", veto.0),
    }
}

/// Disknumret för en volym eller disk (`\\.\E:` eller en diskenhets sökväg).
fn device_number(path: &str) -> Option<u32> {
    // Ingen läs- eller skrivbehörighet behövs för frågan, och handtaget
    // stängs direkt så att det inte självt hindrar utmatningen.
    let h = unsafe {
        CreateFileW(
            &HSTRING::from(path),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()?;
    let n = query_number(h);
    unsafe {
        let _ = CloseHandle(h);
    }
    n
}

fn query_number(h: HANDLE) -> Option<u32> {
    let mut num = STORAGE_DEVICE_NUMBER::default();
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            None,
            0,
            Some(&mut num as *mut _ as *mut _),
            std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            Some(&mut got),
            None,
        )
    }
    .ok()?;
    Some(num.DeviceNumber)
}

/// Enhetsnoden för disken med nummer `number`.
fn disk_devinst(number: u32) -> Option<u32> {
    let set = unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVINTERFACE_DISK), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) }.ok()?;
    let mut found = None;
    for i in 0.. {
        let mut iface = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        if unsafe { SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVINTERFACE_DISK, i, &mut iface) }.is_err() {
            break;
        }
        let mut size = 0u32;
        let _ = unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, None, 0, Some(&mut size), None) };
        if size == 0 {
            continue;
        }
        // Detaljposten har variabel längd; u64-buffert för rätt justering.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        unsafe { (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        let mut info = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        if unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, Some(detail), size, None, Some(&mut info)) }.is_err() {
            continue;
        }
        let path = unsafe {
            let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let len = (0..).take_while(|&k| *p.add(k) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        };
        if device_number(&path) == Some(number) {
            found = Some(info.DevInst);
            break;
        }
    }
    unsafe {
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bara uppslagningen (ingen utmatning): systemdisken ska gå att hitta.
    #[test]
    fn finds_device_for_system_drive() {
        let dev = device_of(Path::new(r"C:\")).expect("C: borde ha en disk");
        assert_ne!(dev, 0);
        assert!(device_of(Path::new(r"\server\share")).is_err());
    }

    #[test]
    fn veto_messages() {
        let name: Vec<u16> = r"\Device\HarddiskVolume3\Windows\explorer.exe".encode_utf16().chain([0]).collect();
        assert!(veto_text(PNP_VetoWindowsApp, &name).contains("explorer.exe"));
        assert!(veto_text(PNP_VetoOutstandingOpen, &[0]).contains("filer öppna"));
    }
}
