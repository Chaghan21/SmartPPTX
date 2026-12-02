use serde::{Deserialize, Serialize};

/// Övergångar mellan bilder. Mappas till ffmpeg:s `xfade`-filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transition {
    None,
    Fade,
    FadeBlack,
    FadeWhite,
    Dissolve,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    SlideLeft,
    SlideRight,
    SmoothLeft,
    SmoothRight,
    CircleOpen,
    CircleClose,
}

/// Hur förhandsvisningen ska rita övergången.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreviewKind {
    Cut,
    Fade,
    FadeThrough { white: bool },
    Wipe { dx: f32, dy: f32 },
    Slide { dx: f32 },
    Circle { open: bool },
}

impl Transition {
    pub const ALL: [Transition; 15] = [
        Transition::None,
        Transition::Fade,
        Transition::FadeBlack,
        Transition::FadeWhite,
        Transition::Dissolve,
        Transition::WipeLeft,
        Transition::WipeRight,
        Transition::WipeUp,
        Transition::WipeDown,
        Transition::SlideLeft,
        Transition::SlideRight,
        Transition::SmoothLeft,
        Transition::SmoothRight,
        Transition::CircleOpen,
        Transition::CircleClose,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Transition::None => "Ingen (hårt klipp)",
            Transition::Fade => "Tona över",
            Transition::FadeBlack => "Tona via svart",
            Transition::FadeWhite => "Tona via vitt",
            Transition::Dissolve => "Upplös",
            Transition::WipeLeft => "Torka åt vänster",
            Transition::WipeRight => "Torka åt höger",
            Transition::WipeUp => "Torka uppåt",
            Transition::WipeDown => "Torka nedåt",
            Transition::SlideLeft => "Skjut åt vänster",
            Transition::SlideRight => "Skjut åt höger",
            Transition::SmoothLeft => "Mjuk åt vänster",
            Transition::SmoothRight => "Mjuk åt höger",
            Transition::CircleOpen => "Cirkel öppnas",
            Transition::CircleClose => "Cirkel stängs",
        }
    }

    /// Namn på ffmpeg `xfade`-övergången, `None` för hårt klipp.
    pub fn xfade_name(self) -> Option<&'static str> {
        Some(match self {
            Transition::None => return None,
            Transition::Fade => "fade",
            Transition::FadeBlack => "fadeblack",
            Transition::FadeWhite => "fadewhite",
            Transition::Dissolve => "dissolve",
            Transition::WipeLeft => "wipeleft",
            Transition::WipeRight => "wiperight",
            Transition::WipeUp => "wipeup",
            Transition::WipeDown => "wipedown",
            Transition::SlideLeft => "slideleft",
            Transition::SlideRight => "slideright",
            Transition::SmoothLeft => "smoothleft",
            Transition::SmoothRight => "smoothright",
            Transition::CircleOpen => "circleopen",
            Transition::CircleClose => "circleclose",
        })
    }

    pub fn preview_kind(self) -> PreviewKind {
        match self {
            Transition::None => PreviewKind::Cut,
            Transition::Fade | Transition::Dissolve => PreviewKind::Fade,
            Transition::FadeBlack => PreviewKind::FadeThrough { white: false },
            Transition::FadeWhite => PreviewKind::FadeThrough { white: true },
            Transition::WipeLeft => PreviewKind::Wipe { dx: -1.0, dy: 0.0 },
            Transition::WipeRight => PreviewKind::Wipe { dx: 1.0, dy: 0.0 },
            Transition::WipeUp => PreviewKind::Wipe { dx: 0.0, dy: -1.0 },
            Transition::WipeDown => PreviewKind::Wipe { dx: 0.0, dy: 1.0 },
            Transition::SlideLeft | Transition::SmoothLeft => PreviewKind::Slide { dx: -1.0 },
            Transition::SlideRight | Transition::SmoothRight => PreviewKind::Slide { dx: 1.0 },
            Transition::CircleOpen => PreviewKind::Circle { open: true },
            Transition::CircleClose => PreviewKind::Circle { open: false },
        }
    }
}
