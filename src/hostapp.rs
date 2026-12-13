//! Generic host driver: runs a foreign `eframe`-style app (logic/ui pass trait)
//! on NovaOS, reusing the same window, input and renderer plumbing as our own
//! bundled apps.  Used by the `eframe` shim crate (`eframe-novaos`).

use crate::{gl_render, novaos, raster, vk_render};
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use std::collections::VecDeque;

/// What an `eframe`-style app must provide.  Mirrors the storytold eframe
/// fork's `App` trait (the `ui` pass receives a fresh root `Ui`).
pub trait HostApp: 'static {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {}
    fn logic(&mut self, ctx: &Context, frame: &mut HostFrame) {}
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut HostFrame);
    fn on_exit(&mut self) {}
    fn clear_color(&self) -> [u8; 3] {
        [32, 32, 32]
    }
    fn window_size(&self) -> (u32, u32) {
        (1280, 800)
    }
}

/// Opaque per-frame info passed to the app (title changes land here later).
pub struct HostFrame {
    pub win: i32,
    pub w: u32,
    pub h: u32,
}

struct Driver {
    ctx: Context,
    win: i32,
    w: u32,
    h: u32,
    fb: Vec<u32>,
    tex: raster::Textures,
    gl_tex: gl_render::GlTextures,
    vk: Option<vk_render::VkRenderer>,
    vk_failed: bool,
    events: VecDeque<Event>,
    pointer: Pos2,
    left_down: bool,
    right_down: bool,
    last_mouse_tick: u64,
    start_tick: u64,
    last_time: f64,
    need_paint: bool,
    busy: bool,
    app: Box<dyn HostApp>,
}

struct Global(core::cell::UnsafeCell<Option<Box<Driver>>>);
// Single-threaded: the WM calls back on the shell thread only.
unsafe impl Sync for Global {}
static GLOBAL: Global = Global(core::cell::UnsafeCell::new(None));

fn ticks() -> u64 {
    unsafe { novaos::nova_ticks() as u64 }
}

fn driver() -> Option<&'static mut Driver> {
    unsafe { (*GLOBAL.0.get()).as_deref_mut() }
}

unsafe extern "C" fn on_draw(_id: i32) {
    if let Some(d) = driver() {
        d.frame();
    }
}

unsafe extern "C" fn on_key(_id: i32, key: i32) {
    if key == 27 {
        novaos::nova_window_close(_id);
        return;
    }
    if let Some(d) = driver() {
        d.push_key(key);
    }
}

unsafe extern "C" fn on_mouse(_id: i32, x: i32, y: i32, buttons: i32) {
    if let Some(d) = driver() {
        d.push_mouse(x, y, buttons);
    }
}

impl Driver {
    fn push_key_pair(&mut self, key: egui::Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.events.push_back(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
    }

    /// NovaOS key codes: ASCII for printable keys, `0x100 | code` for the
    /// navigation cluster, `0x200 | ascii` for Ctrl+letter.
    fn push_key(&mut self, k: i32) {
        let modifiers = Modifiers::default();
        if let Some(c) = char::from_u32(k.max(0) as u32) {
            if !c.is_control() && k < 0x100 {
                self.events.push_back(Event::Text(c.to_string()));
                if c == '\r' {
                    self.push_key_pair(egui::Key::Enter, modifiers);
                    return;
                }
            }
        }
        const SHIFT: u32 = 0x100;
        const CTRL: u32 = 0x200;
        let (code, ctrl) = if k & 0x200 == 0x200 {
            (k & 0xFF, true)
        } else if k & 0x100 == 0x100 {
            (k & 0xFF, false)
        } else {
            (k, false)
        };
        let key = match code {
            0x01 => egui::Key::Enter,       // treated above, keep mapping anyway
            0x08 => egui::Key::Backspace,
            0x09 => egui::Key::Tab,
            0x1B => egui::Key::Escape,
            0x28 => egui::Key::ArrowDown,
            0x26 => egui::Key::ArrowUp,
            0x25 => egui::Key::ArrowLeft,
            0x27 => egui::Key::ArrowRight,
            0x24 => egui::Key::Home,
            0x23 => egui::Key::End,
            0x22 => egui::Key::PageDown,
            0x21 => egui::Key::PageUp,
            0x2E => egui::Key::Delete,
            0x70..=0x7B => match code as u8 - 0x70 + 1 {
                1 => egui::Key::F1,
                2 => egui::Key::F2,
                3 => egui::Key::F3,
                4 => egui::Key::F4,
                5 => egui::Key::F5,
                6 => egui::Key::F6,
                7 => egui::Key::F7,
                8 => egui::Key::F8,
                9 => egui::Key::F9,
                10 => egui::Key::F10,
                11 => egui::Key::F11,
                _ => egui::Key::F12,
            },
            _ => return,
        };
        let _ = SHIFT;
        let mods = Modifiers {
            ctrl,
            shift: false,
            alt: false,
            mac_cmd: false,
            command: ctrl,
        };
        self.push_key_pair(key, mods);
    }

    fn push_mouse(&mut self, x: i32, y: i32, buttons: i32) {
        let pos = Pos2::new(x as f32, y as f32);
        let moved = (pos - self.pointer).length() > 0.5;
        self.pointer = pos;
        if moved {
            self.events.push_back(Event::PointerMoved(pos));
        }
        let now = ticks();
        let l = buttons & 1 != 0;
        let r = buttons & 2 != 0;
        if l && !self.left_down {
            self.left_down = true;
            self.last_mouse_tick = now;
            self.events.push_back(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            });
        }
        if r && !self.right_down {
            self.right_down = true;
            self.last_mouse_tick = now;
            self.events.push_back(Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::default(),
            });
        }
    }

    fn frame(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.frame_inner();
        self.busy = false;
    }

    fn frame_inner(&mut self) {
        if self.events.is_empty() && !self.need_paint {
            return;
        }
        let now_t = ticks();
        let now = now_t.wrapping_sub(self.start_tick) as f64 / 100.0;
        let dt_ms = ((now - self.last_time) * 1000.0) as f32;
        self.last_time = now;

        // Synthesise button release after a short idle (kernel only reports
        // downs and drags).
        if self.left_down && now_t.wrapping_sub(self.last_mouse_tick) > 4 {
            self.left_down = false;
            self.events.push_back(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            });
        }
        if self.right_down && now_t.wrapping_sub(self.last_mouse_tick) > 4 {
            self.right_down = false;
            self.events.push_back(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Secondary,
                pressed: false,
                modifiers: Modifiers::default(),
            });
        }

        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(self.w as f32, self.h as f32),
            )),
            time: Some(now),
            max_texture_side: Some(2048),
            ..Default::default()
        };
        input.events = self.events.drain(..).collect();
        self.app.raw_input_hook(&self.ctx, &mut input);

        let bg = self.app.clear_color();
        let mut frame = HostFrame {
            win: self.win,
            w: self.w,
            h: self.h,
        };
        static TRACE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
        let step = TRACE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if step < 8 {
            crate::novaos::log("[wc] before run_ui\n");
        }
        let out = self.ctx.run_ui(input, |ui| {
            if step < 8 { crate::novaos::log("[wc] in logic\n"); }
            self.app.logic(ui.ctx(), &mut frame);
            if step < 8 { crate::novaos::log("[wc] in ui\n"); }
            self.app.ui(ui, &mut frame);
            if step < 8 { crate::novaos::log("[wc] ui done\n"); }
        });
        if step < 8 { crate::novaos::log("[wc] tessellate\n"); }

        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                self.tex.apply(*id, &delta.image, delta.pos);
            }
            self.gl_tex.mark_dirty(*id);
            if let Some(vk) = &mut self.vk {
                vk.mark_dirty(*id);
            }
        }
        for id in &out.textures_delta.free {
            self.tex.free(*id);
            self.gl_tex.forget(*id);
            if let Some(vk) = &mut self.vk {
                vk.forget(*id);
            }
        }

        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);

        // GL path (the kernel rasterises on the GPU side).  Full redraw: the
        // upstream UI is complex enough that per-vertex dirty tracking is
        // cheaper skipped than half-correct.
        unsafe {
            novaos::nova_gl_dirty_all();
        }
        self.gl_tex.sync(&self.tex);
        if step < 8 { crate::novaos::log("[wc] gl render\n"); }
        gl_render::render(self.win, self.w as usize, self.h as usize, &prims, &self.gl_tex, bg);
        if step < 8 { crate::novaos::log("[wc] frame done\n"); }

        self.need_paint = out
            .viewport_output
            .values()
            .any(|v| v.repaint_delay < core::time::Duration::from_millis(400));
        if self.need_paint || dt_ms as u64 > 15 {
            unsafe { novaos::nova_window_present(self.win) };
        }
        let _ = dt_ms;
    }
}

/// Window metrics mirrored from kernel/wm.cpp (rounded-corner radius and the
/// title bar height the WM insets the client area by).
fn wm_insets(scr_w: i32) -> (i32, i32) {
    if scr_w < 1440 {
        (8, 32)
    } else {
        (12, 44)
    }
}

/// Create the window, install callbacks and hand over to the WM.  Does not
/// return until `nova_exit` is called by the caller.
pub fn run_host_app(title: &str, app: Box<dyn HostApp>, shared_ctx: Option<Context>) -> i32 {
    let probe = unsafe { novaos::nova_color(255, 0, 0) };
    let _order = if probe == 0x00FF_0000 {
        raster::Order::Rgb
    } else {
        raster::Order::Bgr
    };
    let (w, h) = app.window_size();
    let scr_w = unsafe { novaos::nova_width() } as i32;
    let scr_h = unsafe { novaos::nova_height() } as i32;
    let (radius, title_h) = wm_insets(scr_w);
    let inset = radius - 2;
    let win_w = w as i32 + 2 * inset;
    let win_h = h as i32 + title_h + inset;
    let x = ((scr_w - win_w) / 2).max(20);
    let y = ((scr_h - win_h) / 2).max(40);

    let ctitle = novaos::cstr(title);
    let id = unsafe { novaos::nova_window_create(ctitle.as_ptr(), x, y, win_w, win_h) };
    if id < 0 {
        novaos::log("eframe: nova_window_create failed\n");
        return 1;
    }

    let ctx = match shared_ctx {
        Some(c) => c, // app creator already installed the craft runtime + fonts
        None => {
            // Bare host (no eframe shim): provide a minimal dark CJK context.
            let c = Context::default();
            c.set_visuals(egui::Visuals::dark());
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "noto_cjk_sc".to_owned(),
                std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/cjk-subset.otf"
                ))),
            );
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .push("noto_cjk_sc".to_owned());
            }
            c.set_fonts(fonts);
            c
        }
    };

    let mut d = Box::new(Driver {
        ctx,
        win: id,
        w,
        h,
        fb: Vec::new(),
        tex: raster::Textures::new(),
        gl_tex: gl_render::GlTextures::new(),
        vk: None,
        vk_failed: false,
        events: VecDeque::new(),
        pointer: Pos2::ZERO,
        left_down: false,
        right_down: false,
        last_mouse_tick: 0,
        start_tick: ticks(),
        last_time: 0.0,
        need_paint: true,
        busy: false,
        app,
    });
    d.frame(); // first frame builds the font atlas
    unsafe {
        novaos::nova_app_callbacks(id, Some(on_draw), Some(on_key), Some(on_mouse));
    }
    novaos::log("eframe: window ");
    novaos::log_u64(id as u64);
    novaos::log(" ready\n");
    unsafe {
        *GLOBAL.0.get() = Some(d);
    }
    0
}
