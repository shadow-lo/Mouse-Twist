//! The logo of MouseTwist: a wheel of six blades, one of them chosen.
//!
//! Also part of the build script, which makes the icon of the program file.

const BLADES: usize = 6;
/// On a field from -50 to 50.
const INNER: f32 = 19.0;
const OUTER: f32 = 43.0;
/// The chosen blade is longer and stands out a little.
const CHOSEN_OUTER: f32 = 46.0;
const CHOSEN_SHIFT: f32 = 4.0;
/// Turn between the inner and the outer end of a blade, in degrees.
const TWIST: f32 = 26.0;
/// Half the space between two blades.
const GAP: f32 = 2.6;
/// Middle and half side of the square around the whole mark.
const MIDDLE: (f32, f32) = (2.7, -2.9);
const HALF: f32 = 46.5;

const ORANGE: [u8; 3] = [0xF0, 0x64, 0x2B];
const WHITE: [u8; 3] = [0xED, 0xED, 0xEF];
const BLACK: [u8; 3] = [0x16, 0x16, 0x18];
const TILE: [u8; 3] = [0x0E, 0x0E, 0x10];

/// What the logo is shown on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground {
    #[allow(dead_code, reason = "the build script only needs the tile")]
    Dark,
    #[allow(dead_code, reason = "the build script only needs the tile")]
    Light,
    /// Unknown, so it brings a dark tile of its own.
    Tile,
}

/// Rows of red, green, blue and alpha, not multiplied by alpha.
pub fn pixels(side: usize, ground: Ground) -> Vec<u8> {
    const SAMPLES: usize = 6;
    let place =
        |pixel: usize, sample: usize| (pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32) / side as f32 * 2.0 - 1.0;
    let mut pixels = Vec::with_capacity(side * side * 4);
    for at in 0..side * side {
        let (mut sum, mut covered) = ([0; 3], 0);
        for sample in 0..SAMPLES * SAMPLES {
            let point = (place(at % side, sample % SAMPLES), place(at / side, sample / SAMPLES));
            if let Some(color) = color(point, ground) {
                covered += 1;
                sum.iter_mut().zip(color).for_each(|(sum, channel)| *sum += usize::from(channel));
            }
        }
        pixels.extend(sum.map(|sum| (sum / covered.max(1)) as u8));
        pixels.push((covered * 255 / (SAMPLES * SAMPLES)) as u8);
    }
    pixels
}

/// At a point between -1 and 1.
fn color((x, y): (f32, f32), ground: Ground) -> Option<[u8; 3]> {
    let scale = if ground == Ground::Tile { HALF / 0.76 } else { HALF };
    let (x_mark, y_mark) = (x * scale + MIDDLE.0, y * scale + MIDDLE.1);
    let (sin, cos) = (TWIST + 180.0 / BLADES as f32 / 2.0).to_radians().sin_cos();
    if blade(x_mark - CHOSEN_SHIFT * sin, y_mark + CHOSEN_SHIFT * cos, CHOSEN_OUTER) == Some(0) {
        return Some(ORANGE);
    }
    if blade(x_mark, y_mark, OUTER).is_some_and(|blade| blade != 0) {
        return Some(if ground == Ground::Light { BLACK } else { WHITE });
    }
    // The tile has round corners.
    const CORNER: f32 = 0.44;
    let outside = |value: f32| (value.abs() - (1.0 - CORNER)).max(0.0);
    (ground == Ground::Tile && outside(x).hypot(outside(y)) <= CORNER).then_some(TILE)
}

/// The blade at a point; the first one begins at the top, clockwise.
fn blade(x: f32, y: f32, outer: f32) -> Option<usize> {
    let radius = x.hypot(y);
    if !(INNER..=outer).contains(&radius) {
        return None;
    }
    let step = 360.0 / BLADES as f32;
    let angle = x.atan2(-y).to_degrees() - TWIST * (radius - INNER) / (OUTER - INNER);
    let (angle, gap) = (angle.rem_euclid(360.0), (GAP / radius).asin().to_degrees());
    let within = angle % step;
    (within >= gap && within <= step - gap).then_some((angle / step) as usize % BLADES)
}
