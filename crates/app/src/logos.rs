//! Logos of the programs in the wheel.
//!
//! Windows needs a moment for each of them, so they are read in the background
//! and kept. Until then a slice shows its line icon.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use mousetwist_core::config::{Action, Slice};
use mousetwist_core::theme::Color;

use crate::{installed, launch};

/// Enough for a large wheel on a screen with 250 %.
const SIDE: usize = 96;

/// `None` while a logo is being read.
static LOGOS: LazyLock<Mutex<HashMap<String, Option<Arc<Logo>>>>> = LazyLock::new(Mutex::default);
static LOADED: AtomicUsize = AtomicUsize::new(0);

/// Square picture with blue, green, red and premultiplied alpha bytes.
#[derive(Debug, PartialEq)]
pub struct Logo {
    pub side: usize,
    pub pixels: Vec<u8>,
}

fn logos() -> MutexGuard<'static, HashMap<String, Option<Arc<Logo>>>> {
    LOGOS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The logo of a program, if it has been read.
pub fn get(path: &str) -> Option<Arc<Logo>> {
    logos().get(path)?.clone()
}

/// Changes whenever there are more logos than before.
pub fn loaded() -> usize {
    LOADED.load(Relaxed)
}

/// Reads what is missing for these slices, then calls `done` if there is
/// anything new. A logo that cannot be read is tried again the next time.
pub fn request(slices: &[Slice], done: impl FnOnce() + Send + 'static) {
    let missing: Vec<String> = {
        let mut logos = logos();
        let missing: Vec<_> = paths(slices).filter(|path| !logos.contains_key(*path)).map(str::to_string).collect();
        logos.extend(missing.iter().map(|path| (path.clone(), None)));
        missing
    };
    if missing.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let found = launch::with_com(|| missing.into_iter().filter(|path| read(path)).count());
        if found > 0 {
            LOADED.fetch_add(found, Relaxed);
            done();
        }
    });
}

/// Also those of the programs in groups.
fn paths(slices: &[Slice]) -> impl Iterator<Item = &str> {
    fn items(slice: &Slice) -> &[Slice] {
        match &slice.action {
            Action::Group { items } => items,
            _ => &[],
        }
    }
    slices.iter().flat_map(|slice| std::iter::once(slice).chain(items(slice))).filter_map(Slice::logo)
}

fn read(path: &str) -> bool {
    let logo = launch::shell_name(path).ok().and_then(|name| installed::image(&name, SIDE).ok());
    let logo = logo.and_then(|pixels| Logo { side: SIDE, pixels }.trimmed());
    let found = logo.is_some();
    match logo {
        Some(logo) => logos().insert(path.into(), Some(Arc::new(logo))),
        None => logos().remove(path),
    };
    found
}

impl Logo {
    /// Without the empty edge, which differs from program to program. `None`
    /// if there is nothing to see.
    fn trimmed(&self) -> Option<Self> {
        let seen = |x: usize, y: usize| self.pixels[(y * self.side + x) * 4 + 3] > 16;
        let all = 0..self.side;
        let columns: Vec<_> = all.clone().filter(|&x| all.clone().any(|y| seen(x, y))).collect();
        let rows: Vec<_> = all.clone().filter(|&y| all.clone().any(|x| seen(x, y))).collect();
        let (left, right, top, bottom) = (*columns.first()?, *columns.last()?, *rows.first()?, *rows.last()?);
        let (width, height) = (right - left + 1, bottom - top + 1);
        let side = width.max(height);
        let mut pixels = vec![0; side * side * 4];
        for row in 0..height {
            let from = ((top + row) * self.side + left) * 4;
            let to = ((row + (side - height) / 2) * side + (side - width) / 2) * 4;
            pixels[to..to + width * 4].copy_from_slice(&self.pixels[from..from + width * 4]);
        }
        Some(Self { side, pixels })
    }

    /// The same picture in shades of grey that suit the line icons beside it:
    /// its brightest part is as bright as `ink`. If the ink is dark, its
    /// darkest part is as dark.
    pub fn grey(&self, ink: Color) -> Self {
        let shade = |pixel: &[u8; 4]| brightness(pixel) / f32::from(pixel[3].max(1)) * 255.0;
        let solid = self.pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[3] > 128);
        let mut shades: Vec<f32> = solid.map(shade).collect();
        shades.sort_by(f32::total_cmp);
        // Without the few pixels that are darker or brighter than the rest.
        let at = |part: usize| shades.get(shades.len() * part / 100).copied().unwrap_or_default();
        let (darkest, brightest) = (at(3), at(97));
        let ink = {
            let [_, red, green, blue] = ink.rgb.to_be_bytes();
            brightness(&[blue, green, red, 255])
        };
        let (low, high) = if ink > 0.5 { (ink * 0.45, ink) } else { (ink, ink + (1.0 - ink) * 0.5) };
        let mut pixels = self.pixels.clone();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let part = if brightest - darkest < 0.1 {
                // One colour: only the shape matters.
                if ink > 0.5 { 1.0 } else { 0.0 }
            } else {
                ((shade(pixel) - darkest) / (brightest - darkest)).clamp(0.0, 1.0)
            };
            let value = (low + (high - low) * part) * f32::from(pixel[3]);
            pixel[..3].fill(value.round() as u8);
        }
        Self { side: self.side, pixels }
    }

    /// False if hardly anything can be told apart from this background, such
    /// as a black logo on black.
    pub fn stands_out(&self, ground: Color) -> bool {
        let [_, red, green, blue] = ground.rgb.to_be_bytes();
        let solid: Vec<_> = self.pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[3] > 128).collect();
        let differs = |pixel: &&&[u8; 4]| pixel.iter().zip([blue, green, red]).any(|(a, b)| a.abs_diff(b) > 60);
        solid.iter().filter(differs).count() * 100 > solid.len() * 15
    }
}

/// Between 0 and 1, of blue, green and red.
fn brightness([blue, green, red, _]: &[u8; 4]) -> f32 {
    (0.114 * f32::from(*blue) + 0.587 * f32::from(*green) + 0.299 * f32::from(*red)) / 255.0
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];

    fn logo(side: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Logo {
        Logo { side, pixels: (0..side * side).flat_map(|at| pixel(at % side, at / side)).collect() }
    }

    fn app(path: &str) -> Slice {
        Slice::new("A", Action::App { path: path.into(), args: String::new(), files: Vec::new() })
    }

    #[test]
    fn the_empty_edge_is_cut_off() {
        let wide = logo(10, |x, y| if (2..8).contains(&x) && (3..5).contains(&y) { WHITE } else { [0; 4] });
        let expected = logo(6, |_, y| if (2..4).contains(&y) { WHITE } else { [0; 4] });
        assert_eq!(wide.trimmed(), Some(expected));
        assert_eq!(logo(4, |_, _| [0; 4]).trimmed(), None);
    }

    #[test]
    fn grey_keeps_shapes_and_follows_the_ink() {
        let two = logo(8, |x, _| if x < 4 { [200, 60, 20, 255] } else { [40, 220, 240, 255] });
        for (ink, dark, light) in [(0xFFFFFF, 115, 255), (0xB4B4B4, 81, 180), (0x000000, 0, 128)] {
            let grey = two.grey(Color::solid(ink));
            let pixels = grey.pixels.as_chunks::<4>().0;
            assert_eq!((pixels[0], pixels[7]), ([dark, dark, dark, 255], [light, light, light, 255]), "{ink:06x}");
        }
        // One colour becomes the ink itself, also where it is translucent.
        let black = logo(4, |x, _| if x < 3 { BLACK } else { [0, 0, 0, 100] }).grey(Color::solid(0xFFFFFF));
        assert_eq!(black.pixels.as_chunks::<4>().0[..4], [WHITE, WHITE, WHITE, [100; 4]]);
    }

    #[test]
    fn a_logo_in_the_colour_of_the_background_is_noticed() {
        let black = logo(10, |x, y| if x == 0 && y < 5 { WHITE } else { BLACK });
        assert!(!black.stands_out(Color::solid(0x000000)) && black.stands_out(Color::solid(0xFFF3DF)));
        assert!(!logo(4, |_, _| WHITE).stands_out(Color::solid(0xFFF3DF)));
    }

    #[test]
    fn logos_are_read_in_the_background() {
        let group = Slice::new("G", Action::Group { items: vec![app("explorer.exe")] });
        let own = Slice { icon: Some("star".into()), ..app(r"C:\own-icon.exe") };
        let slices = [app(r"%SystemRoot%\System32\cmd.exe"), group, own, app(r"C:\missing-program.exe")];
        assert_eq!(paths(&slices).count(), 3);
        let (sender, done) = channel();
        request(&slices, move || sender.send(()).unwrap());
        done.recv_timeout(Duration::from_secs(20)).unwrap();
        for path in [r"%SystemRoot%\System32\cmd.exe", "explorer.exe"] {
            let logo = get(path).unwrap();
            assert!(logo.side > SIDE / 2 && logo.pixels.len() == logo.side * logo.side * 4, "{path}");
        }
        assert!(get(r"C:\missing-program.exe").is_none() && !logos().contains_key(r"C:\missing-program.exe"));
        assert!(loaded() >= 2);
    }
}
