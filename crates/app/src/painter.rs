//! Draws the wheel with Direct2D into a transparent DirectComposition surface.

use mousetwist_core::config::Slice;
use mousetwist_core::geometry::{LABEL, OUTER, Outline, Point, Segment, TAB_LABEL, TAB_STEP, Wheel, polar};
use mousetwist_core::machine::{Scene, SceneArc};
use mousetwist_core::menu::Tab;
use mousetwist_core::motion::{Pose, ease};
use mousetwist_core::theme::{Color, Font, Opening, Rim, Shadow, Theme};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIDevice3, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{BOOL, Error, HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::backdrop::Backdrop;
use crate::logos::{self, Logo};

/// Window side in device-independent pixels; the wheel sits in the middle.
pub const SIDE: f32 = 640.0;
/// Window side in physical pixels.
pub fn side(scale: f32) -> u32 {
    (SIDE * scale).round() as u32
}

const ICON: f32 = 26.0;
const ICON_GAP: f32 = 4.0;
/// Sides of a program logo. Larger, because it is a surface and not a line.
const LOGO: f32 = 32.0;
const TAB_LOGO: f32 = 28.0;

/// Text to be laid out in a box.
struct Label<'a> {
    text: &'a str,
    format: &'a IDWriteTextFormat,
    size: (f32, f32),
}

/// What a slice or a tab shows above its label, before and after it is raised.
enum Symbol {
    Icon(ID2D1SvgDocument, ID2D1SvgDocument),
    /// Grey first, then in its own colours.
    Logo(ID2D1Bitmap1, ID2D1Bitmap1, f32),
}

impl Symbol {
    fn side(&self) -> f32 {
        match self {
            Symbol::Icon(..) => ICON,
            Symbol::Logo(_, _, side) => *side,
        }
    }
}

/// Prepared picture of a slice or a tab.
struct Art {
    shape: ID2D1PathGeometry1,
    frame: ID2D1PathGeometry1,
    fill: ID2D1Brush,
    symbol: Symbol,
    symbol_at: Vector2,
    label: IDWriteTextLayout,
    label_at: Vector2,
}

/// The window that shows the wheel.
struct Surface {
    swap_chain: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
    size: u32,
    // Releasing these would remove the picture from the window.
    _composition: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

/// Square picture with red, green, blue and premultiplied alpha bytes.
pub struct Picture {
    pub side: usize,
    pub pixels: Vec<u8>,
}

pub struct Painter {
    theme: Theme,
    device: IDXGIDevice3,
    context: ID2D1DeviceContext5,
    /// `None` if the wheel is only drawn as a picture.
    surface: Option<Surface>,
    factory: ID2D1Factory1,
    fonts: Fonts,
    wheel: Wheel,
    slices: Vec<Art>,
    /// The tabs drawn last, kept because only the selection changes usually.
    arc: Option<(SceneArc, Vec<Art>)>,
    /// Gets the colour of whatever is drawn next.
    brush: ID2D1SolidColorBrush,
    soft_shadow: Option<ID2D1RadialGradientBrush>,
    rim: Option<ID2D1PathGeometry1>,
    backdrop: Option<ID2D1BitmapBrush1>,
}

fn color(color: Color, opacity: f32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((color.rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: channel(16), g: channel(8), b: channel(0), a: f32::from(color.alpha) / 255.0 * opacity }
}

fn bitmap_properties(dpi: f32, options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: options,
        ..Default::default()
    }
}

fn vector(p: Point) -> Vector2 {
    Vector2 { X: p.x, Y: p.y }
}

/// Windows reports success here with an empty result only when out of memory.
fn required<T>(value: Option<T>) -> Result<T> {
    value.ok_or_else(Error::from_thread)
}

fn create_device() -> Result<ID3D11Device> {
    let create = |driver: D3D_DRIVER_TYPE| {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        required(device)
    };
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
}

fn path(factory: &ID2D1Factory1, outline: &Outline) -> Result<ID2D1PathGeometry1> {
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(vector(outline.start), D2D1_FIGURE_BEGIN_FILLED);
        for segment in &outline.segments {
            match *segment {
                Segment::Line(to) => sink.AddLine(vector(to)),
                Segment::Quad { control, to } => sink
                    .AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: vector(control), point2: vector(to) }),
                Segment::Arc { radius, clockwise, to } => sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: vector(to),
                    size: D2D_SIZE_F { width: radius, height: radius },
                    rotationAngle: 0.0,
                    sweepDirection: if clockwise {
                        D2D1_SWEEP_DIRECTION_CLOCKWISE
                    } else {
                        D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                    },
                    arcSize: D2D1_ARC_SIZE_SMALL,
                }),
            }
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geometry)
    }
}

fn icon(context: &ID2D1DeviceContext5, path: &str, rgb: u32) -> Result<ID2D1SvgDocument> {
    let content = format!(
        "<path d=\"{path}\" fill=\"none\" stroke=\"#{rgb:06x}\" stroke-width=\"1.8\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\"/>"
    );
    svg(context, &content)
}

/// A circle with two colours.
fn swatch(context: &ID2D1DeviceContext5, [left, right]: [u32; 2], rgb: u32) -> Result<ID2D1SvgDocument> {
    let content = format!(
        "<path d=\"M12 2.5a9.5 9.5 0 0 0 0 19z\" fill=\"#{left:06x}\"/><path d=\"M12 2.5a9.5 9.5 0 0 1 0 19z\" \
         fill=\"#{right:06x}\"/><circle cx=\"12\" cy=\"12\" r=\"9.5\" fill=\"none\" stroke=\"#{rgb:06x}\" \
         stroke-width=\"1.6\"/>"
    );
    svg(context, &content)
}

fn svg(context: &ID2D1DeviceContext5, content: &str) -> Result<ID2D1SvgDocument> {
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{content}</svg>");
    unsafe {
        let stream = required(SHCreateMemStream(Some(svg.as_bytes())))?;
        context.CreateSvgDocument(&stream, D2D_SIZE_F { width: ICON, height: ICON })
    }
}

fn stops(context: &ID2D1RenderTarget, stops: &[(f32, D2D1_COLOR_F)]) -> Result<ID2D1GradientStopCollection> {
    let stops: Vec<_> = stops.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color }).collect();
    unsafe { context.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
}

/// Short lines along the outer edge, like the scale of an instrument.
fn ticks(factory: &ID2D1Factory1) -> Result<ID2D1PathGeometry1> {
    const COUNT: usize = 72;
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        for tick in 0..COUNT {
            let (angle, inner) = (tick as f32 * 360.0 / COUNT as f32, if tick % 6 == 0 { 181.0 } else { 186.0 });
            sink.BeginFigure(vector(polar(inner, angle)), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(vector(polar(OUTER - 1.0, angle)));
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close()?;
        Ok(geometry)
    }
}

struct Fonts {
    factory: IDWriteFactory,
    label: IDWriteTextFormat,
    tab: IDWriteTextFormat,
    title: IDWriteTextFormat,
    detail: IDWriteTextFormat,
}

impl Fonts {
    fn new(font: &Font) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let family = HSTRING::from(font.family.trim());
            let format = |weight: u32, size: f32| -> Result<IDWriteTextFormat> {
                let format = factory.CreateTextFormat(
                    &family,
                    None,
                    DWRITE_FONT_WEIGHT(weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("tr-TR"),
                )?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                Ok(format)
            };
            Ok(Self {
                label: format(font.weight, font.size)?,
                tab: format(font.weight, font.size - 1.5)?,
                title: format((font.weight + 100).min(900), font.size + 4.0)?,
                detail: format(400, font.size)?,
                factory,
            })
        }
    }

    /// Lays text out in a box and cuts what does not fit; also returns the
    /// height that is used.
    fn layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        (width, height): (f32, f32),
    ) -> Result<(IDWriteTextLayout, f32)> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.factory.CreateTextLayout(&text, format, width, height)?;
            let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            layout.SetTrimming(&trimming, &self.factory.CreateEllipsisTrimmingSign(format)?)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.height.min(height)))
        }
    }
}

/// Names of all installed fonts.
pub fn font_families() -> Result<Vec<String>> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut collection = None;
        factory.GetSystemFontCollection(&mut collection, false)?;
        let collection = required(collection)?;
        let mut families = Vec::new();
        for index in 0..collection.GetFontFamilyCount() {
            let names = collection.GetFontFamily(index)?.GetFamilyNames()?;
            let (mut at, mut found) = (0, BOOL::default());
            names.FindLocaleName(w!("en-us"), &mut at, &mut found)?;
            let at = if found.as_bool() { at } else { 0 };
            let mut name = vec![0; names.GetStringLength(at)? as usize + 1];
            names.GetString(at, &mut name)?;
            name.pop();
            families.push(String::from_utf16_lossy(&name));
        }
        families.sort_by_key(|name| name.to_lowercase());
        families.dedup();
        Ok(families)
    }
}

const LINE: f32 = 1.5;
/// Room for three lines of a slice label and two lines of a tab label.
const SLICE_TEXT: f32 = 54.0;
const TAB_TEXT: f32 = 36.0;

impl Surface {
    fn new(device: &ID3D11Device, dxgi: &IDXGIDevice, window: HWND) -> Result<Self> {
        unsafe {
            let size = SIDE as u32;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let swap_chain = dxgi_factory.CreateSwapChainForComposition(
                device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size,
                    Height: size,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(dxgi)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            Ok(Self { swap_chain, target: None, size, _composition: (composition, target, visual) })
        }
    }
}

impl Painter {
    pub fn new(window: Option<HWND>, theme: &Theme, slices: &[Slice]) -> Result<Self> {
        unsafe {
            let device = create_device()?;
            let dxgi: IDXGIDevice = device.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let context: ID2D1DeviceContext5 =
                factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?.cast()?;
            // ClearType needs an opaque background.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let surface = window.map(|window| Surface::new(&device, &dxgi, window)).transpose()?;
            let mut painter = Self {
                theme: theme.clone(),
                wheel: theme.wheel(slices.len()),
                device: dxgi.cast()?,
                fonts: Fonts::new(&theme.font)?,
                brush: context.CreateSolidColorBrush(&color(theme.colors.text, 1.0), None)?,
                soft_shadow: None,
                rim: None,
                backdrop: None,
                factory,
                context,
                surface,
                slices: Vec::new(),
                arc: None,
            };
            painter.load(theme, slices)?;
            Ok(painter)
        }
    }

    /// Prepares other slices or another theme on the same window.
    pub fn load(&mut self, theme: &Theme, slices: &[Slice]) -> Result<()> {
        if self.theme.font != theme.font {
            self.fonts = Fonts::new(&theme.font)?;
        }
        self.theme = theme.clone();
        self.wheel = theme.wheel(slices.len());
        self.soft_shadow = match (theme.effects.shadow, theme.colors.shadow) {
            (Shadow::Soft, Some(shadow)) => Some(self.soft_shadow(shadow)?),
            _ => None,
        };
        self.rim = match theme.effects.rim {
            Rim::None => None,
            Rim::Ticks => Some(ticks(&self.factory)?),
        };
        // The preview has nothing behind it that could be blurred.
        let sample = (self.surface.is_none() && theme.effects.blur).then(Backdrop::sample);
        self.set_backdrop(sample.as_ref())?;
        self.slices = (0..).zip(slices).map(|(index, slice)| self.slice_art(index, slice)).collect::<Result<_>>()?;
        self.arc = None;
        Ok(())
    }

    /// Sets the picture that is seen through the slices.
    pub fn set_backdrop(&mut self, backdrop: Option<&Backdrop>) -> Result<()> {
        self.backdrop = None;
        let Some(Backdrop { side, pixels }) = backdrop else { return Ok(()) };
        let size = D2D_SIZE_U { width: *side as u32, height: *side as u32 };
        let place = Matrix3x2::scale(SIDE / *side as f32, SIDE / *side as f32)
            * Matrix3x2::translation(-SIDE / 2.0, -SIDE / 2.0);
        let look = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
        };
        unsafe {
            let properties = bitmap_properties(96.0, D2D1_BITMAP_OPTIONS_NONE);
            let bitmap =
                self.context.CreateBitmap(size, Some(pixels.as_ptr().cast()), *side as u32 * 4, &properties)?;
            let brush = self.context.CreateBitmapBrush(&bitmap, Some(&look), None)?;
            brush.SetTransform(&place);
            self.backdrop = Some(brush);
        }
        Ok(())
    }

    fn soft_shadow(&self, shadow: Color) -> Result<ID2D1RadialGradientBrush> {
        let fade = [(0.0, color(shadow, 1.0)), (0.8, color(shadow, 0.84)), (1.0, color(shadow, 0.0))];
        let circle = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: SHADOW_CENTRE,
            gradientOriginOffset: Vector2::default(),
            radiusX: SHADOW_RADIUS,
            radiusY: SHADOW_RADIUS,
        };
        unsafe { self.context.CreateRadialGradientBrush(&circle, None, &stops(&self.context, &fade)?) }
    }

    fn slice_art(&self, index: usize, slice: &Slice) -> Result<Art> {
        let (wheel, middle, half) = (&self.wheel, self.wheel.middle(index), self.wheel.step() / 2.0);
        let width = (2.0 * LABEL * half.to_radians().sin() - 10.0).min(98.0);
        let outline = |inset| wheel.outline(index, inset);
        let fill = self.fill(self.theme.slice_color(index, wheel.count), LABEL, middle, half)?;
        let label = Label { text: &slice.label, format: &self.fonts.label, size: (width, SLICE_TEXT) };
        let symbol = match slice.logo().and_then(logos::get) {
            Some(logo) => self.logo(&logo, LOGO)?,
            None => self.symbol(|rgb| icon(&self.context, slice.icon(), rgb))?,
        };
        self.art(label, symbol, polar(LABEL, middle), outline, fill)
    }

    fn tab_art(&self, arc: &SceneArc, index: usize, tab: &Tab) -> Result<Art> {
        let (wheel, count) = (&self.wheel, arc.tabs.len());
        let middle = wheel.tab_middle(arc.slice, count, index);
        // Only straight above and below the wheel are tabs wider than high.
        let width = 62.0 + 32.0 * middle.to_radians().cos().powi(4);
        let outline = |inset| wheel.tab_outline(arc.slice, count, index, inset);
        let fill = self.fill(self.theme.slice_color(arc.slice, wheel.count), TAB_LABEL, middle, TAB_STEP / 2.0)?;
        let label = Label { text: &tab.label, format: &self.fonts.tab, size: (width, TAB_TEXT) };
        let symbol = match (tab.logo.as_deref().and_then(logos::get), tab.swatch) {
            (Some(logo), _) => self.logo(&logo, TAB_LOGO)?,
            (_, Some(colors)) => self.symbol(|rgb| swatch(&self.context, colors, rgb))?,
            _ => self.symbol(|rgb| icon(&self.context, tab.icon, rgb))?,
        };
        self.art(label, symbol, polar(TAB_LABEL, middle), outline, fill)
    }

    fn symbol(&self, picture: impl Fn(u32) -> Result<ID2D1SvgDocument>) -> Result<Symbol> {
        let colors = &self.theme.colors;
        let icon = picture(colors.icon.unwrap_or(colors.text).rgb)?;
        Ok(Symbol::Icon(icon, picture(colors.hover_icon.unwrap_or(colors.hover_text).rgb)?))
    }

    fn logo(&self, logo: &Logo, side: f32) -> Result<Symbol> {
        let colors = &self.theme.colors;
        let bitmap = |logo: &Logo| {
            let size = D2D_SIZE_U { width: logo.side as u32, height: logo.side as u32 };
            let properties = bitmap_properties(96.0, D2D1_BITMAP_OPTIONS_NONE);
            unsafe { self.context.CreateBitmap(size, Some(logo.pixels.as_ptr().cast()), size.width * 4, &properties) }
        };
        let raised = if logo.stands_out(colors.hover) { bitmap(logo) } else { bitmap(&logo.grey(colors.hover_text)) };
        Ok(Symbol::Logo(bitmap(&logo.grey(colors.icon.unwrap_or(colors.text)))?, raised?, side))
    }

    /// One colour, or a darker and a lighter edge if the theme has them.
    fn fill(&self, base: Color, radius: f32, middle: f32, half: f32) -> Result<ID2D1Brush> {
        let edge = |tint: Option<Color>, strength| {
            tint.map_or(base, |tint| Color { alpha: base.alpha, ..base.mix(tint, strength) })
        };
        let (shade, glow) = (self.theme.colors.shade, self.theme.colors.glow);
        if shade.is_none() && glow.is_none() {
            return unsafe { self.context.CreateSolidColorBrush(&color(base, 1.0), None)?.cast() };
        }
        let shades =
            [(0.0, color(edge(shade, 0.55), 1.0)), (0.3, color(base, 1.0)), (1.0, color(edge(glow, 0.16), 1.0))];
        let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: vector(polar(radius, middle - half)),
            endPoint: vector(polar(radius, middle + half)),
        };
        unsafe { self.context.CreateLinearGradientBrush(&ends, None, &stops(&self.context, &shades)?)?.cast() }
    }

    /// `at` is the middle of symbol and label together.
    fn art(
        &self,
        label: Label,
        symbol: Symbol,
        at: Point,
        outline: impl Fn(f32) -> Outline,
        fill: ID2D1Brush,
    ) -> Result<Art> {
        let (width, side) = (label.size.0, symbol.side());
        let (label, label_height) = self.fonts.layout(label.text, label.format, label.size)?;
        let top = at.y - (side + ICON_GAP + label_height) / 2.0;
        Ok(Art {
            shape: path(&self.factory, &outline(0.0))?,
            frame: path(&self.factory, &outline(5.0))?,
            fill,
            symbol,
            symbol_at: Vector2 { X: at.x - side / 2.0, Y: top },
            label,
            label_at: Vector2 { X: at.x - width / 2.0, Y: top + side + ICON_GAP },
        })
    }

    fn paint(&self, rgb: Color, opacity: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(rgb, opacity)) };
        &self.brush
    }

    /// Sets the size of the window's picture for the given scale.
    pub fn resize(&mut self, scale: f32) -> Result<()> {
        let size = side(scale);
        let Some(surface) = &mut self.surface else { return Ok(()) };
        if size == surface.size && surface.target.is_some() {
            return Ok(());
        }
        unsafe {
            // The old buffers must be free before the swap chain can resize.
            self.context.SetTarget(None);
            surface.target = None;
            surface.swap_chain.ResizeBuffers(0, size, size, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            let buffer: IDXGISurface = surface.swap_chain.GetBuffer(0)?;
            let dpi = 96.0 * size as f32 / SIDE;
            let options = D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let bitmap = self.context.CreateBitmapFromDxgiSurface(&buffer, Some(&bitmap_properties(dpi, options)))?;
            self.context.SetTarget(&bitmap);
            self.context.SetDpi(dpi, dpi);
            surface.target = Some(bitmap);
            surface.size = size;
        }
        Ok(())
    }

    /// Draws into the window.
    pub fn draw(&mut self, scene: &Scene, pose: &Pose) -> Result<()> {
        let draw = self.prepare(scene, pose)?;
        self.present(draw)
    }

    /// Draws the wheel as a picture with a side of `side(scale)`.
    pub fn picture(&mut self, scene: &Scene, pose: &Pose, scale: f32) -> Result<Picture> {
        let draw = self.prepare(scene, pose)?;
        self.render(side(scale), 96.0 * scale, draw)
    }

    /// Lays out everything that is not kept from the last time.
    fn prepare(&mut self, scene: &Scene, pose: &Pose) -> Result<impl FnOnce(&Self) + use<>> {
        if self.arc.as_ref().map(|(arc, _)| arc) != scene.arc.as_ref() {
            self.arc = match &scene.arc {
                None => None,
                Some(arc) => {
                    let tabs = (0..).zip(&arc.tabs).map(|(index, tab)| self.tab_art(arc, index, tab));
                    let tabs = tabs.collect::<Result<_>>()?;
                    Some((arc.clone(), tabs))
                }
            };
        }
        let width = self.hub_width();
        let title = self.fonts.layout(&scene.title, &self.fonts.title, (width, 70.0))?;
        let detail = self.fonts.layout(&scene.detail, &self.fonts.detail, (width, 36.0))?;
        let pose = pose.clone();
        Ok(move |painter: &Self| painter.draw_wheel(&pose, title, detail))
    }

    fn draw_wheel(&self, pose: &Pose, title: (IDWriteTextLayout, f32), detail: (IDWriteTextLayout, f32)) {
        let opened = ease(pose.open);
        let (scale, turn) = match self.theme.animation.open {
            Opening::None | Opening::Fade => (1.0, 0.0),
            Opening::Pop => (0.86 + 0.14 * opened, 0.0),
            Opening::Spin => (0.9 + 0.1 * opened, -36.0 * (1.0 - opened)),
        };
        let still = Matrix3x2::scale(scale, scale) * centre();
        let ring = Matrix3x2::rotation(turn) * still;
        self.faded(opened, || {
            let (context, colors) = (&self.context, &self.theme.colors);
            let hard = colors.shadow.filter(|_| self.theme.effects.shadow == Shadow::Hard);
            let below = Matrix3x2::translation(HARD_SHADOW.X, HARD_SHADOW.Y);
            unsafe {
                context.SetTransform(&still);
                if let Some(shadow) = &self.soft_shadow {
                    context.FillEllipse(&ellipse(SHADOW_CENTRE, SHADOW_RADIUS), shadow);
                }
                if let Some(shadow) = hard {
                    context.FillEllipse(&ellipse(HARD_SHADOW, OUTER), self.paint(shadow, 1.0));
                }
            }
            if let Some((_, tabs)) = &self.arc {
                let out = ease(pose.arc);
                let base = Matrix3x2::scale(0.9 + 0.1 * out, 0.9 + 0.1 * out) * ring;
                self.faded(out, || {
                    if let Some(shadow) = hard {
                        for tab in tabs {
                            unsafe {
                                context.SetTransform(&(below * base));
                                context.FillGeometry(&tab.shape, self.paint(shadow, 1.0), None);
                            }
                        }
                    }
                    self.draw_all(tabs, &pose.tabs, &base);
                });
            }
            self.draw_all(&self.slices, &pose.slices, &ring);
            unsafe {
                if let Some(rim) = &self.rim {
                    context.SetTransform(&ring);
                    context.DrawGeometry(rim, self.paint(colors.line.unwrap_or(colors.text), 1.0), 1.0, None);
                }
                context.SetTransform(&still);
            }
            self.draw_hub(title, detail);
        });
    }

    /// Draws something as one translucent picture.
    fn faded(&self, opacity: f32, draw: impl FnOnce()) {
        if opacity >= 1.0 {
            return draw();
        }
        let everything = D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everything,
            maskTransform: Matrix3x2::identity(),
            opacity,
            ..Default::default()
        };
        unsafe {
            self.context.SetTransform(&Matrix3x2::identity());
            self.context.PushLayer(&layer, None);
            draw();
            self.context.PopLayer();
        }
    }

    /// Draws icons in rows of `columns`; each cell has a side of `cell` pixels.
    pub fn icon_sheet(&self, paths: &[&str], columns: usize, cell: u32, rgb: u32) -> Result<Picture> {
        let icons = paths.iter().map(|path| icon(&self.context, path, rgb)).collect::<Result<Vec<_>>>()?;
        let scale = cell as f32 / ICON;
        self.render(columns as u32 * cell, 96.0 * scale, |painter| {
            for (index, icon) in icons.iter().enumerate() {
                let (x, y) = ((index % columns) as f32 * ICON, (index / columns) as f32 * ICON);
                unsafe {
                    painter.context.SetTransform(&Matrix3x2::translation(x, y));
                    painter.context.DrawSvgDocument(icon);
                }
            }
        })
    }

    fn render(&self, side: u32, dpi: f32, draw: impl FnOnce(&Self)) -> Result<Picture> {
        let size = D2D_SIZE_U { width: side, height: side };
        unsafe {
            let bitmap = |options| self.context.CreateBitmap(size, None, 0, &bitmap_properties(dpi, options));
            let target = bitmap(D2D1_BITMAP_OPTIONS_TARGET)?;
            self.context.SetTarget(&target);
            self.context.SetDpi(dpi, dpi);
            self.context.BeginDraw();
            self.context.Clear(None);
            draw(self);
            let drawn = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn?;
            // Only such a copy can be read by the processor.
            let copy = bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?;
            copy.CopyFromBitmap(None, &target, None)?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let row = side as usize * 4;
            let mut pixels = Vec::with_capacity(row * side as usize);
            for y in 0..side as usize {
                pixels.extend_from_slice(std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), row));
            }
            copy.Unmap()?;
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Ok(Picture { side: side as usize, pixels })
        }
    }

    fn draw_all(&self, all: &[Art], raised: &[f32], base: &Matrix3x2) {
        let raised = |index: &usize| raised.get(*index).copied().unwrap_or_default();
        let mut order: Vec<_> = (0..all.len()).collect();
        // The highest one last, so that it covers its neighbours.
        order.sort_by(|a, b| raised(a).total_cmp(&raised(b)));
        for index in order {
            self.draw_art(&all[index], raised(&index), base);
        }
    }

    /// Presents an empty picture, so the next opening cannot flash the old one.
    pub fn clear(&self) -> Result<()> {
        self.present(|_| {})?;
        // Gives back driver memory that only the open wheel needs. Emptying the
        // cache of Direct2D too saves little and doubles the opening time.
        unsafe { self.device.Trim() };
        Ok(())
    }

    fn present(&self, draw: impl FnOnce(&Self)) -> Result<()> {
        let Some(surface) = &self.surface else { return Ok(()) };
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(None);
            draw(self);
            self.context.EndDraw(None, None)?;
            surface.swap_chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    fn draw_art(&self, art: &Art, raised: f32, base: &Matrix3x2) {
        let (context, colors) = (&self.context, &self.theme.colors);
        let scale = 1.0 + (self.theme.effects.hover_scale - 1.0) * raised;
        unsafe {
            context.SetTransform(&(Matrix3x2::scale(scale, scale) * *base));
            if let Some(backdrop) = &self.backdrop {
                context.FillGeometry(&art.shape, backdrop, None);
            }
            // Only one of them if possible: the lower one would shine through
            // at the edges.
            if raised < 1.0 {
                context.FillGeometry(&art.shape, &art.fill, None);
            }
            if raised > 0.0 {
                context.FillGeometry(&art.shape, self.paint(colors.hover, raised), None);
            }
            if let Some(line) = colors.line {
                context.DrawGeometry(&art.shape, self.paint(line, 1.0), LINE, None);
            }
            context.SetTransform(base);
            if let Some(frame) = colors.hover_frame.filter(|_| raised > 0.0) {
                context.DrawGeometry(&art.frame, self.paint(frame, raised), 2.0, None);
            }
            context.SetTransform(&(Matrix3x2::translation(art.symbol_at.X, art.symbol_at.Y) * *base));
        }
        self.draw_symbol(&art.symbol, raised);
        unsafe { context.SetTransform(base) };
        self.text(art.label_at, &art.label, colors.text.mix(colors.hover_text, raised));
    }

    fn draw_symbol(&self, symbol: &Symbol, raised: f32) {
        let (before, after, side) = match symbol {
            Symbol::Icon(before, after) => {
                return unsafe { self.context.DrawSvgDocument(if raised >= 0.5 { after } else { before }) };
            }
            Symbol::Logo(before, after, side) => (before, after, *side),
        };
        let place = D2D_RECT_F { left: 0.0, top: 0.0, right: side, bottom: side };
        let draw = |bitmap: &ID2D1Bitmap1, opacity: f32| unsafe {
            let quality = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
            self.context.DrawBitmap(bitmap, Some(&place), opacity, quality, None, None);
        };
        if raised < 1.0 {
            draw(before, 1.0);
        }
        if raised > 0.0 {
            draw(after, raised);
        }
    }

    fn text(&self, at: Vector2, layout: &IDWriteTextLayout, color: Color) {
        let target: &ID2D1RenderTarget = &self.context;
        unsafe { target.DrawTextLayout(at, layout, self.paint(color, 1.0), D2D1_DRAW_TEXT_OPTIONS_NONE) };
    }

    /// Room for the text in the middle.
    fn hub_width(&self) -> f32 {
        (self.theme.shape.hub * 1.75).min(126.0)
    }

    fn draw_hub(&self, (title, title_height): (IDWriteTextLayout, f32), detail: (IDWriteTextLayout, f32)) {
        let colors = &self.theme.colors;
        let (left, top) = (-self.hub_width() / 2.0, -(title_height + detail.1) / 2.0);
        let hub = ellipse(Vector2::default(), self.theme.shape.hub);
        unsafe {
            if let Some(backdrop) = &self.backdrop {
                self.context.FillEllipse(&hub, backdrop);
            }
            self.context.FillEllipse(&hub, self.paint(colors.hub, 1.0));
            if let Some(line) = colors.line {
                self.context.DrawEllipse(&hub, self.paint(line, 1.0), LINE, None);
            }
        }
        self.text(Vector2 { X: left, Y: top }, &title, colors.hub_text);
        let detail_color = colors.hub_detail.unwrap_or(colors.hub_text);
        self.text(Vector2 { X: left, Y: top + title_height }, &detail.0, detail_color);
    }
}

const HARD_SHADOW: Vector2 = Vector2 { X: 7.0, Y: 9.0 };
const SHADOW_CENTRE: Vector2 = Vector2 { X: 0.0, Y: 12.0 };
const SHADOW_RADIUS: f32 = OUTER + 28.0;

fn centre() -> Matrix3x2 {
    Matrix3x2::translation(SIDE / 2.0, SIDE / 2.0)
}

fn ellipse(point: Vector2, radius: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point, radiusX: radius, radiusY: radius }
}
