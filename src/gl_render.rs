//! Render egui's tessellated meshes through the kernel's software OpenGL.
//!
//! egui hands us triangles with a 2D position, a UV into the font/image atlas
//! and a premultiplied vertex colour.  That maps 1:1 onto fixed-function GL:
//! an orthographic projection, a textured triangle mesh, and alpha blending.
//! Nothing here touches the CPU rasterizer in `raster.rs`.

use crate::novaos;
use crate::raster;
use egui::epaint::Primitive;
use egui::{ClippedPrimitive, TextureId};
use std::collections::HashMap;

pub struct GlTextures {
    ids: HashMap<TextureId, u32>,
    dirty: Vec<TextureId>,
}

impl GlTextures {
    pub fn new() -> Self {
        Self {
            ids: HashMap::new(),
            dirty: Vec::new(),
        }
    }

    pub fn mark_dirty(&mut self, id: TextureId) {
        if !self.dirty.contains(&id) {
            self.dirty.push(id);
        }
    }

    pub fn forget(&mut self, id: TextureId) {
        if let Some(gl_id) = self.ids.remove(&id) {
            let ids = [gl_id];
            unsafe { novaos::glDeleteTextures(1, ids.as_ptr()) };
        }
        self.dirty.retain(|d| *d != id);
    }

    /// Upload any texture egui changed since the last frame.
    pub fn sync(&mut self, textures: &raster::Textures) {
        for id in std::mem::take(&mut self.dirty) {
            if let Some(tex) = textures.get(id) {
                let gl_id = match self.ids.get(&id) {
                    Some(v) => *v,
                    None => {
                        let mut out = [0u32; 1];
                        unsafe { novaos::glGenTextures(1, out.as_mut_ptr()) };
                        self.ids.insert(id, out[0]);
                        out[0]
                    }
                };
                unsafe {
                    novaos::glBindTexture(GL_TEXTURE_2D, gl_id);
                    novaos::glTexImage2D(
                        GL_TEXTURE_2D,
                        0,
                        GL_RGBA_I,
                        tex.w as i32,
                        tex.h as i32,
                        0,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        tex.px.as_ptr() as *const u8 as *const std::ffi::c_void,
                    );
                }
            }
        }
    }

    pub fn id_of(&self, id: TextureId) -> Option<u32> {
        self.ids.get(&id).copied()
    }
}

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_RGBA_I: i32 = 0x1908;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_TRIANGLES: u32 = 0x0004;
const GL_PROJECTION: u32 = 0x1701;
const GL_MODELVIEW: u32 = 0x1700;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_CULL_FACE: u32 = 0x0B44;
const GL_LIGHTING: u32 = 0x0B50;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_DEPTH_BUFFER_BIT: u32 = 0x0100;

pub fn render(
    win: i32,
    w: usize,
    h: usize,
    prims: &[ClippedPrimitive],
    textures: &GlTextures,
    bg: [u8; 3],
) {
    unsafe {
        novaos::nova_gl_bind_window(win);
        novaos::glViewport(0, 0, w as i32, h as i32);

        novaos::glMatrixMode(GL_PROJECTION);
        novaos::glLoadIdentity();
        // y grows downwards in egui, so flip the ortho box.
        novaos::glOrtho(0.0, w as f64, h as f64, 0.0, -1.0, 1.0);
        novaos::glMatrixMode(GL_MODELVIEW);
        novaos::glLoadIdentity();

        novaos::glDisable(GL_DEPTH_TEST);
        novaos::glDisable(GL_CULL_FACE);
        novaos::glDisable(GL_LIGHTING);
        novaos::glEnable(GL_TEXTURE_2D);

        novaos::glClearColor(
            bg[0] as f32 / 255.0,
            bg[1] as f32 / 255.0,
            bg[2] as f32 / 255.0,
            1.0,
        );
        novaos::glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

        for prim in prims {
            let mesh = match &prim.primitive {
                Primitive::Mesh(m) => m,
                _ => continue,
            };
            {
                let nv = mesh.vertices.len();
                let mut bad = 0usize;
                let mut worst = 0u32;
                for &i in &mesh.indices {
                    if i as usize >= nv {
                        bad += 1;
                        if i > worst {
                            worst = i;
                        }
                    }
                }
                if bad > 0 {
                    novaos::log("gl: idxptr=");
                    novaos::log_u64(mesh.indices.as_ptr() as u64);
                    novaos::log(" vptr=");
                    novaos::log_u64(mesh.vertices.as_ptr() as u64);
                    novaos::log(" gltex=");
                    novaos::log_u64(textures.id_of(mesh.texture_id).unwrap_or(0) as u64);
                    novaos::log("gl: mesh nv=");
                    novaos::log_u64(nv as u64);
                    novaos::log(" ni=");
                    novaos::log_u64(mesh.indices.len() as u64);
                    novaos::log(" bad=");
                    novaos::log_u64(bad as u64);
                    novaos::log(" worst=");
                    novaos::log_u64(worst as u64);
                    novaos::log("\n");
                    continue;
                }
            }
            let gl_tex = match textures.id_of(mesh.texture_id) {
                Some(t) => t,
                None => continue,
            };
            novaos::glBindTexture(GL_TEXTURE_2D, gl_tex);
            novaos::glBegin(GL_TRIANGLES);
            for &idx in &mesh.indices {
                let v = &mesh.vertices[idx as usize];
                novaos::glTexCoord2f(v.uv.x, v.uv.y);
                let c = v.color.to_array();
                novaos::glColor4f(
                    c[0] as f32 / 255.0,
                    c[1] as f32 / 255.0,
                    c[2] as f32 / 255.0,
                    c[3] as f32 / 255.0,
                );
                novaos::glVertex2f(v.pos.x, v.pos.y);
            }
            novaos::glEnd();
        }

        novaos::glFlush();
    }
}
