//! novaos-egui library crate: the NovaOS platform layer for egui.
//!
//! The bundled applications (ui/backend/realdoc/filemgr) and the `eframe`
//! shim (`eframe-novaos`) both build on these modules.

pub mod backend;
pub mod crt;
pub mod filemgr;
pub mod gl_render;
pub mod hostapp;
pub mod novaos;
pub mod raster;
#[cfg(feature = "engine")]
pub mod realdoc;
pub mod ui;
pub mod vk_render;
