//! The last few CRT/libm symbols Rust's `std` expects on the MSVC target.
//!
//! NovaOS's Win32 shim covers the kernel32 surface, but not the C runtime's
//! floating-point library or the CRT startup helpers. Instead of asking the
//! kernel to grow a libm, we supply them here so the PE is self-contained and
//! its import table only references symbols NovaOS actually exports.

#![allow(non_snake_case)]

// --- libm -------------------------------------------------------------------
// Rust lowers `f32::sin()` etc. to calls into the C runtime on this target.

#[no_mangle]
pub extern "C" fn sinf(x: f32) -> f32 {
    libm::sinf(x)
}

#[no_mangle]
pub extern "C" fn cosf(x: f32) -> f32 {
    libm::cosf(x)
}

#[no_mangle]
pub extern "C" fn tanf(x: f32) -> f32 {
    libm::tanf(x)
}

#[no_mangle]
pub extern "C" fn atan2f(y: f32, x: f32) -> f32 {
    libm::atan2f(y, x)
}

#[no_mangle]
pub extern "C" fn atanf(x: f32) -> f32 {
    libm::atanf(x)
}

#[no_mangle]
pub extern "C" fn asinf(x: f32) -> f32 {
    libm::asinf(x)
}

#[no_mangle]
pub extern "C" fn acosf(x: f32) -> f32 {
    libm::acosf(x)
}

#[no_mangle]
pub extern "C" fn expf(x: f32) -> f32 {
    libm::expf(x)
}

#[no_mangle]
pub extern "C" fn exp2f(x: f32) -> f32 {
    libm::exp2f(x)
}

#[no_mangle]
pub extern "C" fn logf(x: f32) -> f32 {
    libm::logf(x)
}

#[no_mangle]
pub extern "C" fn log2f(x: f32) -> f32 {
    libm::log2f(x)
}

#[no_mangle]
pub extern "C" fn log10f(x: f32) -> f32 {
    libm::log10f(x)
}

#[no_mangle]
pub extern "C" fn sqrtf(x: f32) -> f32 {
    libm::sqrtf(x)
}

#[no_mangle]
pub extern "C" fn cbrtf(x: f32) -> f32 {
    libm::cbrtf(x)
}

#[no_mangle]
pub extern "C" fn floorf(x: f32) -> f32 {
    libm::floorf(x)
}

#[no_mangle]
pub extern "C" fn ceilf(x: f32) -> f32 {
    libm::ceilf(x)
}

#[no_mangle]
pub extern "C" fn roundf(x: f32) -> f32 {
    libm::roundf(x)
}

#[no_mangle]
pub extern "C" fn truncf(x: f32) -> f32 {
    libm::truncf(x)
}

/// MSVC spells it with a leading underscore.
#[no_mangle]
pub extern "C" fn _hypotf(x: f32, y: f32) -> f32 {
    libm::hypotf(x, y)
}

#[no_mangle]
pub extern "C" fn hypotf(x: f32, y: f32) -> f32 {
    libm::hypotf(x, y)
}

// --- CRT startup helpers ----------------------------------------------------

/// `atexit` registration is a no-op: we never run destructors (the PE is
/// expected to stay resident so the WM can keep calling our draw callback).
#[no_mangle]
pub extern "C" fn atexit(_func: *const u8) -> i32 {
    0
}

/// The image uses small stack frames; an empty probe is what the other NovaOS
/// Rust programs ship with.
#[no_mangle]
pub unsafe extern "C" fn __chkstk() {}

/// Written by NovaOS's PE loader (`TlsRegisterImage`) with this image's TLS
/// slot; `__declspec(thread)` access goes through it.
#[no_mangle]
pub static mut _tls_index: u32 = 0;

#[no_mangle]
pub static _fltused: i32 = 0;

// Memory intrinsics, in case the optimizer emits calls despite compiler_builtins.
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        core::ptr::write_volatile(dst.add(i), c as u8);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn __security_check_cookie(_cookie: usize) {}

// --- the rest of libm ------------------------------------------------------
// The document engine (upstream wordcraft-layout / craft-docx) pulls in the
// double-precision half of libm as well: chart axis formatting rounds through
// `trunc`, geometry through `floor`/`sqrt`, and the inflater wants `strlen`.

macro_rules! unary {
    ($name:ident, $t:ty, $f:expr) => {
        #[no_mangle]
        pub extern "C" fn $name(x: $t) -> $t {
            #[allow(clippy::redundant_closure_call)]
            ($f)(x)
        }
    };
}

unary!(trunc, f64, libm::trunc);
unary!(floor, f64, libm::floor);
unary!(ceil, f64, libm::ceil);
unary!(round, f64, libm::round);
unary!(rint, f64, libm::rint);
unary!(nearbyint, f64, libm::rint);
unary!(sqrt, f64, libm::sqrt);
unary!(cbrt, f64, libm::cbrt);
unary!(exp, f64, libm::exp);
unary!(log, f64, libm::log);
unary!(log2, f64, libm::log2);
unary!(log10, f64, libm::log10);
unary!(sin, f64, libm::sin);
unary!(cos, f64, libm::cos);
unary!(tan, f64, libm::tan);
unary!(asin, f64, libm::asin);
unary!(acos, f64, libm::acos);
unary!(atan, f64, libm::atan);
unary!(asinh, f64, libm::asinh);
unary!(acosh, f64, libm::acosh);
unary!(atanh, f64, libm::atanh);
unary!(sinh, f64, libm::sinh);
unary!(cosh, f64, libm::cosh);
unary!(tanh, f64, libm::tanh);
unary!(fabs, f64, libm::fabs);
unary!(fabsf, f32, libm::fabsf);
unary!(expm1, f64, libm::expm1);
unary!(log1p, f64, libm::log1p);
unary!(tgamma, f64, libm::tgamma);
unary!(lgamma, f64, libm::lgamma);
unary!(erf, f64, libm::erf);
unary!(erfc, f64, libm::erfc);

#[no_mangle]
pub extern "C" fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

#[no_mangle]
pub extern "C" fn fmod(x: f64, y: f64) -> f64 {
    libm::fmod(x, y)
}

#[no_mangle]
pub extern "C" fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

#[no_mangle]
pub extern "C" fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

#[no_mangle]
pub extern "C" fn copysign(x: f64, y: f64) -> f64 {
    libm::copysign(x, y)
}

#[no_mangle]
pub extern "C" fn ldexp(x: f64, n: i32) -> f64 {
    libm::ldexp(x, n)
}

#[no_mangle]
pub extern "C" fn frexp(x: f64, e: *mut i32) -> f64 {
    let (m, ee) = libm::frexp(x);
    unsafe { *e = ee };
    m
}

#[no_mangle]
pub extern "C" fn modf(x: f64, ip: *mut f64) -> f64 {
    let (f, i) = libm::modf(x);
    unsafe { *ip = i };
    f
}

#[no_mangle]
pub extern "C" fn fmax(a: f64, b: f64) -> f64 {
    if a.is_nan() { b } else if b.is_nan() { a } else if a > b { a } else { b }
}

#[no_mangle]
pub extern "C" fn fmin(a: f64, b: f64) -> f64 {
    if a.is_nan() { b } else if b.is_nan() { a } else if a < b { a } else { b }
}

// --- C string / memory -----------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn strlen(s: *const u8) -> usize {
    let mut n = 0;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn strcmp(a: *const u8, b: *const u8) -> i32 {
    let mut i = 0;
    loop {
        let x = *a.add(i);
        let y = *b.add(i);
        if x != y || x == 0 {
            return x as i32 - y as i32;
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn strncmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let x = *a.add(i);
        let y = *b.add(i);
        if x != y || x == 0 {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn strcpy(dst: *mut u8, src: *const u8) -> *mut u8 {
    let mut i = 0;
    loop {
        let c = *src.add(i);
        *dst.add(i) = c;
        if c == 0 {
            return dst;
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn strncpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n && *src.add(i) != 0 {
        *dst.add(i) = *src.add(i);
        i += 1;
    }
    while i < n {
        *dst.add(i) = 0;
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strcat(dst: *mut u8, src: *const u8) -> *mut u8 {
    let mut n = strlen(dst);
    strcpy(dst.add(n), src);
    let _ = &mut n;
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strchr(s: *const u8, c: i32) -> *mut u8 {
    let mut i = 0;
    loop {
        let x = *s.add(i);
        if x == c as u8 {
            return s.add(i) as *mut u8;
        }
        if x == 0 {
            return core::ptr::null_mut();
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let x = *a.add(i);
        let y = *b.add(i);
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dst as usize) < (src as usize) {
        let mut i = 0;
        while i < n {
            *dst.add(i) = *src.add(i);
            i += 1;
        }
    } else if (dst as usize) > (src as usize) {
        let mut i = n;
        while i > 0 {
            i -= 1;
            *dst.add(i) = *src.add(i);
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memchr(s: *const u8, c: i32, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        if *s.add(i) == c as u8 {
            return s.add(i) as *mut u8;
        }
        i += 1;
    }
    core::ptr::null_mut()
}

// Windows' own libm entry points: `powf`/`fmodf` are referenced by the color
// conversion and geometry code, and MSVC's names are what the linker wants.
#[no_mangle]
pub extern "C" fn powf(x: f32, y: f32) -> f32 {
    libm::powf(x, y)
}

#[no_mangle]
pub extern "C" fn fmodf(x: f32, y: f32) -> f32 {
    libm::fmodf(x, y)
}

// MSVC 的 `type_info` RTTI 虚表。Rust 的 panic 类型信息引用了它；NovaOS 没有
// MSVC CRT，这里给出一个只占位的定义即可（panic=abort，不会真的展开异常）。
#[used]
#[export_name = "??_7type_info@@6B@"]
pub static TYPE_INFO_VFTABLE: [u64; 4] = [0; 4];

// Full wordcraft pulls a few more MSVC CRT / libm entry points (font shaping,
// C++ exception stubs in bundled native code). NovaOS never throws C++ and
// aborts on panic, so these are minimal link-time shims.
#[no_mangle]
pub extern "C" fn exp2(x: f64) -> f64 {
    libm::exp2(x)
}

#[no_mangle]
pub unsafe extern "C" fn strerror(_errnum: i32) -> *mut i8 {
    // Static empty message; callers only display it.
    static EMPTY: [i8; 1] = [0];
    EMPTY.as_ptr() as *mut i8
}

#[no_mangle]
pub unsafe extern "C" fn _CxxThrowException(_exception: *mut u8, _throw_info: *const u8) -> ! {
    // No C++ exception unwinding on NovaOS.
    crate::novaos::log("[crt] C++ exception thrown; aborting\n");
    core::arch::asm!("ud2");
    loop {}
}

// ntdll: named pipe creation, used by the automation control channel.
// Stubbed at link time; the NovaOS Win32 shim does not expose named pipes.
#[no_mangle]
pub unsafe extern "C" fn NtCreateNamedPipeFile(
    _handle: *mut *mut u8,
    _desired_access: u32,
    _attributes: *const u8,
    _io_status: *mut u8,
    _share_access: u32,
    _create_disposition: u32,
    _create_options: u32,
    _write_mode: u32,
    _read_mode: u32,
    _named_pipe_type: u32,
    _max_instances: u32,
    _inbound_quota: u32,
    _outbound_quota: u32,
    _default_timeout: *const u8,
) -> i32 {
    -1 // STATUS_UNSUCCESSFUL
}
