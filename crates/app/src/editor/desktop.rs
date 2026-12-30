//! The user's desktop picture, on which the wheel is shown.

use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Color32, ColorImage, Image, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
use windows::core::{PCWSTR, Result};

use super::look;
use crate::launch::with_com;

/// Enough for the preview; the whole picture would need much memory.
const SIDE: u32 = 1400;

pub struct Desktop {
    news: Receiver<ColorImage>,
    picture: Option<TextureHandle>,
}

impl Desktop {
    /// Reads the picture in the background; large ones take a moment.
    pub fn open(context: &egui::Context) -> Self {
        let (sender, news) = channel();
        let context = context.clone();
        std::thread::spawn(move || {
            if let Ok(picture) = with_com(read) {
                let _ = sender.send(picture);
                context.request_repaint();
            }
        });
        Self { news, picture: None }
    }

    /// Fills the area. Without a picture it stays a plain surface.
    pub fn show(&mut self, ui: &egui::Ui, area: Rect) {
        if let Ok(image) = self.news.try_recv() {
            self.picture = Some(ui.ctx().load_texture("desktop", image, TextureOptions::LINEAR));
        }
        ui.painter().rect_filled(area, look::STAGE_CORNER, look::STAGE);
        let Some(picture) = &self.picture else { return };
        // The middle part that has the shape of the area.
        let size = picture.resolution_vec2();
        let shown = area.size() * (size.x / area.width()).min(size.y / area.height());
        let part = Vec2::new(shown.x / size.x, shown.y / size.y);
        let part = Rect::from_center_size(Pos2::new(0.5, 0.5), part);
        let image = Image::from_texture((picture.id(), size)).uv(part).corner_radius(look::STAGE_CORNER);
        // Darker, so that the wheel stays the brightest thing in the window.
        image.tint(Color32::from_gray(150)).paint_at(ui, area);
    }
}

/// The picture, made smaller. Windows keeps it in a file without an extension,
/// so its format is found by its content.
fn read() -> Result<ColorImage> {
    let mut path = [0u16; 1024];
    unsafe {
        let target = path.as_mut_ptr().cast();
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(target), Default::default())?;
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let path = PCWSTR(path.as_ptr());
        let decoder = factory.CreateDecoderFromFilename(path, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let scale = (f64::from(SIDE) / f64::from(width.max(height).max(1))).min(1.0);
        let [width, height] = [width, height].map(|side| ((f64::from(side) * scale) as u32).max(1));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        let format = &GUID_WICPixelFormat32bppRGBA;
        converter.Initialize(&scaler, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &pixels))
    }
}
