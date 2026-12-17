//! The themes the window's colours are made from: a few colours each, as
//! an editor's theme names them.

use iced::Color;

/// One theme: the few colours every colour of the window is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    /// True when its text is lighter than what it stands on.
    pub dark: bool,
    /// What is behind the panes.
    pub behind: Color,
    /// What text stands on.
    pub pane: Color,
    pub text: Color,
    /// Text beside what is read, as a theme colours a comment.
    pub quiet: Color,
    /// What marks the one thing attended to.
    pub accent: Color,
    pub red: Color,
    pub orange: Color,
    pub yellow: Color,
    pub green: Color,
    pub cyan: Color,
    pub blue: Color,
    pub purple: Color,
}

/// A colour from its six hex digits.
const fn hex(rgb: u32) -> Color {
    Color {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Every theme there is to pick from. The first is the one a window opens
/// with when none is remembered.
pub const THEMES: [Theme; 12] = [
    Theme {
        name: "bedev dark",
        dark: true,
        behind: hex(0x0f1219),
        pane: hex(0x141821),
        text: hex(0xeef2f7),
        quiet: hex(0x9aa6b8),
        accent: hex(0x38bdf8),
        red: hex(0xfb7185),
        orange: hex(0xfb923c),
        yellow: hex(0xf59e0b),
        green: hex(0x34d399),
        cyan: hex(0x22d3ee),
        blue: hex(0x60a5fa),
        purple: hex(0xc084fc),
    },
    Theme {
        name: "bedev light",
        dark: false,
        behind: hex(0xe3e8ef),
        pane: hex(0xf6f8fb),
        text: hex(0x1c2430),
        quiet: hex(0x5b6778),
        accent: hex(0x0284c7),
        red: hex(0xbe123c),
        orange: hex(0xc2410c),
        yellow: hex(0xb45309),
        green: hex(0x059669),
        cyan: hex(0x0891b2),
        blue: hex(0x2563eb),
        purple: hex(0x9333ea),
    },
    Theme {
        name: "Solarized Dark",
        dark: true,
        behind: hex(0x002b36),
        pane: hex(0x002b36),
        text: hex(0x93a1a1),
        quiet: hex(0x657b83),
        accent: hex(0x268bd2),
        red: hex(0xdc322f),
        orange: hex(0xcb4b16),
        yellow: hex(0xb58900),
        green: hex(0x859900),
        cyan: hex(0x2aa198),
        blue: hex(0x268bd2),
        purple: hex(0x6c71c4),
    },
    Theme {
        name: "Solarized Light",
        dark: false,
        behind: hex(0xeee8d5),
        pane: hex(0xfdf6e3),
        text: hex(0x586e75),
        quiet: hex(0x657b83),
        accent: hex(0x268bd2),
        red: hex(0xdc322f),
        orange: hex(0xcb4b16),
        yellow: hex(0xb58900),
        green: hex(0x859900),
        cyan: hex(0x2aa198),
        blue: hex(0x268bd2),
        purple: hex(0x6c71c4),
    },
    Theme {
        name: "Gruvbox Dark",
        dark: true,
        behind: hex(0x1d2021),
        pane: hex(0x282828),
        text: hex(0xebdbb2),
        quiet: hex(0x928374),
        accent: hex(0xfabd2f),
        red: hex(0xfb4934),
        orange: hex(0xfe8019),
        yellow: hex(0xfabd2f),
        green: hex(0xb8bb26),
        cyan: hex(0x8ec07c),
        blue: hex(0x83a598),
        purple: hex(0xd3869b),
    },
    Theme {
        name: "Gruvbox Light",
        dark: false,
        behind: hex(0xebdbb2),
        pane: hex(0xfbf1c7),
        text: hex(0x3c3836),
        quiet: hex(0x7c6f64),
        accent: hex(0xaf3a03),
        red: hex(0x9d0006),
        orange: hex(0xaf3a03),
        yellow: hex(0xb57614),
        green: hex(0x79740e),
        cyan: hex(0x427b58),
        blue: hex(0x076678),
        purple: hex(0x8f3f71),
    },
    Theme {
        name: "Nord",
        dark: true,
        behind: hex(0x2e3440),
        pane: hex(0x2e3440),
        text: hex(0xd8dee9),
        quiet: hex(0x4c566a),
        accent: hex(0x88c0d0),
        red: hex(0xbf616a),
        orange: hex(0xd08770),
        yellow: hex(0xebcb8b),
        green: hex(0xa3be8c),
        cyan: hex(0x8fbcbb),
        blue: hex(0x81a1c1),
        purple: hex(0xb48ead),
    },
    Theme {
        name: "Dracula",
        dark: true,
        behind: hex(0x21222c),
        pane: hex(0x282a36),
        text: hex(0xf8f8f2),
        quiet: hex(0x6272a4),
        accent: hex(0xbd93f9),
        red: hex(0xff5555),
        orange: hex(0xffb86c),
        yellow: hex(0xf1fa8c),
        green: hex(0x50fa7b),
        cyan: hex(0x8be9fd),
        blue: hex(0x8be9fd),
        purple: hex(0xff79c6),
    },
    Theme {
        name: "Catppuccin Mocha",
        dark: true,
        behind: hex(0x11111b),
        pane: hex(0x1e1e2e),
        text: hex(0xcdd6f4),
        quiet: hex(0x7f849c),
        accent: hex(0xcba6f7),
        red: hex(0xf38ba8),
        orange: hex(0xfab387),
        yellow: hex(0xf9e2af),
        green: hex(0xa6e3a1),
        cyan: hex(0x94e2d5),
        blue: hex(0x89b4fa),
        purple: hex(0xf5c2e7),
    },
    Theme {
        name: "Catppuccin Latte",
        dark: false,
        behind: hex(0xdce0e8),
        pane: hex(0xeff1f5),
        text: hex(0x4c4f69),
        quiet: hex(0x6c6f85),
        accent: hex(0x8839ef),
        red: hex(0xd20f39),
        orange: hex(0xfe640b),
        yellow: hex(0xdf8e1d),
        green: hex(0x40a02b),
        cyan: hex(0x179299),
        blue: hex(0x1e66f5),
        purple: hex(0xea76cb),
    },
    Theme {
        name: "Tokyo Night",
        dark: true,
        behind: hex(0x16161e),
        pane: hex(0x1a1b26),
        text: hex(0xc0caf5),
        quiet: hex(0x565f89),
        accent: hex(0x7aa2f7),
        red: hex(0xf7768e),
        orange: hex(0xff9e64),
        yellow: hex(0xe0af68),
        green: hex(0x9ece6a),
        cyan: hex(0x7dcfff),
        blue: hex(0x7aa2f7),
        purple: hex(0xbb9af7),
    },
    Theme {
        name: "One Dark",
        dark: true,
        behind: hex(0x21252b),
        pane: hex(0x282c34),
        text: hex(0xabb2bf),
        quiet: hex(0x5c6370),
        accent: hex(0x61afef),
        red: hex(0xe06c75),
        orange: hex(0xd19a66),
        yellow: hex(0xe5c07b),
        green: hex(0x98c379),
        cyan: hex(0x56b6c2),
        blue: hex(0x61afef),
        purple: hex(0xc678dd),
    },
];

/// Which of the themes goes by this name, if one does.
pub fn named(name: &str) -> Option<usize> {
    THEMES.iter().position(|theme| theme.name == name)
}

/// A colour a share of the way from `from` to `to`, as opaque as `from`.
pub fn mix(from: Color, to: Color, share: f32) -> Color {
    let between = |a: f32, b: f32| a + (b - a) * share;
    Color {
        r: between(from.r, to.r),
        g: between(from.g, to.g),
        b: between(from.b, to.b),
        a: from.a,
    }
}

/// How light a colour is to the eye, from none to one, whatever its cover.
pub fn lightness(colour: Color) -> f32 {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(colour.r) + 0.7152 * linear(colour.g) + 0.0722 * linear(colour.b)
}

/// How far apart two colours are to the eye, from one for none to
/// twenty-one for black on white: the contrast ratio the accessibility
/// guidelines for the web define.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (lightness(a), lightness(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `colour`, or the nearest to it on the way to `toward` that stands
/// `least` apart from `on`.
pub fn readable(colour: Color, toward: Color, on: Color, least: f32) -> Color {
    (0..=10)
        .map(|step| mix(colour, toward, step as f32 / 10.0))
        .find(|mixed| contrast(*mixed, on) >= least)
        .unwrap_or(toward)
}
