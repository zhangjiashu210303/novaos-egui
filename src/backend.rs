//! NovaOS platform backend for egui.
//!
//! Responsibilities:
//! * own the `nova_window_*` surface (one HWND-less WM_APP window),
//! * translate NovaOS key/mouse callbacks into `egui::Event`s,
//! * drive `Context::run_pass` + `tessellate` once per WM paint call,
//! * rasterize into a local ARGB buffer and hand it to `nova_window_blit`.
//!
//! The NovaOS window manager calls `draw` from its compositor, which runs while
//! this process is alive. Following the SDK convention used by NovaOffice and
//! NovaPaint, the app registers callbacks, paints one frame, and returns; the
//! PE image (and our leaked state) stays mapped, so later paints still work.

use crate::{gl_render, novaos, raster, ui, vk_render};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use std::cell::UnsafeCell;
use std::collections::VecDeque;

pub const WIN_W: usize = 1000;
pub const WIN_H: usize = 700;

/// Chosen at build time by `build.rs` (see EGUI_API in build.rs).
pub const DEFAULT_API: u8 = include!(concat!(env!("OUT_DIR"), "/api.txt"));

/// Which renderer turns egui's meshes into pixels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Api {
    /// Per-pixel CPU rasterizer in this crate, blitted with nova_window_blit.
    Cpu,
    /// Kernel software OpenGL (immediate mode, textured triangles).
    Gl,
    /// Kernel software Vulkan (command buffer, pipeline, push-constant MVP).
    Vk,
}

impl Api {
    pub fn name(self) -> &'static str {
        match self {
            Api::Cpu => "CPU raster.rs",
            Api::Gl => "OpenGL (内核)",
            Api::Vk => "Vulkan (内核)",
        }
    }
}

struct Global(UnsafeCell<Option<Box<App>>>);
// Single-threaded: the WM calls back on the shell thread only.
unsafe impl Sync for Global {}
static GLOBAL: Global = Global(UnsafeCell::new(None));

fn app() -> Option<&'static mut App> {
    unsafe { (*GLOBAL.0.get()).as_deref_mut() }
}

pub struct App {
    pub ctx: egui::Context,
    pub win: i32,
    pub w: usize,
    pub h: usize,
    pub fb: Vec<u32>,
    pub tex: raster::Textures,
    pub order: raster::Order,
    events: VecDeque<Event>,
    left_down: bool,
    right_down: bool,
    pointer: Pos2,
    last_mouse_tick: u32,
    start_tick: u32,
    last_time: f64,
    /// False when egui reported "no repaint needed" and no input arrived, so the
    /// WM's periodic paint call can be answered by keeping the existing surface.
    need_paint: bool,
    /// Which renderer draws this frame.
    api: Api,
    gl_tex: gl_render::GlTextures,
    vk: Option<vk_render::VkRenderer>,
    vk_failed: bool,
    /// Per-primitive content hashes from the previous frame.  Comparing them
    /// lets us redraw only the tiles whose content changed, reusing the rest of
    /// the persistent framebuffer (tile-level compositing).
    prev_prim_hashes: Vec<u64>,
    /// Previous frame's per-primitive bounding boxes, so a moved primitive
    /// dirties both its old and new location (else stale pixels remain).
    prev_prim_boxes: Vec<(i32, i32, i32, i32)>,
    /// Previous frame's per-vertex fingerprints for localised diffing.
    prev_vertices: Vec<Vec<(u64, f32, f32)>>,
    /// Force the next frame to redraw everything (window init / bg change).
    force_full: bool,
    pub state: ui::State,
    busy: bool,
}

/// Tight pixel bounding box of a primitive's own geometry.  We deliberately
/// do NOT use `clip_rect`: egui sets that to the enclosing panel (often the
/// whole screen), so it would make every change a full-screen redraw.
fn prim_bbox(p: &egui::ClippedPrimitive) -> (i32, i32, i32, i32) {
    use egui::epaint::Primitive;
    match &p.primitive {
        Primitive::Mesh(m) if !m.vertices.is_empty() => {
            let mut x0 = f32::INFINITY;
            let mut y0 = f32::INFINITY;
            let mut x1 = f32::NEG_INFINITY;
            let mut y1 = f32::NEG_INFINITY;
            for v in &m.vertices {
                if v.pos.x < x0 { x0 = v.pos.x; }
                if v.pos.y < y0 { y0 = v.pos.y; }
                if v.pos.x > x1 { x1 = v.pos.x; }
                if v.pos.y > y1 { y1 = v.pos.y; }
            }
            (x0 as i32, y0 as i32, (x1 as i32) + 1, (y1 as i32) + 1)
        }
        Primitive::Clear(r) => {
            (r.min.x as i32, r.min.y as i32, r.max.x as i32, r.max.y as i32)
        }
        _ => (0, 0, 0, 0),
    }
}

/// Per-vertex fingerprints of a primitive.  Lets us localise a change within
/// one big batched mesh (egui merges every glyph using one font into a single
/// mesh spanning the screen) down to the exact vertices that moved.
fn prim_vertices(p: &egui::ClippedPrimitive) -> Vec<(u64, f32, f32)> {
    use egui::epaint::Primitive;
    match &p.primitive {
        Primitive::Mesh(m) => m.vertices.iter().map(|v| {
            let c = v.color.to_array();
            let col = ((c[0] as u64) << 24) | ((c[1] as u64) << 16) |
                      ((c[2] as u64) << 8) | (c[3] as u64);
            let h = (((v.pos.x.to_bits() as u64) ^ (v.pos.y.to_bits() as u64).wrapping_mul(0x9E3779B1))
                     .wrapping_mul(0x100000001b3)) ^ col;
            (h, v.pos.x, v.pos.y)
        }).collect(),
        _ => Vec::new(),
    }
}

/// Stable hash of one primitive's geometry+colour, used to detect changes.
fn prim_hash(p: &egui::ClippedPrimitive) -> u64 {
    use egui::epaint::Primitive;
    let mut h = 0xcbf29ce484222325u64;
    let mut mix = |v: u32| {
        h ^= v as u64;
        h = h.wrapping_mul(0x100000001b3);
    };
    match &p.primitive {
        Primitive::Mesh(m) => {
            mix(m.vertices.len() as u32);
            mix(m.indices.len() as u32);
            for v in &m.vertices {
                mix(v.pos.x.to_bits());
                mix(v.pos.y.to_bits());
                mix(v.color.to_array().iter().fold(0u32, |a, &b| (a << 8) | b as u32));
            }
        }
        Primitive::Clear(r) => {
            mix(0xC1EA);
            mix((r.min.x as i32) as u32);
            mix((r.min.y as i32) as u32);
        }
        Primitive::Callback(_) => {
            mix(0xCA11);
        }
    }
    h
}

fn ticks() -> u32 {
    unsafe { novaos::nova_ticks() }
}

impl App {
    /// Compare this frame's primitives with the previous one and return the
    /// pixel rectangles that must be redrawn.  Empty means "nothing changed".
    /// Returns None when the difference is too large to track cheaply (then
    /// the caller redraws the full frame).
    fn compute_dirty(&mut self, prims: &[egui::ClippedPrimitive]) -> Option<Vec<(i32, i32, i32, i32)>> {
        let verts: Vec<Vec<(u64, f32, f32)>> = prims.iter().map(prim_vertices).collect();
        if self.force_full {
            self.force_full = false;
            self.prev_prim_hashes = prims.iter().map(prim_hash).collect();
            self.prev_prim_boxes = prims.iter().map(prim_bbox).collect();
            self.prev_vertices = verts;
            return None;
        }
        let (cw, ch) = (self.w as i32, self.h as i32);
        // Collect dirty points (x,y) from per-vertex differences.  A changed
        // glyph in a screen-wide batched mesh only marks its own vertices.
        let mut pts: Vec<(i32, i32)> = Vec::new();
        let old_verts = std::mem::take(&mut self.prev_vertices);
        let common = verts.len().min(old_verts.len());
        for i in 0..common {
            let cur = &verts[i];
            let old = &old_verts[i];
            let n = cur.len().min(old.len());
            let mut changed = cur.len() != old.len();
            for j in 0..n {
                if cur[j].0 != old[j].0 {
                    changed = true;
                    pts.push((cur[j].1 as i32, cur[j].2 as i32));
                    pts.push((old[j].1 as i32, old[j].2 as i32));
                }
            }
            if changed && cur.len() != old.len() {
                // Vertex count changed: include the whole (clamped) bbox edges.
                let b = prim_bbox(&prims[i]);
                pts.push((b.0, b.1)); pts.push((b.2, b.3));
            }
        }
        for i in common..verts.len() {
            for &( _, x, y) in &verts[i] { pts.push((x as i32, y as i32)); }
        }
        for i in common..old_verts.len() {
            for &( _, x, y) in &old_verts[i] { pts.push((x as i32, y as i32)); }
        }
        // Quantise points onto a 16px grid and deduplicate, then emit one small
        // rectangle per dirty cell.  The kernel rounds these up to its 32px
        // tiles, so we pass a ±12px box to cover the whole glyph and its edges.
        pts.retain(|&(x, y)| x >= 0 && y >= 0 && x < cw && y < ch);
        let mut cells: Vec<(i32, i32)> = pts.iter()
            .map(|&(x, y)| (x / 16, y / 16)).collect();
        cells.sort_unstable(); cells.dedup();
        let rects: Vec<(i32, i32, i32, i32)> = cells.iter().map(|&(cx, cy)| {
            let x0 = (cx * 16 - 12).max(0);
            let y0 = (cy * 16 - 12).max(0);
            let x1 = (cx * 16 + 28).min(cw);
            let y1 = (cy * 16 + 28).min(ch);
            (x0, y0, x1 - x0, y1 - y0)
        }).collect();
        let total: i64 = rects.iter().map(|r| r.2 as i64 * r.3 as i64).sum();
        self.state.dirty_pct = (total * 100 / (cw as i64 * ch as i64).max(1)) as i32;
        self.state.dirty_rects = rects.len() as i32;
        self.prev_vertices = verts;
        self.prev_prim_hashes = prims.iter().map(prim_hash).collect();
        self.prev_prim_boxes = prims.iter().map(prim_bbox).collect();
        if self.state.dirty_pct > 90 { None } else { Some(rects) }
    }

    /// Re-entrancy guard.  The WM composes from its own task while this app may
    /// be halfway through a frame (it calls our draw callback directly), and the
    /// present we issue at the end of a frame can schedule another compose
    /// immediately.  Without this flag a second entry would tessellate on top of
    /// a half-consumed mesh list and read freed vertices.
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
            // Nothing changed: the surface already holds the right image and the
            // WM keeps composing it, so skip the whole frame.
            return;
        }
        let now_t = ticks();
        let now = now_t.wrapping_sub(self.start_tick) as f64 / 100.0; // 100 ticks/s
        let dt_ms = ((now - self.last_time) * 1000.0) as f32;
        self.last_time = now;

        // Frame pacing as actually observed by the app: the wall-clock gap
        // between two consecutive frames the WM asked us to draw.  Smoothed so
        // the on-screen number does not flicker.
        if dt_ms > 0.05 && dt_ms < 2000.0 {
            self.state.frame_ms = dt_ms;
            let inst = 1000.0 / dt_ms;
            self.state.fps = if self.state.fps <= 1.0 {
                inst
            } else {
                self.state.fps * 0.8 + inst * 0.2
            };
        }

        // The kernel only reports button-down and drags; synthesise the release
        // after a short idle so egui sees a complete press/release pair.
        if self.left_down && now_t.wrapping_sub(self.last_mouse_tick) > 4 {
            self.left_down = false;
            self.state.btn = 0;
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
                egui::vec2(self.w as f32, self.h as f32),
            )),
            time: Some(now),
            max_texture_side: Some(2048),
            ..Default::default()
        };
        input.events = self.events.drain(..).collect();

        let t0 = ticks();
        let state = &mut self.state;
        let ctx = &self.ctx;
        let out = ctx.run_ui(input, |ui| ui::show(ui, state));
        let t1 = ticks();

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
        let t2 = ticks();

        let bg = self.state.bg;

        // Tile-level compositing (GL/VK): keep last frame's pixels for prims
        // that did not change, and only redraw the dirty rectangles.  This is
        // what brings the software rasterizer from ~800ms down to a frame or
        // two of work on interactive changes.
        let mut full_redraw = false;
        if self.api != Api::Cpu {
            match self.compute_dirty(&prims) {
                Some(rects) if rects.is_empty() => {
                    // Identical geometry: nothing to rasterize; the WM surface
                    // already holds the correct image.
                    let t3 = ticks();
                    self.state.tess_ms = (t2 - t1) as f32 / 10.0;
                    self.state.raster_ms = 0.0;
                    self.state.blit_ms = 0.0;
                    self.state.last_ms = (t3 - t0) as f32 / 10.0;
                    self.state.frames = self.state.frames.wrapping_add(1);
                    self.state.surface = (self.w, self.h);
                    self.need_paint = out.viewport_output.values()
                        .any(|v| v.repaint_delay < core::time::Duration::from_millis(400));
                    if self.need_paint {
                        unsafe { novaos::nova_window_present(self.win) };
                    }
                    return;
                }
                Some(rects) => {
                    unsafe {
                        novaos::nova_gl_dirty_begin();
                        for (x, y, w, h) in &rects {
                            novaos::nova_gl_dirty_rect(*x, *y, *w, *h);
                        }
                    }
                }
                None => {
                    full_redraw = true;
                    unsafe { novaos::nova_gl_dirty_all() };
                }
            }
        }
        let _ = full_redraw;
        match self.api {
            Api::Gl => {
                self.gl_tex.sync(&self.tex);
                gl_render::render(self.win, self.w, self.h, &prims, &self.gl_tex, bg);
            }
            Api::Vk => {
                if self.vk.is_none() && !self.vk_failed {
                    match vk_render::VkRenderer::new(self.win, self.w as u32, self.h as u32) {
                        Some(mut v) => {
                            novaos::log("egui: vulkan renderer ready\n");
                            // The renderer is created lazily, after the first
                            // frame already built the font atlas.  Seed every
                            // texture that exists now, otherwise its atlas is
                            // never uploaded and glyph quads sample stale texels
                            // (visible as stray lines on large glyphs).
                            for tex_id in self.tex.ids() {
                                v.mark_dirty(tex_id);
                            }
                            self.vk = Some(v);
                        }
                        None => {
                            novaos::log("egui: vulkan init failed\n");
                            self.vk_failed = true;
                        }
                    }
                }
                if let Some(vk) = &mut self.vk {
                    vk.sync_textures(&self.tex);
                    vk.render(self.w, self.h, &prims, bg);
                }
            }
            Api::Cpu => {
                raster::render(
                    &mut self.fb,
                    self.w,
                    self.h,
                    self.order,
                    &self.tex,
                    bg,
                    &prims,
                );
                unsafe {
                    novaos::nova_window_blit(
                        self.win,
                        self.fb.as_ptr(),
                        0,
                        0,
                        self.w as i32,
                        self.h as i32,
                    );
                }
            }
        }
        let t3 = ticks();
        let t4 = ticks();

        self.need_paint = out
            .viewport_output
            .values()
            .any(|v| v.repaint_delay < core::time::Duration::from_millis(400));

        // The desktop compositor only wakes on input, on an app-present or on
        // its 100 ms heartbeat.  While egui still has animation work queued we
        // present immediately, which turns the loop into a real frame loop and
        // lets the achieved frame rate be limited by the renderer instead of by
        // the desktop tick.
        if self.need_paint {
            unsafe { novaos::nova_window_present(self.win) };
        }

        // Timings are in 10 ms ticks; report milliseconds.
        self.state.frames += 1;
        self.state.last_ms = if dt_ms.is_finite() && dt_ms > 0.0 {
            dt_ms
        } else {
            (now_t.wrapping_sub(self.start_tick) as f32) / 100.0
        };
        self.state.tess_ms = (t2.wrapping_sub(t1) as f32) * 10.0 + (t1.wrapping_sub(t0) as f32) * 10.0;
        self.state.raster_ms = (t3.wrapping_sub(t2) as f32) * 10.0;
        self.state.blit_ms = (t4.wrapping_sub(t3) as f32) * 10.0;
    }

    fn push_key_pair(&mut self, key: Key, modifiers: Modifiers) {
        self.events.push_back(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        self.events.push_back(Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        });
    }

    /// NovaOS key codes: ASCII for printable keys, `0x100 | code` for the
    /// navigation cluster, `0x200 | ascii` for Ctrl+letter.
    fn push_key(&mut self, k: i32) {
        let modifiers = Modifiers::default();

        if k & 0x200 != 0 {
            let ch = (k & 0xFF) as u8;
            if let Some(key) = letter_key(ch) {
                self.push_key_pair(key, Modifiers::CTRL);
            }
            return;
        }

        if k & 0x100 != 0 {
            let key = match k & 0xFF {
                1 => Key::ArrowLeft,
                2 => Key::ArrowRight,
                3 => Key::ArrowUp,
                4 => Key::ArrowDown,
                5 => Key::Home,
                6 => Key::End,
                7 => Key::Delete,
                8 => Key::PageUp,
                9 => Key::PageDown,
                _ => return,
            };
            self.push_key_pair(key, modifiers);
            return;
        }

        let key = match k {
            8 => Key::Backspace,
            9 => Key::Tab,
            10 | 13 => Key::Enter,
            27 => Key::Escape,
            127 => Key::Delete,
            32 => Key::Space,
            c if (33..127).contains(&c) => {
                if let Some(ch) = char::from_u32(c as u32) {
                    self.events.push_back(Event::Text(ch.to_string()));
                    if let Some(k) = char_key(ch) {
                        self.push_key_pair(k, modifiers);
                    }
                }
                return;
            }
            _ => return,
        };
        self.push_key_pair(key, modifiers);
    }

    fn push_mouse(&mut self, x: i32, y: i32, buttons: i32) {
        let pos = egui::pos2(x as f32, y as f32);
        self.pointer = pos;
        self.state.ptr = (pos.x, pos.y);
        self.state.btn = buttons;
        self.last_mouse_tick = ticks();
        self.events.push_back(Event::PointerMoved(pos));

        let left = buttons & 1 != 0;
        let right = buttons & 2 != 0;

        if left != self.left_down {
            self.left_down = left;
            self.events.push_back(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: left,
                modifiers: Modifiers::default(),
            });
        }
        if right != self.right_down {
            self.right_down = right;
            self.events.push_back(Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed: right,
                modifiers: Modifiers::default(),
            });
        }
    }
}

fn letter_key(ch: u8) -> Option<Key> {
    let c = (ch as char).to_ascii_lowercase();
    Some(match c {
        'a' => Key::A,
        'b' => Key::B,
        'c' => Key::C,
        'd' => Key::D,
        'e' => Key::E,
        'f' => Key::F,
        'g' => Key::G,
        'h' => Key::H,
        'i' => Key::I,
        'j' => Key::J,
        'k' => Key::K,
        'l' => Key::L,
        'm' => Key::M,
        'n' => Key::N,
        'o' => Key::O,
        'p' => Key::P,
        'q' => Key::Q,
        'r' => Key::R,
        's' => Key::S,
        't' => Key::T,
        'u' => Key::U,
        'v' => Key::V,
        'w' => Key::W,
        'x' => Key::X,
        'y' => Key::Y,
        'z' => Key::Z,
        _ => return None,
    })
}

fn char_key(ch: char) -> Option<Key> {
    if ch.is_ascii_alphabetic() {
        return letter_key(ch as u8);
    }
    if ch.is_ascii_digit() {
        return Some(match ch {
            '0' => Key::Num0,
            '1' => Key::Num1,
            '2' => Key::Num2,
            '3' => Key::Num3,
            '4' => Key::Num4,
            '5' => Key::Num5,
            '6' => Key::Num6,
            '7' => Key::Num7,
            '8' => Key::Num8,
            _ => Key::Num9,
        });
    }
    None
}

unsafe extern "C" fn on_draw(_id: i32) {
    if let Some(a) = app() {
        a.frame();
    }
}

unsafe extern "C" fn on_key(id: i32, key: i32) {
    // Esc closes the window: the WM has no per-window close shortcut of its
    // own, and a packaged app should be dismissable without the pointer.
    if key == 27 {
        novaos::nova_window_close(id);
        return;
    }
    if let Some(a) = app() {
        a.push_key(key);
    }
}

unsafe extern "C" fn on_mouse(_id: i32, x: i32, y: i32, buttons: i32) {
    if let Some(a) = app() {
        a.push_mouse(x, y, buttons);
    }
}

pub fn run(title: &str) -> i32 {
    // Probe the framebuffer word order once and reuse it everywhere.
    let probe = unsafe { novaos::nova_color(255, 0, 0) };
    let order = if probe == 0x00FF_0000 {
        raster::Order::Rgb
    } else {
        raster::Order::Bgr
    };

    let scr_w = unsafe { novaos::nova_width() } as i32;
    let scr_h = unsafe { novaos::nova_height() } as i32;

    // NovaOS's WM insets the client area inside the window frame (rounded
    // corners + title bar).  Ask for a window large enough that the client is
    // exactly WIN_W x WIN_H, otherwise the bottom/right of the surface is
    // clipped.  The constants mirror kernel/wm.cpp (radius/inset/title height).
    let (radius, title_h) = if scr_w < 1440 { (8, 32) } else { (12, 44) };
    let inset = radius - 2;
    let win_w = WIN_W as i32 + 2 * inset;
    let win_h = WIN_H as i32 + title_h + inset;
    let x = ((scr_w - win_w) / 2).max(20);
    let y = ((scr_h - win_h) / 2).max(40);

    let ctitle = novaos::cstr(title);
    let id = unsafe {
        novaos::nova_window_create(
            ctitle.as_ptr(),
            x,
            y,
            win_w,
            win_h,
        )
    };
    if id < 0 {
        novaos::log("egui: nova_window_create failed\n");
        return 1;
    }

    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());

    let api = match DEFAULT_API {
        0 => Api::Cpu,
        2 => Api::Vk,
        _ => Api::Gl,
    };

    // egui's bundled fonts are Latin-only, so the UI would render CJK as tofu.
    // Ship a 3.7k-glyph subset of Noto Sans CJK SC (about 780 KB) and append it
    // as a fallback to both families: Latin stays on the crisp default face,
    // Chinese falls through to the subset.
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
    ctx.set_fonts(fonts);

    let mut app = Box::new(App {
        ctx,
        win: id,
        w: WIN_W,
        h: WIN_H,
        fb: vec![0u32; WIN_W * WIN_H],
        tex: raster::Textures::new(),
        order,
        events: VecDeque::new(),
        left_down: false,
        right_down: false,
        pointer: Pos2::ZERO,
        last_mouse_tick: 0,
        start_tick: ticks(),
        last_time: 0.0,
        need_paint: true,
        api,
        gl_tex: gl_render::GlTextures::new(),
        vk: None,
        vk_failed: false,
        prev_prim_hashes: Vec::new(),
        prev_prim_boxes: Vec::new(),
        prev_vertices: Vec::new(),
        force_full: true,
        state: ui::State::default(),
        busy: false,
    });
    app.state.backend_name = api.name();
    // Identity and content of the NVP package (empty when run as a bare EXE).
    app.state.load_package();

    // First frame builds the font atlas and produces the initial image.
    app.frame();

    unsafe {
        novaos::nova_app_callbacks(id, Some(on_draw), Some(on_key), Some(on_mouse));
    }

    novaos::log("egui: window ");
    novaos::log_u64(id as u64);
    novaos::log(" ready, api ");
    novaos::log(api.name());
    novaos::log(", atlas ");
    novaos::log_u64(app.tex.len() as u64);
    novaos::log(" textures / ");
    novaos::log_u64(app.tex.bytes() as u64);
    novaos::log(" bytes, order ");
    novaos::log(match order {
        raster::Order::Rgb => "RGB",
        raster::Order::Bgr => "BGR",
    });
    novaos::log("\n");

    app.state.tex_count = app.tex.len();
    app.state.tex_bytes = app.tex.bytes();
    app.state.surface = (WIN_W, WIN_H);

    // Keep the state alive for the WM callbacks; the PE image stays mapped.
    unsafe {
        *GLOBAL.0.get() = Some(app);
    }
    0
}
