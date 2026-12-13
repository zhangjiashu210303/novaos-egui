//! The MVP: a small egui control panel.
//!
//! It is deliberately dense in *widget kinds* rather than features, because the
//! point of the MVP is to prove the port renders and routes input correctly:
//! panels, layout containers, text at several sizes, buttons, checkbox, radio
//! group, sliders, text edit, progress bar, scroll area and a custom painter.

use egui::{Color32, RichText, Sense, Stroke, Vec2};

/// 以 `CRAFT_BRAND=filemgr` 编译的 PE 直接以文件管理器为首页。
fn is_filemgr_brand() -> bool { BRAND.trim() == "filemgr" }

pub struct State {
    pub count: i32,
    pub freq: f32,
    pub amp: f32,
    pub phase: f32,
    pub animate: bool,
    pub show_grid: bool,
    pub name: String,
    pub mode: usize,
    pub progress: f32,
    pub frames: u64,
    pub last_ms: f32,
    pub frame_ms: f32,
    pub fps: f32,
    pub tess_ms: f32,
    pub raster_ms: f32,
    pub blit_ms: f32,
    pub bg: [u8; 3],
    pub ptr: (f32, f32),
    pub btn: i32,
    pub tex_count: usize,
    pub tex_bytes: usize,
    pub surface: (usize, usize),
    pub backend_name: &'static str,
    pub dirty_pct: i32,
    pub dirty_rects: i32,
    /// NVP package this image was launched from ("" when it is a bare EXE).
    pub pkg_file: String,
    pub pkg_name: String,
    pub pkg_version: String,
    pub pkg_id: String,
    pub pkg_res: u32,
    pub pkg_doc: String,
    /// The genuine .docx from the package, parsed and paginated by the upstream
    /// WordCraft engine. `None` for a bare EXE or when the package carries no
    /// document.
    #[cfg(feature = "engine")]
    pub real: Option<crate::realdoc::EngineDoc>,
    /// Why the engine declined to open the document, shown instead of the page.
    pub engine_note: String,
    /// 大型文件管理器：真实的 egui 压力测试程序。
    pub fm: crate::filemgr::FileManager,
    /// 当前是否显示文件管理器。
    pub filemgr: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            count: 7,
            freq: 1.0,
            amp: 0.8,
            phase: 0.0,
            animate: option_env!("EGUI_ANIMATE").is_some(),
            show_grid: true,
            name: String::from("nova"),
            mode: 0,
            progress: 0.35,
            frames: 0,
            last_ms: 0.0,
            frame_ms: 0.0,
            fps: 0.0,
            tess_ms: 0.0,
            raster_ms: 0.0,
            blit_ms: 0.0,
            bg: [22, 26, 34],
            ptr: (0.0, 0.0),
            btn: 0,
            tex_count: 0,
            tex_bytes: 0,
            surface: (0, 0),
            backend_name: "CPU raster.rs",
            dirty_pct: 0,
            dirty_rects: 0,
            pkg_file: String::new(),
            pkg_name: String::new(),
            pkg_version: String::new(),
            pkg_id: String::new(),
            pkg_res: 0,
            pkg_doc: String::new(),
            #[cfg(feature = "engine")]
            real: None,
            engine_note: String::new(),
            fm: crate::filemgr::FileManager::default(),
            filemgr: is_filemgr_brand(),
        }
    }
}

/// Pull a string field out of the flat JSON manifest the packer emits.
fn json_field(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let at = json.find(&pat)? + pat.len();
    let rest = &json[at..];
    let colon = rest.find(':')?;
    let rest = rest[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

impl State {
    /// Read the package manifest and the bundled sample document once, at
    /// startup.  A bare .EXE has no package, so the UI falls back to the
    /// built-in demo text.
    pub fn load_package(&mut self) {
        let man = crate::novaos::nvp_manifest();
        if man.is_empty() {
            return;
        }
        self.pkg_file = crate::novaos::nvp_self();
        self.pkg_name = json_field(&man, "name").unwrap_or_default();
        self.pkg_version = json_field(&man, "version").unwrap_or_default();
        self.pkg_id = json_field(&man, "id").unwrap_or_default();
        self.pkg_doc = crate::novaos::nvp_resource_text("doc.md");

        // The package carries a real .docx. Parsing and pagination are upstream
        // WordCraft code, not a stand-in: whatever it decides about line breaks,
        // column widths and page breaks is what the window shows.
        #[cfg(feature = "engine")]
        {
            let bytes = crate::novaos::nvp_resource_bytes("doc.docx");
            crate::novaos::log(&format!("engine: doc.docx {} bytes", bytes.len()));
            if bytes.is_empty() {
                self.engine_note = String::from("包内没有 doc.docx");
            } else {
                match crate::realdoc::open(&bytes) {
                    Ok(d) => {
                        crate::novaos::log(&format!(
                            "engine: {} pages, {} blocks, {} glyphs, {} ms",
                            d.pages.len(), d.blocks, d.glyphs, d.layout_ms
                        ));
                        self.real = Some(d)
                    }
                    Err(e) => {
                        crate::novaos::log(&format!("engine: error {}", e));
                        self.engine_note = e
                    }
                }
            }
        }
        self.pkg_res = if man.contains("\"resources\"") {
            man.matches("\"kind\"").count() as u32
        } else {
            0
        };
    }
}

pub const BRAND: &str = include_str!(concat!(env!("OUT_DIR"), "/brand.txt"));

/// One entry per storytold craft app.  Each NovaOS build is branded with its
/// own name, accent and tagline so the five PE images are distinct applications
/// sharing the same NovaOS egui backend.
pub struct BrandInfo {
    pub name: &'static str,
    pub tagline: &'static str,
    pub accent: Color32,
    pub doc: &'static str,
}

pub fn brand_info() -> BrandInfo {
    match BRAND.trim() {
        "filemgr" => BrandInfo { name: "文件管理器", tagline: "真实文件系统 · egui 压力测试",
            accent: Color32::from_rgb(90, 200, 160), doc: "浏览 / 搜索 / 预览 NovaOS 文件" },
        "wordcraft" => BrandInfo { name: "WordCraft", tagline: "文字处理 · 文档排版",
            accent: Color32::from_rgb(90, 155, 235), doc: "新建文档 / 打开 .docx / 段落与样式" },
        "gridcraft" => BrandInfo { name: "GridCraft", tagline: "电子表格 · 公式计算",
            accent: Color32::from_rgb(70, 190, 130), doc: "新建工作表 / 单元格 / 公式与图表" },
        "deckcraft" => BrandInfo { name: "DeckCraft", tagline: "演示文稿 · 幻灯片",
            accent: Color32::from_rgb(240, 122, 30), doc: "新建演示 / 幻灯片 / 主题与动画" },
        "pdfcraft" => BrandInfo { name: "PdfCraft", tagline: "PDF 阅读与编辑",
            accent: Color32::from_rgb(225, 80, 80), doc: "打开 PDF / 注释 / 页面管理" },
        "photocraft" => BrandInfo { name: "PhotoCraft", tagline: "图像编辑 · 照片处理",
            accent: Color32::from_rgb(190, 110, 220), doc: "导入照片 / 调整 / 滤镜与导出" },
        _ => BrandInfo { name: "egui", tagline: "immediate-mode UI",
            accent: Color32::from_rgb(86, 196, 235), doc: "NovaOS 移植演示" },
    }
}

const ACCENT: Color32 = Color32::from_rgb(86, 196, 235);
const WARM: Color32 = Color32::from_rgb(240, 176, 90);

/// The sample document shipped inside the NVP package, rendered as a page.
///
/// The text is plain markdown ("# " title, "## " section, "- " bullet) written
/// by tools/build-nvp.py, so the same renderer works for all five craft
/// packages and for any third-party package that follows the convention.
/// Draw the pages the WordCraft engine laid out, one paper sheet per page.
///
/// Every position here comes from the engine's display list: this function
/// only scales page points to pixels and hands the text to egui's painter.
#[cfg(feature = "engine")]
fn engine_view(ui: &mut egui::Ui, st: &State, brand: BrandInfo) {
    let Some(ed) = st.real.as_ref() else { return };

    ui.horizontal(|ui| {
        ui.label(RichText::new(brand.name).size(20.0).strong());
        ui.add_space(8.0);
        ui.label(
            RichText::new("真实 .docx · 上游 WordCraft 引擎")
                .size(11.0)
                .color(Color32::from_gray(140)),
        );
    });
    let caption = if ed.title.is_empty() {
        format!(
            "{} 页 · {} 块 · {} 表格 · {} 字 · 排版 {:.0} 毫秒",
            ed.pages.len(), ed.blocks, ed.tables, ed.chars, ed.layout_ms
        )
    } else {
        format!(
            "{} · {} 页 · {} 字 · 排版 {:.0} 毫秒",
            ed.title, ed.pages.len(), ed.chars, ed.layout_ms
        )
    };
    ui.label(
        RichText::new(caption)
            .size(10.5)
            .monospace()
            .color(brand.accent.gamma_multiply(0.85)),
    );
    ui.add_space(10.0);

    let avail = ui.available_width();
    for pi in 0..ed.pages.len() {
        let p = &ed.pages[pi];
        let scale = ((avail - 10.0) / p.w).clamp(0.15, 1.5);
        let page_size = Vec2::new(p.w * scale, p.h * scale);
        let (rect, _resp) = ui.allocate_exact_size(page_size, Sense::hover());
        let painter = ui.painter_at(rect);

        // Paper. Slightly warm so the black text reads as ink, not as UI.
        painter.rect_filled(rect, 1.0, Color32::from_rgb(253, 253, 251));

        for run in ed.runs.iter().filter(|r| r.page == pi) {
            let font = egui::FontId::proportional((run.size * scale).max(3.0));
            let color = Color32::from_rgb(run.color.0, run.color.1, run.color.2);
            // egui anchors a galley at its top; the engine gives us the
            // baseline, so lift it by the face's ascent (0.80 em for the
            // Source/Noto faces the engine shapes with).
            let pos = egui::pos2(
                rect.min.x + run.x * scale,
                rect.min.y + (run.y - run.size * 0.80) * scale,
            );
            painter.text(
                pos,
                egui::Align2::LEFT_TOP,
                &run.text,
                font,
                color,
            );
        }

        // Rules after text: table borders and underlines sit on top.
        for r in ed.rules.iter().filter(|r| r.page == pi) {
            painter.line_segment(
                [
                    egui::pos2(rect.min.x + r.x0 * scale, rect.min.y + r.y0 * scale),
                    egui::pos2(rect.min.x + r.x1 * scale, rect.min.y + r.y1 * scale),
                ],
                Stroke::new(
                    (r.width * scale).max(0.7),
                    Color32::from_rgb(r.color.0, r.color.1, r.color.2),
                ),
            );
        }

        painter.rect_stroke(
            rect,
            1.0,
            Stroke::new(1.0, Color32::from_gray(70)),
            egui::StrokeKind::Outside,
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("第 {} 页 · {:.0} × {:.0} 磅", pi + 1, p.w, p.h))
                .size(10.0)
                .color(Color32::from_gray(120)),
        );
        ui.add_space(12.0);
    }
}

fn document_card(ui: &mut egui::Ui, st: &mut State, brand: BrandInfo) {
    egui::Frame::group(ui.style())
        .fill(Color32::from_rgb(24, 28, 36))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(4.0);

            let doc = if st.pkg_doc.is_empty() {
                String::from(
                    "此镜像直接以 EXE 启动，没有挂载 NVP 包。\n\n                     用 run WORDCRAFT.NVP 启动，或从开始菜单打开 WordCraft，\n                     就能看到包内清单与随包分发的示例文档。",
                )
            } else {
                st.pkg_doc.clone()
            };

            let mut lines = doc.lines().peekable();
            let mut title = brand.name.to_string();
            if let Some(first) = lines.peek() {
                if let Some(t) = first.strip_prefix("# ") {
                    title = t.trim().to_string();
                    lines.next();
                }
            }

            ui.label(
                RichText::new(&title)
                    .size(21.0)
                    .strong()
                    .color(Color32::from_gray(232)),
            );
            ui.add_space(2.0);
            let caption = if st.pkg_file.is_empty() {
                format!("{} · 直接运行", brand.name)
            } else {
                format!(
                    "{} v{} · 包 {} · doc.md {} 行",
                    brand.name,
                    st.pkg_version,
                    st.pkg_file,
                    doc.lines().count()
                )
            };
            ui.label(
                RichText::new(caption)
                    .size(10.5)
                    .monospace()
                    .color(brand.accent.gamma_multiply(0.85)),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            for line in lines {
                if let Some(t) = line.strip_prefix("## ") {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t)
                            .size(14.5)
                            .strong()
                            .color(Color32::from_gray(226)),
                    );
                } else if let Some(t) = line.strip_prefix("# ") {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t)
                            .size(16.0)
                            .strong()
                            .color(brand.accent),
                    );
                } else if let Some(t) = line.strip_prefix("- ") {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("·").size(13.0).color(brand.accent));
                        ui.label(
                            RichText::new(t)
                                .size(13.0)
                                .color(Color32::from_gray(206)),
                        );
                    });
                } else if line.trim().is_empty() {
                    ui.add_space(6.0);
                } else {
                    ui.label(
                        RichText::new(line)
                            .size(13.0)
                            .color(Color32::from_gray(206)),
                    );
                }
            }
            ui.add_space(4.0);
        });
}

pub fn show(ui: &mut egui::Ui, st: &mut State) {
    let brand = brand_info();

    // F 键在演示面板与文件管理器之间切换。以 filemgr 品牌编译时默认处于
    // 文件管理器，用户随时可以切回演示面板。
    if ui.input(|i| i.key_pressed(egui::Key::F)) {
        st.filemgr = !st.filemgr;
    }
    if st.filemgr {
        egui::Panel::top("fm_titlebar")
            .exact_size(44.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("文件管理器").size(19.0).strong().color(brand.accent));
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("{} · F 返回演示面板 · {} fps", brand.tagline, st.fps as u32)).size(12.0).color(Color32::from_gray(150)));
                });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            st.fm.show(ui, brand.accent);
        });
        return;
    }

    // Keyboard shortcuts: they double as a way to exercise the input path on
    // hardware where the pointer is awkward (and they are genuinely handy).
    //   Space / Enter  increment the counter
    //   Up / Down      nudge the frequency
    //   A             toggle curve animation (stress-test the frame rate)
    let (inc, up, down, toggle_anim) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::A),
        )
    });
    if toggle_anim {
        st.animate = !st.animate;
    }
    if inc {
        st.count += 1;
    }
    if up {
        st.freq = (st.freq + 0.2).min(6.0);
    }
    if down {
        st.freq = (st.freq - 0.2).max(0.1);
    }

    if st.animate {
        st.phase += 0.045;
        ui.ctx().request_repaint();
    }

    egui::Panel::top("titlebar")
        .resizable(false)
        .exact_size(54.0)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(brand.name).size(22.0).strong().color(brand.accent));
                ui.label(
                    RichText::new("on NovaOS")
                        .size(22.0)
                        .color(Color32::from_gray(200)),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("{} · 渲染后端 {}", brand.tagline, st.backend_name))
                        .size(12.0)
                        .color(Color32::from_gray(130)),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new("空格 +1   上下键调频")
                        .size(11.0)
                        .monospace()
                        .color(Color32::from_gray(110)),
                );
                if !st.pkg_file.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("NVP · {}", st.pkg_file))
                            .size(10.0)
                            .monospace()
                            .color(Color32::from_gray(125)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "ptr {:.0},{:.0} b{}   frame {}",
                            st.ptr.0, st.ptr.1, st.btn, st.frames
                        ))
                        .size(12.0)
                        .monospace()
                        .color(Color32::from_gray(140)),
                    );
                });
            });
        });

    egui::Panel::left("controls")
        .resizable(false)
        .exact_size(300.0)
        .show(ui, |ui| {
            ui.add_space(8.0);
            ui.label(
                RichText::new(brand.name)
                    .size(18.0)
                    .strong()
                    .color(brand.accent),
            );
            ui.label(
                RichText::new(brand.doc)
                    .size(11.0)
                    .color(Color32::from_gray(150)),
            );
            ui.add_space(6.0);

            // The package identity comes from the NVP manifest, so a bare EXE
            // and an installed package are visibly different on screen.
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(
                    RichText::new(if st.pkg_file.is_empty() {
                        "未从 NVP 启动"
                    } else {
                        "NVP 包"
                    })
                    .size(11.0)
                    .color(Color32::from_gray(135)),
                );
                let rows = [
                    ("文件", if st.pkg_file.is_empty() { "—".to_string() } else { st.pkg_file.clone() }),
                    ("名称", if st.pkg_name.is_empty() { "—".to_string() } else { st.pkg_name.clone() }),
                    ("版本", if st.pkg_version.is_empty() { "—".to_string() } else { st.pkg_version.clone() }),
                    ("包 ID", if st.pkg_id.is_empty() { "—".to_string() } else { st.pkg_id.clone() }),
                ];
                egui::Grid::new("pkg")
                    .num_columns(2)
                    .spacing([10.0, 2.0])
                    .show(ui, |ui| {
                        for (k, v) in rows.iter() {
                            ui.label(RichText::new(*k).size(11.0).color(Color32::from_gray(125)));
                            ui.label(RichText::new(v).size(11.0).monospace());
                            ui.end_row();
                        }
                    });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(
                RichText::new("控件")
                    .size(11.0)
                    .color(Color32::from_gray(120)),
            );
            ui.add_space(6.0);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label("计数器");
                ui.horizontal(|ui| {
                    if ui.button("  -  ").clicked() {
                        st.count -= 1;
                    }
                    ui.label(
                        RichText::new(format!("{}", st.count))
                            .size(20.0)
                            .monospace()
                            .color(WARM),
                    );
                    if ui.button("  +  ").clicked() {
                        st.count += 1;
                    }
                    if ui.button("reset").clicked() {
                        st.count = 0;
                    }
                });
            });

            ui.add_space(8.0);
            ui.label("波形");
            ui.add(
                egui::Slider::new(&mut st.freq, 0.1..=6.0)
                    .text("频率")
                    .fixed_decimals(2),
            );
            ui.add(egui::Slider::new(&mut st.amp, 0.0..=1.0).text("幅度"));
            ui.checkbox(&mut st.animate, "动画");
            ui.checkbox(&mut st.show_grid, "网格");

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.label("形状");
            ui.radio_value(&mut st.mode, 0, "正弦");
            ui.radio_value(&mut st.mode, 1, "三角波");
            ui.radio_value(&mut st.mode, 2, "方波");

            ui.add_space(6.0);
            ui.label("文本输入");
            ui.text_edit_singleline(&mut st.name);
            ui.label(
                RichText::new(format!("len = {}", st.name.chars().count()))
                    .size(11.0)
                    .color(Color32::from_gray(140)),
            );

            ui.add_space(6.0);
            ui.label("进度");
            ui.add(egui::ProgressBar::new(st.progress).show_percentage());

            ui.add_space(8.0);
            if ui.button("推进进度").clicked() {
                st.progress = (st.progress + 0.2).min(1.0);
            }
        });

    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(6.0);
            #[cfg(feature = "engine")]
            let drew_pages = st.real.is_some();
            #[cfg(not(feature = "engine"))]
            let drew_pages = false;
            if drew_pages {
                #[cfg(feature = "engine")]
                engine_view(ui, st, brand);
            } else {
                document_card(ui, st, brand);
            }
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("实时曲线").size(16.0).strong());
                ui.add_space(6.0);
                ui.label(
                    RichText::new("painter.line_segment()")
                        .size(11.0)
                        .monospace()
                        .color(Color32::from_gray(130)),
                );
            });
            ui.add_space(6.0);

            let (resp, painter) =
                ui.allocate_painter(Vec2::new(ui.available_width(), 220.0), Sense::hover());
            let rect = resp.rect;
            painter.rect_filled(rect, 8.0, Color32::from_rgb(15, 18, 24));

            if st.show_grid {
                let grid = Color32::from_rgb(38, 44, 56);
                for i in 0..=4 {
                    let t = i as f32 / 4.0;
                    let x = rect.left() + t * rect.width();
                    let y = rect.top() + t * rect.height();
                    painter.line_segment(
                        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                        Stroke::new(1.0, grid),
                    );
                    painter.line_segment(
                        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                        Stroke::new(1.0, grid),
                    );
                }
            }

            let n = 140;
            let mut prev: Option<egui::Pos2> = None;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let x = rect.left() + 6.0 + t * (rect.width() - 12.0);
                let phase = t * st.freq + st.phase;
                let s = match st.mode {
                    1 => {
                        let p = phase.fract();
                        if p < 0.5 {
                            p * 4.0 - 1.0
                        } else {
                            3.0 - p * 4.0
                        }
                    }
                    2 => {
                        if (phase * std::f32::consts::TAU).sin() >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    _ => (phase * std::f32::consts::TAU).sin(),
                };
                let y = rect.center().y - s * st.amp * rect.height() * 0.42;
                let p = egui::pos2(x, y);
                if let Some(q) = prev {
                    painter.line_segment([q, p], Stroke::new(1.8, ACCENT));
                }
                prev = Some(p);
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "freq {:.2}   amp {:.2}   shape {}",
                    st.freq, st.amp, st.mode
                ))
                .size(12.0)
                .monospace()
                .color(Color32::from_gray(160)),
            );

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(RichText::new("适配状态").size(16.0).strong());
            ui.add_space(6.0);

            let rows: [(&str, String); 12] = [
                ("画面", format!("{}x{} 像素", st.surface.0, st.surface.1)),
                (
                    "textures",
                    format!("{} atlas, {} KB", st.tex_count, st.tex_bytes / 1024),
                ),
                ("界面+三角化", format!("{:.0} 毫秒", st.tess_ms)),
                ("光栅化", format!("{:.0} 毫秒", st.raster_ms)),
                ("上屏", format!("{:.0} 毫秒", st.blit_ms)),
                ("已绘帧数", format!("{}", st.frames)),
                ("呈现方式", st.backend_name.into()),
                ("脏区", format!("{}% / {} 块", st.dirty_pct, st.dirty_rects)),
                ("帧间隔", format!("{:.1} 毫秒", st.frame_ms)),
                ("帧率", format!("{:.0} 帧/秒", st.fps)),
                (
                    "文档引擎",
                    #[cfg(feature = "engine")]
                    match &st.real {
                        Some(d) => format!("WordCraft {} 页 / {} 块", d.pages.len(), d.blocks),
                        _ => String::from("—"),
                    },
                    #[cfg(not(feature = "engine"))]
                    String::from("—"),
                ),
                (
                    "排版+字形",
                    #[cfg(feature = "engine")]
                    match &st.real {
                        Some(d) => format!("{:.0} 毫秒 / {}", d.layout_ms, d.glyphs),
                        _ => String::from("—"),
                    },
                    #[cfg(not(feature = "engine"))]
                    String::from("—"),
                ),
            ];
            egui::Grid::new("stats")
                .num_columns(2)
                .spacing([18.0, 5.0])
                .show(ui, |ui| {
                    for (k, v) in rows.iter() {
                        ui.label(RichText::new(*k).size(12.0).color(Color32::from_gray(140)));
                        ui.label(RichText::new(v).size(12.0).monospace());
                        ui.end_row();
                    }
                });

            ui.add_space(10.0);
            ui.label(
                RichText::new(format!(
                    "egui 只产出三角形网格。当前由「{}」逐帧绘制：顶点位置、字形 UV、\n预乘 sRGB 颜色，混合方程 dst = src + dst·(1 - src.a)。",
                    st.backend_name
                ))
                .size(12.0)
                .color(Color32::from_gray(130)),
            );
        });
    });
}
