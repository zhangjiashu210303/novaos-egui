//! The real WordCraft engine, running on NovaOS.
//!
//! This is upstream code from github.com/storytold/wordcraft, unchanged:
//!
//! * `wordcraft-docx` parses the OOXML package (zip, relationships, styles, tables),
//! * `wordcraft-doc` holds the document model,
//! * `wordcraft-fonts` shapes text through harfrust/skrifa,
//! * `wordcraft-layout` paginates into pages and produces the display list.
//!
//! Only the last step is ours: the display list is turned into lines that the
//! egui painter draws with our own renderer, because NovaOS has no winit, no
//! wgpu and no vello.  Everything that decides *what* is on the page — line
//! breaks, justification, table column widths, list numbering, page breaks — is
//! the engine's own code.

use wordcraft_layout::display::{page_display, DisplayOptions, Draw};
use wordcraft_layout::{layout, LayoutCache, LayoutOptions};

/// One shaped run of text placed on a page, in page points.
pub struct TextRun {
    pub page: usize,
    pub text: String,
    /// Left edge of the first glyph, from the page's left edge.
    pub x: f32,
    /// Baseline, from the page's top edge.
    pub y: f32,
    pub size: f32,
    pub color: (u8, u8, u8),
    pub bold: bool,
    pub italic: bool,
}

pub struct Rule {
    pub page: usize,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub width: f32,
    pub color: (u8, u8, u8),
}

pub struct Fill {
    pub page: usize,
    pub rect: (f32, f32, f32, f32),
    pub color: (u8, u8, u8),
    pub alpha: f32,
}

pub struct PageSize {
    pub w: f32,
    pub h: f32,
    pub body: (f32, f32, f32, f32),
}

pub struct EngineDoc {
    pub runs: Vec<TextRun>,
    pub rules: Vec<Rule>,
    pub fills: Vec<Fill>,
    pub pages: Vec<PageSize>,
    /// Milliseconds the engine spent paginating, as it measured them.
    pub layout_ms: f64,
    pub blocks: usize,
    pub tables: usize,
    pub chars: usize,
    /// Core properties from the package (`docProps/core.xml`).
    pub title: String,
    pub author: String,
    /// Glyph count the engine emitted, for the on-screen diagnostic.
    pub glyphs: usize,
}

impl EngineDoc {
    pub fn page(&self, i: usize) -> Option<&PageSize> {
        self.pages.get(i)
    }
}

fn rgb(c: wordcraft_doc::props::Rgb) -> (u8, u8, u8) {
    (c.0, c.1, c.2)
}

/// Parse and paginate a `.docx` held in memory.
pub fn open(bytes: &[u8]) -> Result<EngineDoc, String> {
    let doc = wordcraft_docx::read(bytes).map_err(|e| format!("parse: {e}"))?;

    let mut cache = LayoutCache::default();
    let opts = LayoutOptions::default();
    let laid = layout(&doc, &mut cache, &opts);

    let mut out = EngineDoc {
        runs: Vec::new(),
        rules: Vec::new(),
        fills: Vec::new(),
        pages: Vec::with_capacity(laid.pages.len()),
        layout_ms: laid.ms,
        blocks: doc.body.len(),
        tables: 0,
        chars: 0,
        title: doc.core.title.clone(),
        author: doc.core.creator.clone(),
        glyphs: 0,
    };

    for block in doc.body.iter() {
        if matches!(**block, wordcraft_doc::Block::Table(_)) {
            out.tables += 1;
        }
    }

    let dopts = DisplayOptions::default();
    for (pi, page) in laid.pages.iter().enumerate() {
        out.pages.push(PageSize {
            w: page.w,
            h: page.h,
            body: (
                page.body.x,
                page.body.y,
                page.body.x + page.body.w,
                page.body.y + page.body.h,
            ),
        });

        for d in page_display(&doc, page, &dopts) {
            match d {
                Draw::Glyphs { size, glyphs, color, alpha, synth_bold, synth_italic, text, .. } => {
                    if text.is_empty() || alpha <= 0.01 {
                        continue;
                    }
                    let (x, y) = match glyphs.first() {
                        Some(g) => (g.1, g.2),
                        None => continue,
                    };
                    out.glyphs += glyphs.len();
                    out.chars += text.chars().count();
                    out.runs.push(TextRun {
                        page: pi,
                        text,
                        x,
                        y,
                        size,
                        color: rgb(color),
                        bold: synth_bold,
                        italic: synth_italic,
                    });
                }
                Draw::Line { x0, y0, x1, y1, width, color, alpha, .. } => {
                    let _ = alpha;
                    out.rules.push(Rule { page: pi, x0, y0, x1, y1, width, color: rgb(color) });
                }
                Draw::Fill { rect, color, alpha, .. } => {
                    out.fills.push(Fill {
                        page: pi,
                        rect: (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h),
                        color: rgb(color),
                        alpha,
                    });
                }
                _ => {}
            }
        }
    }

    if out.pages.is_empty() {
        return Err("layout produced no pages".into());
    }
    Ok(out)
}
