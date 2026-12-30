//! A blurred picture of what is behind the wheel, for translucent themes.
//!
//! It is taken once per opening, stays in memory and is dropped on closing.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, GetDC, HDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
use windows::core::Result;

/// The blur needs no detail, so the picture is reduced by this factor.
const REDUCE: usize = 8;
const BLUR: usize = 2;

/// Square picture with blue, green, red and alpha bytes.
pub struct Backdrop {
    pub side: usize,
    pub pixels: Vec<u8>,
}

impl Backdrop {
    /// Takes the square of the screen with this corner. `open_wheel` is left
    /// out of the picture if it is already on screen.
    pub fn capture(left: i32, top: i32, side: u32, open_wheel: Option<HWND>) -> Result<Self> {
        if let Some(window) = open_wheel {
            unsafe {
                SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)?;
                let _ = DwmFlush();
            }
        }
        let pixels = copy_screen(left, top, side as i32);
        if let Some(window) = open_wheel {
            unsafe { SetWindowDisplayAffinity(window, WDA_NONE)? };
        }
        Ok(soften(&pixels?, side as usize))
    }

    /// A colourful stand-in for the preview in the settings window.
    pub fn sample() -> Self {
        let side = 32;
        let corners = [[196.0, 176.0, 79.0], [107.0, 132.0, 232.0], [107.0, 47.0, 125.0], [122.0, 78.0, 28.0]];
        let pixels = (0..side * side).flat_map(|index| {
            let (x, y) = ((index % side) as f32 / (side - 1) as f32, (index / side) as f32 / (side - 1) as f32);
            let channel = |c: usize| {
                let top = corners[0][c] + (corners[1][c] - corners[0][c]) * x;
                let bottom = corners[3][c] + (corners[2][c] - corners[3][c]) * x;
                (top + (bottom - top) * y) as u8
            };
            [channel(0), channel(1), channel(2), 255]
        });
        Self { side, pixels: pixels.collect() }
    }
}

fn copy_screen(left: i32, top: i32, side: i32) -> Result<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let result = copy_into(memory, screen, left, top, side);
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        result
    }
}

unsafe fn copy_into(memory: HDC, screen: HDC, left: i32, top: i32, side: i32) -> Result<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            // Negative: the first row is the top one.
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, side, side, Some(screen), left, top, SRCCOPY);
        let _ = GdiFlush();
        let pixels =
            copied.map(|()| std::slice::from_raw_parts(bits.cast::<u8>(), (side * side * 4) as usize).to_vec());
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

/// Reduces and blurs; three passes of averaging come close to a real blur.
fn soften(pixels: &[u8], side: usize) -> Backdrop {
    let small = side / REDUCE;
    let mut channels = vec![[0u16; 3]; small * small];
    for (index, out) in channels.iter_mut().enumerate() {
        let (x, y) = (index % small * REDUCE, index / small * REDUCE);
        let mut sum = [0u32; 3];
        // Every second row is enough for an average.
        for row in (y..y + REDUCE).step_by(2) {
            let start = (row * side + x) * 4;
            for pixel in pixels[start..start + REDUCE * 4].as_chunks::<4>().0 {
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += u32::from(*value);
                }
            }
        }
        *out = sum.map(|total| (total / (REDUCE * REDUCE / 2) as u32) as u16);
    }
    for _ in 0..3 {
        // Each call also turns rows into columns, so two calls do both ways.
        channels = average_rows(&channels, small);
        channels = average_rows(&channels, small);
    }
    let pixels = channels.iter().flat_map(|&[b, g, r]| [b as u8, g as u8, r as u8, 255]).collect();
    Backdrop { side: small, pixels }
}

fn average_rows(pixels: &[[u16; 3]], side: usize) -> Vec<[u16; 3]> {
    let mut out = vec![[0; 3]; pixels.len()];
    for (y, row) in pixels.chunks_exact(side).enumerate() {
        for x in 0..side {
            let near = &row[x.saturating_sub(BLUR)..(x + BLUR + 1).min(side)];
            let sum = near.iter().fold([0u32; 3], |mut sum, pixel| {
                sum.iter_mut().zip(pixel).for_each(|(total, value)| *total += u32::from(*value));
                sum
            });
            out[x * side + y] = sum.map(|total| (total / near.len() as u32) as u16);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_picture_stays_plain() {
        let soft = soften(&[10, 20, 30, 0].repeat(64 * 64), 64);
        assert_eq!((soft.side, soft.pixels.len()), (8, 8 * 8 * 4));
        assert!(soft.pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [10, 20, 30, 255]));
    }

    #[test]
    fn an_edge_becomes_soft_but_keeps_its_direction() {
        let side = 160;
        let pixels: Vec<u8> = (0..side * side).flat_map(|i| [if i % side < side / 2 { 0 } else { 200 }; 4]).collect();
        let soft = soften(&pixels, side);
        let row: Vec<u8> = (0..soft.side).map(|x| soft.pixels[(10 * soft.side + x) * 4]).collect();
        assert!(row.is_sorted() && row[0] == 0 && row[soft.side - 1] == 200);
        assert!(row.iter().filter(|value| (20..180).contains(*value)).count() >= 4);
    }
}
