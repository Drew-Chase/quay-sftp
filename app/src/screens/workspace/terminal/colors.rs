use gpui_kit::{Hsla, Rgba, rgb};
use quay_terminal::{Ink, Style};
use quay_ui::theme::Colors;

/// The text and background colors of a run. No background means the panel shows through.
pub fn of(style: &Style, colors: &Colors) -> (Hsla, Option<Hsla>) {
    let ink = match style.ink {
        Ink::Default if style.bold => colors.text_1,
        Ink::Default => colors.text_2,
        // Bold text in one of the eight basic colors is drawn in its bright version, as terminals do.
        Ink::Palette(number) if style.bold && number < 8 => palette(number + 8, colors),
        ink => solid(ink, colors),
    };
    let paper = (style.paper != Ink::Default).then(|| solid(style.paper, colors));
    let (ink, paper) = match style.inverse {
        true => (paper.unwrap_or(colors.surface_0), Some(ink)),
        false => (ink, paper),
    };
    let ink = if style.faint { ink.opacity(0.6) } else { ink };
    let paper = if style.selected {
        Some(colors.accent.opacity(0.35))
    } else {
        paper
    };
    (ink, paper)
}

fn solid(ink: Ink, colors: &Colors) -> Hsla {
    match ink {
        Ink::Default => colors.text_2,
        Ink::Palette(number) => palette(number, colors),
        Ink::Rgb(r, g, b) => from_bytes(r, g, b),
    }
}

fn palette(number: u8, colors: &Colors) -> Hsla {
    match number {
        0 => colors.surface_3,
        1 => colors.danger,
        2 => colors.ok,
        3 => colors.warn,
        4 => rgb(0x6aa8ff).into(),
        5 => colors.violet,
        6 => colors.accent,
        7 => colors.text_2,
        8 => colors.text_3,
        9 => rgb(0xff8f87).into(),
        10 => rgb(0x8af0b0).into(),
        11 => rgb(0xffd98a).into(),
        12 => rgb(0x9cc6ff).into(),
        13 => rgb(0xd3b4ff).into(),
        14 => rgb(0x8adfff).into(),
        15 => colors.text_1,
        // A cube of 6 by 6 by 6 colors, then 24 grays.
        16..=231 => {
            let step = |level: u8| if level == 0 { 0 } else { 55 + level * 40 };
            let place = number - 16;
            from_bytes(step(place / 36), step(place / 6 % 6), step(place % 6))
        }
        232..=255 => {
            let gray = 8 + (number - 232) * 10;
            from_bytes(gray, gray, gray)
        }
    }
}

fn from_bytes(r: u8, g: u8, b: u8) -> Hsla {
    let share = |byte: u8| f32::from(byte) / 255.;
    Rgba {
        r: share(r),
        g: share(g),
        b: share(b),
        a: 1.,
    }
    .into()
}
