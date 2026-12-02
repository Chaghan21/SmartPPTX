//! Bygger ffmpeg-kommandot som gör om en lista bilder till en TV-säker MP4.
//!
//! Tidsmodell: varje bild står helt stilla i `slide_secs` sekunder och mellan
//! bilderna går en övergång på `trans_secs` sekunder.
//! Total längd = n * slide + (n - 1) * trans.

use std::ffi::OsString;
use std::path::Path;

use crate::profiles::Encoding;
use crate::transitions::Transition;

pub struct Timing {
    pub slide_secs: f64,
    pub trans_secs: f64,
    pub transition: Transition,
}

impl Timing {
    /// Övergång används bara om den finns, har längd och det finns minst två bilder.
    fn xfade(&self, n: usize) -> Option<&'static str> {
        if n < 2 || self.trans_secs <= 0.0 {
            return None;
        }
        self.transition.xfade_name()
    }

    pub fn total_secs(&self, n: usize) -> f64 {
        let n_f = n as f64;
        match self.xfade(n) {
            Some(_) => n_f * self.slide_secs + (n_f - 1.0) * self.trans_secs,
            None => n_f * self.slide_secs,
        }
    }

    /// Hur länge varje inbild behöver loopas. Bilder i mitten behöver tid för
    /// både in- och utgående övergång.
    fn input_secs(&self, i: usize, n: usize) -> f64 {
        if self.xfade(n).is_none() {
            return self.slide_secs;
        }
        let edges = (i > 0) as u8 + (i + 1 < n) as u8;
        self.slide_secs + edges as f64 * self.trans_secs
    }

    /// Starttid (sekunder) för övergång nummer `i` (1-baserat) i xfade-kedjan.
    fn xfade_offset(&self, i: usize) -> f64 {
        i as f64 * self.slide_secs + (i as f64 - 1.0) * self.trans_secs
    }
}

/// Filtergraf för ffmpeg. Skrivs till fil (`-/filter_complex`) så att även
/// hundratals bilder inte slår i Windows gräns för kommandoradslängd.
pub fn filter_graph(n: usize, enc: &Encoding, timing: &Timing) -> String {
    let (w, h, fps) = (enc.width, enc.height, enc.fps);
    let mut parts = Vec::with_capacity(n * 2 + 1);
    for i in 0..n {
        parts.push(format!(
            "[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease:out_range=tv:out_color_matrix=bt709,\
             pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps={fps},format=yuv420p[s{i}]"
        ));
    }

    match timing.xfade(n) {
        Some(name) => {
            let mut last = "s0".to_string();
            for i in 1..n {
                let out = if i + 1 == n { "v".to_string() } else { format!("x{i}") };
                parts.push(format!(
                    "[{last}][s{i}]xfade=transition={name}:duration={d}:offset={o}[{out}]",
                    d = fmt_secs(timing.trans_secs),
                    o = fmt_secs(timing.xfade_offset(i)),
                ));
                last = out;
            }
        }
        None => {
            let inputs: String = (0..n).map(|i| format!("[s{i}]")).collect();
            parts.push(format!("{inputs}concat=n={n}:v=1:a=0[v]"));
        }
    }
    parts.join(";\n")
}

/// Argument till ffmpeg. `images` bör vara korta relativa namn (ffmpeg körs i arbetsmappen).
pub fn ffmpeg_args(images: &[impl AsRef<Path>], graph_file: &Path, out: &Path, enc: &Encoding, timing: &Timing) -> Vec<OsString> {
    let n = images.len();
    let mut a: Vec<OsString> = Vec::new();
    let mut push = |s: &str| a.push(s.into());
    for s in ["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1", "-nostats"] {
        push(s);
    }
    for (i, img) in images.iter().enumerate() {
        a.extend(["-loop", "1", "-framerate"].map(OsString::from));
        a.push(enc.fps.to_string().into());
        a.push("-t".into());
        a.push(fmt_secs(timing.input_secs(i, n)).into());
        a.push("-i".into());
        a.push(img.as_ref().as_os_str().to_owned());
    }
    a.push("-/filter_complex".into());
    a.push(graph_file.as_os_str().to_owned());
    for s in [
        "-map", "[v]", "-an",
        "-c:v", "libx264", "-preset", "medium",
        "-crf", &enc.crf.to_string(),
        "-profile:v", enc.profile, "-level:v", enc.level,
        "-pix_fmt", "yuv420p",
        // Begränsat (TV-)omfång + BT.709: det som TV-apparater förväntar sig.
        "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
        "-r", &enc.fps.to_string(),
        "-movflags", "+faststart",
    ] {
        a.push(s.into());
    }
    a.push(out.as_os_str().to_owned());
    a
}

fn fmt_secs(s: f64) -> String {
    let t = format!("{s:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Display;

    fn timing(t: Transition) -> Timing {
        Timing { slide_secs: 2.0, trans_secs: 1.0, transition: t }
    }

    #[test]
    fn durations() {
        assert_eq!(timing(Transition::Fade).total_secs(4), 11.0);
        assert_eq!(timing(Transition::None).total_secs(4), 8.0);
        assert_eq!(timing(Transition::Fade).total_secs(1), 2.0);
    }

    #[test]
    fn input_lengths_cover_transitions() {
        let t = timing(Transition::Fade);
        assert_eq!(t.input_secs(0, 4), 3.0);
        assert_eq!(t.input_secs(1, 4), 4.0);
        assert_eq!(t.input_secs(3, 4), 3.0);
    }

    #[test]
    fn xfade_offsets_fit_inside_previous_stream() {
        // Varje övergång måste sluta senast när den hittills byggda strömmen tar slut.
        let t = timing(Transition::Fade);
        let n = 6;
        let mut len = t.input_secs(0, n);
        for i in 1..n {
            let off = t.xfade_offset(i);
            assert!(off + t.trans_secs <= len + 1e-9, "övergång {i} går utanför");
            assert!((len - off - t.trans_secs).abs() < 1e-9, "övergång {i} lämnar glapp");
            len = off + t.input_secs(i, n);
        }
        assert!((len - t.total_secs(n)).abs() < 1e-9);
    }

    #[test]
    fn graph_shapes() {
        let enc = Display::ModernTv.encoding();
        let g = filter_graph(3, &enc, &timing(Transition::Fade));
        assert!(g.contains("[s0][s1]xfade=transition=fade:duration=1:offset=2[x1]"));
        assert!(g.contains("[x1][s2]xfade=transition=fade:duration=1:offset=5[v]"));
        let g = filter_graph(3, &enc, &timing(Transition::None));
        assert!(g.ends_with("[s0][s1][s2]concat=n=3:v=1:a=0[v]"));
        let g = filter_graph(1, &enc, &timing(Transition::Fade));
        assert!(g.ends_with("[s0]concat=n=1:v=1:a=0[v]"));
    }

    #[test]
    fn secs_format() {
        assert_eq!(fmt_secs(2.0), "2");
        assert_eq!(fmt_secs(1.25), "1.25");
        assert_eq!(fmt_secs(0.1 + 0.2), "0.3");
    }
}
