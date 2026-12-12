//! CPU rasterizer for `egui`/`epaint` meshes.
//!
//! egui only produces triangles: every widget, glyph and rounded corner ends up
//! as a `Mesh` of vertices carrying `(pos, uv, color)`. NovaOS has no GPU API a
//! user program can use (only `nova_window_blit`), so this module turns those
//! meshes into pixels with a scanline-free barycentric rasterizer and the same
//! premultiplied-sRGB blend equation the egui OpenGL/wgpu backends use.
//!
//! Fidelity notes:
//! * vertex colours and textures are sRGB with premultiplied alpha, blended as
//!   `dst = src + dst * (1 - src.a)` — identical to egui's shader.
//! * anti-aliasing comes from egui's tessellator (feathered edges carry alpha),
//!   so a plain 1-sample rasterizer is enough for text and rounded corners.
//! * `uv` is normalized (0..1) in egui 0.38; sampling is bilinear.

use egui::{ClippedPrimitive, Color32, TextureId};
use std::collections::HashMap;

/// Byte order of the NovaOS framebuffer word, probed with `nova_color`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Rgb,
    Bgr,
}

impl Order {
    #[inline]
    pub fn pack(self, r: u8, g: u8, b: u8) -> u32 {
        match self {
            Order::Rgb => (r as u32) << 16 | (g as u32) << 8 | b as u32,
            Order::Bgr => (b as u32) << 16 | (g as u32) << 8 | r as u32,
        }
    }

    #[inline]
    pub fn unpack(self, c: u32) -> (u8, u8, u8) {
        match self {
            Order::Rgb => ((c >> 16) as u8, (c >> 8) as u8, c as u8),
            Order::Bgr => (c as u8, (c >> 8) as u8, (c >> 16) as u8),
        }
    }
}

/// A texture as premultiplied sRGB bytes, row-major.
pub struct Texture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
    /// True when every texel is premultiplied white (r=g=b=a) — true for the
    /// glyph atlas and the 1x1 white texture. Lets the rasterizer sample one
    /// channel instead of four.
    pub alpha_only: bool,
}

impl Texture {
    pub fn from_color_image(img: &egui::ColorImage) -> Self {
        let [w, h] = img.resolution();
        let px: Vec<[u8; 4]> = img
            .pixels()
            .iter()
            .map(|c| [c.r(), c.g(), c.b(), c.a()])
            .collect();
        let alpha_only = px.iter().all(|p| p[0] == p[3] && p[1] == p[3] && p[2] == p[3]);
        Self { w, h, px, alpha_only }
    }

    /// Replace a sub-rectangle (incremental atlas updates).
    pub fn patch(&mut self, x0: usize, y0: usize, img: &egui::ColorImage) {
        let [iw, ih] = img.resolution();
        let src = img.pixels();
        for y in 0..ih {
            let dy = y0 + y;
            if dy >= self.h {
                break;
            }
            for x in 0..iw {
                let dx = x0 + x;
                if dx >= self.w {
                    break;
                }
                let c = src[y * iw + x];
                self.px[dy * self.w + dx] = [c.r(), c.g(), c.b(), c.a()];
            }
        }
    }

    #[inline]
    fn texel(&self, x: usize, y: usize) -> [f32; 4] {
        let p = self.px[y * self.w + x];
        [
            p[0] as f32 * (1.0 / 255.0),
            p[1] as f32 * (1.0 / 255.0),
            p[2] as f32 * (1.0 / 255.0),
            p[3] as f32 * (1.0 / 255.0),
        ]
    }

    /// Bilinear sample with normalized coordinates, clamped at the edges.
    #[inline]
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.w <= 1 && self.h <= 1 {
            return self.texel(0, 0);
        }
        let fx = u * self.w as f32 - 0.5;
        let fy = v * self.h as f32 - 0.5;
        let x0f = fx.floor();
        let y0f = fy.floor();
        let tx = fx - x0f;
        let ty = fy - y0f;

        let clampx = |x: f32| -> usize {
            if x < 0.0 {
                0
            } else if x >= self.w as f32 {
                self.w - 1
            } else {
                x as usize
            }
        };
        let clampy = |y: f32| -> usize {
            if y < 0.0 {
                0
            } else if y >= self.h as f32 {
                self.h - 1
            } else {
                y as usize
            }
        };

        let x0 = clampx(x0f);
        let y0 = clampy(y0f);
        let x1 = clampx(x0f + 1.0);
        let y1 = clampy(y0f + 1.0);

        let a = self.texel(x0, y0);
        let b = self.texel(x1, y0);
        let c = self.texel(x0, y1);
        let d = self.texel(x1, y1);

        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bot = c[i] + (d[i] - c[i]) * tx;
            out[i] = top + (bot - top) * ty;
        }
        out
    }
}

impl Texture {
    /// Bilinear alpha sample (fixed point), for alpha-only atlases.
    #[inline]
    fn sample_alpha(&self, u: f32, v: f32) -> u32 {
        if self.w <= 1 && self.h <= 1 {
            return self.px[0][3] as u32;
        }
        let fx = u * self.w as f32 - 0.5;
        let fy = v * self.h as f32 - 0.5;
        let tx = ((fx - fx.floor()) * 256.0) as u32;
        let ty = ((fy - fy.floor()) * 256.0) as u32;

        let cx = |x: f32| -> usize {
            if x < 0.0 {
                0
            } else if x >= self.w as f32 {
                self.w - 1
            } else {
                x as usize
            }
        };
        let cy = |y: f32| -> usize {
            if y < 0.0 {
                0
            } else if y >= self.h as f32 {
                self.h - 1
            } else {
                y as usize
            }
        };
        let x0 = cx(fx.floor());
        let y0 = cy(fy.floor());
        let x1 = cx(fx.floor() + 1.0);
        let y1 = cy(fy.floor() + 1.0);

        let a00 = self.px[y0 * self.w + x0][3] as u32;
        let a10 = self.px[y0 * self.w + x1][3] as u32;
        let a01 = self.px[y1 * self.w + x0][3] as u32;
        let a11 = self.px[y1 * self.w + x1][3] as u32;

        let top = a00 * (256 - tx) + a10 * tx;
        let bot = a01 * (256 - tx) + a11 * tx;
        let a = (top * (256 - ty) + bot * ty) >> 16;
        a.min(255)
    }
}

/// All textures egui has handed us, keyed by `TextureId`.
#[derive(Default)]
pub struct Textures {
    map: HashMap<TextureId, Texture>,
}

impl Textures {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, id: TextureId, image: &egui::ImageData, pos: Option<[usize; 2]>) {
        match image {
            egui::ImageData::Color(img) => match pos {
                Some([x, y]) => {
                    if let Some(t) = self.map.get_mut(&id) {
                        t.patch(x, y, img);
                    } else {
                        // Patch for an unknown texture: promote it to a full image.
                        self.map.insert(id, Texture::from_color_image(img));
                    }
                }
                None => {
                    self.map.insert(id, Texture::from_color_image(img));
                }
            },
        }
    }

    pub fn free(&mut self, id: TextureId) {
        self.map.remove(&id);
    }

    #[inline]
    pub fn get(&self, id: TextureId) -> Option<&Texture> {
        self.map.get(&id)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// All live texture ids (used when a backend is created after the font
    /// atlas was already built, so it can seed its GPU textures).
    pub fn ids(&self) -> Vec<TextureId> {
        self.map.keys().copied().collect()
    }

    pub fn bytes(&self) -> usize {
        self.map.values().map(|t| t.px.len() * 4).sum()
    }
}

/// Destination framebuffer plus the texture set to sample from.
pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub order: Order,
    pub tex: &'a Textures,
}

#[inline]
fn edge(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: usize, h: usize, order: Order, tex: &'a Textures) -> Self {
        Self {
            px,
            w,
            h,
            order,
            tex,
        }
    }

    pub fn clear(&mut self, rgb: [u8; 3]) {
        let c = self.order.pack(rgb[0], rgb[1], rgb[2]);
        self.px.fill(c);
    }

    pub fn paint(&mut self, prim: &ClippedPrimitive) {
        let clip = prim.clip_rect;
        match &prim.primitive {
            egui::epaint::Primitive::Mesh(mesh) => {
                let tex = self.tex.get(mesh.texture_id);
                let c = ClipRect {
                    x0: clip.min.x.max(0.0),
                    y0: clip.min.y.max(0.0),
                    x1: clip.max.x.min(self.w as f32),
                    y1: clip.max.y.min(self.h as f32),
                };
                if c.x1 <= c.x0 || c.y1 <= c.y0 {
                    return;
                }
                for tri in mesh.indices.chunks_exact(3) {
                    let v0 = &mesh.vertices[tri[0] as usize];
                    let v1 = &mesh.vertices[tri[1] as usize];
                    let v2 = &mesh.vertices[tri[2] as usize];
                    self.triangle(v0, v1, v2, tex, &c);
                }
            }
            egui::epaint::Primitive::Clear(rect) => {
                // "Sets the pixels of this rect to transparent black, without blending."
                let x0 = rect.min.x.max(0.0) as usize;
                let y0 = rect.min.y.max(0.0) as usize;
                let x1 = (rect.max.x.min(self.w as f32)) as usize;
                let y1 = (rect.max.y.min(self.h as f32)) as usize;
                for y in y0..y1 {
                    let row = &mut self.px[y * self.w + x0..y * self.w + x1];
                    row.fill(0);
                }
            }
            egui::epaint::Primitive::Callback(_) => {
                // No custom paint callbacks in this backend.
            }
        }
    }

    fn triangle(
        &mut self,
        v0: &egui::epaint::Vertex,
        v1: &egui::epaint::Vertex,
        v2: &egui::epaint::Vertex,
        tex: Option<&Texture>,
        clip: &ClipRect,
    ) {
        let (x0, y0) = (v0.pos.x, v0.pos.y);
        let (x1, y1) = (v1.pos.x, v1.pos.y);
        let (x2, y2) = (v2.pos.x, v2.pos.y);

        let area = edge(x0, y0, x1, y1, x2, y2);
        if !area.is_finite() || area.abs() < 1e-7 {
            return;
        }
        let inv = 1.0 / area;

        let minx = x0.min(x1).min(x2).floor().max(clip.x0) as i32;
        let maxx = x0.max(x1).max(x2).ceil().min(clip.x1) as i32;
        let miny = y0.min(y1).min(y2).floor().max(clip.y0) as i32;
        let maxy = y0.max(y1).max(y2).ceil().min(clip.y1) as i32;
        if maxx <= minx || maxy <= miny {
            return;
        }

        let c0 = v0.color.to_array();
        let c1 = v1.color.to_array();
        let c2 = v2.color.to_array();
        let (u0, w0) = (v0.uv.x, v0.uv.y);
        let (u1, w1) = (v1.uv.x, v1.uv.y);
        let (u2, w2) = (v2.uv.x, v2.uv.y);

        // Fast path: a flat-coloured, opaque triangle (no uv variation, unit
        // texture) is just a polygon fill. egui emits almost all panel
        // backgrounds, buttons, slider tracks and separators this way, so this
        // path carries most of the screen area. Integer span fill instead of
        // per-pixel barycentric interpolation is ~10x cheaper.
        let unit_tex = tex.map(|t| t.w <= 1 && t.h <= 1 && t.px[0][3] == 255).unwrap_or(true);
        if unit_tex && c0 == c1 && c1 == c2 && c0[3] == 255 {
            let packed = self.order.pack(c0[0], c0[1], c0[2]);
            let mut xs = [0.0f32; 3];
            for y in miny..maxy {
                let py = y as f32 + 0.5;
                let mut n = 0;
                for (ax, ay, bx, by) in [
                    (x0, y0, x1, y1),
                    (x1, y1, x2, y2),
                    (x2, y2, x0, y0),
                ] {
                    if (ay <= py && by > py) || (by <= py && ay > py) {
                        let t = (py - ay) / (by - ay);
                        xs[n] = ax + t * (bx - ax);
                        n += 1;
                    }
                }
                if n < 2 {
                    continue;
                }
                let mut lo = xs[0];
                let mut hi = xs[0];
                for v in &xs[1..n] {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
                // Pixel centres inside [lo, hi).
                let sx = ((lo - 0.5).ceil() as i32).max(minx);
                let ex = ((hi - 0.5).floor() as i32 + 1).min(maxx);
                if ex > sx {
                    let row = y as usize * self.w;
                    self.px[row + sx as usize..row + ex as usize].fill(packed);
                }
            }
            return;
        }

        // Fast path 2: a flat vertex colour over an alpha-only atlas. This is
        // every glyph in the UI (and the 1x1 white texture). Sampling a single
        // channel with fixed-point bilinear + integer blending is several times
        // cheaper than the generic four-channel float path, which matters a lot
        // when the CPU is emulated.
        if let Some(t) = tex {
            if t.alpha_only && c0 == c1 && c1 == c2 {
                let ca = c0[3] as u32;
                if ca == 0 {
                    return;
                }
                let cr = c0[0] as u32;
                let cg = c0[1] as u32;
                let cb = c0[2] as u32;
                for y in miny..maxy {
                    let py = y as f32 + 0.5;
                    let row = y as usize * self.w;
                    for x in minx..maxx {
                        let pxf = x as f32 + 0.5;
                        let e0 = edge(x1, y1, x2, y2, pxf, py) * inv;
                        let e1 = edge(x2, y2, x0, y0, pxf, py) * inv;
                        let e2 = edge(x0, y0, x1, y1, pxf, py) * inv;
                        if e0 < 0.0 || e1 < 0.0 || e2 < 0.0 {
                            continue;
                        }
                        let u = u0 * e0 + u1 * e1 + u2 * e2;
                        let v = w0 * e0 + w1 * e1 + w2 * e2;
                        let ta = t.sample_alpha(u, v);
                        if ta == 0 {
                            continue;
                        }
                        let a = (ca * ta + 127) / 255;
                        let idx = row + x as usize;
                        let (dr, dg, db) = self.order.unpack(self.px[idx]);
                        let ia = 255 - a;
                        let r = (cr * ta + 127) / 255 + (dr as u32 * ia + 127) / 255;
                        let g = (cg * ta + 127) / 255 + (dg as u32 * ia + 127) / 255;
                        let b = (cb * ta + 127) / 255 + (db as u32 * ia + 127) / 255;
                        self.px[idx] = self.order.pack(clamp255(r), clamp255(g), clamp255(b));
                    }
                }
                return;
            }
        }

        let solid_tex = tex.map(|t| t.w <= 1 && t.h <= 1).unwrap_or(true);
        let solid_tex_color = tex.map(|t| t.texel(0, 0)).unwrap_or([1.0; 4]);

        for y in miny..maxy {
            let py = y as f32 + 0.5;
            for x in minx..maxx {
                let pxf = x as f32 + 0.5;
                let e0 = edge(x1, y1, x2, y2, pxf, py) * inv;
                let e1 = edge(x2, y2, x0, y0, pxf, py) * inv;
                let e2 = edge(x0, y0, x1, y1, pxf, py) * inv;
                if e0 < 0.0 || e1 < 0.0 || e2 < 0.0 {
                    continue;
                }

                let mut src = [0.0f32; 4];
                for i in 0..4 {
                    src[i] = (c0[i] as f32 * e0 + c1[i] as f32 * e1 + c2[i] as f32 * e2)
                        * (1.0 / 255.0);
                }

                if !solid_tex {
                    let u = u0 * e0 + u1 * e1 + u2 * e2;
                    let v = w0 * e0 + w1 * e1 + w2 * e2;
                    if let Some(t) = tex {
                        let s = t.sample(u, v);
                        for i in 0..4 {
                            src[i] *= s[i];
                        }
                    }
                } else {
                    for i in 0..4 {
                        src[i] *= solid_tex_color[i];
                    }
                }

                let a = src[3];
                if a <= 0.0009 {
                    continue;
                }
                let idx = y as usize * self.w + x as usize;
                let dst = self.px[idx];
                let (dr, dg, db) = self.order.unpack(dst);
                let ia = 1.0 - a;
                let r = src[0] + dr as f32 * (1.0 / 255.0) * ia;
                let g = src[1] + dg as f32 * (1.0 / 255.0) * ia;
                let b = src[2] + db as f32 * (1.0 / 255.0) * ia;
                self.px[idx] = self.order.pack(to_u8(r), to_u8(g), to_u8(b));
            }
        }
    }
}

struct ClipRect {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

#[inline]
fn clamp255(v: u32) -> u8 {
    if v > 255 {
        255
    } else {
        v as u8
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    let v = v * 255.0 + 0.5;
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v as u8
    }
}

/// Convenience: full-frame rebuild from a tessellated primitive list.
pub fn render(
    px: &mut [u32],
    w: usize,
    h: usize,
    order: Order,
    tex: &Textures,
    background: [u8; 3],
    prims: &[ClippedPrimitive],
) {
    let mut c = Canvas::new(px, w, h, order, tex);
    c.clear(background);
    for p in prims {
        c.paint(p);
    }
}

/// Used by the host-side replay harness.
pub fn color_to_rgba(c: Color32) -> [u8; 4] {
    [c.r(), c.g(), c.b(), c.a()]
}
