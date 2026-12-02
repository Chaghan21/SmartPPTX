use serde::{Deserialize, Serialize};

/// Vilken typ av skärm videon ska spelas på. Styr upplösning och H.264-profil
/// så att TV:ns inbyggda mediaspelare klarar filen från USB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Display {
    ModernTv,
    OlderTv,
    Tv4k,
}

pub struct Encoding {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub crf: u32,
    pub profile: &'static str,
    pub level: &'static str,
}

impl Display {
    pub const ALL: [Display; 3] = [Display::ModernTv, Display::OlderTv, Display::Tv4k];

    pub fn title(self) -> &'static str {
        match self {
            Display::ModernTv => "Modern TV",
            Display::OlderTv => "Äldre TV",
            Display::Tv4k => "4K-TV",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Display::ModernTv => "1080p · fungerar på de flesta",
            Display::OlderTv => "720p · max kompatibilitet",
            Display::Tv4k => "2160p · skarpast, större fil",
        }
    }

    pub fn encoding(self) -> Encoding {
        match self {
            Display::ModernTv => Encoding { width: 1920, height: 1080, fps: 30, crf: 20, profile: "high", level: "4.1" },
            Display::OlderTv => Encoding { width: 1280, height: 720, fps: 25, crf: 21, profile: "main", level: "3.1" },
            Display::Tv4k => Encoding { width: 3840, height: 2160, fps: 30, crf: 20, profile: "high", level: "5.1" },
        }
    }
}
