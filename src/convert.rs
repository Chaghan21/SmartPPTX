//! Gör om källmaterial till numrerade PNG/bildfiler i arbetsmappen.
//!
//! * PowerPoint (.pptx/.ppt/.pptm/.odp): exporteras via installerad PowerPoint
//!   (COM). Finns inte PowerPoint används en installerad LibreOffice -> PDF.
//! * PDF: renderas med Windows inbyggda PDF-motor (Windows.Data.Pdf). Inga
//!   extra binärer behövs.
//! * Bilder: kopieras med korta namn.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::process::{self, Cancel};
use crate::tools;

pub const SLIDE_EXTS: [&str; 5] = ["pptx", "ppt", "pptm", "ppsx", "odp"];
pub const PDF_EXTS: [&str; 1] = ["pdf"];
pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff"];

pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_image(p: &Path) -> bool {
    IMAGE_EXTS.contains(&ext_of(p).as_str())
}

pub fn is_document(p: &Path) -> bool {
    let e = ext_of(p);
    SLIDE_EXTS.contains(&e.as_str()) || PDF_EXTS.contains(&e.as_str())
}

/// Sorterar bildfilerna i en mapp i naturlig ordning (bild2 före bild10).
pub fn images_in_folder(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && is_image(p)).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| natural_cmp(&a.file_name().unwrap().to_string_lossy(), &b.file_name().unwrap().to_string_lossy()));
    v
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.to_lowercase().chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((ld, buf)) if *ld == d => buf.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let o = match (x.0, y.0) {
            (true, true) => {
                let (xs, ys) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
                xs.len().cmp(&ys.len()).then_with(|| xs.cmp(ys))
            }
            _ => x.1.cmp(&y.1),
        };
        if o.is_ne() {
            return o;
        }
    }
    ca.len().cmp(&cb.len())
}

/// Kopierar bilderna till `work` som 0001.png, 0002.jpg …
pub fn copy_images(images: &[PathBuf], work: &Path, cancel: &Cancel, progress: &mut dyn FnMut(f32)) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for (i, src) in images.iter().enumerate() {
        cancel.check()?;
        let dst = work.join(format!("{:04}.{}", i + 1, ext_of(src)));
        std::fs::copy(src, &dst).with_context(|| format!("Kunde inte läsa {}", src.display()))?;
        out.push(dst);
        progress((i + 1) as f32 / images.len() as f32);
    }
    Ok(out)
}

/// Gör om ett dokument (presentation eller PDF) till bilder i `work`.
pub fn document_to_images(doc: &Path, work: &Path, w: u32, h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    let ext = ext_of(doc);
    if PDF_EXTS.contains(&ext.as_str()) {
        return pdf_to_images(doc, work, w, h, cancel, progress);
    }
    if !SLIDE_EXTS.contains(&ext.as_str()) {
        bail!("Filtypen .{ext} stöds inte.");
    }
    if tools::powerpoint_installed() {
        return pptx_via_powerpoint(doc, work, w, h, cancel, progress);
    }
    if let Some(soffice) = tools::soffice() {
        progress(0.0, "Konverterar med LibreOffice…");
        let pdf = office_to_pdf(&soffice, doc, work, cancel)?;
        return pdf_to_images(&pdf, work, w, h, cancel, progress);
    }
    bail!(
        "För att läsa PowerPoint-filer behövs Microsoft PowerPoint eller LibreOffice.\n\
         Alternativ: spara presentationen som PDF och välj PDF-filen i stället."
    )
}

const PPT_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$src = $env:SPPTX_SRC; $out = $env:SPPTX_OUT
$maxW = [double]$env:SPPTX_W; $maxH = [double]$env:SPPTX_H
$app = New-Object -ComObject PowerPoint.Application
try {
    # ReadOnly, Untitled=false, WithWindow=false
    $pres = $app.Presentations.Open($src, -1, 0, 0)
    try {
        $sw = $pres.PageSetup.SlideWidth; $sh = $pres.PageSetup.SlideHeight
        $scale = [Math]::Min($maxW / $sw, $maxH / $sh)
        $w = [int][Math]::Round($sw * $scale); $h = [int][Math]::Round($sh * $scale)
        $n = $pres.Slides.Count
        [Console]::Out.WriteLine("COUNT $n"); [Console]::Out.Flush()
        $k = 0
        for ($i = 1; $i -le $n; $i++) {
            $s = $pres.Slides.Item($i)
            if ($s.SlideShowTransition.Hidden -eq -1) { continue }
            $k++
            $file = Join-Path $out ('{0:D4}.png' -f $k)
            $s.Export($file, 'PNG', $w, $h)
            [Console]::Out.WriteLine("SLIDE $i"); [Console]::Out.Flush()
        }
    } finally { $pres.Close() }
} finally {
    # Stäng bara PowerPoint om användaren inte har egna presentationer öppna.
    if ($app.Presentations.Count -eq 0) { $app.Quit() }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app)
}
"#;

fn pptx_via_powerpoint(doc: &Path, work: &Path, w: u32, h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    progress(0.0, "Öppnar presentationen i PowerPoint…");
    let slides_dir = work.join("slides");
    std::fs::create_dir_all(&slides_dir)?;
    let script = work.join("export.ps1");
    // UTF-8 med BOM så att Windows PowerShell 5.1 läser åäö rätt.
    std::fs::write(&script, [&[0xEF, 0xBB, 0xBF][..], PPT_SCRIPT.as_bytes()].concat())?;

    let mut cmd = process::hidden("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        // Sökvägar skickas som miljövariabler: inga problem med citattecken.
        .env("SPPTX_SRC", std::path::absolute(doc)?)
        .env("SPPTX_OUT", &slides_dir)
        .env("SPPTX_W", w.to_string())
        .env("SPPTX_H", h.to_string());

    let mut total = 0u32;
    process::run(cmd, "PowerPoint-export", cancel, |line| {
        if let Some(n) = line.strip_prefix("COUNT ") {
            total = n.trim().parse().unwrap_or(0);
        } else if let Some(i) = line.strip_prefix("SLIDE ") {
            let i: u32 = i.trim().parse().unwrap_or(0);
            progress(i as f32 / total.max(1) as f32, &format!("Exporterar bild {i} av {total}…"));
        }
    })?;

    let images = sorted_files(&slides_dir)?;
    if images.is_empty() {
        bail!("Presentationen innehåller inga (synliga) bilder.");
    }
    Ok(images)
}

fn office_to_pdf(soffice: &Path, doc: &Path, work: &Path, cancel: &Cancel) -> Result<PathBuf> {
    let mut cmd = process::hidden(soffice);
    cmd.args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"]).arg(work).arg(doc);
    process::run(cmd, "LibreOffice", cancel, |_| {})?;
    let pdf = work.join(doc.with_extension("pdf").file_name().unwrap());
    if !pdf.is_file() {
        bail!("LibreOffice skapade ingen PDF.");
    }
    Ok(pdf)
}

fn pdf_to_images(pdf: &Path, work: &Path, w: u32, h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
    // PDF-renderaren måste köras i ett STA-apartment: i MTA kraschar processen
    // (0xC0000409) vid avslut. Alla WinRT-objekt släpps
    // inne i render_pdf, före RoUninitialize.
    let inited = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_ok();
    let res = render_pdf(pdf, work, w, h, cancel, progress);
    if inited {
        unsafe { RoUninitialize() };
    }
    res
}

fn render_pdf(pdf: &Path, work: &Path, w: u32, h: u32, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<Vec<PathBuf>> {
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::core::HSTRING;

    progress(0.0, "Öppnar PDF…");
    let pages_dir = work.join("pages");
    std::fs::create_dir_all(&pages_dir)?;

    let abs = std::path::absolute(pdf)?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(abs.as_os_str()))?.join().context("Kunde inte öppna PDF-filen")?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join().context("PDF-filen kunde inte läsas (lösenordsskyddad eller skadad?)")?;
    let n = doc.PageCount()?;
    if n == 0 {
        bail!("PDF-filen har inga sidor.");
    }

    let mut out = Vec::new();
    for i in 0..n {
        cancel.check()?;
        let page = doc.GetPage(i)?;
        let size = page.Size()?;
        let scale = (w as f32 / size.Width).min(h as f32 / size.Height);
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth((size.Width * scale).round() as u32)?;
        opts.SetDestinationHeight((size.Height * scale).round() as u32)?;

        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.join()?;
        let len = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(len)?.join()?;
        let mut buf = vec![0u8; len as usize];
        reader.ReadBytes(&mut buf)?;

        let dst = pages_dir.join(format!("{:04}.png", i + 1));
        std::fs::write(&dst, &buf)?;
        out.push(dst);
        progress((i + 1) as f32 / n as f32, &format!("Renderar sida {} av {n}…", i + 1));
    }
    Ok(out)
}

fn sorted_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    v.sort();
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::natural_cmp;
    use std::cmp::Ordering::*;

    #[test]
    fn natural_order() {
        assert_eq!(natural_cmp("bild2.png", "bild10.png"), Less);
        assert_eq!(natural_cmp("Bild10.png", "bild9.png"), Greater);
        assert_eq!(natural_cmp("a.png", "a.png"), Equal);
        assert_eq!(natural_cmp("img001.jpg", "img1.jpg"), Equal);
    }
}
