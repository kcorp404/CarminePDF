//! PDF → PPTX that keeps the page: Carmine's rewrite of the upstream layout writer.
//!
//! One slide per page, read by [`crate::converters::page_model`]: paragraphs as text boxes with
//! the source line breaks, real PowerPoint tables, rotated text, vector art as custom geometry
//! and images at their placement. A deck has a single slide size (the first page's), so a page
//! of another size is scaled to fit and centred.
//!
//! `PptxWriter` owns the package (master, layout, theme, relationships) and stores the images;
//! each slide's shape tree is then replaced with the shapes built here.

use crate::converters::page_model::{
    emu, escape_xml, read_page, reading_order, Block, Bounds, Fonts, ImageStore, Page, Picture, RotatedRun, Run,
    View, WordTable, vector_xml, WATERMARK_SIZE,
};
use crate::error::{Error, Result};
use office_oxide::ir::ImageFormat;
use office_oxide::pptx::write::PptxWriter;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// With exact line spacing PowerPoint sets the baseline this far down the line.
const PPT_BASELINE_RATIO: f32 = 0.8;
/// PowerPoint's slide side limits, in points (1 in and 56 in).
const MIN_SLIDE_PT: f32 = 72.0;
const MAX_SLIDE_PT: f32 = 4032.0;
/// Stands in for an image's relationship id until the package has been written.
const IMAGE_TOKEN: &str = "__CARMINE_IMAGE_";

fn pptx_err(e: impl std::fmt::Display) -> Error {
    Error::InvalidOperation(format!("pptx package: {e}"))
}

/// Maps a page onto the slide.
#[derive(Clone, Copy)]
struct Fit {
    scale: f32,
    dx: f32,
    dy: f32,
}

impl Fit {
    fn new(page_w: f32, page_h: f32, slide_w: f32, slide_h: f32) -> Self {
        let scale = (slide_w / page_w.max(1.0)).min(slide_h / page_h.max(1.0));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        Self { scale, dx: (slide_w - page_w * scale) / 2.0, dy: (slide_h - page_h * scale) / 2.0 }
    }

    fn x(&self, v: f32) -> i64 {
        emu(v * self.scale + self.dx)
    }

    fn y(&self, v: f32) -> i64 {
        emu(v * self.scale + self.dy)
    }

    fn len(&self, v: f32) -> i64 {
        emu(v * self.scale).max(1)
    }
}

/// Convert a `PdfDocument` to page-faithful PPTX bytes.
pub fn to_pptx_bytes_layout(doc: &crate::document::PdfDocument) -> Result<Vec<u8>> {
    let n_pages = doc.page_count()?;
    if n_pages == 0 {
        return Err(Error::InvalidOperation("PDF has zero pages".into()));
    }
    let lookups = doc.page_font_face_lookups().unwrap_or_default();
    let first = View::new(doc, 0)?;
    let (slide_w, slide_h) = (first.w.clamp(MIN_SLIDE_PT, MAX_SLIDE_PT), first.h.clamp(MIN_SLIDE_PT, MAX_SLIDE_PT));

    let mut writer = PptxWriter::new();
    writer.set_presentation_size(emu(slide_w) as u64, emu(slide_h) as u64);
    let mut fonts = Fonts::default();
    let empty = HashMap::new();
    let mut trees = Vec::with_capacity(n_pages);
    for i in 0..n_pages {
        let faces = lookups.get(i).unwrap_or(&empty);
        let slide = writer.add_slide();
        let mut images = 0usize;
        let mut store = |ext: &str, bytes: Vec<u8>| -> Result<String> {
            let format = if ext == "jpg" { ImageFormat::Jpeg } else { ImageFormat::Png };
            slide.add_image(bytes, format, 0, 0, 12_700, 12_700);
            images += 1;
            Ok(format!("{IMAGE_TOKEN}{}__", images - 1))
        };
        let store: &mut ImageStore<'_> = &mut store;
        let page = read_page(doc, i, faces, &mut fonts, store)?;
        trees.push(slide_shapes(&page, Fit::new(page.w, page.h, slide_w, slide_h)));
    }
    let mut package = Cursor::new(Vec::new());
    writer.write_to(&mut package).map_err(pptx_err)?;
    replace_shape_trees(package.into_inner(), &trees)
}

/// Swap each slide's shapes for ours, pointing the images at the relationships the writer made.
fn replace_shape_trees(package: Vec<u8>, trees: &[String]) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(package)).map_err(pptx_err)?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for k in 0..archive.len() {
        let mut entry = archive.by_index(k).map_err(pptx_err)?;
        let name = entry.name().map_err(pptx_err)?.to_string();
        let slide = name
            .strip_prefix("ppt/slides/slide")
            .and_then(|n| n.strip_suffix(".xml"))
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| trees.get(n));
        match slide {
            Some(tree) => {
                let mut xml = String::new();
                entry.read_to_string(&mut xml).map_err(pptx_err)?;
                let xml = with_shapes(&xml, tree)?;
                out.start_file(name, options).map_err(pptx_err)?;
                out.write_all(xml.as_bytes()).map_err(pptx_err)?;
            },
            None => out.raw_copy_file(entry).map_err(pptx_err)?,
        }
    }
    Ok(out.finish().map_err(pptx_err)?.into_inner())
}

fn with_shapes(xml: &str, tree: &str) -> Result<String> {
    const HEAD: &str = "<p:grpSpPr/>";
    const TAIL: &str = "</p:spTree>";
    let start = xml.find(HEAD).ok_or_else(|| pptx_err("slide has no shape tree"))? + HEAD.len();
    let end = xml.rfind(TAIL).filter(|e| *e >= start).ok_or_else(|| pptx_err("slide has no shape tree"))?;
    let existing = xml.get(start..end).unwrap_or_default();
    let rids: Vec<&str> = existing
        .split("r:embed=\"")
        .skip(1)
        .filter_map(|part| part.split('"').next())
        .collect();
    let mut shapes = tree.to_string();
    for (k, rid) in rids.iter().enumerate() {
        shapes = shapes.replace(&format!("{IMAGE_TOKEN}{k}__"), rid);
    }
    if shapes.contains(IMAGE_TOKEN) {
        return Err(pptx_err("an image lost its relationship"));
    }
    Ok(format!("{}{shapes}{}", xml.get(..start).unwrap_or_default(), xml.get(end..).unwrap_or_default()))
}

fn slide_shapes(page: &Page, fit: Fit) -> String {
    let mut out = String::with_capacity(32 * 1024);
    // Id 1 is the shape tree itself.
    let mut id = 1usize;
    let mut next = || {
        id += 1;
        id
    };
    for g in &page.under {
        write_vector(&mut out, g, fit, next());
    }
    for r in page.rotated.iter().filter(|r| r.size >= WATERMARK_SIZE) {
        write_rotated(&mut out, r, page.h, fit, next());
    }
    for p in &page.pictures {
        write_picture(&mut out, p, fit, next());
    }
    for g in &page.over {
        write_vector(&mut out, g, fit, next());
    }
    let blocks = page.blocks.iter().map(|b| b.bounds(page.h));
    let tables = page.tables.iter().map(|t| t.bounds);
    let bounds: Vec<Bounds> = blocks.chain(tables).collect();
    for k in reading_order(&bounds) {
        if let Some(b) = page.blocks.get(k) {
            write_block(&mut out, b, page, fit, next());
        } else if let Some(t) = k.checked_sub(page.blocks.len()).and_then(|j| page.tables.get(j)) {
            write_table(&mut out, t, fit, next());
        }
    }
    for r in page.rotated.iter().filter(|r| r.size < WATERMARK_SIZE) {
        write_rotated(&mut out, r, page.h, fit, next());
    }
    out
}

fn run_xml(r: &Run, scale: f32) -> String {
    let size = (r.size * scale * 100.0).round().clamp(100.0, 400_000.0) as i64;
    let font = escape_xml(&r.font);
    let fill = r.color.map_or(String::new(), |(red, g, b)| {
        format!(r#"<a:solidFill><a:srgbClr val="{red:02X}{g:02X}{b:02X}"/></a:solidFill>"#)
    });
    format!(
        r#"<a:r><a:rPr lang="en-US" sz="{size}" b="{}" i="{}" dirty="0">{fill}<a:latin typeface="{font}"/><a:cs typeface="{font}"/></a:rPr><a:t>{}</a:t></a:r>"#,
        u8::from(r.bold),
        u8::from(r.italic),
        escape_xml(&r.text),
    )
}

/// A paragraph's properties: exact line spacing, nothing before or after, no bullet.
fn para_props(line_pt: f32, left: i64) -> String {
    // PowerPoint lays exact spacing out in whole points (14.4 renders as 14).
    let spacing = (line_pt.round() * 100.0).clamp(100.0, 158_400.0) as i64;
    format!(
        r#"<a:pPr marL="{left}" indent="0" algn="l"><a:lnSpc><a:spcPts val="{spacing}"/></a:lnSpc><a:spcBef><a:spcPts val="0"/></a:spcBef><a:spcAft><a:spcPts val="0"/></a:spcAft><a:buNone/></a:pPr>"#
    )
}

const TEXT_BODY: &str = r#"<a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" rtlCol="0" anchor="t"><a:noAutofit/></a:bodyPr><a:lstStyle/>"#;

#[allow(clippy::too_many_arguments)]
fn open_text_box(out: &mut String, id: usize, x: i64, y: i64, cx: i64, cy: i64, rot: Option<i64>) {
    let rot = rot.map_or(String::new(), |r| format!(r#" rot="{r}""#));
    let _ = write!(
        out,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm{rot}><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody>{TEXT_BODY}"#
    );
}

/// Whole-point heights for `n` lines of `line` points, so each line stays within half a point of
/// where it belongs instead of the rounding adding up down a long paragraph.
fn line_heights(line: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|k| (((k + 1) as f32 * line).round() - (k as f32 * line).round()).max(1.0))
        .collect()
}

fn write_block(out: &mut String, b: &Block, page: &Page, fit: Fit, id: usize) {
    let line = b.line_height();
    let widest = (b.right - b.x).max(1.0);
    let room = (page.w - b.x).max(widest + 4.0);
    let width = (widest * 1.5).max(widest + 16.0).min(room);
    let heights = line_heights(line * fit.scale, b.lines.len());
    let first = heights.first().copied().unwrap_or(1.0);
    let baseline = page.h - b.first_baseline;
    let top = fit.y(baseline) - emu(PPT_BASELINE_RATIO * first);
    let height: f32 = heights.iter().sum::<f32>() + 1.0;
    open_text_box(out, id, fit.x(b.x), top, fit.len(width), emu(height).max(1), None);
    // One paragraph per source line: each carries its own whole-point height.
    for (runs, h) in b.lines.iter().zip(&heights) {
        let _ = write!(out, "<a:p>{}", para_props(*h, 0));
        for run in runs {
            out.push_str(&run_xml(run, fit.scale));
        }
        out.push_str("</a:p>");
    }
    out.push_str("</p:txBody></p:sp>");
}

fn write_rotated(out: &mut String, r: &RotatedRun, page_h: f32, fit: Fit, id: usize) {
    let box_h = r.size * 1.25;
    let box_w = r.length + r.size;
    let clockwise = (-r.angle).rem_euclid(360.0);
    let (sin, cos) = clockwise.to_radians().sin_cos();
    let (lx, ly) = (-box_w / 2.0, (PPT_BASELINE_RATIO - 0.5) * box_h);
    let (ox, oy) = (lx * cos - ly * sin, lx * sin + ly * cos);
    let (cx, cy) = (r.x - ox, page_h - r.y - oy);
    open_text_box(
        out,
        id,
        fit.x(cx - box_w / 2.0),
        fit.y(cy - box_h / 2.0),
        fit.len(box_w),
        fit.len(box_h),
        Some((f64::from(clockwise) * 60_000.0).round() as i64),
    );
    let _ = write!(out, "<a:p>{}{}</a:p></p:txBody></p:sp>", para_props(box_h * fit.scale, 0), run_xml(&r.run, fit.scale));
}

fn write_vector(out: &mut String, g: &crate::converters::page_model::VectorGroup, fit: Fit, id: usize) {
    let (cx, cy, shape) = vector_xml(g, fit.scale);
    let _ = write!(
        out,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Shape {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{shape}</p:spPr></p:sp>"#,
        fit.x(g.bbox.x),
        fit.y(g.bbox.y),
    );
}

fn write_picture(out: &mut String, p: &Picture, fit: Fit, id: usize) {
    let rot = if p.rot != 0.0 { format!(r#" rot="{}""#, (f64::from(p.rot) * 60_000.0).round() as i64) } else { String::new() };
    let flip = if p.flip_v { r#" flipV="1""# } else { "" };
    let _ = write!(
        out,
        r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Image {id}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm{rot}{flip}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        p.rid,
        fit.x(p.x),
        fit.y(p.y),
        fit.len(p.w),
        fit.len(p.h),
    );
}

fn write_table(out: &mut String, t: &WordTable, fit: Fit, id: usize) {
    let width: f32 = t.columns.iter().sum();
    let height: f32 = t.rows.iter().map(|r| r.height).sum();
    let _ = write!(
        out,
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table {id}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr/><a:tblGrid>"#,
        fit.x(t.x),
        fit.y(t.top),
        fit.len(width),
        fit.len(height),
    );
    for w in &t.columns {
        let _ = write!(out, r#"<a:gridCol w="{}"/>"#, fit.len(*w));
    }
    out.push_str("</a:tblGrid>");

    let edge = |out: &mut String, name: &str| match t.border {
        Some((eighths, (r, g, b))) => {
            let _ = write!(
                out,
                r#"<a:{name} w="{}"><a:solidFill><a:srgbClr val="{r:02X}{g:02X}{b:02X}"/></a:solidFill></a:{name}>"#,
                emu(eighths as f32 / 8.0 * fit.scale).max(1),
            );
        },
        None => {
            let _ = write!(out, r#"<a:{name} w="0"><a:noFill/></a:{name}>"#);
        },
    };
    let anchor = if t.border.is_some() { "ctr" } else { "t" };
    for (r, row) in t.rows.iter().enumerate() {
        let _ = write!(out, r#"<a:tr h="{}">"#, fit.len(row.height));
        let mut col = 0usize;
        for c in &row.cells {
            let mut attrs = String::new();
            if c.span > 1 {
                let _ = write!(attrs, r#" gridSpan="{}""#, c.span);
            }
            match c.merge {
                Some(true) => {
                    let _ = write!(attrs, r#" rowSpan="{}""#, row_span(t, r, col));
                },
                Some(false) => attrs.push_str(r#" vMerge="1""#),
                None => {},
            }
            let _ = write!(out, r#"<a:tc{attrs}><a:txBody><a:bodyPr/><a:lstStyle/><a:p>"#);
            match &c.run {
                Some(run) => {
                    out.push_str(&para_props(c.line * fit.scale, 0));
                    out.push_str(&run_xml(run, fit.scale));
                },
                None => out.push_str(r#"<a:endParaRPr lang="en-US" sz="800" dirty="0"/>"#),
            }
            let _ = write!(
                out,
                r#"</a:p></a:txBody><a:tcPr marL="{}" marR="0" marT="0" marB="0" anchor="{anchor}">"#,
                emu(c.indent * fit.scale).max(0),
            );
            for name in ["lnL", "lnR", "lnT", "lnB"] {
                edge(out, name);
            }
            out.push_str("<a:noFill/></a:tcPr></a:tc>");
            // PowerPoint needs a placeholder cell for each grid column a span covers.
            for _ in 1..c.span {
                let v = if c.merge.is_some() { r#" vMerge="1""# } else { "" };
                let _ = write!(
                    out,
                    r#"<a:tc hMerge="1"{v}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" sz="800" dirty="0"/></a:p></a:txBody><a:tcPr/></a:tc>"#
                );
            }
            col += c.span;
        }
        out.push_str("</a:tr>");
    }
    out.push_str("</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
}

/// How many rows the merge starting at (`row`, `col`) covers.
fn row_span(t: &WordTable, row: usize, col: usize) -> usize {
    let mut span = 1;
    for below in t.rows.iter().skip(row + 1) {
        let mut at = 0usize;
        let continues = below.cells.iter().any(|c| {
            let hit = at == col && c.merge == Some(false);
            at += c.span;
            hit
        });
        if !continues {
            break;
        }
        span += 1;
    }
    span
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_another_size_is_scaled_and_centred() {
        let fit = Fit::new(1224.0, 792.0, 612.0, 792.0);
        assert!((fit.scale - 0.5).abs() < 1e-6);
        assert_eq!(fit.x(0.0), 0);
        assert_eq!(fit.y(0.0), emu(198.0));
    }

    #[test]
    fn line_heights_do_not_accumulate_rounding() {
        let heights = line_heights(14.4, 30);
        assert!(heights.iter().all(|h| *h == 14.0 || *h == 15.0));
        let mut total = 0.0;
        for (k, h) in heights.iter().enumerate() {
            total += h;
            assert!((total - 14.4 * (k + 1) as f32).abs() <= 0.51, "line {k}");
        }
    }

    #[test]
    fn image_tokens_resolve_or_the_slide_is_refused() {
        let xml = r#"<p:spTree><p:grpSpPr/><p:pic><a:blip r:embed="rId7"/></p:pic></p:spTree>"#;
        let ok = with_shapes(xml, &format!(r#"<a:blip r:embed="{IMAGE_TOKEN}0__"/>"#)).unwrap();
        assert!(ok.contains(r#"r:embed="rId7""#) && !ok.contains(IMAGE_TOKEN));
        assert!(with_shapes(xml, &format!(r#"<a:blip r:embed="{IMAGE_TOKEN}1__"/>"#)).is_err());
    }
}
