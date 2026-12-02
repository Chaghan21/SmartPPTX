//! Exporterar bilder ur en presentation genom att styra installerad PowerPoint
//! direkt via COM (sen bindning med IDispatch). Ingen PowerShell behövs, så det
//! fungerar även där IT-policyer låser skript.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, DISPATCH_FLAGS,
    DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPPARAMS, EXCEPINFO, IDispatch,
};
use windows::Win32::System::Com::CLSIDFromProgID;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, HSTRING, PCWSTR, w};

use crate::process::Cancel;

const LOCALE_USER_DEFAULT: u32 = 0x0400;
const MSO_TRUE: i32 = -1;
const MSO_FALSE: i32 = 0;

/// Tunt omslag kring ett COM-objekt som anropas via namn.
struct Disp(IDispatch);

impl Disp {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT> {
        let wide = HSTRING::from(name);
        let names = [PCWSTR(wide.as_ptr())];
        let mut id = 0i32;
        unsafe { self.0.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LOCALE_USER_DEFAULT, &mut id) }
            .with_context(|| format!("PowerPoint saknar '{name}'"))?;

        // IDispatch vill ha argumenten i omvänd ordning.
        let mut rev: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let params = DISPPARAMS {
            rgvarg: if rev.is_empty() { std::ptr::null_mut() } else { rev.as_mut_ptr() },
            rgdispidNamedArgs: std::ptr::null_mut(),
            cArgs: rev.len() as u32,
            cNamedArgs: 0,
        };
        let mut result = VARIANT::default();
        let mut excep = EXCEPINFO::default();
        let r = unsafe {
            self.0.Invoke(id, &GUID::zeroed(), LOCALE_USER_DEFAULT, flags, &params, Some(&mut result), Some(&mut excep), None)
        };
        // EXCEPINFO-strängarna ägs av oss och måste frigöras (into_inner + drop).
        let desc = std::mem::ManuallyDrop::into_inner(excep.bstrDescription).display().to_string();
        drop(std::mem::ManuallyDrop::into_inner(excep.bstrSource));
        drop(std::mem::ManuallyDrop::into_inner(excep.bstrHelpFile));
        if let Err(e) = r {
            return Err(if desc.is_empty() { anyhow!("PowerPoint: {name} misslyckades: {e}") } else { anyhow!("PowerPoint: {desc}") });
        }
        Ok(result)
    }

    fn get(&self, name: &str) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_PROPERTYGET, &[])
    }
    fn get_obj(&self, name: &str) -> Result<Disp> {
        to_obj(&self.get(name)?, name)
    }
    fn call(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_METHOD, args)
    }
    fn call_obj(&self, name: &str, args: &[VARIANT]) -> Result<Disp> {
        // Indexerade egenskaper som Slides.Item(i) kan vara metod eller get.
        to_obj(&self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)?, name)
    }
}

fn to_obj(v: &VARIANT, name: &str) -> Result<Disp> {
    Ok(Disp(IDispatch::try_from(v).with_context(|| format!("PowerPoint: {name} gav inget objekt"))?))
}

fn num(v: &VARIANT) -> Result<f64> {
    Ok(f64::try_from(v)?)
}

/// Exporterar alla synliga bilder som 0001.png, 0002.png … till `out_dir`, skalade
/// så att de ryms i `max_w`×`max_h` med bibehållet format.
pub fn export_slides(src: &Path, out_dir: &Path, max_w: u32, max_h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    // Egen STA för COM-anropen på den här tråden.
    let inited = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let res = export_inner(src, out_dir, max_w, max_h, cancel, progress);
    if inited {
        unsafe { CoUninitialize() };
    }
    res
}

fn export_inner(src: &Path, out_dir: &Path, max_w: u32, max_h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out_dir)?;
    let src = std::path::absolute(src)?;

    progress(0.0, "Startar PowerPoint…");
    let clsid = unsafe { CLSIDFromProgID(w!("PowerPoint.Application")) }.context("PowerPoint är inte installerat")?;
    let app: IDispatch = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }.context("Kunde inte starta PowerPoint")?;
    let app = Disp(app);

    let result = (|| -> Result<Vec<PathBuf>> {
        progress(0.0, "Öppnar presentationen i PowerPoint…");
        let presentations = app.get_obj("Presentations")?;
        // Open(FileName, ReadOnly, Untitled, WithWindow)
        let pres = presentations.call_obj(
            "Open",
            &[VARIANT::from(src.to_string_lossy().as_ref()), MSO_TRUE.into(), MSO_FALSE.into(), MSO_FALSE.into()],
        )?;

        let exported = (|| -> Result<Vec<PathBuf>> {
            let setup = pres.get_obj("PageSetup")?;
            let (sw, sh) = (num(&setup.get("SlideWidth")?)?, num(&setup.get("SlideHeight")?)?);
            let scale = (max_w as f64 / sw).min(max_h as f64 / sh);
            let (w, h) = ((sw * scale).round() as i32, (sh * scale).round() as i32);

            let slides = pres.get_obj("Slides")?;
            let n = num(&slides.get("Count")?)? as i32;
            let mut out = Vec::new();
            for i in 1..=n {
                cancel.check()?;
                let slide = slides.call_obj("Item", &[i.into()])?;
                let hidden = num(&slide.get_obj("SlideShowTransition")?.get("Hidden")?)? as i32;
                if hidden == MSO_TRUE {
                    continue;
                }
                let file = out_dir.join(format!("{:04}.png", out.len() + 1));
                slide.call("Export", &[VARIANT::from(file.to_string_lossy().as_ref()), "PNG".into(), w.into(), h.into()])?;
                out.push(file);
                progress(i as f32 / n.max(1) as f32, &format!("Exporterar bild {i} av {n}…"));
            }
            Ok(out)
        })();

        let _ = pres.call("Close", &[]);
        exported
    })();

    // Stäng bara PowerPoint om användaren inte har egna presentationer öppna.
    let open = app.get_obj("Presentations").and_then(|p| num(&p.get("Count")?)).unwrap_or(1.0);
    if open == 0.0 {
        let _ = app.call("Quit", &[]);
    }

    let images = result?;
    if images.is_empty() {
        bail!("Presentationen innehåller inga (synliga) bilder.");
    }
    Ok(images)
}
