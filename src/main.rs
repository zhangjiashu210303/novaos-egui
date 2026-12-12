//! egui on NovaOS — MVP.
//!
//! Entry point is `mainCRTStartup` instead of Rust's usual `main`: NovaOS's PE
//! loader jumps to AddressOfEntryPoint with no arguments and ships no MSVC CRT,
//! so we provide the one function the CRT would have provided. `std` still
//! works because the Win32 shim covers the heap, TLS, threads and sync
//! primitives that Rust's runtime touches.
#![no_main]
#![allow(non_snake_case)]

mod backend;
mod crt;
mod filemgr;
mod gl_render;
mod novaos;
mod raster;
#[cfg(feature = "engine")]
mod realdoc;
mod ui;
mod vk_render;

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    // The WM title bar shows the brand, so each craft build is identifiable
    // from the taskbar and the window frame.
    let mut title = String::from(crate::ui::brand_info().name);
    title.push_str(" on NovaOS");
    let code = backend::run(&title);
    unsafe { novaos::nova_exit(code) }
}
