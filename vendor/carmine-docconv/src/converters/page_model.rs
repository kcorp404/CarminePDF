//! The format-neutral reading of a PDF page, shared by the Word, PowerPoint and Excel writers.
//!
//! All coordinates are moved to the *displayed* page (CropBox origin, `/Rotate` applied). A page
//! becomes paragraphs with their source line breaks and baselines, tables (only when every word
//! of the region is accounted for in the cells), rotated text, vector art and placed images.

use crate::elements::{PathContent, PathOperation};
use crate::error::Result;
use crate::extractors::images::{ColorSpace, ImageData};
use crate::geometry::Rect;
use crate::layout::text_block::{TextChar, TextSpan};
use crate::structure::table_extractor::Table;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

/// Keeps an image's encoded bytes (`"jpg"` or `"png"`) and returns the reference to place it by.
pub(crate) type ImageStore<'a> = dyn FnMut(&str, Vec<u8>) -> Result<String> + 'a;

/// A styled piece of text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub(crate) text: String,
    pub(crate) font: String,
    pub(crate) size: f32,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) color: Option<(u8, u8, u8)>,
}

impl Run {
    fn plain(text: &str) -> Self {
        Self { text: text.to_string(), font: "Arial".into(), size: 10.0, bold: false, italic: false, color: None }
    }
}

pub(crate) fn twips(pt: f32) -> i32 {
    (finite(pt) * TWIPS_PER_PT).round().clamp(-(MAX_PAGE_TWIPS as f32), MAX_PAGE_TWIPS as f32) as i32
}

pub(crate) fn emu(pt: f32) -> i64 {
    (f64::from(finite(pt)) * f64::from(EMU_PER_PT)).round() as i64
}

/// The largest page side Office handles, in twips (22 in).
pub(crate) const MAX_PAGE_TWIPS: i32 = 31_680;

/// Twips per point. 1 pt = 20 twips (Word's basic unit).
pub(crate) const TWIPS_PER_PT: f32 = 20.0;

/// EMUs per point. 1 pt = 12 700 EMU.
pub(crate) const EMU_PER_PT: f32 = 12_700.0;

/// With exact line spacing Word sets the baseline 80% of the way down the line, whatever the
/// font (measured in Word across eight families, 8–36 pt, 1.0–1.5× leading).
pub(crate) const BASELINE_RATIO: f32 = 0.8;

/// Word refuses a table with 64 or more columns.
pub(crate) const MAX_TABLE_COLUMNS: usize = 63;

/// Drawing segments one shape may hold before a new shape starts.
pub(crate) const MAX_SHAPE_SEGMENTS: usize = 20_000;

/// Drawing segments kept per page; a page past this is a plot Word could not lay out.
pub(crate) const MAX_PAGE_SEGMENTS: usize = 400_000;

/// Text this far off horizontal (degrees) is written as a rotated box.
pub(crate) const ROTATED_DEGREES: f32 = 5.0;

/// Rotated text at least this large (points) is a watermark, kept behind the page's content.
pub(crate) const WATERMARK_SIZE: f32 = 36.0;

/// Maps PDF user space to the displayed page in points, origin bottom-left, y up.
#[derive(Clone, Copy)]
pub(crate) struct View {
    pub(crate) x0: f32,
    pub(crate) y0: f32,
    pub(crate) x1: f32,
    pub(crate) y1: f32,
    pub(crate) rot: i32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl View {
    pub(crate) fn new(doc: &crate::document::PdfDocument, page: usize) -> Result<Self> {
        let (a, b, c, d) = doc.get_page_visible_box(page)?;
        let (x0, y0, x1, y1) = (a.min(c), b.min(d), a.max(c), b.max(d));
        let rot = doc.get_page_rotation(page).unwrap_or(0).rem_euclid(360);
        let (w, h) = if rot == 90 || rot == 270 { (y1 - y0, x1 - x0) } else { (x1 - x0, y1 - y0) };
        Ok(Self { x0, y0, x1, y1, rot, w, h })
    }

    pub(crate) fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        match self.rot {
            90 => (y - self.y0, self.x1 - x),
            180 => (self.x1 - x, self.y1 - y),
            270 => (self.y1 - y, x - self.x0),
            _ => (x - self.x0, y - self.y0),
        }
    }

    pub(crate) fn rect(&self, r: &Rect) -> Rect {
        let (ax, ay) = self.pt(r.x, r.y);
        let (bx, by) = self.pt(r.x + r.width, r.y + r.height);
        Rect::new(ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs())
    }

    /// A baseline angle on the displayed page, in (-180, 180].
    pub(crate) fn angle(&self, degrees: f32) -> f32 {
        let a = (degrees - self.rot as f32).rem_euclid(360.0);
        if a > 180.0 {
            a - 360.0
        } else {
            a
        }
    }
}

pub(crate) fn finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

pub(crate) struct Page {
    pub(crate) w: f32,
    pub(crate) h: f32,
    pub(crate) blocks: Vec<Block>,
    pub(crate) tables: Vec<WordTable>,
    pub(crate) rotated: Vec<RotatedRun>,
    /// Large fills, painted beneath the images.
    pub(crate) under: Vec<VectorGroup>,
    pub(crate) pictures: Vec<Picture>,
    pub(crate) over: Vec<VectorGroup>,
}

/// One source paragraph: its lines of styled runs.
pub(crate) struct Block {
    pub(crate) lines: Vec<Vec<Run>>,
    pub(crate) x: f32,
    pub(crate) right: f32,
    /// Baseline of the first line, y up.
    pub(crate) first_baseline: f32,
    pub(crate) last_baseline: f32,
    pub(crate) last_right: f32,
    pub(crate) last_size: f32,
    pub(crate) size: f32,
    /// Distance between baselines once there are two lines.
    pub(crate) leading: Option<f32>,
    pub(crate) heading: Option<u8>,
}

impl Block {
    /// The exact line height to set.
    pub(crate) fn line_height(&self) -> f32 {
        self.leading.unwrap_or(self.size * 1.2).max(1.0)
    }

    pub(crate) fn top(&self, page_h: f32) -> f32 {
        page_h - self.first_baseline - BASELINE_RATIO * self.line_height()
    }

    pub(crate) fn bounds(&self, page_h: f32) -> Bounds {
        let top = self.top(page_h);
        Bounds {
            x0: self.x,
            x1: self.right,
            top,
            bottom: top + self.line_height() * self.lines.len() as f32,
        }
    }
}

pub(crate) struct Picture {
    pub(crate) rid: String,
    /// Unrotated box, y down.
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
    /// Clockwise degrees.
    pub(crate) rot: f32,
    pub(crate) flip_v: bool,
}

pub(crate) struct RotatedRun {
    /// Origin of the first glyph on the displayed page, y up.
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) angle: f32,
    pub(crate) size: f32,
    pub(crate) length: f32,
    pub(crate) run: Run,
}

pub(crate) fn rotated(angle: f32) -> bool {
    angle.abs() >= ROTATED_DEGREES
}

/// Analyse one page. `store` keeps an image's encoded bytes and returns how to refer to it.
pub(crate) fn read_page(
    doc: &crate::document::PdfDocument,
    i: usize,
    faces: &HashMap<String, String>,
    fonts: &mut Fonts,
    store: &mut ImageStore<'_>,
) -> Result<Page> {
    let view = View::new(doc, i)?;

    let mut chars = doc.extract_chars(i).unwrap_or_default();
    for c in &mut chars {
        let (x, y) = view.pt(c.origin_x, c.origin_y);
        c.origin_x = x;
        c.origin_y = y;
        c.rotation_degrees = view.angle(c.rotation_degrees);
    }
    let any_rotated = chars.iter().any(|c| rotated(c.rotation_degrees));
    let horizontal = chars.iter().filter(|c| !rotated(c.rotation_degrees)).count();
    let dominant = chars.is_empty() || horizontal * 4 >= chars.len() * 3;

    let mut spans = doc.extract_spans(i).unwrap_or_default();
    for s in &mut spans {
        s.bbox = view.rect(&s.bbox);
        s.rotation_degrees = view.angle(s.rotation_degrees);
    }
    // Rotated text is rebuilt from its characters below, so it is not lost here.
    if any_rotated {
        spans.retain(|s| {
            !rotated(s.rotation_degrees)
                && !crate::converters::pdf_to_ir::span_overlaps_rotated_chars(s, &chars, dominant)
        });
    }
    annotate_heading_levels(&mut spans);

    let mut paths: Vec<PathContent> = doc.extract_paths(i).unwrap_or_default();
    paths.retain(|p| p.stroke_color.is_some() || p.fill_color.is_some());

    // Tables take their words and, when ruled, their rules out of the flow.
    let mut tables = Vec::new();
    if view.rot == 0 {
        for table in doc.extract_tables(i).unwrap_or_default() {
            if let Some(t) = word_table(&table, &view, &mut spans, &mut paths, faces, fonts) {
                tables.push(t);
            }
        }
    }

    let rotated_runs = rotated_runs(&chars, faces, fonts);
    let blocks = text_blocks(spans, &chars, faces, fonts);

    let page_area = view.w * view.h;
    let mut segments = 0usize;
    let shapes: Vec<(Style, Vec<Seg>, Rect)> = paths
        .iter()
        .filter_map(|p| {
            let (style, segs, bbox) = page_path(p, &view)?;
            if bbox.width > view.w * 1.2 || bbox.height > view.h * 1.2 {
                return None;
            }
            // Clipping is not carried over, so a page-sized white or black fill that only
            // existed under a clip would blank the page.
            let share = bbox.width * bbox.height / page_area.max(1.0);
            if (style.fill == Some((0, 0, 0)) && share > 0.25)
                || (style.fill == Some((255, 255, 255)) && share > 0.5)
            {
                return None;
            }
            segments = segments.saturating_add(segs.len());
            (segments <= MAX_PAGE_SEGMENTS).then_some((style, segs, bbox))
        })
        .collect();
    let (under, over) = group_shapes(shapes, page_area);

    let pictures = page_pictures(doc, i, &view, store)?;
    Ok(Page {
        w: view.w,
        h: view.h,
        blocks,
        tables,
        rotated: rotated_runs,
        under,
        pictures,
        over,
    })
}

pub(crate) fn text_blocks(
    spans: Vec<TextSpan>,
    chars: &[TextChar],
    faces: &HashMap<String, String>,
    fonts: &mut Fonts,
) -> Vec<Block> {
    let mut origins: Vec<(f32, f32)> = chars
        .iter()
        .filter(|c| !rotated(c.rotation_degrees) && c.origin_y.is_finite() && c.origin_x.is_finite())
        .map(|c| (c.origin_y, c.origin_x))
        .collect();
    origins.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut blocks: Vec<Block> = Vec::new();
    // Justified word gaps stay under 1.6 em; a wider gap is a gutter or a separate field.
    for line in crate::converters::layout_lines::group_spans_into_lines_with_gap(spans, 1.6) {
        let runs = line_runs(&line.spans, faces, fonts);
        if runs.is_empty() {
            continue;
        }
        let size = line.spans.iter().map(|s| s.font_size).fold(0.0_f32, f32::max).max(1.0);
        let baseline = line_baseline(&line, &origins);
        let (x, right) = (line.x_pt, line.x_pt + line.width_pt);
        let heading = line.spans.first().and_then(|s| s.heading_level).filter(|n| (1..=6).contains(n));
        // Columns interleave in top-to-bottom order, so look back over the recent paragraphs.
        let target = blocks
            .iter()
            .rev()
            .take(12)
            .position(|b| b.heading == heading && continues(b, x, right, baseline, size))
            .map(|back| blocks.len() - 1 - back);
        match target.and_then(|k| blocks.get_mut(k)) {
            Some(b) => {
                let gap = b.last_baseline - baseline;
                b.leading = Some(match b.leading {
                    Some(l) => (l * (b.lines.len() - 1) as f32 + gap) / b.lines.len() as f32,
                    None => gap,
                });
                b.lines.push(runs);
                b.right = b.right.max(right);
                b.x = b.x.min(x);
                b.last_baseline = baseline;
                b.last_right = right;
                b.last_size = size;
                b.size = b.size.max(size);
            },
            None => blocks.push(Block {
                lines: vec![runs],
                x,
                right,
                first_baseline: baseline,
                last_baseline: baseline,
                last_right: right,
                last_size: size,
                size,
                leading: None,
                heading,
            }),
        }
    }
    blocks
}

/// Whether a line carries on paragraph `b`: same left edge and size, the paragraph's leading,
/// and the previous line ran close to full width (a short line ends a paragraph).
pub(crate) fn continues(b: &Block, x: f32, right: f32, baseline: f32, size: f32) -> bool {
    let unit = b.last_size.max(size);
    if (b.last_size - size).abs() > unit * 0.08 || (x - b.x).abs() > unit * 0.35 {
        return false;
    }
    let gap = b.last_baseline - baseline;
    // Below 0.98 em, exact spacing would clip ascenders in Word.
    if !(unit * 0.98..=unit * 1.7).contains(&gap) {
        return false;
    }
    if b.leading.is_some_and(|l| (gap - l).abs() > unit * 0.12) {
        return false;
    }
    let width = b.right - b.x;
    b.last_right >= b.x + width * 0.7 && right <= b.right + unit * 6.0
}

/// The line's baseline: the median glyph origin, so a superscript does not move it.
pub(crate) fn line_baseline(line: &crate::converters::layout_lines::Line, origins: &[(f32, f32)]) -> f32 {
    let (low, high) = (line.y_pt - 2.0, line.y_pt + line.height_pt + 2.0);
    let (left, right) = (line.x_pt - 1.0, line.x_pt + line.width_pt + 1.0);
    let start = origins.partition_point(|c| c.0 < low);
    let mut ys: Vec<f32> = origins
        .get(start..)
        .unwrap_or_default()
        .iter()
        .take_while(|c| c.0 <= high)
        .filter(|c| c.1 >= left && c.1 <= right)
        .map(|c| c.0)
        .collect();
    if ys.is_empty() {
        return line.y_pt + line.height_pt * 0.22;
    }
    ys.sort_by(f32::total_cmp);
    ys.get(ys.len() / 2).copied().unwrap_or(line.y_pt)
}

pub(crate) fn span_color(c: &crate::layout::text_block::Color) -> Option<(u8, u8, u8)> {
    if crate::color::is_document_black(c.r, c.g, c.b) {
        return None;
    }
    Some((channel(c.r), channel(c.g), channel(c.b)))
}

pub(crate) fn channel(v: f32) -> u8 {
    (finite(v) * 255.0).round().clamp(0.0, 255.0) as u8
}

pub(crate) fn line_runs(spans: &[TextSpan], faces: &HashMap<String, String>, fonts: &mut Fonts) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::with_capacity(spans.len());
    let mut previous: Option<&TextSpan> = None;
    for span in spans {
        let text = span.text.trim_matches('\u{0000}');
        if text.is_empty() {
            continue;
        }
        let run = span_run(text, span, faces, fonts);
        if let Some(prev) = previous {
            // The extractor's own word-gap test: it knows kerning, CJK and tracked-out titles.
            let spaced = prev.text.ends_with(char::is_whitespace) || text.starts_with(char::is_whitespace);
            if !spaced && crate::document::PdfDocument::should_insert_space(prev, span) {
                runs.push(Run { text: " ".into(), ..run.clone() });
            }
        }
        runs.push(run);
        previous = Some(span);
    }
    runs
}

pub(crate) fn span_run(text: &str, span: &TextSpan, faces: &HashMap<String, String>, fonts: &mut Fonts) -> Run {
    let face = fonts.resolve(&span.font_name, span.is_monospace, faces);
    Run {
        text: symbol_text(&face.name, text),
        font: face.name,
        size: span.font_size,
        bold: span.font_weight.is_bold() || face.bold,
        italic: span.is_italic || face.italic,
        color: span_color(&span.color),
    }
}

/// Rotated text, rebuilt from its characters: extraction order is not reading order, so glyphs
/// are grouped by angle, size and baseline, then sorted along the baseline.
pub(crate) fn rotated_runs(chars: &[TextChar], faces: &HashMap<String, String>, fonts: &mut Fonts) -> Vec<RotatedRun> {
    struct Glyph<'a> {
        c: &'a TextChar,
        along: f32,
        across: f32,
    }
    let mut groups: BTreeMap<(i32, i32), Vec<Glyph<'_>>> = BTreeMap::new();
    for c in chars.iter().filter(|c| rotated(c.rotation_degrees)) {
        if !(c.origin_x.is_finite() && c.origin_y.is_finite() && c.rotation_degrees.is_finite()) {
            continue;
        }
        let angle = c.rotation_degrees.round() as i32;
        let (sin, cos) = (angle as f32).to_radians().sin_cos();
        let glyph = Glyph {
            c,
            along: c.origin_x * cos + c.origin_y * sin,
            across: -c.origin_x * sin + c.origin_y * cos,
        };
        groups.entry((angle, (c.font_size * 10.0).round() as i32)).or_default().push(glyph);
    }
    let mut out = Vec::new();
    for mut glyphs in groups.into_values() {
        glyphs.sort_by(|a, b| a.across.total_cmp(&b.across));
        let mut lines: Vec<Vec<Glyph<'_>>> = Vec::new();
        for g in glyphs {
            let tolerance = g.c.font_size.max(1.0) * 0.3;
            match lines.last_mut() {
                Some(line) if line.last().is_some_and(|l| (g.across - l.across).abs() <= tolerance) => line.push(g),
                _ => lines.push(vec![g]),
            }
        }
        for mut line in lines {
            line.sort_by(|a, b| a.along.total_cmp(&b.along));
            let size = line.first().map_or(1.0, |g| g.c.font_size.max(1.0));
            let mut start = 0;
            for k in 1..=line.len() {
                let split = k == line.len() || line[k].along - line[k - 1].along > size * 2.5;
                if !split {
                    continue;
                }
                let piece = &line[start..k];
                start = k;
                let mut text = String::with_capacity(piece.len());
                for (n, g) in piece.iter().enumerate() {
                    if n > 0
                        && g.along - piece[n - 1].along > size * 0.9
                        && !text.ends_with(' ')
                        && g.c.char != ' '
                    {
                        text.push(' ');
                    }
                    text.push(g.c.char);
                }
                let text = text.trim().to_string();
                let (Some(first), Some(last)) = (piece.first(), piece.last()) else { continue };
                if text.is_empty() {
                    continue;
                }
                let face = fonts.resolve(&first.c.font_name, first.c.is_monospace, faces);
                let run = Run {
                    text: symbol_text(&face.name, &text),
                    font: face.name,
                    size: first.c.font_size,
                    bold: first.c.font_weight.is_bold() || face.bold,
                    italic: first.c.is_italic || face.italic,
                    color: span_color(&first.c.color),
                };
                out.push(RotatedRun {
                    x: first.c.origin_x,
                    y: first.c.origin_y,
                    angle: first.c.rotation_degrees,
                    size,
                    length: (last.along - first.along) + size * 0.8,
                    run,
                });
            }
        }
    }
    out
}

pub(crate) struct Face {
    pub(crate) name: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

/// The faces used in the document that Word may need to substitute, with what to substitute.
#[derive(Default)]
pub(crate) struct Fonts {
    pub(crate) used: BTreeMap<String, &'static str>,
}

impl Fonts {
    pub(crate) fn resolve(&mut self, raw: &str, monospace: bool, faces: &HashMap<String, String>) -> Face {
        let real = faces.get(raw).map_or(raw, String::as_str);
        let name = real.split_once('+').map_or(real, |(tag, rest)| if tag.len() == 6 { rest } else { real });
        let lower = name.to_ascii_lowercase();
        let bold = ["bold", "black", "heavy", "semibold", "demi"].iter().any(|w| lower.contains(w));
        let italic = lower.contains("italic") || lower.contains("oblique");
        let synthetic = name.len() < 12 && name.starts_with('F') && name.bytes().skip(1).all(|b| b.is_ascii_digit());
        let family = if synthetic {
            if monospace { "Courier New" } else { "Times New Roman" }.to_string()
        } else {
            word_family(name, monospace)
        };
        if !matches!(family.as_str(), "Arial" | "Times New Roman" | "Courier New") {
            self.used.entry(family.clone()).or_insert_with(|| substitute(&family, monospace));
        }
        Face { name: family, bold, italic }
    }

    pub(crate) fn table_xml(&self) -> String {
        let mut out = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        );
        for (name, alt) in &self.used {
            let (family, pitch) = match *alt {
                "Courier New" => ("modern", "fixed"),
                "Times New Roman" => ("roman", "variable"),
                _ => ("swiss", "variable"),
            };
            let _ = write!(
                out,
                r#"<w:font w:name="{}"><w:altName w:val="{alt}"/><w:family w:val="{family}"/><w:pitch w:val="{pitch}"/></w:font>"#,
                escape_xml(name)
            );
        }
        out.push_str("</w:fonts>");
        out
    }
}

/// The installed family a PDF BaseFont stands for: `ABCDEF+TimesNewRomanPS-BoldMT` is Times New
/// Roman. Word's own guess for an unknown PostScript name is often a much wider face.
/// Office addresses the glyphs of a dingbat font in the private-use range: the Wingdings bullet at
/// code 0x6C is U+F06C. As a plain `l`, or a C1 control code, it shows the wrong glyph or a box.
pub(crate) fn symbol_text(font: &str, text: &str) -> String {
    let lower = font.to_ascii_lowercase();
    if !(lower.starts_with("wingdings") || lower.starts_with("webdings")) {
        return text.to_string();
    }
    text.chars()
        .map(|c| {
            let code = c as u32;
            if (0x21..=0xFF).contains(&code) {
                char::from_u32(0xF000 + code).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

pub(crate) fn word_family(name: &str, monospace: bool) -> String {
    let base = name.split([',', '-']).next().unwrap_or(name).trim();
    let mut base = base.to_string();
    for suffix in ["PSMT", "PS", "MT"] {
        if base.len() > suffix.len() + 2 && base.ends_with(suffix) {
            base.truncate(base.len() - suffix.len());
            break;
        }
    }
    let key: String = base.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let starts = |list: &[&str]| list.iter().any(|p| key.starts_with(p));
    if starts(&["arial", "helvetica", "arimo", "liberationsans", "nimbussans", "texgyreheros", "freesans"])
        && !key.contains("narrow")
    {
        return "Arial".into();
    }
    if starts(&["timesnewroman", "times", "tinos", "liberationserif", "nimbusroman", "texgyretermes", "freeserif"]) {
        return "Times New Roman".into();
    }
    if starts(&["couriernew", "courier", "cousine", "liberationmono", "nimbusmono", "texgyrecursor", "freemono"]) {
        return "Courier New".into();
    }
    if key.is_empty() {
        return if monospace { "Courier New" } else { "Arial" }.into();
    }
    if key.starts_with("dejavu") {
        return base.replacen("DejaVu", "DejaVu ", 1).trim().to_string();
    }
    // "SegoeUI" → "Segoe UI", "MyriadPro" → "Myriad Pro".
    let mut spaced = String::with_capacity(base.len() + 4);
    let mut previous: Option<char> = None;
    for c in base.chars() {
        if previous.is_some_and(|p| p.is_lowercase() && c.is_uppercase()) {
            spaced.push(' ');
        }
        spaced.push(c);
        previous = Some(c);
    }
    spaced
}

pub(crate) fn substitute(family: &str, monospace: bool) -> &'static str {
    let key = family.to_ascii_lowercase();
    if monospace || ["mono", "consolas", "code", "typewriter", "menlo"].iter().any(|w| key.contains(w)) {
        return "Courier New";
    }
    const SERIF: [&str; 19] = [
        "serif", "roman", "garamond", "georgia", "palatino", "cambria", "minion", "antiqua", "century",
        "baskerville", "caslon", "didot", "bodoni", "libertine", "charter", "utopia", "sabon", "bookman", "merriweather",
    ];
    if !key.contains("sans") && SERIF.iter().any(|w| key.contains(w)) {
        "Times New Roman"
    } else {
        "Arial"
    }
}

pub(crate) struct WordTable {
    pub(crate) x: f32,
    pub(crate) top: f32,
    pub(crate) columns: Vec<f32>,
    pub(crate) rows: Vec<WordRow>,
    /// Border width (eighths of a point) and colour, for a table with a complete ruled grid.
    pub(crate) border: Option<(u32, (u8, u8, u8))>,
    pub(crate) bounds: Bounds,
}

pub(crate) struct WordRow {
    pub(crate) height: f32,
    pub(crate) cells: Vec<WordCell>,
}

pub(crate) struct WordCell {
    pub(crate) span: usize,
    pub(crate) width: f32,
    /// `Some(true)` starts a vertical merge, `Some(false)` continues one.
    pub(crate) merge: Option<bool>,
    pub(crate) indent: f32,
    pub(crate) line: f32,
    pub(crate) run: Option<Run>,
}

pub(crate) fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Merge values closer than `tolerance`, in ascending order.
pub(crate) fn cluster(mut values: Vec<f32>, tolerance: f32) -> Vec<f32> {
    values.retain(|v| v.is_finite());
    values.sort_by(f32::total_cmp);
    let mut out: Vec<(f32, usize)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((mean, n)) if (v - *mean).abs() <= tolerance => {
                *mean = (*mean * *n as f32 + v) / (*n + 1) as f32;
                *n += 1;
            },
            _ => out.push((v, 1)),
        }
    }
    out.into_iter().map(|(v, _)| v).collect()
}

/// The horizontal and vertical rule positions a path draws, if it is a rule or stroked box.
pub(crate) fn rule_edges(p: &PathContent, xs: &mut Vec<f32>, ys: &mut Vec<f32>) -> bool {
    let b = &p.bbox;
    if p.fill_color.is_none() {
        if let [PathOperation::Rectangle(x, y, w, h), ..] = p.operations.as_slice() {
            if w.abs() > 2.0 && h.abs() > 2.0 {
                xs.extend([*x, *x + *w]);
                ys.extend([*y, *y + *h]);
                return true;
            }
        }
    }
    if b.height.abs() <= 1.5 && b.width.abs() > 3.0 {
        ys.push(b.y + b.height / 2.0);
        return true;
    }
    if b.width.abs() <= 1.5 && b.height.abs() > 3.0 {
        xs.push(b.x + b.width / 2.0);
        return true;
    }
    false
}

/// A Word table for `t`, taking its spans (and rules, when they form the full grid) off the
/// page. `None` leaves the region as positioned text: the table must account for every word in
/// it, or converting it would lose content.
pub(crate) fn word_table(
    t: &Table,
    view: &View,
    spans: &mut Vec<TextSpan>,
    paths: &mut Vec<PathContent>,
    faces: &HashMap<String, String>,
    fonts: &mut Fonts,
) -> Option<WordTable> {
    let bbox = view.rect(t.bbox.as_ref()?);
    let (n_rows, n_cols) = (t.rows.len(), t.col_count);
    if n_rows < 2 || !(2..=MAX_TABLE_COLUMNS).contains(&n_cols) {
        return None;
    }

    // Place every cell on the grid, honouring spans.
    struct Placed<'a> {
        row: usize,
        col: usize,
        cell: &'a crate::structure::table_extractor::TableCell,
        rect: Rect,
        colspan: usize,
        rowspan: usize,
    }
    let mut placed: Vec<Placed<'_>> = Vec::new();
    let mut busy = vec![0usize; n_cols];
    for (r, row) in t.rows.iter().enumerate() {
        let mut col = 0usize;
        for cell in &row.cells {
            while busy.get(col).is_some_and(|until| *until > r) {
                col += 1;
            }
            let colspan = (cell.colspan as usize).max(1);
            let rowspan = (cell.rowspan as usize).max(1);
            if col + colspan > n_cols || r + rowspan > n_rows {
                return None;
            }
            for slot in busy.get_mut(col..col + colspan)? {
                *slot = r + rowspan;
            }
            if let Some(rect) = cell.bbox.as_ref().map(|b| view.rect(b)) {
                placed.push(Placed { row: r, col, cell, rect, colspan, rowspan });
            } else if !cell.text.trim().is_empty() {
                return None;
            }
            col += colspan;
        }
    }

    // Prose that merely lines up is not a table.
    let filled: Vec<&Placed<'_>> = placed.iter().filter(|p| !p.cell.text.trim().is_empty()).collect();
    if filled.len() * 5 < (n_rows * n_cols) * 2 {
        return None;
    }
    let chars: usize = filled.iter().map(|p| p.cell.text.chars().count()).sum();
    if chars / filled.len().max(1) > 60 {
        return None;
    }

    // Every word in the region must be in a cell, exactly once.
    let inside = |s: &TextSpan| {
        let (cx, cy) = (s.bbox.x + s.bbox.width / 2.0, s.bbox.y + s.bbox.height / 2.0);
        cx >= bbox.x - 1.0 && cx <= bbox.x + bbox.width + 1.0 && cy >= bbox.y - 1.0 && cy <= bbox.y + bbox.height + 1.0
    };
    let mut page_words: Vec<String> = spans.iter().filter(|s| inside(s)).flat_map(|s| words(&s.text)).collect();
    let mut cell_words: Vec<String> = filled.iter().flat_map(|p| words(&p.cell.text)).collect();
    page_words.sort_unstable();
    cell_words.sort_unstable();
    if page_words.is_empty() || page_words != cell_words {
        return None;
    }

    // The grid: from the rules when they draw every column and row, else from the text.
    let (mut rule_x, mut rule_y) = (Vec::new(), Vec::new());
    let mut rule_paths = Vec::new();
    let near = |r: &Rect| {
        r.x >= bbox.x - 8.0
            && r.x + r.width <= bbox.x + bbox.width + 8.0
            && r.y >= bbox.y - 8.0
            && r.y + r.height <= bbox.y + bbox.height + 8.0
    };
    for (k, p) in paths.iter().enumerate() {
        if near(&view.rect(&p.bbox)) && p.stroke_color.is_some() | p.fill_color.is_some() {
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            if rule_edges(p, &mut xs, &mut ys) {
                rule_x.extend(xs.into_iter().map(|x| view.pt(x, 0.0).0));
                rule_y.extend(ys.into_iter().map(|y| view.pt(0.0, y).1));
                rule_paths.push(k);
            }
        }
    }
    let rule_x = cluster(rule_x, 1.5);
    let mut rule_y = cluster(rule_y, 1.5);
    rule_y.reverse();
    let ruled = rule_x.len() == n_cols + 1 && rule_y.len() == n_rows + 1;

    let (edges, tops): (Vec<f32>, Vec<f32>) = if ruled {
        (rule_x, rule_y)
    } else {
        let mut lefts = vec![f32::INFINITY; n_cols];
        for p in placed.iter().filter(|p| p.colspan == 1) {
            if let Some(l) = lefts.get_mut(p.col) {
                *l = l.min(p.rect.x);
            }
        }
        let mut row_tops = vec![f32::NEG_INFINITY; n_rows];
        for p in &placed {
            if let Some(top) = row_tops.get_mut(p.row) {
                *top = top.max(p.rect.y + p.rect.height);
            }
        }
        if lefts.iter().chain(&row_tops).any(|v| !v.is_finite()) {
            return None;
        }
        lefts.push(bbox.x + bbox.width);
        row_tops.push(bbox.y);
        (lefts, row_tops)
    };
    if edges.windows(2).any(|w| w[1] - w[0] < 3.0) || tops.windows(2).any(|w| w[0] - w[1] < 3.0) {
        return None;
    }

    let columns: Vec<f32> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    let mut rows = Vec::with_capacity(n_rows);
    for r in 0..n_rows {
        let height = tops.get(r)? - tops.get(r + 1)?;
        let mut cells = Vec::new();
        let mut col = 0usize;
        while col < n_cols {
            // The cell that starts here, or the one a row above spans down through it.
            let own = placed.iter().find(|p| p.row == r && p.col == col);
            let through = placed.iter().find(|p| {
                p.row < r && p.row + p.rowspan > r && p.col == col
            });
            let (colspan, merge, source) = match (own, through) {
                (Some(p), _) => (p.colspan, (p.rowspan > 1).then_some(true), Some(p)),
                (None, Some(p)) => (p.colspan, Some(false), None),
                (None, None) => (1, None, None),
            };
            let width: f32 = columns.get(col..col + colspan)?.iter().sum();
            let (run, size, indent) = match source {
                Some(p) if !p.cell.text.trim().is_empty() => {
                    let style = spans.iter().find(|s| {
                        let (cx, cy) = (s.bbox.x + s.bbox.width / 2.0, s.bbox.y + s.bbox.height / 2.0);
                        cx >= p.rect.x - 1.0
                            && cx <= p.rect.x + p.rect.width + 1.0
                            && cy >= p.rect.y - 1.0
                            && cy <= p.rect.y + p.rect.height + 1.0
                    });
                    let text = p.cell.text.trim();
                    let (run, size) = match style {
                        Some(s) => (Some(span_run(text, s, faces, fonts)), s.font_size),
                        None => (Some(Run::plain(text)), 10.0),
                    };
                    let left = edges.get(col).copied().unwrap_or(p.rect.x);
                    let text_x = spans
                        .iter()
                        .filter(|s| {
                            let (cx, cy) = (s.bbox.x + s.bbox.width / 2.0, s.bbox.y + s.bbox.height / 2.0);
                            cx >= left
                                && cx <= left + width
                                && cy >= p.rect.y - 1.0
                                && cy <= p.rect.y + p.rect.height + 1.0
                        })
                        .map(|s| s.bbox.x)
                        .fold(f32::INFINITY, f32::min);
                    let text_x = if text_x.is_finite() { text_x } else { p.rect.x };
                    (run, size, (text_x - left).clamp(0.0, (width - 2.0).max(0.0)))
                },
                _ => (None, 10.0, 0.0),
            };
            cells.push(WordCell { span: colspan, width, merge, indent, line: (size * 1.2).max(1.0), run });
            col += colspan;
        }
        rows.push(WordRow { height, cells });
    }

    // Keep the first rule's look for the whole grid.
    let border = ruled.then(|| {
        let first = rule_paths.first().and_then(|k| paths.get(*k));
        let width = first.map_or(0.5, |p| p.stroke_width.max(0.25));
        let color = first
            .and_then(|p| p.stroke_color.as_ref().or(p.fill_color.as_ref()))
            .map_or((0, 0, 0), |c| (channel(c.r), channel(c.g), channel(c.b)));
        (((width * 8.0).round() as u32).clamp(2, 96), color)
    });
    if ruled {
        for k in rule_paths.into_iter().rev() {
            paths.remove(k);
        }
    }
    spans.retain(|s| !inside(s));

    let (x, right) = (*edges.first()?, *edges.last()?);
    let (top, bottom) = (view.h - *tops.first()?, view.h - *tops.last()?);
    Some(WordTable {
        x,
        top,
        columns,
        rows,
        border,
        bounds: Bounds { x0: x, x1: right, top, bottom },
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub(crate) fill: Option<(u8, u8, u8)>,
    pub(crate) stroke: Option<(u8, u8, u8)>,
    pub(crate) width: f32,
    pub(crate) dashed: bool,
}

/// A drawing segment on the displayed page, y down.
#[derive(Clone, Copy)]
pub(crate) enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A run of same-style paths drawn as one shape; each stays its own `a:path`, so overlapping
/// fills do not cancel each other out.
pub(crate) struct VectorGroup {
    pub(crate) style: Style,
    pub(crate) paths: Vec<Vec<Seg>>,
    pub(crate) bbox: Rect,
    pub(crate) segments: usize,
}

pub(crate) fn page_path(p: &PathContent, view: &View) -> Option<(Style, Vec<Seg>, Rect)> {
    let rgb = |c: &crate::layout::text_block::Color| (channel(c.r), channel(c.g), channel(c.b));
    let style = Style {
        fill: p.fill_color.as_ref().map(rgb),
        stroke: p.stroke_color.as_ref().map(rgb),
        width: finite(p.stroke_width).max(0.25),
        dashed: p.dash_pattern.as_ref().is_some_and(|(d, _)| !d.is_empty()),
    };
    let at = |x: f32, y: f32| {
        let (dx, dy) = view.pt(x, y);
        (finite(dx), finite(view.h - dy))
    };
    let mut segs = Vec::with_capacity(p.operations.len() + 4);
    for op in &p.operations {
        match *op {
            PathOperation::MoveTo(x, y) => {
                let (x, y) = at(x, y);
                segs.push(Seg::Move(x, y));
            },
            PathOperation::LineTo(x, y) => {
                let (x, y) = at(x, y);
                segs.push(Seg::Line(x, y));
            },
            PathOperation::CurveTo(a, b, c, d, e, f) => {
                let (a, b) = at(a, b);
                let (c, d) = at(c, d);
                let (e, f) = at(e, f);
                segs.push(Seg::Curve(a, b, c, d, e, f));
            },
            PathOperation::Rectangle(x, y, w, h) => {
                let (ax, ay) = at(x, y);
                let (bx, by) = at(x + w, y);
                let (cx, cy) = at(x + w, y + h);
                let (dx, dy) = at(x, y + h);
                segs.extend([Seg::Move(ax, ay), Seg::Line(bx, by), Seg::Line(cx, cy), Seg::Line(dx, dy), Seg::Close]);
            },
            PathOperation::ClosePath => segs.push(Seg::Close),
        }
    }
    // A segment before any move has no start point in DrawingML.
    if !matches!(segs.first(), Some(Seg::Move(..))) {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut grow = |x: f32, y: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for s in &segs {
        match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => grow(x, y),
            Seg::Curve(a, b, c, d, e, f) => {
                grow(a, b);
                grow(c, d);
                grow(e, f);
            },
            Seg::Close => {},
        }
    }
    (x1 >= x0 && y1 >= y0).then(|| (style, segs, Rect::new(x0, y0, x1 - x0, y1 - y0)))
}

/// Group consecutive same-style paths; fills covering a tenth of the page go beneath images.
pub(crate) fn group_shapes(shapes: Vec<(Style, Vec<Seg>, Rect)>, page_area: f32) -> (Vec<VectorGroup>, Vec<VectorGroup>) {
    let (mut under, mut over): (Vec<VectorGroup>, Vec<VectorGroup>) = (Vec::new(), Vec::new());
    for (style, segs, bbox) in shapes {
        let large = style.fill.is_some() && bbox.width * bbox.height >= page_area * 0.1;
        let list = if large { &mut under } else { &mut over };
        match list.last_mut() {
            Some(g) if g.style == style && g.segments + segs.len() <= MAX_SHAPE_SEGMENTS => {
                let (x0, y0) = (g.bbox.x.min(bbox.x), g.bbox.y.min(bbox.y));
                let x1 = (g.bbox.x + g.bbox.width).max(bbox.x + bbox.width);
                let y1 = (g.bbox.y + g.bbox.height).max(bbox.y + bbox.height);
                g.bbox = Rect::new(x0, y0, x1 - x0, y1 - y0);
                g.segments += segs.len();
                g.paths.push(segs);
            },
            _ => list.push(VectorGroup { style, segments: segs.len(), paths: vec![segs], bbox }),
        }
    }
    (under, over)
}

pub(crate) fn page_pictures(
    doc: &crate::document::PdfDocument,
    i: usize,
    view: &View,
    store: &mut ImageStore<'_>,
) -> Result<Vec<Picture>> {
    let mut out = Vec::new();
    for img in doc.extract_images(i).unwrap_or_default() {
        let Some(bbox) = img.bbox().map(|b| view.rect(b)) else { continue };
        // Keep a JPEG as it is: re-encoding a photo as PNG multiplies its size. CMYK JPEGs are
        // converted, because Office shows them with inverted colours.
        let cmyk = matches!(img.color_space(), ColorSpace::DeviceCMYK | ColorSpace::ICCBased(4));
        let (ext, bytes) = match img.data() {
            ImageData::Jpeg(data) if !cmyk && !data.is_empty() => ("jpg", data.clone()),
            _ => match img.to_png_bytes() {
                Ok(b) if !b.is_empty() => ("png", b),
                _ => continue,
            },
        };
        let rid = store(ext, bytes)?;
        out.push(place_picture(rid, img.matrix(), bbox, view));
    }
    Ok(out)
}

/// The picture's unrotated box and rotation, from its image matrix when that agrees with its
/// bounding box.
pub(crate) fn place_picture(rid: String, m: [f32; 6], bbox: Rect, view: &View) -> Picture {
    let [a, b, c, d, e, f] = m;
    let p0 = view.pt(e, f);
    let p1 = view.pt(e + a, f + b);
    let p2 = view.pt(e + c, f + d);
    let (ux, uy) = (p1.0 - p0.0, p1.1 - p0.1);
    let (vx, vy) = (p2.0 - p0.0, p2.1 - p0.1);
    let (w, h) = (ux.hypot(uy), vx.hypot(vy));
    let (cx, cy) = (p0.0 + (ux + vx) / 2.0, p0.1 + (uy + vy) / 2.0);
    let agrees = w >= 1.0
        && h >= 1.0
        && cx >= bbox.x - 2.0
        && cx <= bbox.x + bbox.width + 2.0
        && cy >= bbox.y - 2.0
        && cy <= bbox.y + bbox.height + 2.0;
    if !agrees {
        return Picture {
            rid,
            x: bbox.x,
            y: view.h - bbox.y - bbox.height,
            w: bbox.width.max(1.0),
            h: bbox.height.max(1.0),
            rot: 0.0,
            flip_v: false,
        };
    }
    let rot = (-uy.atan2(ux).to_degrees()).rem_euclid(360.0);
    Picture {
        rid,
        x: cx - w / 2.0,
        y: view.h - cy - h / 2.0,
        w,
        h,
        rot: if rot < 0.01 || rot > 359.99 { 0.0 } else { rot },
        flip_v: ux * vy - uy * vx < 0.0,
    }
}

/// An item's box on the page, y down.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) x0: f32,
    pub(crate) x1: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

/// Recursive XY-cut: columns first when a real gutter runs the height of the region (so aligned
/// columns are not sliced line by line), otherwise bands top to bottom.
pub(crate) fn reading_order(items: &[Bounds]) -> Vec<usize> {
    fn by_position(items: &[Bounds], set: &mut [usize]) {
        set.sort_by(|a, b| {
            let (a, b) = (&items[*a], &items[*b]);
            a.top.total_cmp(&b.top).then(a.x0.total_cmp(&b.x0))
        });
    }

    /// Split at gaps of at least `min_gap` in the sweep `key` → (start, end).
    fn split(items: &[Bounds], set: &[usize], min_gap: f32, key: impl Fn(&Bounds) -> (f32, f32)) -> Vec<Vec<usize>> {
        let mut sorted = set.to_vec();
        sorted.sort_by(|a, b| key(&items[*a]).0.total_cmp(&key(&items[*b]).0));
        let mut out: Vec<Vec<usize>> = Vec::new();
        let mut reach = f32::NEG_INFINITY;
        for k in sorted {
            let (start, end) = key(&items[k]);
            match out.last_mut() {
                Some(group) if start - reach < min_gap => group.push(k),
                _ => out.push(vec![k]),
            }
            reach = reach.max(end);
        }
        out
    }

    /// Group bands at the region's clearly larger gaps. Cutting at every line gap would slice
    /// columns that sit under a full-width title into rows, reading straight across them.
    fn section_breaks(items: &[Bounds], bands: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let extent = |band: &[usize]| {
            let top = band.iter().map(|k| items[*k].top).fold(f32::MAX, f32::min);
            let bottom = band.iter().map(|k| items[*k].bottom).fold(f32::MIN, f32::max);
            (top, bottom)
        };
        let gaps: Vec<f32> = bands.windows(2).map(|w| extent(&w[1]).0 - extent(&w[0]).1).collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        let largest = sorted.last().copied().unwrap_or(0.0);
        if largest < median * 1.5 || largest <= median + 1.0 {
            return bands;
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (k, band) in bands.into_iter().enumerate() {
            let joins = k > 0 && gaps.get(k - 1).is_some_and(|g| *g < largest * 0.75);
            match groups.last_mut() {
                Some(group) if joins => group.extend(band),
                _ => groups.push(band),
            }
        }
        groups
    }

    fn cut(items: &[Bounds], set: Vec<usize>, depth: usize, out: &mut Vec<usize>) {
        if set.len() <= 1 || depth > 64 {
            let mut set = set;
            by_position(items, &mut set);
            out.extend(set);
            return;
        }
        let height = set.iter().map(|k| items[*k].bottom).fold(f32::MIN, f32::max)
            - set.iter().map(|k| items[*k].top).fold(f32::MAX, f32::min);
        let columns = split(items, &set, 9.0, |b| (b.x0, b.x1));
        let real_columns = columns.len() > 1
            && columns.iter().all(|c| {
                let span = c.iter().map(|k| items[*k].bottom).fold(f32::MIN, f32::max)
                    - c.iter().map(|k| items[*k].top).fold(f32::MAX, f32::min);
                c.len() >= 2 && span >= height * 0.3
            });
        if real_columns {
            for c in columns {
                cut(items, c, depth + 1, out);
            }
            return;
        }
        let bands = split(items, &set, 0.5, |b| (b.top, b.bottom));
        if bands.len() > 1 {
            for group in section_breaks(items, bands) {
                cut(items, group, depth + 1, out);
            }
            return;
        }
        let mut set = set;
        by_position(items, &mut set);
        out.extend(set);
    }

    let mut out = Vec::with_capacity(items.len());
    cut(items, (0..items.len()).collect(), 0, &mut out);
    out
}

/// Stamp `heading_level` on spans that look like a heading by font-size ratio (1.75 / 1.35 /
/// 1.15 × modal body size). Only spans with ≥2 letters, ≤120 chars and no sentence ending count.
pub(crate) fn annotate_heading_levels(spans: &mut [TextSpan]) {
    if spans.is_empty() {
        return;
    }
    let mut buckets: HashMap<i32, usize> = HashMap::new();
    for s in spans.iter() {
        *buckets.entry((s.font_size * 10.0).round() as i32).or_default() += 1;
    }
    // Ties resolve to the smaller size; `max_by_key` over a HashMap would vary per process.
    let body_size_tenth = buckets
        .iter()
        .max_by(|(a_key, a_c), (b_key, b_c)| a_c.cmp(b_c).then_with(|| b_key.cmp(a_key)))
        .map(|(k, _)| *k)
        .unwrap_or(120);
    let body = (body_size_tenth as f32) / 10.0;
    for s in spans.iter_mut() {
        if !looks_like_heading_text(&s.text) {
            continue;
        }
        let ratio = s.font_size / body.max(1.0);
        let level = if ratio >= 1.75 {
            Some(1)
        } else if ratio >= 1.35 {
            Some(2)
        } else if ratio >= 1.15 {
            Some(3)
        } else {
            None
        };
        if level.is_some() {
            s.heading_level = level;
        }
    }
}

pub(crate) fn looks_like_heading_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 2 || trimmed.len() > 120 || !trimmed.chars().any(char::is_alphabetic) {
        return false;
    }
    !(trimmed.len() > 60 && trimmed.ends_with('.'))
}

/// A group's `a:custGeom`, fill and line at `scale`, with the shape's size in EMU.
pub(crate) fn vector_xml(g: &VectorGroup, scale: f32) -> (i64, i64, String) {
    let (cx, cy) = (emu(g.bbox.width * scale).max(1), emu(g.bbox.height * scale).max(1));
    let mut out = String::with_capacity(g.segments * 48 + 256);
    out.push_str(r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst>"#);
    let local = |x: f32, y: f32| (emu((x - g.bbox.x) * scale).clamp(0, cx), emu((y - g.bbox.y) * scale).clamp(0, cy));
    let fill_attr = if g.style.fill.is_none() { r#" fill="none""# } else { "" };
    for path in &g.paths {
        let _ = write!(out, r#"<a:path w="{cx}" h="{cy}"{fill_attr}>"#);
        for s in path {
            match *s {
                Seg::Move(x, y) => {
                    let (x, y) = local(x, y);
                    let _ = write!(out, r#"<a:moveTo><a:pt x="{x}" y="{y}"/></a:moveTo>"#);
                },
                Seg::Line(x, y) => {
                    let (x, y) = local(x, y);
                    let _ = write!(out, r#"<a:lnTo><a:pt x="{x}" y="{y}"/></a:lnTo>"#);
                },
                Seg::Curve(a, b, c, d, e, f) => {
                    let (a, b) = local(a, b);
                    let (c, d) = local(c, d);
                    let (e, f) = local(e, f);
                    let _ = write!(
                        out,
                        r#"<a:cubicBezTo><a:pt x="{a}" y="{b}"/><a:pt x="{c}" y="{d}"/><a:pt x="{e}" y="{f}"/></a:cubicBezTo>"#
                    );
                },
                Seg::Close => out.push_str("<a:close/>"),
            }
        }
        out.push_str("</a:path>");
    }
    out.push_str("</a:pathLst></a:custGeom>");
    match g.style.fill {
        Some((r, gr, b)) => {
            let _ = write!(out, r#"<a:solidFill><a:srgbClr val="{r:02X}{gr:02X}{b:02X}"/></a:solidFill>"#);
        },
        None => out.push_str("<a:noFill/>"),
    }
    match g.style.stroke {
        Some((r, gr, b)) => {
            let dash = if g.style.dashed { r#"<a:prstDash val="dash"/>"# } else { "" };
            let _ = write!(
                out,
                r#"<a:ln w="{}"><a:solidFill><a:srgbClr val="{r:02X}{gr:02X}{b:02X}"/></a:solidFill>{dash}</a:ln>"#,
                emu(g.style.width * scale).max(1),
            );
        },
        None => out.push_str("<a:ln><a:noFill/></a:ln>"),
    }
    (cx, cy, out)
}

pub(crate) fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        // Word can't typeset the math-italic codepoints from standard fonts.
        let c = crate::fonts::encoding::math_alphanumeric_base(c as u32)
            .and_then(char::from_u32)
            .unwrap_or(c);
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 forbids these; one of them makes Word refuse the whole file.
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {},
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, size: f32) -> TextSpan {
        TextSpan { text: text.to_string(), font_size: size, ..Default::default() }
    }

    #[test]
    fn modal_body_size_tie_resolves_to_smaller_size() {
        let mut spans = vec![
            span("Chapter One", 20.0),
            span("Chapter Two", 20.0),
            span("Chapter Three", 20.0),
            span("Some body text", 10.0),
            span("More body text", 10.0),
            span("Further body text", 10.0),
        ];
        annotate_heading_levels(&mut spans);
        assert!(spans.iter().take(3).all(|s| s.heading_level == Some(1)));
        assert!(spans.iter().skip(3).all(|s| s.heading_level.is_none()));
    }

    #[test]
    fn postscript_names_map_to_installed_families() {
        for (raw, want) in [
            ("ABCDEF+TimesNewRomanPS-BoldItalicMT", "Times New Roman"),
            ("ArialMT", "Arial"),
            ("Arial,Bold", "Arial"),
            ("Helvetica-Oblique", "Arial"),
            ("CourierNewPS-BoldMT", "Courier New"),
            ("Times-Roman", "Times New Roman"),
            ("SegoeUI-Semibold", "Segoe UI"),
            ("MyriadPro-Regular", "Myriad Pro"),
            ("Calibri", "Calibri"),
        ] {
            let name = raw.split_once('+').map_or(raw, |(_, r)| r);
            assert_eq!(word_family(name, false), want, "{raw}");
        }
    }

    #[test]
    fn dingbat_bullets_use_the_symbol_range() {
        assert_eq!(symbol_text("Wingdings", "l\u{83} "), "\u{F06C}\u{F083} ");
        assert_eq!(symbol_text("Webdings", "a"), "\u{F061}");
        assert_eq!(symbol_text("Arial", "l"), "l");
        assert_eq!(symbol_text("Wingdings", "\u{2022}"), "\u{2022}", "already Unicode");
    }

    #[test]
    fn displayed_page_handles_crop_and_rotation() {
        let v = |rot| {
            let (x0, y0, x1, y1) = (10.0, 20.0, 110.0, 220.0);
            let (w, h) = if rot == 90 || rot == 270 { (y1 - y0, x1 - x0) } else { (x1 - x0, y1 - y0) };
            View { x0, y0, x1, y1, rot, w, h }
        };
        assert_eq!(v(0).pt(10.0, 20.0), (0.0, 0.0));
        // Rotated 90° clockwise, the raw bottom-left corner is the displayed top-left.
        assert_eq!(v(90).pt(10.0, 20.0), (0.0, 100.0));
        assert_eq!(v(180).pt(110.0, 220.0), (0.0, 0.0));
        assert_eq!(v(270).pt(110.0, 20.0), (200.0, 100.0));
        assert_eq!(v(90).angle(90.0), 0.0);
        // Text set at -90° on a page displayed at 270° reads upright.
        assert_eq!(v(270).angle(-90.0), 0.0);
        assert_eq!(v(270).angle(0.0), 90.0);
    }

    #[test]
    fn reading_order_reads_columns_before_crossing_them() {
        let b = |x0: f32, top: f32| Bounds { x0, x1: x0 + 200.0, top, bottom: top + 12.0 };
        // A title across the page, then two columns whose lines share y positions.
        let mut items = vec![Bounds { x0: 50.0, x1: 500.0, top: 40.0, bottom: 60.0 }];
        for k in 0..4 {
            items.push(b(50.0, 100.0 + 20.0 * k as f32));
            items.push(b(300.0, 100.0 + 20.0 * k as f32));
        }
        assert_eq!(reading_order(&items), vec![0, 1, 3, 5, 7, 2, 4, 6, 8]);
    }
}
