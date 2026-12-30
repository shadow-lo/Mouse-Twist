//! Themes. Each one is a small TOML file that can be shared.

use std::fmt;
use std::ops::RangeInclusive;

use serde::de::Error;
use serde::{Deserialize, Deserializer};
use toml_edit::{Array, DocumentMut, Value, table};

use crate::config::{Named, read_toml};
use crate::edit::replace;
use crate::geometry::Wheel;

/// File name without extension, and the text.
pub const BUILT_IN: &[(&str, &str)] = &[
    (DEFAULT, include_str!("../../../themes/twist.toml")),
    ("onyx", include_str!("../../../themes/onyx.toml")),
    ("glass", include_str!("../../../themes/glass.toml")),
];
pub const DEFAULT: &str = "twist";

pub const MAX_NAME: usize = 24;
pub const MAX_COLORS: usize = 6;
pub const TWIST: RangeInclusive<f32> = -45.0..=45.0;
pub const GAP: RangeInclusive<f32> = 0.0..=12.0;
pub const CORNER: RangeInclusive<f32> = 0.0..=20.0;
pub const HUB: RangeInclusive<f32> = 50.0..=77.0;
pub const FONT_SIZE: RangeInclusive<f32> = 10.0..=16.0;
pub const WEIGHT: RangeInclusive<u32> = 300..=900;
pub const HOVER_SCALE: RangeInclusive<f32> = 1.0..=1.1;
pub const OPEN_MS: RangeInclusive<u32> = 0..=400;
pub const HOVER_MS: RangeInclusive<u32> = 0..=300;

/// Written as `#RRGGBB` or `#RRGGBBAA`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: u32,
    pub alpha: u8,
}

impl Color {
    pub const fn solid(rgb: u32) -> Self {
        Self { rgb, alpha: 255 }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let alpha = f32::from(self.alpha) + (f32::from(other.alpha) - f32::from(self.alpha)) * t;
        Self { rgb: mix(self.rgb, other.rgb, t), alpha: alpha.round() as u8 }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{:06X}", self.rgb)?;
        if self.alpha == 255 { Ok(()) } else { write!(f, "{:02X}", self.alpha) }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let text = String::deserialize(source)?;
        let digits = text.strip_prefix('#').filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let number = |digits: &str| u32::from_str_radix(digits, 16).map_err(D::Error::custom);
        match digits {
            Some(digits) if digits.len() == 6 => Ok(Self::solid(number(digits)?)),
            Some(digits) if digits.len() == 8 => {
                let all = number(digits)?;
                Ok(Self { rgb: all >> 8, alpha: all as u8 })
            }
            _ => Err(D::Error::custom(format!("\"{text}\" renk değil; \"#RRGGBB\" veya \"#RRGGBBAA\" yaz"))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub font: Font,
    pub colors: Colors,
    #[serde(default)]
    pub effects: Effects,
    #[serde(default)]
    pub animation: Animation,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Shape {
    /// Degrees by which the blades turn.
    pub twist: f32,
    pub gap: f32,
    pub corner: f32,
    /// Radius of the middle.
    pub hub: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Self { twist: 0.0, gap: 4.0, corner: 0.0, hub: 70.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Font {
    pub family: String,
    pub size: f32,
    pub weight: u32,
}

impl Default for Font {
    fn default() -> Self {
        Self { family: "Segoe UI".into(), size: 13.0, weight: 600 }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    /// Runs through the list and back around the wheel.
    pub slices: Vec<Color>,
    /// Colours of the two edges of a slice.
    pub shade: Option<Color>,
    pub glow: Option<Color>,
    pub line: Option<Color>,
    pub text: Color,
    /// Like the text if missing; the same for the other two below.
    pub icon: Option<Color>,
    pub hub: Color,
    pub hub_text: Color,
    pub hub_detail: Option<Color>,
    pub hover: Color,
    pub hover_text: Color,
    pub hover_icon: Option<Color>,
    /// Outline drawn inside the selected slice.
    pub hover_frame: Option<Color>,
    pub shadow: Option<Color>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shadow {
    #[default]
    None,
    Soft,
    Hard,
}

impl Named for Shadow {
    const ALL: &[(Self, &str, &str)] =
        &[(Self::None, "none", "Yok"), (Self::Soft, "soft", "Yumuşak"), (Self::Hard, "hard", "Sert")];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rim {
    #[default]
    None,
    Ticks,
}

impl Named for Rim {
    const ALL: &[(Self, &str, &str)] = &[(Self::None, "none", "Yok"), (Self::Ticks, "ticks", "Ölçek çizgileri")];
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Effects {
    pub shadow: Shadow,
    pub rim: Rim,
    /// Blurs what is behind translucent slices.
    pub blur: bool,
    pub hover_scale: f32,
}

impl Default for Effects {
    fn default() -> Self {
        Self { shadow: Shadow::None, rim: Rim::None, blur: false, hover_scale: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Opening {
    None,
    Fade,
    #[default]
    Pop,
    /// The slices turn into place like the blades of a camera.
    Spin,
}

impl Named for Opening {
    const ALL: &[(Self, &str, &str)] = &[
        (Self::None, "none", "Yok"),
        (Self::Fade, "fade", "Belirme"),
        (Self::Pop, "pop", "Büyüme"),
        (Self::Spin, "spin", "Dönme"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Animation {
    pub open: Opening,
    pub open_ms: u32,
    pub hover_ms: u32,
}

impl Default for Animation {
    fn default() -> Self {
        Self { open: Opening::Pop, open_ms: 130, hover_ms: 80 }
    }
}

impl Theme {
    pub fn parse(text: &str) -> Result<Self, String> {
        let theme: Self = read_toml(text)?;
        theme.check()?;
        Ok(theme)
    }

    pub fn built_in(id: &str) -> Option<Self> {
        let (_, text) = BUILT_IN.iter().find(|(name, _)| name.eq_ignore_ascii_case(id))?;
        Self::parse(text).ok()
    }

    pub fn wheel(&self, count: usize) -> Wheel {
        Wheel { count, twist: self.shape.twist, gap: self.shape.gap, corner: self.shape.corner }
    }

    /// Colour of one of `count` slices.
    pub fn slice_color(&self, index: usize, count: usize) -> Color {
        let colors = &self.colors.slices;
        let there_and_back = 1.0 - (2.0 * index as f32 / count as f32 - 1.0).abs();
        let position = there_and_back * (colors.len() - 1) as f32;
        let first = position as usize;
        colors[first].mix(colors[(first + 1).min(colors.len() - 1)], position.fract())
    }

    /// Two colours that stand for the theme in a list.
    pub fn swatch(&self) -> [u32; 2] {
        // Translucent colours are shown as on a light blue surface.
        let shown = |color: Color| mix(0x4FB0C4, color.rgb, f32::from(color.alpha) / 255.0);
        let colors = &self.colors;
        let second = if colors.slices.len() > 1 { colors.slices[colors.slices.len() - 1] } else { colors.hover };
        [shown(colors.slices[0]), shown(second)]
    }

    pub fn check(&self) -> Result<(), String> {
        fn range<T: PartialOrd + fmt::Display>(key: &str, value: T, range: RangeInclusive<T>) -> Result<(), String> {
            if range.contains(&value) {
                return Ok(());
            }
            Err(format!("{key} {} ile {} arasında olmalı", range.start(), range.end()))
        }
        let length = self.name.trim().chars().count();
        if length == 0 || length > MAX_NAME {
            return Err(format!("name 1-{MAX_NAME} karakter olmalı"));
        }
        if self.colors.slices.is_empty() || self.colors.slices.len() > MAX_COLORS {
            return Err(format!("slices 1-{MAX_COLORS} renk olmalı"));
        }
        if self.font.family.trim().is_empty() {
            return Err("family boş olamaz".into());
        }
        range("twist", self.shape.twist, TWIST)?;
        range("gap", self.shape.gap, GAP)?;
        range("corner", self.shape.corner, CORNER)?;
        range("hub", self.shape.hub, HUB)?;
        range("size", self.font.size, FONT_SIZE)?;
        range("weight", self.font.weight, WEIGHT)?;
        range("hover_scale", self.effects.hover_scale, HOVER_SCALE)?;
        range("open_ms", self.animation.open_ms, OPEN_MS)?;
        range("hover_ms", self.animation.hover_ms, HOVER_MS)
    }

    /// Changes the text of a theme file to this theme and keeps its comments.
    pub fn write_into(&self, text: &str) -> Result<String, String> {
        let windows_lines = text.contains("\r\n");
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let mut document: DocumentMut =
            text.parse().map_err(|error: toml_edit::TomlError| error.message().to_string())?;
        let color = |color: Color| Some(Value::from(color.to_string()));
        let (shape, font, colors, effects) = (&self.shape, &self.font, &self.colors, &self.effects);
        let slices = colors.slices.iter().map(|color| Value::from(color.to_string())).collect::<Array>();
        let values = [
            ("", "name", Some(self.name.trim().into())),
            ("shape", "twist", Some(number(shape.twist))),
            ("shape", "gap", Some(number(shape.gap))),
            ("shape", "corner", Some(number(shape.corner))),
            ("shape", "hub", Some(number(shape.hub))),
            ("font", "family", Some(font.family.trim().into())),
            ("font", "size", Some(number(font.size))),
            ("font", "weight", Some(i64::from(font.weight).into())),
            ("colors", "slices", Some(slices.into())),
            ("colors", "shade", colors.shade.and_then(color)),
            ("colors", "glow", colors.glow.and_then(color)),
            ("colors", "line", colors.line.and_then(color)),
            ("colors", "text", color(colors.text)),
            ("colors", "icon", colors.icon.and_then(color)),
            ("colors", "hub", color(colors.hub)),
            ("colors", "hub_text", color(colors.hub_text)),
            ("colors", "hub_detail", colors.hub_detail.and_then(color)),
            ("colors", "hover", color(colors.hover)),
            ("colors", "hover_text", color(colors.hover_text)),
            ("colors", "hover_icon", colors.hover_icon.and_then(color)),
            ("colors", "hover_frame", colors.hover_frame.and_then(color)),
            ("colors", "shadow", colors.shadow.and_then(color)),
            ("effects", "shadow", Some(effects.shadow.name().into())),
            ("effects", "rim", Some(effects.rim.name().into())),
            ("effects", "blur", Some(effects.blur.into())),
            ("effects", "hover_scale", Some(number(effects.hover_scale))),
            ("animation", "open", Some(self.animation.open.name().into())),
            ("animation", "open_ms", Some(i64::from(self.animation.open_ms).into())),
            ("animation", "hover_ms", Some(i64::from(self.animation.hover_ms).into())),
        ];
        for (section, key, value) in values {
            let target = if section.is_empty() {
                document.as_table_mut()
            } else {
                let section = document.entry(section).or_insert_with(table);
                section.as_table_like_mut().ok_or("bölümler tablo olmalı")?
            };
            match value {
                Some(value) => replace(target, key, value),
                None => {
                    target.remove(key);
                }
            }
        }
        let text = document.to_string();
        Self::parse(&text)?;
        Ok(if windows_lines { text.replace('\n', "\r\n") } else { text })
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::built_in(DEFAULT).expect("the built-in theme is valid")
    }
}

/// Without the noise of a 32-bit number, and without ".0".
fn number(value: f32) -> Value {
    let value = (f64::from(value) * 100.0).round() / 100.0;
    if value.fract() == 0.0 { (value as i64).into() } else { value.into() }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let (from, to) = ((a >> shift & 0xFF) as f32, (b >> shift & 0xFF) as f32);
        out | ((from + (to - from) * t).round() as u32) << shift
    })
}

/// True if a theme file may have this name. It becomes part of a path, so it
/// must not lead anywhere else.
pub fn is_id(id: &str) -> bool {
    let forbidden = |c: char| c.is_control() || "\\/:*?\"<>|".contains(c);
    let edge = |c: char| c == '.' || c.is_whitespace();
    (1..=60).contains(&id.chars().count()) && !id.contains(forbidden) && !id.starts_with(edge) && !id.ends_with(edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "name = \"A\"\n[colors]\nslices = [\"#102030\"]\ntext = \"#fff000\"\nhub = \"#00000080\"\n\
                         hub_text = \"#FFFFFF\"\nhover = \"#FFFFFF\"\nhover_text = \"#000000\"\n";

    #[test]
    fn built_in_themes_are_valid() {
        let names: Vec<_> = BUILT_IN.iter().map(|(id, text)| (*id, Theme::parse(text).unwrap().name)).collect();
        for (id, name) in &names {
            assert_eq!(*id, name.to_lowercase());
            assert!(is_id(id));
        }
        assert_eq!(names.len(), 3);
        assert_eq!(Theme::built_in("ONYX").unwrap().name, "Onyx");
        assert_eq!(Theme::built_in("yok"), None);
        // The black theme is black everywhere.
        let onyx = Theme::built_in("onyx").unwrap().colors;
        assert!(onyx.slices.iter().chain([&onyx.hub, &onyx.hover]).all(|color| *color == Color::solid(0)));
    }

    #[test]
    fn text_is_readable_in_built_in_themes() {
        let light = |rgb: u32| {
            let part = |shift: u32| {
                let value = (rgb >> shift & 0xFF) as f32 / 255.0;
                if value <= 0.04 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let contrast = |text: Color, on: Color, behind: u32| {
            let (a, b) = (light(text.rgb), light(mix(behind, on.rgb, f32::from(on.alpha) / 255.0)));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for (id, _) in BUILT_IN {
            let theme = Theme::built_in(id).unwrap();
            let colors = &theme.colors;
            for behind in [0x000000, 0xFFFFFF] {
                for slice in &colors.slices {
                    // Bold white on orange is the weakest pair.
                    assert!(contrast(colors.text, *slice, behind) > 3.5, "{id}");
                }
                assert!(contrast(colors.hub_text, colors.hub, behind) > 4.5, "{id}");
                assert!(contrast(colors.hub_detail.unwrap(), colors.hub, behind) > 4.5, "{id}");
                assert!(contrast(colors.hover_text, colors.hover, behind) > 4.5, "{id}");
            }
        }
    }

    #[test]
    fn missing_parts_have_plain_values() {
        let theme = Theme::parse(SMALL).unwrap();
        assert_eq!(theme.colors.hub, Color { rgb: 0, alpha: 0x80 });
        assert_eq!(theme.colors.icon, None);
        assert_eq!(theme.effects.shadow, Shadow::None);
        assert_eq!(theme.animation, Animation::default());
    }

    #[test]
    fn mistakes_are_explained() {
        for (old, new, expected) in [
            ("#102030", "red", "Satır 3: \"red\" renk değil"),
            ("#102030", "#12345", "renk değil"),
            ("\"#102030\"", "", "slices 1-6"),
            ("name = \"A\"", "name = \" \"", "name 1-24"),
            ("name = \"A\"", "name = \"A\"\nbilinmeyen = 1", "Satır 2"),
            ("[colors]", "[shape]\ntwist = 90\n[colors]", "twist -45 ile 45"),
            ("[colors]", "[shape]\ngap = nan\n[colors]", "gap 0 ile 12"),
            ("[colors]", "[animation]\nopen_ms = 5000\n[colors]", "open_ms 0 ile 400"),
            ("text = \"#fff000\"\n", "", "text"),
        ] {
            let error = Theme::parse(&SMALL.replace(old, new)).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn colours_run_there_and_back() {
        let mut theme = Theme::parse(SMALL).unwrap();
        assert_eq!(theme.slice_color(5, 8), Color::solid(0x102030));
        theme.colors.slices = vec![Color::solid(0), Color::solid(0x640000), Color { rgb: 0x640064, alpha: 0 }];
        let colors: Vec<_> = (0..8).map(|index| theme.slice_color(index, 8).rgb).collect();
        assert_eq!(colors, [0, 0x320000, 0x640000, 0x640032, 0x640064, 0x640032, 0x640000, 0x320000]);
        assert_eq!(theme.slice_color(3, 8).alpha, 128);
    }

    #[test]
    fn writing_keeps_comments_and_unchanged_values() {
        for (id, text) in BUILT_IN {
            for text in [text.replace("\r\n", "\n"), text.replace("\r\n", "\n").replace('\n', "\r\n")] {
                assert_eq!(Theme::built_in(id).unwrap().write_into(&text).unwrap(), text);
            }
        }
        let text = BUILT_IN[0].1.replace("\r\n", "\n");
        let mut theme = Theme { name: "Benim".into(), ..Theme::default() };
        theme.shape.twist = -12.5;
        theme.colors.glow = None;
        theme.colors.line = Some(Color { rgb: 0xABCDEF, alpha: 1 });
        theme.effects.blur = true;
        let changed = theme.write_into(&text).unwrap();
        assert_eq!(Theme::parse(&changed).unwrap(), theme);
        assert!(changed.contains("twist = -12.5       # kanatların"));
        assert!(changed.contains("line = \"#ABCDEF01\"") && !changed.contains("glow ="));
        assert!(theme.write_into(SMALL).is_ok_and(|small| Theme::parse(&small).unwrap() == theme));
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        for good in ["twist", "Mavi Gece", "güneş-2", "a.b"] {
            assert!(is_id(good), "{good}");
        }
        for bad in ["", "..", "../x", "a\\b", "C:x", ".gizli", "a ", "a\n", "a/b", &"x".repeat(61)] {
            assert!(!is_id(bad), "{bad}");
        }
    }
}
