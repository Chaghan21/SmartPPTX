//! Hela bygget: källa -> bilder -> MP4 i temp -> kopia till USB.
//! Körs i en egen tråd och rapporterar förlopp via en kanal.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::audio::{self, Audio, AudioFit};
use crate::convert;
use crate::drives;
use crate::encode::{self, AudioIn, Timing};
use crate::process::{self, Cancel, Cancelled};
use crate::profiles::Display;
use crate::tools;
use crate::transitions::Transition;

#[derive(Clone, Debug)]
pub enum Source {
    Document(PathBuf),
    Images(Vec<PathBuf>),
}

#[derive(Clone, Debug)]
pub struct Job {
    pub source: Source,
    pub target_dir: PathBuf,
    pub file_name: String,
    pub display: Display,
    pub slide_secs: f64,
    pub transition: Transition,
    pub trans_secs: f64,
    pub audio: Option<Audio>,
}

pub enum Msg {
    Progress(f32, String),
    Done(PathBuf),
    Failed(String),
    Cancelled,
}

/// Temporär arbetsmapp som städas bort när bygget är klart.
struct WorkDir(PathBuf);
impl WorkDir {
    fn new() -> Result<Self> {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("smartpptx-{}-{ts}", std::process::id()));
        std::fs::create_dir_all(&p)?;
        Ok(Self(p))
    }
}
impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run(job: Job, cancel: Cancel, tx: Sender<Msg>, repaint: impl Fn() + Clone) {
    let send = {
        let tx = tx.clone();
        let repaint = repaint.clone();
        move |m: Msg| {
            let _ = tx.send(m);
            repaint();
        }
    };
    let result = build(&job, &cancel, &mut |f, s: &str| send(Msg::Progress(f, s.to_string())));
    send(match result {
        Ok(p) => Msg::Done(p),
        Err(e) if e.is::<Cancelled>() => Msg::Cancelled,
        Err(e) => Msg::Failed(format!("{e:#}")),
    });
}

/// Säkert filnamn för FAT32/exFAT/NTFS.
pub fn sanitize_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    let s = s.trim().trim_end_matches('.').trim();
    let s = s.strip_suffix(".mp4").or_else(|| s.strip_suffix(".MP4")).unwrap_or(s).trim();
    if s.is_empty() { "Bildspel".into() } else { s.chars().take(120).collect() }
}

fn build(job: &Job, cancel: &Cancel, progress: &mut dyn FnMut(f32, &str)) -> Result<PathBuf> {
    let ffmpeg = tools::ffmpeg().context(
        "Hittar inte ffmpeg.exe. Lägg den bredvid SmartPPTX.exe eller i mappen tools/ (se README).",
    )?;
    if !job.target_dir.is_dir() {
        bail!("Målmappen finns inte: {}", job.target_dir.display());
    }
    let enc = job.display.encoding();
    let work = WorkDir::new()?;

    // 1. Källa -> bilder (0–40 %)
    progress(0.01, "Förbereder…");
    let images = match &job.source {
        Source::Document(doc) => convert::document_to_images(doc, &work.0, enc.width, enc.height, cancel, &mut |f, s| {
            progress(0.02 + f * 0.38, s)
        })?,
        Source::Images(list) => {
            if list.is_empty() {
                bail!("Inga bilder valda.");
            }
            convert::copy_images(list, &work.0, cancel, &mut |f| progress(0.02 + f * 0.08, "Läser bilder…"))?
        }
    };
    cancel.check()?;

    // 2. Bilder (+ ljud) -> MP4 i arbetsmappen (40–92 %)
    let mut timing = Timing { slide_secs: job.slide_secs, trans_secs: job.trans_secs, transition: job.transition };
    if let Some(a) = &job.audio {
        if !a.path.is_file() {
            bail!("Ljudfilen finns inte: {}", a.path.display());
        }
        if a.fit == AudioFit::FitSlides {
            let secs = audio::probe_secs(&ffmpeg, &a.path)
                .with_context(|| format!("Kunde inte läsa ljudfilens längd: {}", a.path.display()))?;
            timing.slide_secs = audio::fit_slide_secs(secs, images.len(), timing.trans_between(images.len()));
        }
    }
    let audio_in = job.audio.as_ref().map(|a| AudioIn { path: &a.path, repeat: a.fit == AudioFit::Repeat, fade_out: a.fade_out });
    let total = timing.total_secs(images.len());
    let graph = work.0.join("graph.txt");
    std::fs::write(&graph, encode::filter_graph(images.len(), &enc, &timing, audio_in.as_ref()))?;
    let rel: Vec<PathBuf> = images.iter().map(|p| p.strip_prefix(&work.0).unwrap_or(p).to_path_buf()).collect();
    let tmp_mp4 = work.0.join("out.mp4");

    let mut cmd = process::hidden(&ffmpeg);
    cmd.current_dir(&work.0).args(encode::ffmpeg_args(&rel, audio_in.as_ref(), Path::new("graph.txt"), Path::new("out.mp4"), &enc, &timing));
    let n = images.len();
    progress(0.4, &format!("Skapar video av {n} bilder…"));
    process::run(cmd, "ffmpeg", cancel, |line| {
        if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
            let f = (us / 1e6 / total).clamp(0.0, 1.0) as f32;
            progress(0.4 + f * 0.52, &format!("Skapar video… {:.0} %", f * 100.0));
        }
    })?;
    let size = std::fs::metadata(&tmp_mp4).context("ffmpeg skapade ingen video")?.len();

    // 3. Kopiera till USB (92–100 %)
    if size >= 4 * 1024 * 1024 * 1024 - 1 && drives::filesystem_of(&job.target_dir).as_deref() == Some("FAT32") {
        bail!("Videon är större än 4 GB och får inte plats på ett FAT32-formaterat USB-minne. Välj \"Äldre TV\" eller formatera minnet som exFAT.");
    }
    progress(0.93, "Kopierar till USB…");
    let final_path = job.target_dir.join(format!("{}.mp4", sanitize_file_name(&job.file_name)));
    let part = final_path.with_extension("mp4.part");
    std::fs::copy(&tmp_mp4, &part).with_context(|| format!("Kunde inte skriva till {}", job.target_dir.display()))?;
    if final_path.exists() {
        std::fs::remove_file(&final_path)?;
    }
    std::fs::rename(&part, &final_path)?;
    progress(1.0, "Klart!");
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helhetstest mot riktiga filer. Kör med:
    /// `SMARTPPTX_E2E=<mapp> cargo test e2e -- --ignored --nocapture`
    /// Mappen ska innehålla Testpresentation.pptx, Testdokument.pdf och en
    /// undermapp med bilder. Videorna skrivs till <mapp>/out.
    #[test]
    #[ignore]
    fn e2e() {
        let dir = PathBuf::from(std::env::var("SMARTPPTX_E2E").expect("SMARTPPTX_E2E"));
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let img_dir = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.is_dir() && p != &out).unwrap();
        let sources = [
            ("pptx", Source::Document(dir.join("Testpresentation.pptx")), Transition::Fade),
            ("pdf", Source::Document(dir.join("Testdokument.pdf")), Transition::SlideLeft),
            ("bilder", Source::Images(convert::images_in_folder(&img_dir)), Transition::None),
        ];
        // SMARTPPTX_E2E_ONLY=pptx|pdf|bilder kör bara en källa.
        let only = std::env::var("SMARTPPTX_E2E_ONLY").unwrap_or_default();
        for (name, source, transition) in sources {
            if !only.is_empty() && only != name {
                continue;
            }
            // SMARTPPTX_E2E_AUDIO=<ljudfil> lägger på ljud på alla källor,
            // SMARTPPTX_E2E_AUDIO_FIT=repeat|once|fit väljer hur längden anpassas.
            let fit = match std::env::var("SMARTPPTX_E2E_AUDIO_FIT").as_deref() {
                Ok("once") => AudioFit::Once,
                Ok("fit") => AudioFit::FitSlides,
                _ => AudioFit::Repeat,
            };
            let audio = std::env::var_os("SMARTPPTX_E2E_AUDIO").map(|p| Audio { path: PathBuf::from(p), fit, fade_out: true });
            let job = Job {
                audio,
                source,
                target_dir: out.clone(),
                file_name: format!("e2e-{name}"),
                display: Display::OlderTv,
                slide_secs: 2.0,
                transition,
                trans_secs: 0.5,
            };
            let mut last = String::new();
            let res = build(&job, &Cancel::default(), &mut |_, s| last = s.to_string());
            let path = res.unwrap_or_else(|e| panic!("{name}: {e:#} (senast: {last})"));
            println!("{name}: {}", path.display());
        }
    }

    #[test]
    fn file_names() {
        assert_eq!(sanitize_file_name("Q4: Rapport?"), "Q4_ Rapport_");
        assert_eq!(sanitize_file_name("  bild.mp4 "), "bild");
        assert_eq!(sanitize_file_name("..."), "Bildspel");
        assert_eq!(sanitize_file_name("Charlie's bilder"), "Charlie's bilder");
    }
}
