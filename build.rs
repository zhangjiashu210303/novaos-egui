//! Selects the default render backend at compile time.
//!
//! `EGUI_API=cpu|gl|vk cargo build --release` picks the path the app starts
//! with, so one source tree produces the CPU, OpenGL and Vulkan builds.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=EGUI_API");
    let api = env::var("EGUI_API").unwrap_or_else(|_| "gl".to_string());
    let code = match api.as_str() {
        "cpu" => "0",
        "vk" | "vulkan" => "2",
        _ => "1",
    };
    println!("cargo:rerun-if-env-changed=EGUI_ANIMATE");
    println!("cargo:rerun-if-env-changed=CRAFT_BRAND");
    let brand = env::var("CRAFT_BRAND").unwrap_or_else(|_| "egui".to_string());
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("api.txt"), code).expect("write api.txt");
    fs::write(out.join("brand.txt"), brand).expect("write brand.txt");
}
