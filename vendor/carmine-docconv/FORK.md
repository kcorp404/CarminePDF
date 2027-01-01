# carmine-docconv

Carmine's document conversion core. This is a **modified fork of PDFOxide 0.3.78**
(https://github.com/yfedoseev/pdf_oxide), Copyright (c) 2025-2026 Yury Fedoseev and the
PDFOxide project contributors, used under the MIT license (`LICENSE-MIT`; `LICENSE-APACHE`
is kept alongside it). See `NOTICE`.

"PDFOxide" and "pdf_oxide" are trademarks of Yury Fedoseev (`TRADEMARKS.md`). This fork is
not the official project and is not endorsed by it, so it is published under its own name.

## Changes from upstream 0.3.78

- Package and library renamed to `carmine-docconv` / `carmine_docconv`; library target only.
- Benchmarks, command-line binaries and C headers removed.
- Documents it creates name Carmine as their creator.
- `converters/page_model.rs` (new): one reading of a page shared by the Office writers, on the
  displayed page (CropBox, `/Rotate`), keeping rotated text and vector art.
- `converters/docx_layout.rs`, `pptx_layout.rs`, `xlsx_layout.rs`: rewritten. Word and PowerPoint
  get paragraphs, real tables, custom-geometry shapes and exact baselines; Excel gets real cells
  with numeric values.
- `layout_lines`: a tighter gap option, so narrow column gutters are not read as one line.
- `extractors/text.rs`: nested forms are read 50 deep and up to 50 000 per page (upstream: 10 and
  500), matching what Carmine's viewer and its export report promise.
- HTML keeps text colour.
