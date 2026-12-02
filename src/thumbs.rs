//! Miniatyrbilder för bildlistan.
//!
//! Använder Windows egna miniatyrer (samma som Utforskaren, via
//! IShellItemImageFactory). Det klarar alla bildformat Windows kan visa och
//! kräver inga extra avkodare i appen. Miniatyrerna tas fram i en
//! bakgrundstråd, bara för rader som syns, och cachas per fil.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

/// Begärd storlek i pixlar (rymmer 16:9-miniatyren även vid 200 % skalning).
const THUMB_PX: i32 = 160;

enum State {
    Pending,
    Ready(TextureHandle),
    Failed,
}

pub struct Thumbs {
    cache: HashMap<PathBuf, State>,
    req: Sender<PathBuf>,
    res: Receiver<(PathBuf, Option<ColorImage>)>,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (req, req_rx) = mpsc::channel::<PathBuf>();
        let (res_tx, res) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("thumbs".into())
            .spawn(move || worker(req_rx, res_tx, ctx))
            .expect("miniatyrtråd");
        Self { cache: HashMap::new(), req, res }
    }

    /// Tar emot färdiga miniatyrer. Anropas en gång per bildruta.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((path, img)) = self.res.try_recv() {
            let state = match img {
                Some(img) => {
                    let name = format!("thumb:{}", path.display());
                    State::Ready(ctx.load_texture(name, img, TextureOptions::LINEAR))
                }
                None => State::Failed,
            };
            self.cache.insert(path, state);
        }
    }

    /// Miniatyren för `path` om den är klar. Begär den annars (en gång).
    pub fn get(&mut self, path: &Path) -> Option<&TextureHandle> {
        if !self.cache.contains_key(path) {
            self.cache.insert(path.to_path_buf(), State::Pending);
            let _ = self.req.send(path.to_path_buf());
        }
        match self.cache.get(path) {
            Some(State::Ready(t)) => Some(t),
            _ => None,
        }
    }

    /// `true` om miniatyren inte kunde tas fram (visa en platshållare).
    pub fn failed(&self, path: &Path) -> bool {
        matches!(self.cache.get(path), Some(State::Failed))
    }
}

fn worker(req: Receiver<PathBuf>, res: Sender<(PathBuf, Option<ColorImage>)>, ctx: egui::Context) {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    // Shell-objekten kräver COM på tråden (STA, som Utforskaren själv).
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    while let Ok(path) = req.recv() {
        let img = shell_thumbnail(&path);
        if res.send((path, img)).is_err() {
            break;
        }
        ctx.request_repaint();
    }
}

fn shell_thumbnail(path: &Path) -> Option<ColorImage> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
        GetDIBits, GetObjectW, HGDIOBJ,
    };
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY};
    use windows::core::HSTRING;

    let abs = std::path::absolute(path).ok()?;
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&HSTRING::from(abs.as_os_str()), None) }.ok()?;
    // THUMBNAILONLY: hellre misslyckas än att få filtypens ikon.
    let hbmp = unsafe { factory.GetImage(SIZE { cx: THUMB_PX, cy: THUMB_PX }, SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY) }.ok()?;

    let mut bm = BITMAP::default();
    let got = unsafe { GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) };
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut buf = vec![0u8; (w.max(0) * h * 4) as usize];
    let ok = got != 0 && w > 0 && h > 0 && {
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // uppifrån och ned
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = unsafe { CreateCompatibleDC(None) };
        let lines = unsafe { GetDIBits(dc, hbmp, 0, h as u32, Some(buf.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) };
        unsafe {
            let _ = DeleteDC(dc);
        }
        lines == h
    };
    unsafe {
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
    }
    if !ok {
        return None;
    }

    // BGRA -> RGBA. Har bilden ingen alfakanal (allt 0) är den helt ogenomskinlig,
    // annars är färgerna förmultiplicerade med alfa.
    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2);
        if !has_alpha {
            p[3] = 255;
        }
    }
    Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], &buf))
}
