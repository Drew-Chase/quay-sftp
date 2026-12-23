use std::sync::LazyLock;

use gpui_kit::{Hsla, Rgba};
use serde::Deserialize;

const EMBEDDED: &str = include_str!("../../../../.design/tokens.json");

#[derive(Deserialize)]
struct File {
    color: Plain,
    oklch: Bright,
    font: Font,
}

#[derive(Deserialize)]
struct Plain {
    background: Hsla,
    surface_0: Hsla,
    surface_1: Hsla,
    surface_2: Hsla,
    surface_3: Hsla,
    text_1: Hsla,
    text_2: Hsla,
    text_3: Hsla,
    text_4: Hsla,
    line: Hsla,
    line_strong: Hsla,
    accent_ink: Hsla,
}

#[derive(Deserialize)]
struct Bright {
    accent: [f32; 3],
    ok: [f32; 3],
    warn: [f32; 3],
    danger: [f32; 3],
    violet: [f32; 3],
}

#[derive(Deserialize)]
struct Font {
    code_size: f32,
}

/// The colors of the design, named after their job. Higher surfaces are closer to the reader and
/// higher text numbers are quieter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub background: Hsla,
    pub surface_0: Hsla,
    pub surface_1: Hsla,
    pub surface_2: Hsla,
    pub surface_3: Hsla,
    pub text_1: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub text_4: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub accent_ink: Hsla,
    pub ok: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub violet: Hsla,
}

pub struct Tokens {
    pub colors: Colors,
    pub code_size: f32,
}

impl Tokens {
    pub fn embedded() -> &'static Self {
        static TOKENS: LazyLock<Tokens> =
            LazyLock::new(|| Tokens::parse(EMBEDDED).expect("the embedded tokens.json is valid"));
        &TOKENS
    }

    fn parse(json: &str) -> Result<Self, serde_json::Error> {
        let File { color, oklch, font } = serde_json::from_str(json)?;
        let bright = |[lightness, chroma, hue]: [f32; 3]| self::oklch(lightness, chroma, hue);
        let accent = bright(oklch.accent);
        Ok(Self {
            colors: Colors {
                background: color.background,
                surface_0: color.surface_0,
                surface_1: color.surface_1,
                surface_2: color.surface_2,
                surface_3: color.surface_3,
                text_1: color.text_1,
                text_2: color.text_2,
                text_3: color.text_3,
                text_4: color.text_4,
                line: color.line,
                line_strong: color.line_strong,
                accent,
                accent_soft: accent.opacity(0.16),
                accent_ink: color.accent_ink,
                ok: bright(oklch.ok),
                warn: bright(oklch.warn),
                danger: bright(oklch.danger),
                violet: bright(oklch.violet),
            },
            code_size: font.code_size,
        })
    }
}

/// Converts an OKLCH color as CSS writes it, with the hue in degrees.
pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Hsla {
    let (sine, cosine) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cosine, chroma * sine);
    let long = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let medium = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let short = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let linear = [
        4.076_741_7 * long - 3.307_711_6 * medium + 0.230_969_94 * short,
        -1.268_438 * long + 2.609_757_4 * medium - 0.341_319_4 * short,
        -0.004_196_086_3 * long - 0.703_418_6 * medium + 1.707_614_7 * short,
    ];
    let [r, g, b] = linear.map(|channel| match channel.clamp(0., 1.) {
        dark if dark <= 0.003_130_8 => dark * 12.92,
        channel => 1.055 * channel.powf(1. / 2.4) - 0.055,
    });
    Rgba { r, g, b, a: 1. }.into()
}

#[cfg(test)]
#[path = "../../tests/theme/tokens.rs"]
mod tests;
