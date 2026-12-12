//! 大型文件管理器 —— 用来对 NovaOS 上的 egui 端口做真实压力测试。
//!
//! 它不是假数据：目录、文件大小和文件内容都通过 Rust 标准库访问
//! NovaOS 的 Win32 shim（CreateFileW / FindFirstFileW / ReadFile）。
//! 列表最多容纳 2048 项，所有文本预览都按字节读取并做 UTF-8 / 十六进制回退。

use egui::{Color32, RichText, Stroke, Vec2};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Size,
    Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Tiles,
}

struct Entry {
    name: String,
    size: u64,
    is_dir: bool,
}

impl Entry {
    fn kind(&self) -> &'static str {
        if self.is_dir {
            return "文件夹";
        }
        match self.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
            Some(ext) => match ext.as_str() {
                "nvp" => "NVP 应用包",
                "exe" => "可执行文件",
                "docx" | "doc" => "Word 文档",
                "xlsx" | "xls" => "电子表格",
                "pptx" | "ppt" => "演示文稿",
                "pdf" => "PDF 文档",
                "png" | "jpg" | "jpeg" | "bmp" => "图片",
                "md" | "txt" => "文本",
                "py" => "Python 脚本",
                "dll" | "lib" => "程序库",
                _ => "文件",
            },
            None => "文件",
        }
    }
}

/// 文件管理器的全部可变状态。放在 State 里，随窗口存活。
pub struct FileManager {
    path: String,
    entries: Vec<Entry>,
    selected: usize,
    query: String,
    sort: Sort,
    view: View,
    preview: String,
    status: String,
    dirty: bool,
    bookmarks: Vec<(&'static str, &'static str)>,
    last_count: usize,
}

impl Default for FileManager {
    fn default() -> Self {
        let mut fm = Self {
            path: String::from("C:\\"),
            entries: Vec::with_capacity(512),
            selected: usize::MAX,
            query: String::new(),
            sort: Sort::Name,
            view: View::List,
            preview: String::new(),
            status: String::new(),
            dirty: true,
            bookmarks: vec![
                ("系统盘", "C:\\"),
                ("根目录", "/"),
                ("标准库", "C:\\lib"),
                ("RAM 盘", "R:\\"),
            ],
            last_count: 0,
        };
        fm.refresh();
        if fm.entries.is_empty() {
            fm.path = String::from("/");
            fm.refresh();
        }
        fm
    }
}

fn human(n: u64) -> String {
    if n < 1024 {
        format!("{} B", n)
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f32 / 1024.0)
    } else {
        format!("{:.2} MB", n as f32 / (1024.0 * 1024.0))
    }
}

impl FileManager {
    fn refresh(&mut self) {
        self.entries.clear();
        match fs::read_dir(&self.path) {
            Ok(iter) => {
                for item in iter.flatten() {
                    if self.entries.len() >= 2048 {
                        break;
                    }
                    let name = item.file_name().to_string_lossy().into_owned();
                    let size = item.metadata().map(|m| m.len()).unwrap_or(0);
                    let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    self.entries.push(Entry { name, size, is_dir });
                }
                self.sort_entries();
                self.status = format!("已读取 {} 个项目", self.entries.len());
            }
            Err(e) => {
                self.status = format!("无法打开 {}: {}", self.path, e);
            }
        }
        self.last_count = self.entries.len();
        self.selected = usize::MAX;
        self.preview.clear();
        self.dirty = false;
    }

    fn sort_entries(&mut self) {
        match self.sort {
            Sort::Name => self.entries.sort_by(|a, b| {
                b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            Sort::Size => self.entries.sort_by(|a, b| b.size.cmp(&a.size)),
            Sort::Kind => self.entries.sort_by(|a, b| {
                a.kind().cmp(b.kind()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
        }
    }

    fn visible_indices(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        (0..self.entries.len())
            .filter(|&i| q.is_empty() || self.entries[i].name.to_lowercase().contains(&q))
            .collect()
    }

    fn open(&mut self, idx: usize) {
        if self.entries[idx].is_dir {
            let mut p = PathBuf::from(&self.path);
            p.push(&self.entries[idx].name);
            self.path = p.to_string_lossy().replace('/', "\\");
            self.refresh();
        } else {
            self.preview_file(idx, false);
        }
    }

    fn go_up(&mut self) {
        let p = self.path.trim_end_matches(|c| c == '\\' || c == '/');
        if let Some((head, _)) = p.rsplit_once('\\') {
            self.path = format!("{}\\", head);
        } else {
            self.path = String::from("C:\\");
        }
        self.refresh();
    }

    fn preview_file(&mut self, idx: usize, full: bool) {
        let mut p = PathBuf::from(&self.path);
        p.push(&self.entries[idx].name);
        let path = p.to_string_lossy().replace('/', "\\");
        match fs::read(&path) {
            Ok(bytes) => {
                let limit = if full { bytes.len().min(64 * 1024) } else { bytes.len().min(8192) };
                let part = &bytes[..limit];
                if let Ok(text) = std::str::from_utf8(part) {
                    self.preview = format!(
                        "路径: {}\n大小: {}\n\n{}",
                        path,
                        human(bytes.len() as u64),
                        text
                    );
                } else {
                    let mut hex = String::with_capacity(limit * 3);
                    for (i, b) in part.iter().take(512).enumerate() {
                        if i % 16 == 0 {
                            hex.push_str(&format!("\n{:04x}  ", i));
                        }
                        hex.push_str(&format!("{:02x} ", b));
                    }
                    self.preview = format!("路径: {}\n大小: {}\n{}", path, human(bytes.len() as u64), hex);
                }
                self.status = format!("已读取 {} ({} 字节)", self.entries[idx].name, bytes.len());
            }
            Err(e) => {
                self.preview = format!("无法读取 {}:\n{}", path, e);
                self.status = self.preview.clone();
            }
        }
    }

    /// 绘制完整的文件管理器界面。返回是否请求了重绘。
    pub fn show(&mut self, ui: &mut egui::Ui, accent: Color32) {
        if self.dirty {
            self.refresh();
        }
        let enter = ui.input(|i| {
            (
                i.key_pressed(egui::Key::F5),
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if enter.0 {
            self.refresh();
        }
        if enter.1 {
            self.go_up();
        }
        if enter.2 {
            self.query.clear();
        }

        // ── 工具栏 ──────────────────────────────────────────────
        egui::Frame::new().fill(Color32::from_rgb(28, 33, 44)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("↑ 上级").clicked() {
                    self.go_up();
                }
                if ui.button("⟳ 刷新").clicked() {
                    self.refresh();
                }
                ui.label("路径:");
                let w = (ui.available_width() - 300.0).max(140.0);
                ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(w));
                if ui.button("前往").clicked() {
                    self.refresh();
                }
                ui.separator();
                ui.label("搜索:");
                ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(150.0).hint_text("过滤文件名"));
            });
        });
        ui.add_space(3.0);
        egui::Frame::new().fill(Color32::from_rgb(24, 29, 39)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("排序").size(12.0).color(Color32::from_gray(140)));
                ui.selectable_value(&mut self.sort, Sort::Name, "名称");
                ui.selectable_value(&mut self.sort, Sort::Size, "大小");
                ui.selectable_value(&mut self.sort, Sort::Kind, "类型");
                if ui.button("应用排序").clicked() {
                    self.sort_entries();
                }
                ui.separator();
                ui.selectable_value(&mut self.view, View::List, "列表");
                ui.selectable_value(&mut self.view, View::Tiles, "磁贴");
                ui.separator();
                ui.label(RichText::new("F5 刷新 · Backspace 上级 · Enter 打开").size(11.0).color(Color32::from_gray(110)));
            });
        });
        ui.add_space(4.0);

        // ── 三栏主体 ────────────────────────────────────────────
        let vis = self.visible_indices();
        egui::Panel::left("fm_bookmarks")
            .exact_size(140.0)
            .show_inside(ui, |ui| {
                ui.label(RichText::new("位置").strong().color(accent));
                for (label, path) in self.bookmarks.clone() {
                    let active = path == self.path;
                    if ui.selectable_label(active, label).clicked() {
                        self.path = String::from(path);
                        self.refresh();
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("统计").strong().color(accent));
                ui.label(format!("共 {} 项", self.last_count));
                ui.label(format!("显示 {} 项", vis.len()));
                ui.label(format!(
                    "总大小 {}",
                    human(self.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum())
                ));
            });

        let selected = self.selected;
        egui::CentralPanel::default().show_inside(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("fm_list").show(ui, |ui| {
                match self.view {
                    View::List => {
                        for &idx in &vis {
                            let e = &self.entries[idx];
                            let is_sel = idx == selected;
                            let (click, dbl) = ui
                                .horizontal(|ui| {
                                    let rect = ui.available_rect_before_wrap();
                                    let row = ui.selectable_label(
                                        is_sel,
                                        RichText::new(if e.is_dir { format!("📁 {}", e.name) } else { e.name.clone() })
                                            .size(13.0),
                                    );
                                    ui.add_space(rect.width() - row.rect.width() - 2.0);
                                    ui.label(RichText::new(human(e.size)).size(11.0).color(Color32::from_gray(150)));
                                    ui.add_space(18.0);
                                    ui.label(RichText::new(e.kind()).size(11.0).color(Color32::from_gray(120)));
                                    (row.clicked(), row.double_clicked())
                                })
                                .inner;
                            if dbl || (click && idx != selected) {
                                if dbl {
                                    self.open(idx);
                                } else {
                                    self.selected = idx;
                                    self.preview_file(idx, false);
                                }
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    View::Tiles => {
                        let width = ui.available_width().max(200.0);
                        let cols = ((width / 150.0).floor() as usize).clamp(1, 8);
                        let count = vis.len();
                        for chunk in vis.chunks(cols) {
                            ui.horizontal(|ui| {
                                for &idx in chunk {
                                    let e = &self.entries[idx];
                                    let txt = format!(
                                        "{}\n{}",
                                        if e.name.len() > 18 { &e.name[..18] } else { &e.name },
                                        human(e.size)
                                    );
                                    if ui
                                        .add(egui::Button::new(RichText::new(txt).size(12.0)).min_size(Vec2::new(138.0, 56.0)))
                                        .on_hover_text(e.kind())
                                        .clicked()
                                    {
                                        self.selected = idx;
                                        if e.is_dir {
                                            self.open(idx);
                                        } else {
                                            self.preview_file(idx, false);
                                        }
                                    }
                                }
                            });
                        }
                        let _ = count;
                    }
                }
            });
        });

        egui::Panel::right("fm_preview")
            .exact_size(270.0)
            .show_inside(ui, |ui| {
                ui.label(RichText::new("预览").strong().color(accent));
                ui.separator();
                egui::ScrollArea::vertical().id_salt("fm_prev").show(ui, |ui| {
                    if self.preview.is_empty() {
                        ui.label(RichText::new("选择一个文件以查看内容").size(12.0).color(Color32::from_gray(120)));
                    } else {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.preview)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(24),
                        );
                        if ui.button("读取完整内容（上限 64KB）").clicked() {
                            if self.selected < self.entries.len() {
                                self.preview_file(self.selected, true);
                            }
                        }
                    }
                });
            });

        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status).size(11.0).color(Color32::from_gray(150)));
            ui.add_space(8.0);
            ui.label(RichText::new("NovaOS 文件管理器 · 真实文件系统访问").size(11.0).color(accent));
        });
        let _ = Stroke::new(1.0, accent);
    }
}
