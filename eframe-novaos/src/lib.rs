//! `eframe` shim for NovaOS.
//!
//! Implements the storytold eframe fork's API surface that the Craft apps
//! use — [`App`] (logic/ui passes), [`NativeOptions`], [`Frame`],
//! [`ViewportHooks`], [`run_native`] — on top of the NovaOS window system
//! (kernel GL compositor) instead of winit/wgpu/glow.  The real fork's
//! `egui_wgpu` is re-exported unchanged so crates like `craft::gpu` can keep
//! configuring it.

pub mod egui_wgpu {
    pub use egui_wgpu::*;
}

/// Re-export of the fork's `wgpu` so apps can match on `DeviceType` etc.
/// On NovaOS the real wgpu device is never created, but the types are needed
/// at compile time for the apps' GPU probing code.
pub mod wgpu {
    pub use egui_wgpu::wgpu::*;
}

pub use egui_wgpu::WgpuSetup;
pub use winit;

use egui_novaos::hostapp::{HostApp, HostFrame};
use std::sync::Arc;

pub type Result<T = ()> = std::result::Result<T, Error>;

/// Subset of the fork's error enum that the apps match on.
#[derive(Debug)]
pub enum Error {
    AppCreation(String),
    NoGl_CONTEXTConfigs(String),
    /// Configuration the NovaOS platform cannot provide (mirrors the fork).
    UnsupportedConfiguration(String),
    /// A wgpu error variant the apps match on with `eframe::Error::Wgpu(_)`.
    /// NovaOS never creates a wgpu device, so this is never constructed, but
    /// the variant must exist for the pattern match to compile.
    Wgpu(egui_wgpu::WgpuError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::AppCreation(reason) | Error::NoGl_CONTEXTConfigs(reason) | Error::UnsupportedConfiguration(reason) => {
                f.write_str(reason)
            }
            Error::Wgpu(err) => write!(f, "wgpu: {err}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(reason: String) -> Self {
        Error::AppCreation(reason)
    }
}

impl From<&str> for Error {
    fn from(reason: &str) -> Self {
        Error::AppCreation(reason.to_owned())
    }
}

impl From<DynError> for Error {
    fn from(reason: DynError) -> Self {
        Error::AppCreation(reason.to_string())
    }
}

/// Mirror of the fork's `App` trait: `ui` is the required pass, `logic` runs
/// before it and also when the window is hidden.
pub trait App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut Frame) {}

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame);

    fn raw_input_hook(&mut self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {}

    fn on_exit(&mut self) {}

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.125, 0.125, 0.125, 1.0]
    }

    fn save(&mut self, _storage: &mut dyn Storage) {}

    fn auto_save_interval(&self) -> core::time::Duration {
        core::time::Duration::from_secs(30)
    }

    fn persist_egui_memory(&self) -> bool {
        true
    }

    fn on_viewport_open_failed(&mut self, _failure: &ViewportOpenFailure) {}
}

/// The relationship of the root viewport to native windows.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RootViewportMode {
    #[default]
    Windowed,
    /// On NovaOS the root always owns the one window; child viewports fall
    /// back to in-window dialogs, so this is accepted but not distinguished.
    Windowless,
}

/// Resource that failed while opening a document viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportOpenFailure {
    pub stage: ViewportOpenStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportOpenStage {
    Window,
    Surface,
}

/// Mirror of the fork's `Storage` trait (memory-only on NovaOS).
pub trait Storage {
    fn get_string(&self, key: &str) -> Option<String>;
    fn set_string(&mut self, key: &str, value: String);
    fn flush(&mut self) {}
}

/// Minimal in-memory storage handed to `App::save`.
#[derive(Default)]
pub struct MemoryStorage {
    pub map: std::collections::BTreeMap<String, String>,
}

impl Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.map.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.map.insert(key.to_owned(), value);
    }
}

/// Info about the integration (subset of the fork's `IntegrationInfo`).
#[derive(Clone, Debug)]
pub struct IntegrationInfo {
    pub system_theme: Option<Theme>,
    /// Seconds of CPU time on the previous frame. NovaOS does not measure it,
    /// so apps' diagnostics see `None` and skip the field.
    pub cpu_usage: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

/// The per-frame handle the app receives.
pub struct Frame {
    pub info: IntegrationInfo,
    wgpu_render_state: Option<egui_wgpu::RenderState>,
}

impl Frame {
    pub fn new() -> Self {
        Self {
            info: IntegrationInfo { system_theme: Some(Theme::Dark), cpu_usage: None },
            wgpu_render_state: None,
        }
    }

    pub fn is_web(&self) -> bool {
        false
    }

    pub fn info(&self) -> &IntegrationInfo {
        &self.info
    }

    pub fn info_mut(&mut self) -> &mut IntegrationInfo {
        &mut self.info
    }

    /// NovaOS renders through the kernel compositor; no real wgpu device.
    pub fn wgpu_render_state(&self) -> Option<&egui_wgpu::RenderState> {
        self.wgpu_render_state.as_ref()
    }

    /// NovaOS owns windows; dialog attachment is not provided, so the apps'
    /// dialog bookkeeping sees nothing attached and falls back gracefully.
    pub fn winit_window(&self) -> Option<&Arc<winit::window::Window>> {
        None
    }

    pub fn set_window_title(&self, _title: &str) {}
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

// craft-ui-shell's embed::before_ui needs a window handle to route native
// dialogs. NovaOS has no winit window, so report an unsupported handle; the
// shell checks the result and falls back to in-window dialogs.
impl winit::raw_window_handle::HasWindowHandle for Frame {
    fn window_handle(&self) -> std::result::Result<winit::raw_window_handle::WindowHandle<'_>, winit::raw_window_handle::HandleError> {
        Err(winit::raw_window_handle::HandleError::NotSupported)
    }
}

impl winit::raw_window_handle::HasDisplayHandle for Frame {
    fn display_handle(&self) -> std::result::Result<winit::raw_window_handle::DisplayHandle<'_>, winit::raw_window_handle::HandleError> {
        Err(winit::raw_window_handle::HandleError::NotSupported)
    }
}

// The real raw-window-handle 0.6 trait — craft-ui-shell's embed::before_ui is
// generic over this one, so Frame must implement it even though NovaOS has no
// native window to expose.
impl raw_window_handle::HasWindowHandle for Frame {
    fn window_handle(&self) -> std::result::Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl raw_window_handle::HasDisplayHandle for Frame {
    fn display_handle(&self) -> std::result::Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

/// Data given to the app creator.
pub struct CreationContext<'a> {
    pub egui_ctx: egui::Context,
    pub integration_info: IntegrationInfo,
    pub storage: Option<&'a dyn Storage>,
    /// NovaOS renders through the kernel compositor, not a real wgpu device,
    /// so apps' `if let Some(state) = &cc.wgpu_render_state` GPU probe simply
    /// sees `None` and falls back to the software-drawing path gracefully.
    pub wgpu_render_state: Option<egui_wgpu::RenderState>,
}

impl<'a> CreationContext<'a> {
    fn new(egui_ctx: egui::Context) -> Self {
        Self {
            egui_ctx,
            integration_info: IntegrationInfo { system_theme: Some(Theme::Dark), cpu_usage: None },
            storage: None,
            wgpu_render_state: None,
        }
    }

    /// Root winit window. NovaOS owns the window in the kernel shim, so apps
    /// that try to attach native children see `None` and fall back gracefully.
    pub fn winit_window(&self) -> Option<&Arc<winit::window::Window>> {
        None
    }
}

/// Matches the fork's `DynError = Box<dyn Error + Send + Sync>`: upstream app
/// creators return boxed dyn errors, so the creator signature must use it.
pub type DynError = Box<dyn std::error::Error + Send + Sync>;

pub type AppCreator<'a> = Box<dyn FnOnce(&CreationContext<'_>) -> std::result::Result<Box<dyn App>, DynError> + 'a>;

/// Mirror of the fork's `ViewportWindowKey` (never constructed on NovaOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewportWindowKey {
    viewport_id: egui::ViewportId,
    window_id: winit::window::WindowId,
    incarnation: core::num::NonZeroU64,
}

impl ViewportWindowKey {
    pub fn viewport_id(&self) -> egui::ViewportId {
        self.viewport_id
    }

    pub fn window_id(&self) -> winit::window::WindowId {
        self.window_id
    }

    pub fn incarnation(&self) -> core::num::NonZeroU64 {
        self.incarnation
    }
}

/// Mirror of the fork's `ViewportHooks`.
pub trait ViewportHooks: Send + Sync {
    fn window_created(&self, _viewport: egui::ViewportId, _window: &winit::window::Window) {}
    fn window_destroyed(&self, _viewport: egui::ViewportId) {}
    fn window_attached(&self, _key: ViewportWindowKey, _window: std::sync::Weak<winit::window::Window>) {}
    fn window_detached(&self, _key: ViewportWindowKey) {}
    fn raw_input(&self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {}
}

static HOOKS: std::sync::RwLock<Option<Arc<dyn ViewportHooks>>> = std::sync::RwLock::new(None);

/// Window options (subset of the fork's `NativeOptions`).
pub struct NativeOptions {
    pub viewport: egui::ViewportBuilder,
    #[cfg(not(target_arch = "wasm32"))]
    pub root_viewport_mode: RootViewportMode,
    pub wgpu_options: egui_wgpu::WgpuConfiguration,
    pub viewport_hooks: Option<Arc<dyn ViewportHooks>>,
    /// Accepted but ignored: NovaOS has no winit event loop to configure.
    pub event_loop_builder: Option<EventLoopBuilderHook>,
}

pub type EventLoopBuilderHook = Box<dyn FnMut(&mut winit::event_loop::EventLoopBuilder) + Send>;

impl Clone for NativeOptions {
    // The event-loop hook is not cloneable and never used on NovaOS; a clone
    // drops it (as the fork does not either — its hook lives behind X11 cfgs).
    fn clone(&self) -> Self {
        Self {
            viewport: self.viewport.clone(),
            root_viewport_mode: self.root_viewport_mode,
            wgpu_options: self.wgpu_options.clone(),
            viewport_hooks: self.viewport_hooks.clone(),
            event_loop_builder: None,
        }
    }
}

impl Default for NativeOptions {
    fn default() -> Self {
        Self {
            viewport: egui::ViewportBuilder::default(),
            root_viewport_mode: RootViewportMode::default(),
            wgpu_options: egui_wgpu::WgpuConfiguration::default(),
            viewport_hooks: None,
            event_loop_builder: None,
        }
    }
}

pub mod icon_data {
    use egui::IconData;

    /// Mirrors the fork's loader, but NovaOS builds carry no window icon.
    #[derive(Debug)]
    pub struct IconError;

    impl std::fmt::Display for IconError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("window icons are not supported on NovaOS")
        }
    }

    pub fn from_png_bytes(_png_bytes: &[u8]) -> Result<IconData, IconError> {
        Err(IconError)
    }
}

/// Bridge from the fork's `App` to the NovaOS host driver.
struct HostAdapter {
    app: Box<dyn App>,
    frame: Frame,
}

impl HostApp for HostAdapter {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Ok(hooks) = HOOKS.read() {
            if let Some(hooks) = hooks.as_ref() {
                hooks.raw_input(ctx, raw);
            }
        }
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut HostFrame) {
        self.app.logic(ctx, &mut self.frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut HostFrame) {
        self.app.ui(ui, &mut self.frame);
    }

    fn on_exit(&mut self) {
        self.app.on_exit();
    }

    fn clear_color(&self) -> [u8; 3] {
        let [r, g, b, _a] = self.app.clear_color(&egui::Visuals::dark());
        [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
    }

    fn window_size(&self) -> (u32, u32) {
        // `with_inner_size` is the requested client area (captured in
        // run_native); otherwise the upstream default.
        let sz = INNER_SIZE.get().copied().unwrap_or([1280.0, 800.0]);
        (sz[0] as u32, sz[1] as u32)
    }
}

/// `ViewportBuilder` is opaque-ish; capture `with_inner_size` here so the
/// window opens with what the app asked for.
static INNER_SIZE: std::sync::OnceLock<[f32; 2]> = std::sync::OnceLock::new();

/// Run the app on NovaOS.  Signature matches the fork's `run_native`.
pub fn run_native(
    app_name: &str,
    native_options: NativeOptions,
    app_creator: AppCreator<'_>,
) -> Result<()> {
    // Install viewport hooks first: the app's raw_input hook runs per frame.
    *HOOKS.write().unwrap() = native_options.viewport_hooks.clone();

    // Remember the requested client size for the driver.
    let requested = native_options
        .viewport
        .inner_size
        .map(|v| [v.x, v.y])
        .unwrap_or([1280.0, 800.0]);
    let _ = INNER_SIZE.set(requested);

    let mut title = String::from(app_name);
    title.push_str(" — NovaOS");

    let ctx = egui::Context::default();
    let cc = CreationContext::new(ctx.clone());
    let app = app_creator(&cc)?;
    // The app creator installs the craft runtime (command-board registry,
    // fonts, keymap) onto `cc.egui_ctx`.  The host driver MUST reuse that
    // exact context: a bare Context has no command registry, and the first
    // `app.ui()` pass dereferences an empty board -> null vtable crash.
    egui_novaos::hostapp::run_host_app(
        &title,
        Box::new(HostAdapter { app, frame: Frame::new() }),
        Some(ctx),
    );
    Ok(())
}

/// NovaOS PE entry point.  NovaOS's loader jumps to `AddressOfEntryPoint`
/// directly and ships no MSVC CRT, so the shim provides the startup the
/// linker's `/ENTRY:mainCRTStartup` points at and forwards to rustc's
/// generated `main` (which runs the std runtime and calls the app's `main`).
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> i32 {
    extern "C" {
        fn main(argc: i32, argv: *const *const u8) -> i32;
    }
    unsafe { main(0, core::ptr::null()) }
}
