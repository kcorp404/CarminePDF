//! PDF → DOCX that keeps the page: Carmine's rewrite of the upstream layout writer.
//!
//! Every page becomes one Word section of the source size holding:
//!   - text as paragraphs in page-anchored frames, one frame per source paragraph, with the
//!     source line breaks and baselines;
//!   - real Word tables, only when every word of the region is accounted for in the cells;
//!   - rotated text as rotated text boxes (upstream deleted it);
//!   - vector art as DrawingML custom geometry, and images at their source placement.
//!
//! The page itself is read by [`crate::converters::page_model`]. Nothing in a section takes up body height beyond one 1 pt host paragraph, so a page cannot
//! spill onto a second one.

use crate::converters::page_model::{
    emu, escape_xml, read_page, reading_order, twips, Block, Bounds, Fonts, ImageStore, Page, Picture, RotatedRun, Run,
    VectorGroup, WordTable, vector_xml, BASELINE_RATIO, MAX_PAGE_TWIPS, WATERMARK_SIZE,
};
use crate::error::{Error, Result};
use office_oxide::core::opc::{OpcWriter, PartName};
use office_oxide::core::relationships::rel_types;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Cursor;


fn opc_err(e: impl std::fmt::Display) -> Error {
    Error::InvalidOperation(format!("docx package: {e}"))
}

/// Convert a `PdfDocument` to page-faithful DOCX bytes.
pub fn to_docx_bytes_layout(doc: &crate::document::PdfDocument) -> Result<Vec<u8>> {
    let n_pages = doc.page_count()?;
    if n_pages == 0 {
        return Err(Error::InvalidOperation("PDF has zero pages".into()));
    }
    let lookups = doc.page_font_face_lookups().unwrap_or_default();
    let mut opc = OpcWriter::new(Cursor::new(Vec::new())).map_err(opc_err)?;
    let doc_part = PartName::new("/word/document.xml").map_err(opc_err)?;
    opc.add_package_rel(rel_types::OFFICE_DOCUMENT, "word/document.xml");

    let mut body = String::with_capacity(256 * 1024);
    let mut fonts = Fonts::default();
    let mut ids = 0usize;
    let mut media = 0usize;
    let empty = HashMap::new();
    for i in 0..n_pages {
        let faces = lookups.get(i).unwrap_or(&empty);
        let mut store = |ext: &str, bytes: Vec<u8>| -> Result<String> {
            media += 1;
            let mime = if ext == "jpg" { "image/jpeg" } else { "image/png" };
            let part = PartName::new(&format!("/word/media/image{media}.{ext}")).map_err(opc_err)?;
            opc.add_part(&part, mime, &bytes).map_err(opc_err)?;
            Ok(opc.add_part_rel(&doc_part, rel_types::IMAGE, &format!("media/image{media}.{ext}")))
        };
        let store: &mut ImageStore<'_> = &mut store;
        let page = read_page(doc, i, faces, &mut fonts, store)?;
        write_page(&mut body, &page, i + 1 == n_pages, &mut ids);
    }

    opc.add_part(
        &doc_part,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        wrap_document(&body).as_bytes(),
    )
    .map_err(opc_err)?;

    let styles = PartName::new("/word/styles.xml").map_err(opc_err)?;
    opc.add_part_rel(&doc_part, rel_types::STYLES, "styles.xml");
    opc.add_part(
        &styles,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml",
        layout_styles_xml().as_bytes(),
    )
    .map_err(opc_err)?;

    // Without a compatibility setting Word opens the file in Compatibility Mode.
    let settings = PartName::new("/word/settings.xml").map_err(opc_err)?;
    opc.add_part_rel(
        &doc_part,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings",
        "settings.xml",
    );
    opc.add_part(
        &settings,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml",
        SETTINGS_XML.as_bytes(),
    )
    .map_err(opc_err)?;

    // Tells Word what to substitute for a face this machine does not have. Subset font programs
    // from the PDF are deliberately not embedded: they lack the glyphs editing would need.
    let table = PartName::new("/word/fontTable.xml").map_err(opc_err)?;
    opc.add_part_rel(&doc_part, rel_types::FONT_TABLE, "fontTable.xml");
    opc.add_part(
        &table,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml",
        fonts.table_xml().as_bytes(),
    )
    .map_err(opc_err)?;

    Ok(opc.finish().map_err(opc_err)?.into_inner())
}

const SETTINGS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;

/// `word/styles.xml`: `Normal` and `Heading1..6`, so headings reach Word's navigation pane. Runs
/// carry their own font, size and colour.
fn layout_styles_xml() -> String {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    );
    for level in 1..=6 {
        let _ = write!(
            out,
            r#"<w:style w:type="paragraph" w:styleId="Heading{level}"><w:name w:val="heading {level}"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr></w:style>"#,
            level - 1
        );
    }
    out.push_str("</w:styles>");
    out
}

fn wrap_document(body_xml: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><w:body>{body_xml}</w:body></w:document>"#
    )
}

// ── Displayed page ─────────────────────────────────────────────────────────────────────────




// ── Page model ─────────────────────────────────────────────────────────────────────────────








// ── Text ───────────────────────────────────────────────────────────────────────────────────








fn run_xml(r: &Run) -> String {
    let half_points = (r.size * 2.0).round().clamp(2.0, 3276.0) as i32;
    let font = escape_xml(&r.font);
    let color = r.color.map_or(String::new(), |(red, g, b)| format!(r#"<w:color w:val="{red:02X}{g:02X}{b:02X}"/>"#));
    format!(
        r#"<w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/>{}{}{color}<w:sz w:val="{half_points}"/><w:szCs w:val="{half_points}"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
        if r.bold { "<w:b/><w:bCs/>" } else { "" },
        if r.italic { "<w:i/><w:iCs/>" } else { "" },
        escape_xml(&r.text),
    )
}


// ── Fonts ──────────────────────────────────────────────────────────────────────────────────






// ── Tables ─────────────────────────────────────────────────────────────────────────────────








fn write_table(out: &mut String, t: &WordTable) {
    let total: i32 = t.columns.iter().map(|w| twips(*w)).sum();
    let _ = write!(
        out,
        r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="0" w:rightFromText="0" w:vertAnchor="page" w:horzAnchor="page" w:tblpX="{}" w:tblpY="{}"/><w:tblOverlap w:val="overlap"/><w:tblW w:w="{total}" w:type="dxa"/>"#,
        twips(t.x).max(1),
        twips(t.top).max(1),
    );
    if let Some((size, (r, g, b))) = t.border {
        out.push_str("<w:tblBorders>");
        for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
            let _ = write!(out, r#"<w:{edge} w:val="single" w:sz="{size}" w:space="0" w:color="{r:02X}{g:02X}{b:02X}"/>"#);
        }
        out.push_str("</w:tblBorders>");
    }
    out.push_str(r#"<w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#);
    for w in &t.columns {
        let _ = write!(out, r#"<w:gridCol w:w="{}"/>"#, twips(*w));
    }
    out.push_str("</w:tblGrid>");
    let v_align = if t.border.is_some() { r#"<w:vAlign w:val="center"/>"# } else { "" };
    for row in &t.rows {
        let fits = row.cells.iter().all(|c| c.line <= row.height);
        let rule = if t.border.is_some() && fits { "exact" } else { "atLeast" };
        let _ = write!(out, r#"<w:tr><w:trPr><w:trHeight w:val="{}" w:hRule="{rule}"/></w:trPr>"#, twips(row.height).max(20));
        for c in &row.cells {
            let _ = write!(out, r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/>"#, twips(c.width));
            if c.span > 1 {
                let _ = write!(out, r#"<w:gridSpan w:val="{}"/>"#, c.span);
            }
            match c.merge {
                Some(true) => out.push_str(r#"<w:vMerge w:val="restart"/>"#),
                Some(false) => out.push_str("<w:vMerge/>"),
                None => {},
            }
            let _ = write!(
                out,
                r#"{v_align}</w:tcPr><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/><w:ind w:left="{}"/></w:pPr>{}</w:p></w:tc>"#,
                twips(c.line).max(20),
                twips(c.indent).max(0),
                c.run.as_ref().map_or(String::new(), run_xml),
            );
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    out.push_str(HOST_SPACING_PARAGRAPH);
}

/// Word merges adjacent tables, and floats a table on the paragraph after it.
const HOST_SPACING_PARAGRAPH: &str = r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/></w:pPr></w:p>"#;

// ── Vector art ─────────────────────────────────────────────────────────────────────────────






const ANCHOR_NS_FREE_TAIL: &str = r#"<wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/>"#;

/// Opens a page-anchored drawing at (x, y) of size (cx, cy), in EMU.
#[allow(clippy::too_many_arguments)]
fn open_anchor(out: &mut String, behind: bool, z: usize, x: i64, y: i64, cx: i64, cy: i64, id: usize, name: &str) {
    let _ = write!(
        out,
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{}" behindDoc="{}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/>{ANCHOR_NS_FREE_TAIL}<wp:docPr id="{id}" name="{name} {id}"/><wp:cNvGraphicFramePr/>"#,
        z + 1,
        u8::from(behind),
    );
}

const CLOSE_ANCHOR: &str = "</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>";

fn write_vector(out: &mut String, g: &VectorGroup, id: usize, z: usize) {
    let (cx, cy, shape) = vector_xml(g, 1.0);
    open_anchor(out, true, z, emu(g.bbox.x), emu(g.bbox.y), cx, cy, id, "Shape");
    let _ = write!(
        out,
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{shape}</wps:spPr><wps:bodyPr/></wps:wsp>"#
    );
    out.push_str(CLOSE_ANCHOR);
}

// ── Images ─────────────────────────────────────────────────────────────────────────────────



fn write_picture(out: &mut String, p: &Picture, id: usize, z: usize) {
    let (cx, cy) = (emu(p.w).max(1), emu(p.h).max(1));
    open_anchor(out, true, z, emu(p.x), emu(p.y), cx, cy, id, "Image");
    let rot = if p.rot != 0.0 { format!(r#" rot="{}""#, (f64::from(p.rot) * 60_000.0).round() as i64) } else { String::new() };
    let flip = if p.flip_v { r#" flipV="1""# } else { "" };
    let _ = write!(
        out,
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Image {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm{rot}{flip}><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
        p.rid,
    );
    out.push_str(CLOSE_ANCHOR);
}

fn write_rotated(out: &mut String, r: &RotatedRun, page_h: f32, id: usize, z: usize) {
    let box_h = r.size * 1.25;
    let box_w = r.length + r.size;
    // Word rotates clockwise about the box centre. Put the baseline start on the source origin.
    let clockwise = (-r.angle).rem_euclid(360.0);
    let (sin, cos) = clockwise.to_radians().sin_cos();
    let (lx, ly) = (-box_w / 2.0, (BASELINE_RATIO - 0.5) * box_h);
    let (ox, oy) = (lx * cos - ly * sin, lx * sin + ly * cos);
    let center = (r.x - ox, page_h - r.y - oy);
    let (cx, cy) = (emu(box_w).max(1), emu(box_h).max(1));
    // Large rotated text is a watermark: it stays behind the page's text.
    open_anchor(
        out,
        r.size >= WATERMARK_SIZE,
        z,
        emu(center.0 - box_w / 2.0),
        emu(center.1 - box_h / 2.0),
        cx,
        cy,
        id,
        "Rotated text",
    );
    let _ = write!(
        out,
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm rot="{}"><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr>{}</w:p></w:txbxContent></wps:txbx><wps:bodyPr rot="0" wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="t"><a:noAutofit/></wps:bodyPr></wps:wsp>"#,
        (f64::from(clockwise) * 60_000.0).round() as i64,
        twips(box_h).max(20),
        run_xml(&r.run),
    );
    out.push_str(CLOSE_ANCHOR);
}

// ── Reading order ──────────────────────────────────────────────────────────────────────────



// ── Page output ────────────────────────────────────────────────────────────────────────────

fn write_block(out: &mut String, b: &Block, page: &Page) {
    let widest = (b.right - b.x).max(1.0);
    let x = b.x.clamp(0.0, page.w.max(0.0));
    // Room for a substitute font that runs wider, without wrapping a line.
    let room = (page.w - x).max(widest + 4.0);
    let width = (widest * 1.5).max(widest + 16.0).min(room);
    let line = b.line_height();
    let style = b.heading.map_or(String::new(), |n| format!(r#"<w:pStyle w:val="Heading{n}"/>"#));
    let _ = write!(
        out,
        r#"<w:p><w:pPr>{style}<w:framePr w:w="{}" w:hSpace="0" w:vSpace="0" w:wrap="around" w:vAnchor="page" w:hAnchor="page" w:x="{}" w:y="{}"/><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr>"#,
        twips(width).max(40),
        twips(x).max(1),
        twips(b.top(page.h).max(0.0)).max(1),
        twips(line).max(20),
    );
    for (k, runs) in b.lines.iter().enumerate() {
        if k > 0 {
            out.push_str("<w:r><w:br/></w:r>");
        }
        for run in runs {
            out.push_str(&run_xml(run));
        }
    }
    out.push_str("</w:p>");
}

fn write_page(out: &mut String, page: &Page, last: bool, ids: &mut usize) {
    // Text and tables in reading order.
    let blocks = page.blocks.iter().map(|b| b.bounds(page.h));
    let tables = page.tables.iter().map(|t| t.bounds);
    let bounds: Vec<Bounds> = blocks.chain(tables).collect();
    for k in reading_order(&bounds) {
        if let Some(b) = page.blocks.get(k) {
            write_block(out, b, page);
        } else if let Some(t) = k.checked_sub(page.blocks.len()).and_then(|j| page.tables.get(j)) {
            write_table(out, t);
        }
    }

    // One 1 pt host paragraph anchors every drawing and carries the section break, so drawings
    // never take body height.
    let section = {
        let (w, h) = (twips(page.w).clamp(144, MAX_PAGE_TWIPS), twips(page.h).clamp(144, MAX_PAGE_TWIPS));
        format!(
            r#"<w:sectPr><w:type w:val="nextPage"/><w:pgSz w:w="{w}" w:h="{h}"{}/><w:pgMar w:top="0" w:right="0" w:bottom="0" w:left="0" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr>"#,
            if w > h { r#" w:orient="landscape""# } else { "" },
        )
    };
    out.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/>"#);
    if !last {
        out.push_str(&section);
    }
    out.push_str("</w:pPr>");
    let mut z = 0usize;
    let mut next = |ids: &mut usize| {
        *ids += 1;
        z += 1;
        (*ids, z)
    };
    for g in &page.under {
        let (id, z) = next(ids);
        write_vector(out, g, id, z);
    }
    for r in page.rotated.iter().filter(|r| r.size >= WATERMARK_SIZE) {
        let (id, z) = next(ids);
        write_rotated(out, r, page.h, id, z);
    }
    for p in &page.pictures {
        let (id, z) = next(ids);
        write_picture(out, p, id, z);
    }
    for g in &page.over {
        let (id, z) = next(ids);
        write_vector(out, g, id, z);
    }
    for r in page.rotated.iter().filter(|r| r.size < WATERMARK_SIZE) {
        let (id, z) = next(ids);
        write_rotated(out, r, page.h, id, z);
    }
    out.push_str("</w:p>");
    if last {
        out.push_str(&section);
    }
}

// ── Headings and escaping ──────────────────────────────────────────────────────────────────




#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_text_cannot_break_the_package() {
        assert_eq!(escape_xml("a\u{1}b\u{FFFF}<&>"), "ab&lt;&amp;&gt;");
    }
}
