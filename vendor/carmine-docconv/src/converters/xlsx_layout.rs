//! PDF → XLSX with the data in real cells: Carmine's rewrite of the upstream layout writer,
//! which left the grid empty and drew the text as floating shapes.
//!
//! One worksheet per page, read by [`crate::converters::page_model`]. Tables keep their rows,
//! columns and merged cells; other text goes top to bottom, with text that shares a line on the
//! page placed in separate columns. Values that are plainly numbers become numbers, so they can
//! be summed and sorted. Images are placed to the right of the data.

use crate::converters::page_model::{cluster, read_page, Block, Fonts, ImageStore, Page, Run, WordTable};
use crate::error::{Error, Result};
use office_oxide::xlsx::write::{CellData, CellStyle, PageSetup, XlsxWriter};
use std::collections::HashMap;

/// Points per unit of Excel column width (default font).
const PT_PER_WIDTH_UNIT: f32 = 5.25;
const MIN_COLUMN_WIDTH: f32 = 6.0;
const MAX_COLUMN_WIDTH: f32 = 60.0;
/// Text in one row more than this many columns apart in the source keeps one column each.
const COLUMN_TOLERANCE_PT: f32 = 4.0;
/// Excel's limit on rows, far above any page.
const MAX_ROWS: usize = 1_048_576;
const EMU_PER_PT: f32 = 12_700.0;

/// One row of the sheet, before it is written.
enum Row<'a> {
    /// Text pieces on one source line, by left edge.
    Text(Vec<(f32, &'a [Run])>),
    Table(&'a WordTable),
}

/// Convert a `PdfDocument` to a workbook with one sheet per page.
pub fn to_xlsx_bytes_layout(doc: &crate::document::PdfDocument) -> Result<Vec<u8>> {
    let n_pages = doc.page_count()?;
    if n_pages == 0 {
        return Err(Error::InvalidOperation("PDF has zero pages".into()));
    }
    let lookups = doc.page_font_face_lookups().unwrap_or_default();
    let mut writer = XlsxWriter::new();
    let mut fonts = Fonts::default();
    let empty = HashMap::new();
    for i in 0..n_pages {
        let faces = lookups.get(i).unwrap_or(&empty);
        let mut images: Vec<(String, Vec<u8>)> = Vec::new();
        let mut keep = |ext: &str, bytes: Vec<u8>| -> Result<String> {
            images.push((if ext == "jpg" { "jpeg" } else { "png" }.to_string(), bytes));
            Ok((images.len() - 1).to_string())
        };
        let store: &mut ImageStore<'_> = &mut keep;
        let page = read_page(doc, i, faces, &mut fonts, store)?;

        let mut sheet = writer.add_sheet(&format!("Page {}", i + 1));
        sheet.set_page_setup(PageSetup {
            width_twips: (page.w.max(1.0) * 20.0) as u32,
            height_twips: (page.h.max(1.0) * 20.0) as u32,
            margin_top_twips: 360,
            margin_bottom_twips: 360,
            margin_left_twips: 360,
            margin_right_twips: 360,
            header_distance_twips: 0,
            footer_distance_twips: 0,
            landscape: page.w > page.h,
        });

        let rows = page_rows(&page);
        let columns = text_columns(&rows);
        let mut widths: Vec<f32> = Vec::new();
        let widen = |widths: &mut Vec<f32>, col: usize, pt: f32| {
            if widths.len() <= col {
                widths.resize(col + 1, 0.0);
            }
            if let Some(w) = widths.get_mut(col) {
                *w = w.max(pt);
            }
        };
        let mut r = 0usize;
        for row in &rows {
            if r >= MAX_ROWS {
                break;
            }
            match row {
                Row::Text(pieces) => {
                    let mut next_free = 0usize;
                    for (x, runs) in pieces {
                        let text = runs.iter().map(|run| run.text.as_str()).collect::<String>();
                        let text = text.trim();
                        if text.is_empty() {
                            continue;
                        }
                        // A lone line starts at column A and spills across the empty cells. Close
                        // left edges can share a column position, so a piece never takes a cell
                        // already used on this row: that would overwrite its text.
                        let col = if pieces.len() == 1 { 0 } else { column_of(&columns, *x).max(next_free) };
                        next_free = col + 1;
                        let (value, style) = cell(text, runs.iter().find(|run| !run.text.trim().is_empty()));
                        sheet.set_cell_styled(r, col, value, style);
                        if pieces.len() > 1 {
                            widen(&mut widths, col, text.chars().count() as f32 * 5.5);
                        }
                    }
                    r += 1;
                },
                Row::Table(t) => {
                    for (k, width) in t.columns.iter().enumerate() {
                        widen(&mut widths, k, *width);
                    }
                    for (row_index, table_row) in t.rows.iter().enumerate() {
                        let mut col = 0usize;
                        for c in &table_row.cells {
                            if let Some(run) = &c.run {
                                let (value, style) = cell(run.text.trim(), Some(run));
                                sheet.set_cell_styled(r, col, value, style);
                            }
                            let down = if c.merge == Some(true) { rows_merged(t, row_index, col) } else { 1 };
                            if c.merge != Some(false) && (c.span > 1 || down > 1) {
                                sheet.merge_cells(r, col, down, c.span);
                            }
                            col += c.span;
                        }
                        r += 1;
                    }
                    // A blank row keeps the table a separate range for sorting and filtering.
                    r += 1;
                },
            }
        }
        // Rotated text has no place in the flow; it still must not be lost.
        for rotated in &page.rotated {
            let (value, style) = cell(rotated.run.text.trim(), Some(&rotated.run));
            sheet.set_cell_styled(r, 0, value, style);
            r += 1;
        }

        let mut used_width = 0.0_f32;
        for (col, pt) in widths.iter().enumerate() {
            let units = (pt / PT_PER_WIDTH_UNIT).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
            sheet.set_column_width(col, f64::from(units));
            used_width += units * PT_PER_WIDTH_UNIT;
        }
        let image_x = used_width.max(page.w * 0.6) + 18.0;
        let mut image_y = 6.0_f32;
        for (k, p) in page.pictures.iter().enumerate() {
            let Some((format, bytes)) = p.rid.parse::<usize>().ok().and_then(|n| images.get(n)) else { continue };
            let _ = k;
            sheet.add_image(
                bytes.clone(),
                format.clone(),
                (image_x * EMU_PER_PT) as i64,
                (image_y * EMU_PER_PT) as i64,
                (p.w.max(1.0) * EMU_PER_PT) as i64,
                (p.h.max(1.0) * EMU_PER_PT) as i64,
            );
            image_y += p.h.max(1.0) + 12.0;
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    writer
        .write_to(&mut out)
        .map_err(|e| Error::InvalidOperation(format!("XLSX export: {e}")))?;
    Ok(out.into_inner())
}

/// The page's text lines and tables, top to bottom, with text sharing a baseline in one row.
fn page_rows(page: &Page) -> Vec<Row<'_>> {
    enum Item<'a> {
        Line { x: f32, baseline_down: f32, size: f32, runs: &'a [Run] },
        Table(&'a WordTable),
    }
    let mut items: Vec<(f32, Item<'_>)> = Vec::new();
    for b in &page.blocks {
        push_lines(b, page.h, &mut |x, down, size, runs| {
            items.push((down, Item::Line { x, baseline_down: down, size, runs }));
        });
    }
    for t in &page.tables {
        items.push((t.top, Item::Table(t)));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut rows: Vec<Row<'_>> = Vec::new();
    let mut current: Option<(f32, f32)> = None;
    for (_, item) in items {
        match item {
            Item::Table(t) => {
                rows.push(Row::Table(t));
                current = None;
            },
            Item::Line { x, baseline_down, size, runs } => {
                let same = current.is_some_and(|(y, s)| (baseline_down - y).abs() <= s.max(size) * 0.5);
                match rows.last_mut() {
                    Some(Row::Text(pieces)) if same => {
                        pieces.push((x, runs));
                        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
                    },
                    _ => {
                        rows.push(Row::Text(vec![(x, runs)]));
                        current = Some((baseline_down, size));
                    },
                }
            },
        }
    }
    rows
}

fn push_lines<'a>(b: &'a Block, page_h: f32, add: &mut dyn FnMut(f32, f32, f32, &'a [Run])) {
    let leading = b.line_height();
    for (k, runs) in b.lines.iter().enumerate() {
        add(b.x, page_h - b.first_baseline + leading * k as f32, b.size, runs.as_slice());
    }
}

/// The column positions used by lines that hold more than one piece of text.
fn text_columns(rows: &[Row<'_>]) -> Vec<f32> {
    let xs = rows
        .iter()
        .filter_map(|row| match row {
            Row::Text(pieces) if pieces.len() > 1 => Some(pieces.iter().map(|p| p.0)),
            _ => None,
        })
        .flatten()
        .collect();
    cluster(xs, COLUMN_TOLERANCE_PT)
}

fn column_of(columns: &[f32], x: f32) -> usize {
    let at = columns.partition_point(|c| *c < x);
    let before = at.checked_sub(1).and_then(|k| columns.get(k).map(|c| (k, (x - c).abs())));
    let after = columns.get(at).map(|c| (at, (c - x).abs()));
    match (before, after) {
        (Some(b), Some(a)) => {
            if b.1 <= a.1 {
                b.0
            } else {
                a.0
            }
        },
        (Some(b), None) => b.0,
        (None, Some(a)) => a.0,
        (None, None) => 0,
    }
}

fn rows_merged(t: &WordTable, row: usize, col: usize) -> usize {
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

fn cell(text: &str, run: Option<&Run>) -> (CellData, CellStyle) {
    let mut style = CellStyle::new();
    if let Some(r) = run {
        style = style.font_name(r.font.clone()).font_size(r.size.clamp(1.0, 409.0));
        if r.bold {
            style = style.bold();
        }
        if r.italic {
            style = style.italic();
        }
        if let Some((red, g, b)) = r.color {
            style = style.font_color(format!("{red:02X}{g:02X}{b:02X}"));
        }
    }
    match parse_number(text) {
        Some((value, format)) => {
            if let Some(code) = format {
                style = style.number_format_code(code);
            }
            (CellData::Number(value), style)
        },
        None => (CellData::String(clean(text)), style),
    }
}

/// Excel rejects a workbook holding XML-forbidden control characters.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| matches!(c, '\t' | '\n' | '\r') || !((*c as u32) < 0x20 || *c == '\u{FFFE}' || *c == '\u{FFFF}'))
        .collect()
}

/// The value of text that is plainly a number, with the format that displays it as written.
/// Identifiers stay text: a leading zero (`007`), or more digits than Excel keeps exactly.
fn parse_number(text: &str) -> Option<(f64, Option<String>)> {
    let t = text.trim();
    let (negative, t) = match t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        Some(inner) => (true, inner.trim()),
        None => match t.strip_prefix('-').or_else(|| t.strip_prefix('\u{2212}')) {
            Some(rest) => (true, rest.trim_start()),
            None => (false, t),
        },
    };
    let (currency, t) = match t.chars().next() {
        Some(c @ ('$' | '€' | '£')) => (Some(c), t.get(c.len_utf8()..)?.trim_start()),
        _ => (None, t),
    };
    let (percent, t) = match t.strip_suffix('%') {
        Some(rest) => (true, rest.trim_end()),
        None => (false, t),
    };
    let (whole, fraction) = match t.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (t, None),
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit() || b == b',') {
        return None;
    }
    if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let grouped = whole.contains(',');
    if grouped {
        let mut groups = whole.split(',');
        let first = groups.next()?;
        if first.is_empty() || first.len() > 3 || !groups.all(|g| g.len() == 3) {
            return None;
        }
    }
    let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    if digits.len() + fraction.map_or(0, str::len) > 15 {
        return None;
    }
    let plain = match fraction {
        Some(f) => format!("{digits}.{f}"),
        None => digits,
    };
    let mut value: f64 = plain.parse().ok()?;
    if percent {
        value /= 100.0;
    }
    if negative {
        value = -value;
    }
    let decimals = fraction.map_or(0, str::len);
    let mut code = String::new();
    if let Some(c) = currency {
        code.push('"');
        code.push(c);
        code.push('"');
    }
    code.push_str(if grouped { "#,##0" } else { "0" });
    if decimals > 0 {
        code.push('.');
        code.push_str(&"0".repeat(decimals));
    }
    if percent {
        code.push('%');
    }
    let general = currency.is_none() && !grouped && !percent && decimals == 0;
    Some((value, (!general).then_some(code)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_become_numbers_and_keep_their_look() {
        assert_eq!(parse_number("1,487.50"), Some((1487.5, Some("#,##0.00".into()))));
        assert_eq!(parse_number("12.50"), Some((12.5, Some("0.00".into()))));
        assert_eq!(parse_number("42"), Some((42.0, None)));
        assert_eq!(parse_number("$1,200"), Some((1200.0, Some("\"$\"#,##0".into()))));
        assert_eq!(parse_number("(3.5)"), Some((-3.5, Some("0.0".into()))));
        let (pct, code) = parse_number("15%").unwrap();
        assert!((pct - 0.15).abs() < 1e-9);
        assert_eq!(code.as_deref(), Some("0%"));
    }

    #[test]
    fn identifiers_stay_text() {
        for text in ["007", "SKU-100", "1234567890123456", "12,34", "1.2.3", "", "-", "$", "2024-01-02"] {
            assert_eq!(parse_number(text), None, "{text:?}");
        }
    }

    #[test]
    fn nearest_column_wins() {
        let columns = [10.0, 100.0, 200.0];
        assert_eq!(column_of(&columns, 12.0), 0);
        assert_eq!(column_of(&columns, 98.0), 1);
        assert_eq!(column_of(&columns, 500.0), 2);
        assert_eq!(column_of(&[], 5.0), 0);
    }
}
