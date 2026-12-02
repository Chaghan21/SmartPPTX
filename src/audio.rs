//! Valfritt ljud (t.ex. bakgrundsmusik) till videon.
//!
//! Ljudet görs om till AAC-LC i stereo, 48 kHz – det alla TV-apparater klarar –
//! och klipps alltid exakt till videons längd med en kort uttoning på slutet.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const AUDIO_EXTS: [&str; 10] = ["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma", "aif", "aiff"];

pub fn is_audio(p: &Path) -> bool {
    AUDIO_EXTS.contains(&crate::convert::ext_of(p).as_str())
}

/// Vad som händer när ljudet och bildspelet är olika långa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFit {
    /// Ljudet spelas om från början tills videon är slut.
    Repeat,
    /// Ljudet spelas en gång; är det kortare blir resten tyst.
    Once,
    /// Visningstiden räknas om så att bildspelet blir lika långt som ljudet.
    FitSlides,
}

impl AudioFit {
    pub const ALL: [AudioFit; 3] = [AudioFit::Repeat, AudioFit::Once, AudioFit::FitSlides];

    pub fn label(self) -> &'static str {
        match self {
            AudioFit::Repeat => "Upprepa ljudet",
            AudioFit::Once => "Spela en gång, sedan tyst",
            AudioFit::FitSlides => "Anpassa visningstiden efter ljudet",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Audio {
    pub path: PathBuf,
    pub fit: AudioFit,
    pub fade_out: bool,
}

/// Kortaste visningstid när den räknas fram ur ljudets längd.
pub const MIN_SLIDE_SECS: f64 = 1.0;

/// Visningstid per bild så att `n` bilder med övergångar (`trans` s, 0 = inga)
/// blir lika långa som ljudet: n·s + (n−1)·t = ljud.
pub fn fit_slide_secs(audio_secs: f64, n: usize, trans: f64) -> f64 {
    let n_f = n.max(1) as f64;
    ((audio_secs - (n_f - 1.0) * trans) / n_f).max(MIN_SLIDE_SECS)
}

const FADE_SECS: f64 = 2.0;

/// Filterkedja för ljudingång nummer `input`: TV-säkert format, tystnad om
/// ljudet tar slut, klipps till `total` sekunder och tonas eventuellt ut.
pub fn filter(input: usize, total: f64, fade_out: bool) -> String {
    let mut f = format!(
        "[{input}:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,apad,atrim=end={},asetpts=N/SR/TB",
        secs(total)
    );
    if fade_out {
        let d = FADE_SECS.min(total / 4.0);
        f.push_str(&format!(",afade=t=out:st={}:d={}", secs(total - d), secs(d)));
    }
    f.push_str("[a]");
    f
}

fn secs(s: f64) -> String {
    let t = format!("{s:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Ljudfilens längd i sekunder, enligt ffmpeg (`ffmpeg -i fil` skriver
/// "Duration: hh:mm:ss.cc" på stderr).
pub fn probe_secs(ffmpeg: &Path, file: &Path) -> Option<f64> {
    let out = crate::process::hidden(ffmpeg).args(["-hide_banner", "-nostdin", "-i"]).arg(file).output().ok()?;
    parse_duration(&String::from_utf8_lossy(&out.stderr))
}

fn parse_duration(log: &str) -> Option<f64> {
    let rest = &log[log.find("Duration: ")? + 10..];
    let stamp = rest.split(',').next()?.trim();
    let mut parts = stamp.split(':');
    let (h, m, s) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
    let total = h * 3600.0 + m * 60.0 + s;
    (total > 0.0).then_some(total)
}

/// "3:07" eller "1:02:30".
pub fn clock(secs: f64) -> String {
    let s = secs.round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_from_ffmpeg_log() {
        let log = "Input #0, mp3, from 'låt.mp3':\n  Duration: 00:03:12.34, start: 0.025057, bitrate: 320 kb/s\n";
        assert!((parse_duration(log).unwrap() - 192.34).abs() < 1e-9);
        assert_eq!(parse_duration("  Duration: N/A, bitrate: N/A"), None);
        assert_eq!(parse_duration("inget här"), None);
    }

    #[test]
    fn slides_fit_audio() {
        // 4 bilder, 1 s övergång: 4s + 3 = 60 -> s = 14,25
        assert!((fit_slide_secs(60.0, 4, 1.0) - 14.25).abs() < 1e-9);
        assert_eq!(fit_slide_secs(60.0, 6, 0.0), 10.0);
        // För kort ljud: aldrig under minsta visningstid.
        assert_eq!(fit_slide_secs(2.0, 10, 1.0), MIN_SLIDE_SECS);
    }

    #[test]
    fn filter_chain() {
        assert_eq!(
            filter(3, 20.0, true),
            "[3:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,apad,atrim=end=20,asetpts=N/SR/TB,afade=t=out:st=18:d=2[a]"
        );
        assert!(filter(0, 4.0, true).ends_with("afade=t=out:st=3:d=1[a]"));
        assert!(filter(1, 9.5, false).ends_with("atrim=end=9.5,asetpts=N/SR/TB[a]"));
    }

    #[test]
    fn clock_format() {
        assert_eq!(clock(187.4), "3:07");
        assert_eq!(clock(3750.0), "1:02:30");
    }
}
