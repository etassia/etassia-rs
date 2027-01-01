//! Text measurement, ported from `lib/etassia/text_measurement.rb` and its
//! helpers. Pure Rust, no font file read at runtime: width is the sum of
//! per-glyph advances (per-mille em) from tables generated out of the Ruby
//! ones by `scripts/generate_text_tables.rb` (see `tables.rs`).
//!
//! Results are bit-identical `f64`s to the Ruby implementation; the
//! `text_parity` test checks this against a Ruby-produced fixture.
//!
//! # Public API
//!
//! * [`measure`]`(text, font_size, face)` -> [`Measure`]: mirrors
//!   `TextMeasurement.measure` (`Face::Arial`) and `.measure_in` for every
//!   supported face (regular, bold, italic and bold italic for Arial,
//!   Trebuchet, DejaVu and Times).
//! * [`measure_kerning`] - `measure` with explicit kerning override.
//! * [`measure_monospace`] - `TextMeasurement.measure(.., monospace: true)`.
//! * [`measure_with`] - `measure` with optional width/height overrides.
//! * [`width`] - shorthand for `measure(..).width`.
//! * [`reserved_text_width`] - `Renderer::Base#reserved_text_width`
//!   (measured width x [`SUBSTITUTE_FONT_HEADROOM`]).
//! * [`kerning_adjustment`] - `TextMeasurement.kerning_adjustment`.
//! * [`trebuchet_kerning_adjustment`] - `TrebuchetKerning.adjustment`.
//! * [`advance_of`]: per-mille advance of one codepoint in a table face
//!   (`TrebuchetAdvances::TABLE` / `TimesAdvances::TABLE` / Arial lookups).
//! * [`timeline`]: `Layout::TimelineText` (wrap, width, heights).
//!
//! Rules (same as Ruby): the text is one line (tab/LF/CR count as a space);
//! zero-width categories (Mn, Me, Cf, Cc) are 0; CJK/unknown 1.0 em; emoji
//! (and pictograph + U+FE0F) 1.5 em; four Arabic ligature OUTLIERS; a
//! codepoint missing from a face falls back to the Arial table.

pub mod tables;
pub mod timeline;

/// Text height as a ratio of font size.
pub const HEIGHT_RATIO: f64 = 1.0;
/// Headroom `reserved_text_width` adds for a substituted font.
pub const SUBSTITUTE_FONT_HEADROOM: f64 = 1.2;

const DEFAULT_ADVANCE: i64 = 1000;
const EMOJI_ADVANCE: i64 = 1500;
const MONOSPACE_ADVANCE: i64 = 600;
const UNITS_PER_EM: f64 = 2048.0;

/// The faces a caller can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Arial,
    ArialBold,
    ArialItalic,
    ArialBoldItalic,
    Trebuchet,
    TrebuchetBold,
    TrebuchetItalic,
    TrebuchetBoldItalic,
    DejaVu,
    DejaVuBold,
    DejaVuItalic,
    DejaVuBoldItalic,
    Times,
    TimesBold,
    TimesItalic,
    TimesBoldItalic,
}

fn is_dejavu(face: Face) -> bool {
    matches!(
        face,
        Face::DejaVu | Face::DejaVuBold | Face::DejaVuItalic | Face::DejaVuBoldItalic
    )
}

/// Measured text box, in the unit of `font_size`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub width: f64,
    pub height: f64,
}

fn lookup<V: Copy>(table: &[(u32, V)], code: u32) -> Option<V> {
    table
        .binary_search_by_key(&code, |&(c, _)| c)
        .ok()
        .map(|i| table[i].1)
}

fn in_ranges(ranges: &[(u32, u32)], code: u32) -> bool {
    ranges
        .binary_search_by(|&(lo, hi)| {
            if code < lo {
                std::cmp::Ordering::Greater
            } else if code > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn is_emoji(c: char) -> bool {
    in_ranges(tables::EMOJI, c as u32)
}

fn space_advance() -> i64 {
    i64::from(lookup(tables::ARIAL, 0x20).expect("arial has space"))
}

fn face_advance(face: Face, code: u32) -> Option<f64> {
    let own = match face {
        Face::Arial => lookup(tables::ARIAL, code).map(f64::from),
        Face::ArialBold => lookup(tables::ARIAL_BOLD, code).map(f64::from),
        Face::ArialItalic => lookup(tables::ARIAL_ITALIC, code).map(f64::from),
        Face::ArialBoldItalic => lookup(tables::ARIAL_BOLD_ITALIC, code).map(f64::from),
        Face::Trebuchet => lookup(tables::TREBUCHET, code).map(f64::from),
        Face::TrebuchetBold => lookup(tables::TREBUCHET_BOLD, code).map(f64::from),
        Face::TrebuchetItalic => lookup(tables::TREBUCHET_ITALIC, code).map(f64::from),
        Face::TrebuchetBoldItalic => lookup(tables::TREBUCHET_BOLD_ITALIC, code).map(f64::from),
        Face::DejaVu => lookup(tables::DEJAVU, code),
        Face::DejaVuBold => lookup(tables::DEJAVU_BOLD, code),
        Face::DejaVuItalic => lookup(tables::DEJAVU_ITALIC, code),
        Face::DejaVuBoldItalic => lookup(tables::DEJAVU_BOLD_ITALIC, code),
        Face::Times => lookup(tables::TIMES, code).map(f64::from),
        Face::TimesBold => lookup(tables::TIMES_BOLD, code).map(f64::from),
        Face::TimesItalic => lookup(tables::TIMES_ITALIC, code).map(f64::from),
        Face::TimesBoldItalic => lookup(tables::TIMES_BOLD_ITALIC, code).map(f64::from),
    };
    own.or_else(|| lookup(tables::ARIAL, code).map(f64::from))
}

fn face_kerning(face: Face) -> &'static [(u32, i32)] {
    match face {
        Face::Arial => tables::ARIAL_KERNING,
        Face::ArialBold => tables::ARIAL_BOLD_KERNING,
        Face::ArialItalic => tables::ARIAL_ITALIC_KERNING,
        Face::ArialBoldItalic => tables::ARIAL_BOLD_ITALIC_KERNING,
        Face::Trebuchet => tables::TREBUCHET_KERNING,
        Face::TrebuchetBold => tables::TREBUCHET_BOLD_KERNING,
        Face::TrebuchetItalic => tables::TREBUCHET_ITALIC_KERNING,
        Face::TrebuchetBoldItalic => tables::TREBUCHET_BOLD_ITALIC_KERNING,
        Face::DejaVu => tables::DEJAVU_KERNING,
        Face::DejaVuBold => tables::DEJAVU_BOLD_KERNING,
        Face::DejaVuItalic => tables::DEJAVU_ITALIC_KERNING,
        Face::DejaVuBoldItalic => tables::DEJAVU_BOLD_ITALIC_KERNING,
        Face::Times => tables::TIMES_KERNING,
        Face::TimesBold => tables::TIMES_BOLD_KERNING,
        Face::TimesItalic => tables::TIMES_ITALIC_KERNING,
        Face::TimesBoldItalic => tables::TIMES_BOLD_ITALIC_KERNING,
    }
}

/// Per-mille advance of `code` in `face` (Arial fallback), `None` when no
/// table has it. Mirrors `FACE_TABLES[face][code] || ArialAdvances::TABLE[code]`.
pub fn advance_of(face: Face, code: u32) -> Option<f64> {
    face_advance(face, code)
}

/// Per-mille advance of `code` in Times New Roman, `None` when absent.
pub fn times_advance_of(code: u32) -> Option<i64> {
    lookup(tables::TIMES, code).map(i64::from)
}

/// Trebuchet table lookup only (no Arial fallback):
/// `TrebuchetAdvances::TABLE[code]`.
pub fn trebuchet_advance_of(code: u32) -> Option<i64> {
    lookup(tables::TREBUCHET, code).map(i64::from)
}

fn table_advance(table: f64, monospace: bool) -> f64 {
    if monospace && table > 0.0 {
        MONOSPACE_ADVANCE as f64
    } else {
        table
    }
}

fn whitespace_advance(monospace: bool) -> f64 {
    if monospace {
        MONOSPACE_ADVANCE as f64
    } else {
        space_advance() as f64
    }
}

fn advance(c: char, monospace: bool, face: Face) -> f64 {
    let code = c as u32;
    if matches!(c, '\t' | '\n' | '\r') {
        return whitespace_advance(monospace);
    }
    if in_ranges(tables::ZERO_WIDTH, code) {
        return 0.0;
    }
    if let Some(table) = face_advance(face, code) {
        return table_advance(table, monospace);
    }
    if let Some(o) = lookup(tables::OUTLIERS, code) {
        return o as f64;
    }
    if is_emoji(c) {
        return EMOJI_ADVANCE as f64;
    }
    if monospace {
        MONOSPACE_ADVANCE as f64
    } else {
        DEFAULT_ADVANCE as f64
    }
}

fn ascii_advance(code: u8, monospace: bool, face: Face) -> f64 {
    if matches!(code, 9 | 10 | 13) {
        return whitespace_advance(monospace);
    }
    if code < 32 || code == 127 {
        return 0.0;
    }
    table_advance(
        face_advance(face, u32::from(code)).expect("ascii glyph in table"),
        monospace,
    )
}

fn total_advance(text: &str, monospace: bool, face: Face) -> f64 {
    if text.is_ascii() {
        // fold from +0.0: the Iterator::sum for f64 starts at -0.0, and an
        // empty text must read as Ruby's Integer 0, not -0.0.
        return text
            .bytes()
            .map(|b| ascii_advance(b, monospace, face))
            .fold(0.0, |a, b| a + b);
    }
    let mut total = 0.0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // pictograph + U+FE0F is one 2-char cluster at emoji width.
        if is_emoji(c) && chars.peek() == Some(&'\u{FE0F}') {
            chars.next();
            total += EMOJI_ADVANCE as f64;
        } else {
            total += advance(c, monospace, face);
        }
    }
    total
}

fn kerning_enabled(face: Face, monospace: bool, override_value: Option<bool>) -> bool {
    if monospace {
        return false;
    }
    match override_value {
        Some(value) => value,
        None => !is_dejavu(face),
    }
}

/// Signed kerning adjustment units for `text` in `face`.
pub fn kerning_units(text: &str, face: Face) -> i64 {
    let table = face_kerning(face);
    let chars: Vec<char> = text.chars().collect();
    let mut codes: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_emoji(c) && chars.get(i + 1) == Some(&'\u{FE0F}') {
            codes.push(0xFFFD);
            i += 2;
            continue;
        }
        if matches!(c, '\t' | '\n' | '\r') {
            codes.push(0x20);
        } else if !in_ranges(tables::ZERO_WIDTH, c as u32) {
            codes.push(c as u32);
        }
        i += 1;
    }
    let mut units: i64 = 0;
    for w in codes.windows(2) {
        let key = (w[0] << 16) | w[1];
        if let Some(v) = lookup(table, key) {
            units += i64::from(v);
        }
    }
    units
}

/// `TextMeasurement.kerning_adjustment`.
pub fn kerning_adjustment(text: &str, face: Face, font_size: f64) -> f64 {
    let units = kerning_units(text, face);
    units as f64 * font_size / UNITS_PER_EM
}

fn calculate_width(text: &str, font_size: f64, monospace: bool, face: Face) -> f64 {
    calculate_width_kerning(text, font_size, monospace, face, None)
}

fn calculate_width_kerning(
    text: &str,
    font_size: f64,
    monospace: bool,
    face: Face,
    kerning: Option<bool>,
) -> f64 {
    let base = total_advance(text, monospace, face) * font_size / 1000.0;
    if !kerning_enabled(face, monospace, kerning) {
        return base;
    }
    let units = kerning_units(text, face);
    if units == 0 {
        base
    } else {
        base + units as f64 * font_size / UNITS_PER_EM
    }
}

/// Measures `text` (one line) at `font_size` in `face`.
pub fn measure(text: &str, font_size: f64, face: Face) -> Measure {
    Measure {
        width: calculate_width(text, font_size, false, face),
        height: font_size * HEIGHT_RATIO,
    }
}

/// `TextMeasurement.measure_in(face, text, font_size:, kerning:)`.
pub fn measure_kerning(text: &str, font_size: f64, face: Face, kerning: bool) -> Measure {
    Measure {
        width: calculate_width_kerning(text, font_size, false, face, Some(kerning)),
        height: font_size * HEIGHT_RATIO,
    }
}

/// `TextMeasurement.measure(.., monospace: true)` (Arial table, monospace
/// advances).
pub fn measure_monospace(text: &str, font_size: f64) -> Measure {
    Measure {
        width: calculate_width(text, font_size, true, Face::Arial),
        height: font_size * HEIGHT_RATIO,
    }
}

/// `TextMeasurement.measure_mono`: the `monospace` family PlantUML's JAR
/// resolves to, DejaVu Sans Mono - every non-zero-width cluster advances
/// 1233/2048 em, a combining mark or control character advances nothing.
pub fn measure_mono(text: &str, font_size: f64) -> Measure {
    let chars: Vec<char> = text.chars().collect();
    let mut cells = 0.0f64;
    let mut i = 0;
    while i < chars.len() {
        if is_emoji(chars[i]) && chars.get(i + 1) == Some(&'\u{FE0F}') {
            // pictograph + U+FE0F is one cluster.
            cells += 1.0;
            i += 2;
        } else {
            if !in_ranges(tables::ZERO_WIDTH, chars[i] as u32) {
                cells += 1.0;
            }
            i += 1;
        }
    }
    Measure {
        width: cells * (1233.0 * 1000.0 / UNITS_PER_EM) * font_size / 1000.0,
        height: font_size * HEIGHT_RATIO,
    }
}

/// `TextMeasurement.measure` with optional overrides and monospace flag.
pub fn measure_with(
    text: &str,
    font_size: f64,
    width: Option<f64>,
    height: Option<f64>,
    monospace: bool,
) -> Measure {
    Measure {
        width: width.unwrap_or_else(|| calculate_width(text, font_size, monospace, Face::Arial)),
        height: height.unwrap_or(font_size * HEIGHT_RATIO),
    }
}

/// Width of `text` in `face` (`measure(..).width`).
pub fn width(text: &str, font_size: f64, face: Face) -> f64 {
    calculate_width(text, font_size, false, face)
}

/// `Renderer::Base#reserved_text_width`: Arial width with headroom for a
/// substituted font. Not a bound.
pub fn reserved_text_width(text: &str, font_size: f64) -> f64 {
    width(text, font_size, Face::Arial) * SUBSTITUTE_FONT_HEADROOM
}

/// `TextMeasurement::TrebuchetKerning.adjustment`.
pub fn trebuchet_kerning_adjustment(text: &str, font_size: f64) -> f64 {
    let chars: Vec<char> = text.chars().collect();
    let mut units: i64 = 0;
    for w in chars.windows(2) {
        let key = ((w[0] as u32) << 16) | (w[1] as u32);
        if let Some(v) = lookup(tables::TREBUCHET_KERNING, key) {
            units += i64::from(v);
        }
    }
    units as f64 * font_size / UNITS_PER_EM
}
