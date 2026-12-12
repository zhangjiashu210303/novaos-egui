//! Host-side replay harness.
//!
//! Compiles the *exact same* `raster.rs` + `ui.rs` used by the NovaOS binary and
//! drives them through egui on Linux, emitting PNGs. This separates "does the
//! egui integration render correctly" from "does NovaOS run the binary":
//! if the QEMU screenshot matches these images, the port is faithful.

#[path = "../../src/raster.rs"]
mod raster;
#[path = "../../src/ui.rs"]
mod ui;

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

fn frame(
    ctx: &egui::Context,
    tex: &mut raster::Textures,
    st: &mut ui::State,
    events: Vec<Event>,
    t: f64,
) -> (Vec<u8>, usize, usize) {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))),
        time: Some(t),
        max_texture_side: Some(2048),
        ..Default::default()
    };
    input.events = events;

    let out = ctx.run_ui(input, |ui| ui::show(ui, st));
    for (id, deltas) in &out.textures_delta.set {
        for d in deltas {
            tex.apply(*id, &d.image, d.pos);
        }
    }
    for id in &out.textures_delta.free {
        tex.free(*id);
    }
    let prims = ctx.tessellate(out.shapes, out.pixels_per_point);

    // Run the real rasterizer into an RGB order buffer, then convert to RGBA.
    let (w, h) = (1000usize, 700usize);
    let mut fb = vec![0u32; w * h];
    raster::render(&mut fb, w, h, raster::Order::Rgb, tex, st.bg, &prims);

    let mut rgba = Vec::with_capacity(w * h * 4);
    for p in &fb {
        rgba.push((p >> 16) as u8);
        rgba.push((p >> 8) as u8);
        rgba.push(*p as u8);
        rgba.push(255);
    }
    st.tex_count = tex.len();
    st.tex_bytes = tex.bytes();
    st.surface = (w, h);
    (rgba, w, h)
}

fn save(rgba: &[u8], w: usize, h: usize, path: &str) {
    image::save_buffer(path, rgba, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
    println!("wrote {path}");
}

fn main() {
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());
    let mut st = ui::State::default();
    let mut tex = raster::Textures::new();

    // Frame 1: cold start (font atlas build).
    let (rgba, w, h) = frame(&ctx, &mut tex, &mut st, vec![], 0.0);
    save(&rgba, w, h, "shot-1-initial.png");

    // Frame 2: pointer over the "+" button, then a click.
    let mut ev = vec![Event::PointerMoved(Pos2::new(109.0, 124.0))];
    ev.push(Event::PointerButton {
        pos: Pos2::new(109.0, 124.0),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    ev.push(Event::PointerButton {
        pos: Pos2::new(109.0, 124.0),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    let (rgba, w, h) = frame(&ctx, &mut tex, &mut st, ev, 0.1);
    save(&rgba, w, h, "shot-2-clicked.png");
    println!("count after click = {}", st.count);

    // Frame 3: drag the frequency slider, type into the text box, toggle a radio.
    let mut ev = vec![
        Event::PointerMoved(Pos2::new(95.0, 184.0)),
        Event::PointerButton {
            pos: Pos2::new(95.0, 184.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::default(),
        },
    ];
    let (rgba, w, h) = frame(&ctx, &mut tex, &mut st, ev, 0.2);
    save(&rgba, w, h, "shot-3-drag.png");

    let mut ev = vec![Event::PointerMoved(Pos2::new(40.0, 184.0))];
    ev.push(Event::PointerButton {
        pos: Pos2::new(40.0, 184.0),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    ev.push(Event::Key {
        key: egui::Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    });
    ev.push(Event::Text("n".into()));
    let (rgba, w, h) = frame(&ctx, &mut tex, &mut st, ev, 0.3);
    save(&rgba, w, h, "shot-4-typed.png");

    println!(
        "freq={:.2} amp={:.2} name={:?} textures={} ({} KB)",
        st.freq,
        st.amp,
        st.name,
        st.tex_count,
        st.tex_bytes / 1024
    );
}
