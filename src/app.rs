use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::audio::{self, Audio, AudioFit};
use crate::convert;
use crate::drives::{self, Drive};
use crate::pipeline::{self, Job, Msg, Source};
use crate::preview;
use crate::process::Cancel;
use crate::profiles::Display;
use crate::thumbs::Thumbs;
use crate::tools;
use crate::transitions::Transition;

pub mod theme {
    use super::Color32;
    pub const BG: Color32 = Color32::from_rgb(0x0f, 0x11, 0x16);
    pub const CARD: Color32 = Color32::from_rgb(0x18, 0x1b, 0x22);
    pub const CARD_HI: Color32 = Color32::from_rgb(0x20, 0x24, 0x2d);
    pub const BORDER: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x3a);
    pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xee);
    pub const MUTED: Color32 = Color32::from_rgb(0x8b, 0x93, 0xa7);
    pub const ACCENT: Color32 = Color32::from_rgb(0x4f, 0x8c, 0xff);
    pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x1d, 0x2b, 0x48);
    pub const OK: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);
    pub const WARN: Color32 = Color32::from_rgb(0xd2, 0x99, 0x22);
    pub const ERR: Color32 = Color32::from_rgb(0xf8, 0x51, 0x49);
}
use theme::*;

/// Inställningar som sparas mellan körningar.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    display: Display,
    slide_secs: f64,
    transition: Transition,
    trans_secs: f64,
    audio_fit: AudioFit,
    audio_fade: bool,
    eject_after: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            display: Display::ModernTv,
            slide_secs: 8.0,
            transition: Transition::Fade,
            trans_secs: 1.0,
            audio_fit: AudioFit::Repeat,
            audio_fade: true,
            eject_after: false,
        }
    }
}

/// Vald ljudfil och dess längd (tas fram av ffmpeg i bakgrunden).
struct AudioPick {
    path: PathBuf,
    secs: Option<f64>,
    probe: Option<Receiver<Option<f64>>>,
}

struct Running {
    rx: Receiver<Msg>,
    cancel: Cancel,
    progress: f32,
    status: String,
}

/// Utmatning av USB-minnet efter bygget.
enum Eject {
    Idle,
    Running(Receiver<Result<(), String>>),
    Done,
    Failed(String),
}

enum Outcome {
    Done(PathBuf, Eject),
    Failed(String),
    Cancelled,
}

pub struct SmartApp {
    prefs: Prefs,
    source: Option<Source>,
    selected_img: Option<usize>,
    drives: Vec<Drive>,
    target: Option<PathBuf>,
    file_name: String,
    ffmpeg: Option<PathBuf>,
    can_read_pptx: bool,
    /// Fönstret har placerats inom skärmens användbara yta.
    placed: bool,
    thumbs: Thumbs,
    audio: Option<AudioPick>,
    running: Option<Running>,
    outcome: Option<Outcome>,
}

impl SmartApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let prefs = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        let drives = drives::removable();
        let mut app = Self {
            prefs,
            source: None,
            selected_img: None,
            target: drives.first().map(|d| d.root.clone()),
            drives,
            file_name: String::new(),
            ffmpeg: tools::ffmpeg(),
            can_read_pptx: tools::office_available(),
            placed: false,
            thumbs: Thumbs::new(&cc.egui_ctx),
            audio: None,
            running: None,
            outcome: None,
        };
        // Filer som skickas som argument (dra till exe-ikonen / "Öppna med").
        let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()).collect();
        if !args.is_empty() {
            app.handle_paths(args, Some(&cc.egui_ctx));
        }
        app
    }

    // ---------- källa ----------

    fn set_document(&mut self, p: PathBuf) {
        self.file_name = stem(&p);
        self.source = Some(Source::Document(p));
        self.outcome = None;
    }

    fn add_images(&mut self, mut imgs: Vec<PathBuf>, name_hint: Option<String>) {
        if imgs.is_empty() {
            return;
        }
        match &mut self.source {
            Some(Source::Images(list)) => list.append(&mut imgs),
            _ => {
                self.file_name = name_hint.unwrap_or_else(|| "Bildspel".into());
                self.source = Some(Source::Images(imgs));
            }
        }
        self.selected_img = None;
        self.outcome = None;
    }

    fn set_audio(&mut self, path: PathBuf, ctx: Option<&egui::Context>) {
        let probe = self.ffmpeg.clone().map(|ffmpeg| {
            let (tx, rx) = mpsc::channel();
            let (p, ctx) = (path.clone(), ctx.cloned());
            std::thread::spawn(move || {
                let _ = tx.send(audio::probe_secs(&ffmpeg, &p));
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
            rx
        });
        self.audio = Some(AudioPick { path, secs: None, probe });
        self.outcome = None;
    }

    /// Kan den här datorn läsa filen? Presentationer kräver PowerPoint/LibreOffice.
    fn can_open(&self, p: &Path) -> bool {
        convert::is_pdf(p) || (self.can_read_pptx && convert::is_document(p))
    }

    fn handle_paths(&mut self, paths: Vec<PathBuf>, ctx: Option<&egui::Context>) {
        // En ljudfil bland de släppta filerna blir videons ljud.
        let (sounds, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| p.is_file() && audio::is_audio(p));
        if let Some(a) = sounds.into_iter().next() {
            self.set_audio(a, ctx);
        }
        if paths.is_empty() {
            return;
        }
        if let Some(doc) = paths.iter().find(|p| self.can_open(p)) {
            self.set_document(doc.clone());
            return;
        }
        // En presentation släpptes men går inte att läsa här: säg det bara då.
        if paths.iter().any(|p| convert::is_document(p)) && !paths.iter().any(|p| p.is_dir() || convert::is_image(p)) {
            self.outcome = Some(Outcome::Failed(
                "PowerPoint-filer kan inte läsas på den här datorn (PowerPoint/LibreOffice saknas). Spara presentationen som PDF och välj den.".into(),
            ));
            return;
        }
        for p in &paths {
            if p.is_dir() {
                let imgs = convert::images_in_folder(p);
                self.add_images(imgs, Some(stem(p)));
            }
        }
        let files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file() && convert::is_image(p)).collect();
        self.add_images(files, None);
    }

    // ---------- bygg ----------

    fn start(&mut self, ctx: &egui::Context) {
        let (Some(source), Some(target)) = (self.source.clone(), self.target.clone()) else { return };
        let job = Job {
            source,
            target_dir: target,
            file_name: self.file_name.clone(),
            display: self.prefs.display,
            slide_secs: self.prefs.slide_secs,
            transition: self.prefs.transition,
            trans_secs: self.prefs.trans_secs,
            audio: self.audio.as_ref().map(|a| Audio { path: a.path.clone(), fit: self.prefs.audio_fit, fade_out: self.prefs.audio_fade }),
        };
        let (tx, rx) = mpsc::channel();
        let cancel = Cancel::default();
        let c2 = cancel.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || pipeline::run(job, c2, tx, move || ctx2.request_repaint()));
        self.outcome = None;
        self.running = Some(Running { rx, cancel, progress: 0.0, status: "Startar…".into() });
    }

    /// USB-minnet som videon sparas på, om målet är roten på ett sådant.
    fn target_drive(&self) -> Option<&Drive> {
        let t = self.target.as_ref()?;
        self.drives.iter().find(|d| &d.root == t)
    }

    /// Matar ut USB-minnet i bakgrunden (kan ta några sekunder).
    fn start_eject(&mut self) {
        let Some(root) = self.target_drive().map(|d| d.root.clone()) else { return };
        let Some(Outcome::Done(_, eject)) = &mut self.outcome else { return };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::eject::eject(&root).map_err(|e| format!("{e:#}")));
        });
        *eject = Eject::Running(rx);
    }

    fn poll_eject(&mut self) {
        let Some(Outcome::Done(_, eject)) = &mut self.outcome else { return };
        let Eject::Running(rx) = eject else { return };
        let Ok(res) = rx.try_recv() else { return };
        *eject = match res {
            Ok(()) => Eject::Done,
            Err(e) => Eject::Failed(e),
        };
        if matches!(eject, Eject::Done) {
            self.drives = drives::removable();
            if self.target_drive().is_none() {
                self.target = None;
            }
        }
    }

    fn poll(&mut self) {
        self.poll_eject();
        if let Some(a) = &mut self.audio {
            if let Some(secs) = a.probe.as_ref().and_then(|rx| rx.try_recv().ok()) {
                a.secs = secs;
                a.probe = None;
            }
        }
        let Some(r) = &mut self.running else { return };
        let mut finished = None;
        while let Ok(m) = r.rx.try_recv() {
            match m {
                Msg::Progress(f, s) => {
                    r.progress = f;
                    r.status = s;
                }
                Msg::Done(p) => finished = Some(Outcome::Done(p, Eject::Idle)),
                Msg::Failed(e) => finished = Some(Outcome::Failed(e)),
                Msg::Cancelled => finished = Some(Outcome::Cancelled),
            }
        }
        if let Some(o) = finished {
            self.running = None;
            self.outcome = Some(o);
            self.drives = drives::removable(); // uppdatera ledigt utrymme
            if self.prefs.eject_after {
                self.start_eject();
            }
        }
    }

    fn image_count(&self) -> Option<usize> {
        match &self.source {
            Some(Source::Images(v)) => Some(v.len()),
            _ => None,
        }
    }

    /// Ljudet styr visningstiden ("Anpassa visningstiden efter ljudet").
    fn fit_to_audio(&self) -> bool {
        self.audio.is_some() && self.prefs.audio_fit == AudioFit::FitSlides
    }

    fn timing(&self) -> crate::encode::Timing {
        crate::encode::Timing { slide_secs: self.prefs.slide_secs, trans_secs: self.prefs.trans_secs, transition: self.prefs.transition }
    }

    /// Tidsmodellen som videon faktiskt får, om den går att räkna ut nu
    /// (antal bilder känt, och ljudets längd känd när den styr visningstiden).
    fn effective_timing(&self) -> Option<(usize, crate::encode::Timing)> {
        let n = self.image_count().filter(|&n| n > 0)?;
        let mut t = self.timing();
        if self.fit_to_audio() {
            let secs = self.audio.as_ref()?.secs?;
            t.slide_secs = audio::fit_slide_secs(secs, n, t.trans_between(n));
        }
        Some((n, t))
    }

    fn missing(&self) -> Option<&'static str> {
        if self.ffmpeg.is_none() {
            return Some("ffmpeg.exe saknas – se README");
        }
        match &self.source {
            None => return Some("Välj en presentation, PDF eller bilder"),
            Some(Source::Images(v)) if v.is_empty() => return Some("Lägg till minst en bild"),
            _ => {}
        }
        if self.target.is_none() {
            return Some("Välj USB-minne eller mapp");
        }
        None
    }

    // ---------- UI ----------

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SmartPPTX").size(22.0).strong().color(TEXT));
            ui.add_space(8.0);
            ui.label(RichText::new("Presentationer till video för TV via USB").color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match &self.ffmpeg {
                    Some(p) => pill(ui, "ffmpeg OK", OK).on_hover_text(p.display().to_string()),
                    None => pill(ui, "ffmpeg saknas", ERR).on_hover_text("Lägg ffmpeg.exe bredvid programmet eller i tools/"),
                };
            });
        });
    }

    fn source_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "1", "Källa", |ui| {
            ui.horizontal_wrapped(|ui| {
                // Presentationer erbjuds bara om PowerPoint/LibreOffice finns.
                let (label, filter, exts) = if self.can_read_pptx {
                    ("Välj presentation / PDF…", "Presentation eller PDF", [&convert::SLIDE_EXTS[..], &convert::PDF_EXTS[..]].concat())
                } else {
                    ("Välj PDF…", "PDF", convert::PDF_EXTS.to_vec())
                };
                if ui.button(label).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter(filter, &exts).pick_file() {
                        self.set_document(p);
                    }
                }
                if ui.button("Välj bilder…").clicked() {
                    if let Some(v) = rfd::FileDialog::new().add_filter("Bilder", &convert::IMAGE_EXTS).pick_files() {
                        let mut v = v;
                        v.sort();
                        self.add_images(v, None);
                    }
                }
                if ui.button("Välj bildmapp…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        let imgs = convert::images_in_folder(&d);
                        if imgs.is_empty() {
                            self.outcome = Some(Outcome::Failed(format!("Mappen innehåller inga bilder: {}", d.display())));
                        }
                        self.add_images(imgs, Some(stem(&d)));
                    }
                }
            });
            ui.label(RichText::new("…eller dra och släpp filer/mappar i fönstret").small().color(MUTED));
            ui.add_space(6.0);

            let mut clear = false;
            match &mut self.source {
                None => {
                    ui.label(RichText::new("Inget valt ännu").color(MUTED));
                }
                Some(Source::Document(p)) => {
                    let is_pdf = convert::ext_of(p) == "pdf";
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if is_pdf { "PDF" } else { "Presentation" }).small().color(ACCENT));
                        ui.label(RichText::new(file_name(p)).strong());
                        if ui.small_button("×").on_hover_text("Ta bort").clicked() {
                            clear = true;
                        }
                    });
                }
                Some(Source::Images(list)) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} bilder", list.len())).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Rensa").clicked() {
                                clear = true;
                            }
                            let sel = self.selected_img.filter(|&i| i < list.len());
                            if ui.add_enabled(sel.is_some(), egui::Button::new("Ta bort").small()).clicked() {
                                let i = sel.unwrap();
                                list.remove(i);
                                self.selected_img = if list.is_empty() { None } else { Some(i.min(list.len() - 1)) };
                            }
                            if ui.add_enabled(sel.is_some_and(|i| i + 1 < list.len()), egui::Button::new("Ned").small()).clicked() {
                                let i = sel.unwrap();
                                list.swap(i, i + 1);
                                self.selected_img = Some(i + 1);
                            }
                            if ui.add_enabled(sel.is_some_and(|i| i > 0), egui::Button::new("Upp").small()).clicked() {
                                let i = sel.unwrap();
                                list.swap(i, i - 1);
                                self.selected_img = Some(i - 1);
                            }
                        });
                    });
                    image_list(ui, list, &mut self.selected_img, &mut self.thumbs);
                    ui.label(RichText::new("Dra i en rad för att ändra ordning").small().color(MUTED));
                    if list.is_empty() {
                        clear = true;
                    }
                }
            }
            if clear {
                self.source = None;
                self.selected_img = None;
            }
        });
    }

    fn target_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "3", "Spara till", |ui| {
            // Knapparna läggs från höger så att listan fyller resten av bredden.
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Mapp…").on_hover_text("Välj valfri mapp").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.target = Some(d);
                    }
                }
                if ui.button("Sök").on_hover_text("Leta efter USB-minnen igen").clicked() {
                    self.drives = drives::removable();
                    if self.target.is_none() {
                        self.target = self.drives.first().map(|d| d.root.clone());
                    }
                }
                let current = match &self.target {
                    Some(t) => self.drives.iter().find(|d| &d.root == t).map(Drive::display).unwrap_or_else(|| t.display().to_string()),
                    None => "Välj USB-minne…".into(),
                };
                egui::ComboBox::from_id_salt("target")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if self.drives.is_empty() {
                            ui.label(RichText::new("Inga USB-minnen hittades").color(MUTED));
                        }
                        for d in &self.drives {
                            ui.selectable_value(&mut self.target, Some(d.root.clone()), d.display());
                        }
                    });
            });
            if self.drives.is_empty() && self.target.is_none() {
                ui.label(RichText::new("Sätt i ett USB-minne och tryck Sök").small().color(MUTED));
            }
            if self.target_drive().is_some() {
                ui.checkbox(&mut self.prefs.eject_after, "Mata ut USB-minnet när videon är klar");
            }
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(".mp4").color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.file_name).hint_text("Bildspel").desired_width(ui.available_width() - 70.0));
                ui.label("Filnamn");
            });
        });
    }

    fn display_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "4", "Skärm", |ui| {
            ui.columns(Display::ALL.len(), |cols| {
                for (col, d) in cols.iter_mut().zip(Display::ALL) {
                    let selected = self.prefs.display == d;
                    let resp = egui::Frame::new()
                        .fill(if selected { ACCENT_DIM } else { CARD_HI })
                        .stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { ACCENT } else { BORDER }))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(col, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new(d.title()).strong().color(TEXT));
                            ui.label(RichText::new(d.subtitle()).small().color(MUTED));
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        self.prefs.display = d;
                    }
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
            });
        });
    }

    fn slideshow_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "5", "Bildspel", |ui| {
            egui::Grid::new("slideshow").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Visningstid");
                if self.fit_to_audio() {
                    let text = match self.effective_timing() {
                        Some((_, t)) => format!("{:.1} s per bild – anpassas efter ljudet", t.slide_secs),
                        None => "Anpassas efter ljudet".into(),
                    };
                    ui.label(RichText::new(text).color(ACCENT));
                } else {
                    ui.add(egui::Slider::new(&mut self.prefs.slide_secs, 1.0..=120.0).logarithmic(true).suffix(" s").max_decimals(1));
                }
                ui.end_row();

                ui.label("Övergång");
                egui::ComboBox::from_id_salt("transition")
                    .width(200.0)
                    .selected_text(self.prefs.transition.label())
                    .show_ui(ui, |ui| {
                        for t in Transition::ALL {
                            ui.selectable_value(&mut self.prefs.transition, t, t.label());
                        }
                    });
                ui.end_row();

                ui.label("Övergångstid");
                let has_trans = self.prefs.transition != Transition::None;
                ui.add_enabled(has_trans, egui::Slider::new(&mut self.prefs.trans_secs, 0.2..=3.0).step_by(0.1).suffix(" s"));
                ui.end_row();
            });

            ui.add_space(8.0);
            let animate = ui.ctx().input(|i| i.viewport().focused.unwrap_or(true));
            preview::show(ui, self.prefs.transition, self.prefs.trans_secs as f32, animate);

            if let Some((n, timing)) = self.effective_timing() {
                let secs = timing.total_secs(n).round() as u64;
                ui.label(RichText::new(format!("Videons längd: {} min {} s  ·  {n} bilder", secs / 60, secs % 60)).small().color(MUTED));
            }
        });
    }

    fn audio_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "2", "Ljud (valfritt)", |ui| {
            let mut pick = false;
            let mut remove = false;
            ui.horizontal(|ui| match &self.audio {
                None => {
                    pick = ui.button("Välj ljudfil…").clicked();
                    ui.label(RichText::new("t.ex. bakgrundsmusik – utan ljudfil blir videon tyst").small().color(MUTED));
                }
                Some(a) => {
                    ui.label(RichText::new("Ljud").small().color(ACCENT));
                    ui.add(egui::Label::new(RichText::new(file_name(&a.path)).strong()).truncate());
                    match (a.secs, &a.probe) {
                        (Some(s), _) => ui.label(RichText::new(audio::clock(s)).color(MUTED)),
                        (None, Some(_)) => ui.label(RichText::new("läser…").small().color(MUTED)),
                        (None, None) => ui.label(RichText::new("okänd längd").small().color(WARN)),
                    };
                    if ui.small_button("×").on_hover_text("Ta bort ljudet").clicked() {
                        remove = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pick = ui.button("Byt…").on_hover_text("Välj en annan ljudfil").clicked();
                    });
                }
            });
            if pick {
                if let Some(p) = rfd::FileDialog::new().add_filter("Ljud", &audio::AUDIO_EXTS).pick_file() {
                    let ctx = ui.ctx().clone();
                    self.set_audio(p, Some(&ctx));
                }
            }
            if remove {
                self.audio = None;
            }
            if self.audio.is_none() {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("audio_fit")
                    .width(250.0)
                    .selected_text(self.prefs.audio_fit.label())
                    .show_ui(ui, |ui| {
                        for f in AudioFit::ALL {
                            ui.selectable_value(&mut self.prefs.audio_fit, f, f.label());
                        }
                    })
                    .response
                    .on_hover_text("Vad som händer när ljudet och bildspelet är olika långa");
                ui.checkbox(&mut self.prefs.audio_fade, "Tona ut i slutet");
            });
            if let Some(text) = self.audio_note() {
                ui.label(RichText::new(text).small().color(MUTED));
            }
        });
    }

    /// Kort förklaring av hur ljud och bildspel kommer att passa ihop.
    fn audio_note(&self) -> Option<String> {
        let secs = self.audio.as_ref()?.secs?;
        let fit = self.prefs.audio_fit;
        let Some((n, t)) = self.effective_timing() else {
            return (fit == AudioFit::FitSlides && self.image_count().is_none())
                .then(|| "Visningstiden räknas ut när presentationen har lästs in.".into());
        };
        let video = t.total_secs(n);
        Some(match fit {
            AudioFit::FitSlides if t.slide_secs <= audio::MIN_SLIDE_SECS + 1e-9 => {
                format!("Ljudet är för kort för {n} bilder – visningstiden blir 1 s och ljudet klipps.")
            }
            AudioFit::FitSlides => format!("Bildspelet blir {} långt, lika långt som ljudet.", audio::clock(video)),
            _ if (secs - video).abs() < 0.5 => format!("Ljudet och videon är lika långa ({}).", audio::clock(video)),
            _ if secs > video => format!("Videon är {} – ljudet klipps där.", audio::clock(video)),
            AudioFit::Repeat => format!("Videon är {} – ljudet ({}) spelas om från början.", audio::clock(video), audio::clock(secs)),
            AudioFit::Once => format!("Videon är {} – efter {} är det tyst.", audio::clock(video), audio::clock(secs)),
        })
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if let Some(r) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(r.progress).desired_width(ui.available_width() - 100.0).fill(ACCENT).corner_radius(CornerRadius::same(6)));
                if ui.add_sized([90.0, 28.0], egui::Button::new("Avbryt")).clicked() {
                    r.cancel.cancel();
                }
            });
            ui.label(RichText::new(&r.status).color(MUTED));
            return;
        }

        let missing = self.missing();
        let mut eject_now = false;
        ui.horizontal(|ui| {
            let btn = egui::Button::new(RichText::new("Skapa video").size(16.0).strong().color(Color32::WHITE))
                .fill(if missing.is_none() { ACCENT } else { CARD_HI })
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(180.0, 40.0));
            if ui.add_enabled(missing.is_none(), btn).clicked() {
                let ctx = ui.ctx().clone();
                self.start(&ctx);
            }
            ui.add_space(10.0);
            match (&self.outcome, missing) {
                (Some(Outcome::Done(p, eject)), _) => {
                    ui.colored_label(OK, format!("Klart: {}", p.display()));
                    match eject {
                        Eject::Idle => {
                            if ui.button("Visa i Utforskaren").clicked() {
                                reveal(p);
                            }
                            if self.target_drive().is_some() && ui.button("Mata ut USB-minnet").clicked() {
                                eject_now = true;
                            }
                        }
                        Eject::Running(_) => {
                            ui.spinner();
                            ui.label(RichText::new("Matar ut USB-minnet…").color(MUTED));
                        }
                        Eject::Done => {
                            ui.colored_label(OK, "USB-minnet kan tas ut.");
                        }
                        Eject::Failed(e) => {
                            if ui.button("Försök igen").clicked() {
                                eject_now = true;
                            }
                            ui.add(egui::Label::new(RichText::new(format!("Kunde inte mata ut: {e}")).color(WARN).small()).wrap());
                        }
                    }
                }
                (Some(Outcome::Failed(e)), _) => {
                    ui.colored_label(ERR, "Något gick fel:");
                    ui.add(egui::Label::new(RichText::new(e).color(ERR).small()).wrap());
                }
                (Some(Outcome::Cancelled), _) => {
                    ui.colored_label(WARN, "Avbrutet.");
                }
                (None, Some(m)) => {
                    ui.label(RichText::new(m).color(MUTED));
                }
                (None, None) => {
                    ui.label(RichText::new("Redo!").color(MUTED));
                }
            }
        });
        if eject_now {
            self.start_eject();
        }
    }

    fn drop_zone(&mut self, ui: &mut egui::Ui) {
        let (hovering, dropped) = ui.ctx().input(|i| {
            (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect::<Vec<_>>())
        });
        if !dropped.is_empty() && self.running.is_none() {
            let ctx = ui.ctx().clone();
            self.handle_paths(dropped, Some(&ctx));
        }
        if hovering {
            let rect = ui.ctx().content_rect();
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(190));
            painter.rect_stroke(rect.shrink(16.0), 12.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Släpp för att lägga till", egui::FontId::proportional(24.0), TEXT);
        }
    }
}

impl eframe::App for SmartApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.placed {
            self.placed = crate::screen::center_in_work_area(ui.ctx());
        }
        self.poll();
        self.thumbs.poll(ui.ctx());
        let busy = self.running.is_some();

        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 20, right: 20, top: 14, bottom: 6 }))
            .show(ui, |ui| self.header(ui));

        egui::Panel::bottom("footer")
            .frame(egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::symmetric(20, 12)))
            .show(ui, |ui| self.footer(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 8)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.columns(2, |cols| {
                            self.source_card(&mut cols[0]);
                            cols[0].add_space(12.0);
                            self.audio_card(&mut cols[0]);
                            cols[0].add_space(12.0);
                            self.target_card(&mut cols[0]);
                            self.display_card(&mut cols[1]);
                            cols[1].add_space(12.0);
                            self.slideshow_card(&mut cols[1]);
                        });
                    });
                });
            });

        self.drop_zone(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.prefs);
    }
}

// ---------- bildlistan ----------

/// Det som bärs när en rad i bildlistan dras: radens index.
struct ImgDrag(usize);

const ROW_H: f32 = 48.0;
const THUMB: Vec2 = Vec2::new(64.0, 36.0);

/// Bildlistan med miniatyrer. En rad kan dras till en ny plats; en linje visar
/// var den hamnar, och listan rullar när man drar nära kanten.
fn image_list(ui: &mut egui::Ui, list: &mut Vec<PathBuf>, selected: &mut Option<usize>, thumbs: &mut Thumbs) {
    let ctx = ui.ctx().clone();
    let dragging = egui::DragAndDrop::payload::<ImgDrag>(&ctx).map(|p| p.0).filter(|&i| i < list.len());
    let pointer = ctx.pointer_latest_pos();
    // (index att infoga före, y-position för markeringslinjen)
    let mut insert_at: Option<(usize, f32)> = None;

    egui::Frame::new().fill(BG).corner_radius(CornerRadius::same(6)).inner_margin(Margin::same(4)).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut rows_bottom = ui.min_rect().top();
            let mut rows_x = ui.max_rect().x_range();
            for (i, path) in list.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), egui::Sense::click_and_drag());
                resp.dnd_set_drag_payload(ImgDrag(i));
                if resp.clicked() || resp.drag_started() {
                    *selected = Some(i);
                }
                if resp.hovered() && dragging.is_none() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }

                if ui.is_rect_visible(rect) {
                    let is_sel = *selected == Some(i);
                    let fill = if is_sel {
                        ACCENT_DIM
                    } else if resp.hovered() && dragging.is_none() {
                        CARD_HI
                    } else {
                        Color32::TRANSPARENT
                    };
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 6.0, fill);
                    // Raden som dras tonas ned på sin gamla plats.
                    let alpha = if dragging == Some(i) { 0.3 } else { 1.0 };
                    let trect = egui::Rect::from_min_size(egui::pos2(rect.left() + 6.0, rect.center().y - THUMB.y / 2.0), THUMB);
                    draw_thumb(&painter, trect, path, thumbs, alpha);
                    let tx = trect.right() + 10.0;
                    painter.text(
                        egui::pos2(tx, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("{}.", i + 1),
                        egui::FontId::proportional(13.0),
                        MUTED.gamma_multiply(alpha),
                    );
                    painter.text(
                        egui::pos2(tx + 30.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        file_name(path),
                        egui::FontId::proportional(13.0),
                        TEXT.gamma_multiply(alpha),
                    );
                }

                if let (Some(_), Some(pos)) = (dragging, pointer) {
                    if rect.x_range().contains(pos.x) && pos.y >= rect.top() - 1.0 && pos.y < rect.bottom() + 1.0 {
                        insert_at = Some(if pos.y < rect.center().y { (i, rect.top() - 1.0) } else { (i + 1, rect.bottom() + 1.0) });
                    }
                }
                rows_bottom = rect.bottom();
                rows_x = rect.x_range();
            }

            if let (Some(_), Some(pos)) = (dragging, pointer) {
                let clip = ui.clip_rect();
                // Släpp under sista raden = sist i listan.
                if insert_at.is_none() && clip.contains(pos) && pos.y > rows_bottom {
                    insert_at = Some((list.len(), rows_bottom + 1.0));
                }
                // Rulla när man drar nära över- eller underkanten.
                if clip.x_range().contains(pos.x) {
                    let edge = 24.0;
                    if pos.y < clip.top() + edge {
                        ui.scroll_with_delta(Vec2::new(0.0, 8.0));
                        ctx.request_repaint();
                    } else if pos.y > clip.bottom() - edge {
                        ui.scroll_with_delta(Vec2::new(0.0, -8.0));
                        ctx.request_repaint();
                    }
                }
                if let Some((_, y)) = insert_at {
                    let x = egui::Rangef::new(rows_x.min + 2.0, rows_x.max - 2.0);
                    ui.painter().hline(x, y, Stroke::new(2.0, ACCENT));
                }
            }
        });
    });

    let Some(from) = dragging else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    // En liten kopia av miniatyren följer muspekaren.
    if let Some(pos) = pointer {
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("img-drag"));
        let painter = ctx.layer_painter(layer);
        let r = egui::Rect::from_min_size(pos + Vec2::new(12.0, 8.0), THUMB);
        draw_thumb(&painter, r, &list[from], thumbs, 0.9);
    }
    if ctx.input(|i| i.pointer.any_released()) {
        if let Some((to, _)) = insert_at {
            *selected = Some(move_item(list, from, to));
        }
        egui::DragAndDrop::clear_payload(&ctx);
    }
}

fn draw_thumb(painter: &egui::Painter, r: egui::Rect, path: &Path, thumbs: &mut Thumbs, alpha: f32) {
    painter.rect_filled(r, 4.0, Color32::BLACK.gamma_multiply(alpha));
    if let Some(tex) = thumbs.get(path) {
        let size = tex.resolution_vec2();
        let scale = (r.width() / size.x).min(r.height() / size.y);
        let img = egui::Rect::from_center_size(r.center(), size * scale);
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(tex.id(), img, uv, Color32::WHITE.gamma_multiply(alpha));
    } else if thumbs.failed(path) {
        let ext = convert::ext_of(path).to_uppercase();
        painter.text(r.center(), egui::Align2::CENTER_CENTER, ext, egui::FontId::proportional(11.0), MUTED.gamma_multiply(alpha));
    }
    painter.rect_stroke(r, 4.0, Stroke::new(1.0, BORDER.gamma_multiply(alpha)), egui::StrokeKind::Inside);
}

/// Flyttar elementet på plats `from` så att det hamnar före nuvarande plats `to`
/// (`to == len` = sist). Returnerar elementets nya index.
fn move_item<T>(list: &mut Vec<T>, from: usize, to: usize) -> usize {
    let to = if to > from { to - 1 } else { to };
    let item = list.remove(from);
    list.insert(to, item);
    to
}

// ---------- hjälpfunktioner ----------

fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = BG;
        v.faint_bg_color = CARD_HI;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        let r = CornerRadius::same(6);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
        }
        v.widgets.inactive.weak_bg_fill = CARD_HI;
        v.widgets.inactive.bg_fill = CARD_HI;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2a, 0x30, 0x3c);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.weak_bg_fill = ACCENT_DIM;
        v.slider_trailing_fill = true;
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.slider_width = 200.0;
    });
}

fn card(ui: &mut egui::Ui, num: &str, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                egui::Frame::new().fill(ACCENT_DIM).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(7, 1)).show(ui, |ui| {
                    ui.label(RichText::new(num).strong().color(ACCENT));
                });
                ui.label(RichText::new(title).size(16.0).strong());
            });
            ui.add_space(6.0);
            add(ui);
        });
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.15))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).small().color(color)))
        .response
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Bildspel".into())
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn reveal(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
}

#[cfg(test)]
mod tests {
    use super::move_item;

    fn moved(from: usize, to: usize) -> (Vec<char>, usize) {
        let mut v = vec!['a', 'b', 'c', 'd'];
        let i = move_item(&mut v, from, to);
        (v, i)
    }

    #[test]
    fn drag_reorder() {
        assert_eq!(moved(0, 2), (vec!['b', 'a', 'c', 'd'], 1)); // a före c
        assert_eq!(moved(0, 4), (vec!['b', 'c', 'd', 'a'], 3)); // a sist
        assert_eq!(moved(3, 0), (vec!['d', 'a', 'b', 'c'], 0)); // d först
        assert_eq!(moved(2, 1), (vec!['a', 'c', 'b', 'd'], 1)); // c före b
        assert_eq!(moved(1, 1), (vec!['a', 'b', 'c', 'd'], 1)); // samma plats
        assert_eq!(moved(1, 2), (vec!['a', 'b', 'c', 'd'], 1)); // direkt efter sig själv
    }
}
