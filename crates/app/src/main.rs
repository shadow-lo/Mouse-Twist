//! MouseTwist: hold a mouse button to open a radial menu at the cursor.

// Without a console window. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod autostart;
mod backdrop;
mod editor;
mod hook;
mod installed;
mod launch;
mod logos;
mod mark;
mod painter;
mod settings;
mod taskbar;
mod themes;
mod tray;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use backdrop::Backdrop;
use mousetwist_core::config::Config;
use mousetwist_core::edit::Setting;
use mousetwist_core::geometry::{Point, Rect};
use mousetwist_core::machine::{Action, Choice, Machine};
use mousetwist_core::menu::{List, Run, Tab, theme_tabs};
use mousetwist_core::motion::Pose;
use mousetwist_core::theme::Theme;
use painter::Painter;
use themes::Library;
use tray::Tray;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Result, w};

const HOLD_TIMER: usize = 1;
const RELOAD_TIMER: usize = 2;
/// Saving a file causes several change events; wait until they are over.
const RELOAD_DELAY_MS: u32 = 200;
const ESCAPE_KEY: i32 = 1;

/// Time until the first picture of a movement.
const FRAME_MS: f32 = 16.0;

const MSG_CONFIG_CHANGED: u32 = WM_APP + 10;
const MSG_QUIT: u32 = WM_APP + 11;
const MSG_FILES_READ: u32 = WM_APP + 12;
const MSG_LOGOS_READ: u32 = WM_APP + 13;

/// Recent files of the folder in one slice.
struct Files {
    slice: usize,
    /// Number of the opening they belong to.
    opening: u32,
    tabs: std::result::Result<Vec<Tab>, String>,
}

struct App {
    window: HWND,
    options: Options,
    config: Config,
    theme: Theme,
    /// Last problems shown to the user, so that they are not repeated.
    config_error: Option<String>,
    theme_error: Option<String>,
    tray: Tray,
    /// `None` after a graphics error or new settings; created when needed.
    painter: Option<Painter>,
    scale: f32,
    /// Corner of the open window on the screen.
    corner: (i32, i32),
    machine: Machine,
    visible: bool,
    pose: Pose,
    /// When the last picture was drawn, while something is moving.
    moving: Option<Instant>,
    animated: bool,
    /// Counts how often the wheel was opened.
    opening: u32,
    files: (Sender<Files>, Receiver<Files>),
}

impl App {
    fn message_loop(&mut self) {
        let mut msg = MSG::default();
        loop {
            if self.moving.is_some() {
                // Input first, so that a movement never delays a choice.
                if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    self.draw();
                    // Waits for the next picture of the screen.
                    let _ = unsafe { DwmFlush() };
                    continue;
                }
            } else if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
                return;
            }
            match msg.message {
                hook::MSG_PRESS => self.press(hook::message_point(msg.lParam)),
                hook::MSG_MOVE => {
                    let action = self.machine.moved_to(hook::take_move());
                    self.apply(action);
                }
                hook::MSG_RELEASE => self.release(hook::message_point(msg.lParam)),
                WM_TIMER if msg.wParam.0 == HOLD_TIMER => self.open(),
                WM_TIMER if msg.wParam.0 == RELOAD_TIMER => self.reload(),
                hook::MSG_CLICK => {
                    let action = self.machine.click(hook::message_point(msg.lParam));
                    self.apply(action);
                }
                hook::MSG_RIGHT_CLICK => {
                    let action = self.machine.right_click(hook::message_point(msg.lParam));
                    self.apply(action);
                }
                hook::MSG_SCROLL => {
                    let action = self.machine.scroll(msg.wParam.0 as i32);
                    self.apply(action);
                }
                MSG_FILES_READ => self.show_files(),
                MSG_LOGOS_READ => self.show_logos(),
                WM_HOTKEY => {
                    let action = self.machine.cancel();
                    self.apply(action);
                }
                MSG_CONFIG_CHANGED => self.reload_later(),
                MSG_QUIT | WM_QUIT => return,
                _ => {
                    unsafe { DispatchMessageW(&msg) };
                }
            }
        }
    }

    fn press(&mut self, point: Point) {
        // Only possible if the previous release never arrived.
        if self.visible && !self.machine.is_latched() {
            self.hide();
        }
        let action = self.machine.press(point);
        self.apply(action);
    }

    fn open(&mut self) {
        let started = Instant::now();
        self.stop_timer();
        let Some(cursor) = self.machine.cursor() else { return };
        let (screen, dpi_scale) = screen_at(cursor);
        let action = self.machine.open(screen, dpi_scale);
        self.apply(action);
        if self.options.timing {
            // Returns once the compositor has put the wheel on screen.
            let _ = unsafe { DwmFlush() };
            println!("Açılış: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn release(&mut self, point: Point) {
        self.stop_timer();
        let action = self.machine.release(point);
        self.apply(action);
    }

    fn apply(&mut self, action: Action) {
        hook::set_menu(self.machine.is_open(), self.machine.is_latched());
        match action {
            Action::None => {}
            Action::StartTimer => {
                unsafe { SetTimer(Some(self.window), HOLD_TIMER, self.config.trigger.hold_ms, None) };
            }
            Action::OpenNow => self.open(),
            Action::Replay => hook::replay_click(),
            Action::Show { centre, scale } => self.show(centre, scale),
            Action::Redraw => self.draw(),
            Action::Choose(choice) => {
                self.choose(choice);
                self.draw();
            }
            Action::Close(choice) => {
                self.hide();
                if let Some(choice) = choice {
                    self.launch(&choice);
                }
            }
        }
    }

    fn launch(&self, choice: &Choice) {
        launch::run(&choice.label, &choice.run, &self.options.config, self.tray);
    }

    /// Carries out a choice that leaves the wheel open.
    fn choose(&mut self, choice: Choice) {
        let Some(slice) = self.machine.arc_slice() else { return };
        match choice.run {
            Run::List(List::Recent { path }) => self.read_files(slice, path),
            Run::List(list) => self.show_list(slice, &list),
            Run::Set(setting) => {
                let list = if matches!(setting, Setting::Theme(_)) { List::Themes } else { List::Modes };
                self.set(setting);
                self.show_list(slice, &list);
            }
            _ => self.launch(&choice),
        }
    }

    fn show_list(&mut self, slice: usize, list: &List) {
        let tabs = match list {
            List::Themes => {
                let library = Library::read(&themes::folder(&self.options.config));
                let entries = library.entries.iter();
                let themes = entries.map(|entry| (entry.id.as_str(), entry.theme.name.as_str(), entry.theme.swatch()));
                Some(theme_tabs(&self.config.theme, themes))
            }
            list => list.tabs(&self.config),
        };
        if let Some(tabs) = tabs {
            self.machine.show_list(slice, tabs);
        }
    }

    /// Reading a folder can be slow, so the current tabs stay until it is done.
    fn read_files(&self, slice: usize, path: String) {
        let (sender, opening, window) = (self.files.0.clone(), self.opening, self.window.0 as isize);
        std::thread::spawn(move || {
            let _ = sender.send(Files { slice, opening, tabs: launch::recent_files(&path) });
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), MSG_FILES_READ, WPARAM(0), LPARAM(0)) };
        });
    }

    fn show_files(&mut self) {
        while let Ok(files) = self.files.1.try_recv() {
            if files.opening != self.opening || !self.machine.is_open() {
                continue;
            }
            match files.tabs {
                Ok(tabs) => {
                    let action = self.machine.show_list(files.slice, tabs);
                    self.apply(action);
                }
                Err(error) => self.tray.notify("Son dosyalar gösterilemedi", &error),
            }
        }
    }

    /// The wheel does not wait for the logos; they appear when they are there.
    fn read_logos(&self) {
        let window = self.window.0 as isize;
        logos::request(&self.config.slices, move || {
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), MSG_LOGOS_READ, WPARAM(0), LPARAM(0)) };
        });
    }

    fn show_logos(&mut self) {
        self.load_painter();
        if self.visible {
            self.draw();
        } else {
            self.warm_up();
        }
    }

    /// Prepares the pictures of the slices again.
    fn load_painter(&mut self) {
        let loaded = self.painter.as_mut().map(|painter| painter.load(&self.theme, &self.config.slices));
        if let Some(Err(_)) = loaded {
            // Drawing creates a new one.
            self.painter = None;
        }
        if self.visible {
            self.look_behind();
        }
    }

    /// Applies a setting at once and writes it to the file.
    fn set(&mut self, setting: Setting) {
        match &setting {
            Setting::Theme(id) => {
                match themes::load(&themes::folder(&self.options.config), id) {
                    Ok(theme) => self.theme = theme,
                    Err(error) => return self.tray.notify("Tema açılamadı", &error),
                }
                self.config.theme.clone_from(id);
                self.machine.set_wheel(self.theme.wheel(self.config.slices.len()));
                self.load_painter();
            }
            Setting::Mode(mode) => {
                self.config.trigger.mode = *mode;
                self.machine.set_mode(*mode);
            }
            // The wheel does not offer these.
            Setting::Button(_) | Setting::HoldMs(_) | Setting::Animations(_) | Setting::ExcludedApps(_) => {}
        }
        if let Err(error) = settings::save(&self.options.config, setting) {
            self.tray.notify("Ayar kaydedilemedi", &error);
        }
    }

    fn draw(&mut self) {
        let (scene, slices) = (self.machine.scene(), self.config.slices.len());
        let now = Instant::now();
        let moving = if self.animated {
            let passed = self.moving.map_or(FRAME_MS, |last| (now - last).as_secs_f32() * 1000.0);
            self.pose.advance(&scene, slices, passed, &self.theme.animation)
        } else {
            self.pose.settle(&scene, slices);
            false
        };
        self.moving = moving.then_some(now);
        let pose = self.pose.clone();
        self.paint(|painter| painter.draw(&scene, &pose));
    }

    fn show(&mut self, centre: Point, scale: f32) {
        self.scale = scale;
        self.opening = self.opening.wrapping_add(1);
        let side = painter::side(scale) as i32;
        let (x, y) = (centre.x.round() as i32 - side / 2, centre.y.round() as i32 - side / 2);
        self.corner = (x, y);
        self.animated = self.config.animations && animations_wanted();
        self.pose = Pose::default();
        self.moving = None;
        self.look_behind();
        self.draw();
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, side, side, flags);
            // The wheel never takes focus, so Esc is claimed only while it is open.
            let _ = RegisterHotKey(Some(self.window), ESCAPE_KEY, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
        }
        self.visible = true;
    }

    /// Translucent themes blur what is behind the wheel. Without that picture
    /// the slices are only translucent.
    fn look_behind(&mut self) {
        if !self.theme.effects.blur {
            return;
        }
        let ((x, y), side) = (self.corner, painter::side(self.scale));
        let backdrop = Backdrop::capture(x, y, side, self.visible.then_some(self.window)).ok();
        self.paint(|painter| painter.set_backdrop(backdrop.as_ref()));
    }

    fn hide(&mut self) {
        self.visible = false;
        self.moving = None;
        unsafe {
            let _ = UnregisterHotKey(Some(self.window), ESCAPE_KEY);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
        self.paint(|painter| {
            painter.set_backdrop(None)?;
            painter.clear()
        });
    }

    /// The graphics device can disappear, for example after a driver update or
    /// sleep. In that case everything is created again and drawn once more.
    fn paint(&mut self, draw: impl Fn(&mut Painter) -> Result<()>) {
        let mut result = Ok(());
        for _ in 0..2 {
            result = self.try_paint(&draw);
            if result.is_ok() {
                return;
            }
            // A window accepts a new painter only after the old one is gone.
            self.painter = None;
        }
        if let Err(error) = result {
            self.tray.notify("Çark çizilemedi", &error.message());
        }
    }

    fn try_paint(&mut self, draw: impl Fn(&mut Painter) -> Result<()>) -> Result<()> {
        if self.painter.is_none() {
            self.painter = Some(Painter::new(Some(self.window), &self.theme, &self.config.slices)?);
        }
        let Some(painter) = &mut self.painter else { return Ok(()) };
        painter.resize(self.scale)?;
        draw(painter)
    }

    /// Draws once while hidden, so the next opening is as fast as the rest.
    fn warm_up(&mut self) {
        let scene = self.machine.scene();
        let pose = Pose::settled(&scene, self.config.slices.len());
        self.paint(|painter| {
            painter.draw(&scene, &pose)?;
            painter.clear()
        });
    }

    fn reload_later(&self) {
        unsafe { SetTimer(Some(self.window), RELOAD_TIMER, RELOAD_DELAY_MS, None) };
    }

    fn reload(&mut self) {
        // The open wheel must not change; the timer fires again.
        if !self.machine.is_idle() || hook::held() {
            return;
        }
        let _ = unsafe { KillTimer(Some(self.window), RELOAD_TIMER) };
        match settings::load(&self.options.config) {
            Ok(config) => {
                self.config_error = None;
                let theme = self.load_theme(&config.theme);
                if config != self.config || theme != self.theme {
                    self.machine = machine(&config, &theme);
                    hook::set_trigger(config.trigger.button);
                    apps::set_excluded(&config.trigger.excluded_apps);
                    (self.config, self.theme) = (config, theme);
                    self.painter = None;
                    self.warm_up();
                    self.read_logos();
                }
            }
            Err(error) => self.report_config(error),
        }
    }

    /// The theme with this id. If it cannot be used, the current one stays, or
    /// the usual one takes its place.
    fn load_theme(&mut self, id: &str) -> Theme {
        match themes::load(&themes::folder(&self.options.config), id) {
            Ok(theme) => {
                self.theme_error = None;
                theme
            }
            Err(error) => {
                if self.theme_error.as_ref() != Some(&error) {
                    self.tray.notify("Tema kullanılamıyor", &error);
                    self.theme_error = Some(error);
                }
                if id == self.config.theme { self.theme.clone() } else { Theme::default() }
            }
        }
    }

    fn report_config(&mut self, error: String) {
        if self.config_error.as_ref() != Some(&error) {
            self.tray.notify("Ayar dosyasında hata, son geçerli ayarlar kullanılıyor", &error);
            self.config_error = Some(error);
        }
    }

    fn stop_timer(&self) {
        let _ = unsafe { KillTimer(Some(self.window), HOLD_TIMER) };
    }
}

/// False if animations are switched off in the settings of Windows.
fn animations_wanted() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

fn machine(config: &Config, theme: &Theme) -> Machine {
    let wheel = theme.wheel(config.slices.len());
    Machine::new(wheel, config.trigger.mode, config.slices.clone())
}

/// Bounds and scale of the monitor under a point.
fn screen_at(point: Point) -> (Rect, f32) {
    unsafe {
        let point = POINT { x: point.x as i32, y: point.y as i32 };
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let r = info.rcMonitor;
        let bounds = Rect { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 };
        (bounds, dpi as f32 / 96.0)
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("MouseTwistWheel"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("MouseTwist"),
            WS_POPUP,
            0,
            0,
            painter::SIDE as i32,
            painter::SIDE as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

struct Options {
    config: PathBuf,
    /// Print how long each opening took.
    timing: bool,
    /// Show the settings window instead of the wheel.
    settings: bool,
}

const USAGE: &str = "Kullanım: mousetwist [--settings] [--config <dosya>] [--timing]";

fn parse_args() -> std::result::Result<Options, String> {
    let (mut config, mut timing, mut settings) = (None, false, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--timing") => timing = true,
            Some("--settings") => settings = true,
            Some("--config") => {
                let path = args.next().ok_or(format!("--config için dosya eksik\n{USAGE}"))?;
                config = Some(std::path::absolute(path).map_err(|error| error.to_string())?);
            }
            _ => return Err(format!("Bilinmeyen seçenek: {}\n{USAGE}", arg.display())),
        }
    }
    let config = config.map_or_else(crate::settings::default_path, Ok)?;
    Ok(Options { config, timing, settings })
}

fn run(options: Options) -> std::result::Result<(), String> {
    settings::create_if_missing(&options.config)?;
    if options.settings {
        return editor::run(options.config);
    }
    unsafe {
        // Two hooks would fight over the same button. Held until the process ends.
        let _single = CreateMutexW(None, false, w!("Local\\MouseTwist"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err("MouseTwist zaten çalışıyor. Simgesi görev çubuğunun sağında.".into());
        }
    }
    // A place for own themes. Without it only the built-in ones are offered.
    let _ = std::fs::create_dir_all(themes::folder(&options.config));
    let loaded = settings::load(&options.config);
    start(options, loaded).map_err(|error| format!("MouseTwist başlatılamadı: {}", error.message()))
}

fn start(options: Options, loaded: std::result::Result<Config, String>) -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let (config, error) = match loaded {
        Ok(config) => (config, None),
        Err(error) => (Config::default(), Some(error)),
    };
    let window = create_window()?;
    let tray = Tray::start(options.config.clone(), window, MSG_QUIT)?;
    let mut app = App {
        window,
        machine: machine(&config, &Theme::default()),
        config,
        theme: Theme::default(),
        config_error: None,
        theme_error: None,
        tray,
        painter: None,
        scale: screen_at(Point::default()).1,
        corner: (0, 0),
        visible: false,
        pose: Pose::default(),
        moving: None,
        animated: true,
        opening: 0,
        files: channel(),
        options,
    };
    if let Some(error) = error {
        app.report_config(error);
    }
    let id = app.config.theme.clone();
    app.theme = app.load_theme(&id);
    app.machine = machine(&app.config, &app.theme);
    app.warm_up();
    app.read_logos();
    hook::set_trigger(app.config.trigger.button);
    apps::set_excluded(&app.config.trigger.excluded_apps);
    let result = hook::start(window).and_then(|()| {
        let folder = app.options.config.parent().unwrap_or(Path::new("."));
        settings::watch(folder, window, MSG_CONFIG_CHANGED)?;
        // Without this folder there are no themes that could change.
        let _ = settings::watch(&themes::folder(&app.options.config), window, MSG_CONFIG_CHANGED);
        app.message_loop();
        Ok(())
    });
    // Otherwise the icon would stay until the mouse passes over it.
    tray.remove();
    result
}

fn main() {
    // Libraries come from Windows only, not from the folder of the program,
    // which may be the one for downloads. The linker flag in `build.rs` does the
    // same for those that are loaded before this line.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if let Err(message) = parse_args().and_then(run) {
        unsafe { MessageBoxW(None, &HSTRING::from(message), w!("MouseTwist"), MB_OK | MB_ICONWARNING) };
        std::process::exit(1);
    }
}
