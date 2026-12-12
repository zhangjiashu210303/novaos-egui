//! Bindings to the NovaOS native ABI.
//!
//! Mirrors `programs/novaos_rust.h` from the NovaOS tree. Every symbol here is
//! resolved by the kernel's PE loader by name, so the import library we link
//! against only needs *names*, not a real DLL.
#![allow(dead_code, non_snake_case)]

use std::ffi::c_void;

pub type DrawFn = unsafe extern "C" fn(i32);
pub type KeyFn = unsafe extern "C" fn(i32, i32);
pub type MouseFn = unsafe extern "C" fn(i32, i32, i32, i32);

extern "C" {
    pub fn nova_print(s: *const u8);
    pub fn nova_ticks() -> u32;
    pub fn nova_width() -> u32;
    pub fn nova_height() -> u32;
    pub fn nova_alloc(size: u64) -> *mut c_void;
    pub fn nova_beep(hz: u32);
    pub fn nova_exit(code: i32) -> !;

    pub fn nova_color(r: u8, g: u8, b: u8) -> u32;

    pub fn nova_window_create(title: *const u8, x: i32, y: i32, w: i32, h: i32) -> i32;
    pub fn nova_window_close(id: i32);
    pub fn nova_window_present(id: i32);
    pub fn nova_window_width(id: i32) -> u32;
    pub fn nova_window_height(id: i32) -> u32;
    pub fn nova_window_blit(id: i32, pixels: *const u32, x: i32, y: i32, w: i32, h: i32);

    pub fn nova_app_callbacks(
        id: i32,
        draw: Option<DrawFn>,
        key: Option<KeyFn>,
        mouse: Option<MouseFn>,
    ) -> i32;
    pub fn nova_app_find(title: *const u8) -> i32;


    // --- software OpenGL, used by gl_render.rs ---
    pub fn nova_gl_bind_window(id: i32);
    pub fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub fn glMatrixMode(mode: u32);
    pub fn glLoadIdentity();
    pub fn glOrtho(l: f64, r: f64, b: f64, t: f64, zn: f64, zf: f64);
    pub fn glEnable(cap: u32);
    pub fn glDisable(cap: u32);
    pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub fn glClear(mask: u32);
    pub fn glGenTextures(n: i32, ids: *mut u32);
    pub fn glDeleteTextures(n: i32, ids: *const u32);
    pub fn glBindTexture(target: u32, id: u32);
    pub fn glTexImage2D(target: u32, level: i32, ifmt: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, px: *const c_void);
    pub fn glTexCoord2f(u: f32, v: f32);
    pub fn glColor4f(r: f32, g: f32, b: f32, a: f32);
    pub fn glVertex2f(x: f32, y: f32);
    pub fn glBegin(mode: u32);
    pub fn glEnd();
    pub fn glFlush();
    pub fn nova_gl_dirty_begin();
    pub fn nova_gl_dirty_all();
    pub fn nova_gl_dirty_rect(x: i32, y: i32, w: i32, h: i32);

    pub fn nova_fs_write(name: *const u8, data: *const u8, n: u32, append: i32) -> i32;
    pub fn nova_fs_size(name: *const u8) -> u32;

    // --- NVP packages, used by ui.rs ---
    pub fn nova_nvp_manifest(buf: *mut u8, cap: u32) -> u32;
    pub fn nova_nvp_resource(name: *const u8, buf: *mut u8, cap: u32) -> u32;
    pub fn nova_nvp_self() -> *const u8;
}

pub fn cstr(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// Print a line to the NovaOS shell console (not the GUI window).
pub fn log(s: &str) {
    // The kernel wants NUL-terminated ASCII; split into stack-sized chunks.
    let mut buf = [0u8; 128];
    let mut n = 0usize;
    for &b in s.as_bytes() {
        if b == 0 || n + 1 >= buf.len() {
            buf[n] = 0;
            unsafe { nova_print(buf.as_ptr()) };
            n = 0;
            if b == 0 {
                continue;
            }
        }
        buf[n] = b;
        n += 1;
    }
    if n > 0 {
        buf[n] = 0;
        unsafe { nova_print(buf.as_ptr()) };
    }
}

pub fn log_u64(mut v: u64) {
    let mut digits = [0u8; 20];
    let mut n = 0usize;
    if v == 0 {
        log("0");
        return;
    }
    while v > 0 {
        digits[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    let mut out = [0u8; 21];
    for i in 0..n {
        out[i] = digits[n - 1 - i];
    }
    out[n] = 0;
    unsafe { nova_print(out.as_ptr()) };
}

/// Manifest of the NVP package this image was launched from, or an empty string
/// when the EXE was run directly.  The kernel keeps the package resident, so
/// this is a copy of at most 8 KiB of JSON.
pub fn nvp_manifest() -> String {
    let mut buf = vec![0u8; 8192];
    let n = unsafe { nova_nvp_manifest(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let n = n.min(buf.len());
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

/// Name of the .NVP file this process is running from ("" for a bare EXE).
pub fn nvp_self() -> String {
    unsafe {
        let p = nova_nvp_self();
        if p.is_null() {
            return String::new();
        }
        let mut n = 0usize;
        while n < 64 && *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned()
    }
}

/// Read one embedded resource as UTF-8 text.  Empty when absent.
pub fn nvp_resource_text(name: &str) -> String {
    let cname = cstr(name);
    let size = unsafe { nova_nvp_resource(cname.as_ptr(), std::ptr::null_mut(), 0) } as usize;
    if size == 0 || size > 256 * 1024 {
        return String::new();
    }
    let mut buf = vec![0u8; size];
    let got = unsafe {
        nova_nvp_resource(cname.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    let got = got.min(buf.len());
    String::from_utf8_lossy(&buf[..got]).into_owned()
}

/// Read one embedded resource as raw bytes (the .docx payload, pictures).
pub fn nvp_resource_bytes(name: &str) -> Vec<u8> {
    let cname = cstr(name);
    let size = unsafe { nova_nvp_resource(cname.as_ptr(), std::ptr::null_mut(), 0) } as usize;
    if size == 0 || size > 32 * 1024 * 1024 {
        return Vec::new();
    }
    let mut buf = vec![0u8; size];
    let got = unsafe {
        nova_nvp_resource(cname.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    let got = got.min(buf.len());
    buf.truncate(got);
    buf
}
