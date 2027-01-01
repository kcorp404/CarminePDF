//! pdfcraft-convert: PDF ⇄ Office, HTML, Markdown and text (L4).
//!
//! A narrow, panic-contained boundary around the vendored `carmine-docconv` core (a modified
//! fork of PDFOxide). Every call parses untrusted bytes, so each runs on its own thread with a
//! large stack, and a panic in the core comes back as [`ConvertError::Failed`].

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fmt;

/// What a PDF can be converted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Word: paragraphs and tables held at their source position, one section per page.
    Docx,
    Pptx,
    Xlsx,
    Html,
    Markdown,
    Text,
}

/// Why a conversion did not produce a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConvertError {
    /// The source format is not one this build converts.
    Unsupported(String),
    /// The core rejected the file, or failed while reading it.
    Failed(String),
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConvertError::Unsupported(m) | ConvertError::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ConvertError {}

/// Source extensions [`to_pdf`] accepts.
pub const TO_PDF: [&str; 7] = ["docx", "xlsx", "pptx", "html", "htm", "md", "markdown"];

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{ConvertError, Target};
    use carmine_docconv::PdfDocument;
    use carmine_docconv::api::Pdf;
    use carmine_docconv::converters::{ConversionOptions, OfficeConverter, docx_layout, pptx_layout, xlsx_layout};

    /// Stack for one conversion: deeply nested page trees and forms recurse in the core.
    const STACK: usize = 64 << 20;

    fn failed(e: impl std::fmt::Display) -> ConvertError {
        ConvertError::Failed(e.to_string())
    }

    /// Run `job` on its own thread, turning a panic into an error.
    fn contained<T: Send + 'static>(job: impl FnOnce() -> Result<T, ConvertError> + Send + 'static) -> Result<T, ConvertError> {
        std::thread::Builder::new()
            .name("carmine-convert".into())
            .stack_size(STACK)
            .spawn(job)
            .map_err(failed)?
            .join()
            .unwrap_or_else(|_| Err(ConvertError::Failed("the converter could not read this file".into())))
    }

    pub fn from_pdf(pdf: Vec<u8>, target: Target, title: &str) -> Result<Vec<u8>, ConvertError> {
        let title = title.to_string();
        contained(move || {
            let doc = PdfDocument::from_bytes(pdf).map_err(failed)?;
            // Self-contained output: upstream leaves images out by default.
            let options = ConversionOptions { include_images: true, embed_images: true, ..ConversionOptions::default() };
            match target {
                Target::Docx => docx_layout::to_docx_bytes_layout(&doc).map_err(failed),
                Target::Pptx => pptx_layout::to_pptx_bytes_layout(&doc).map_err(failed),
                Target::Xlsx => xlsx_layout::to_xlsx_bytes_layout(&doc).map_err(failed),
                Target::Html => doc.to_html_all(&options).map(|body| html_page(&title, &body).into_bytes()).map_err(failed),
                Target::Markdown => doc.to_markdown_all(&options).map(String::into_bytes).map_err(failed),
                Target::Text => doc.to_plain_text_all(&options).map(String::into_bytes).map_err(failed),
            }
        })
    }

    /// A complete, self-contained page around the core's body markup.
    fn html_page(title: &str, body: &str) -> String {
        let title = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>body{{max-width:46em;margin:2em auto;padding:0 1em;font-family:sans-serif;line-height:1.45}}img{{max-width:100%;height:auto}}table{{border-collapse:collapse;margin:1em 0}}td,th{{border:1px solid #999;padding:2px 6px;vertical-align:top}}.page+.page{{border-top:1px solid #ccc;margin-top:2em;padding-top:2em}}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
        )
    }

    pub fn to_pdf(extension: &str, bytes: Vec<u8>) -> Result<Vec<u8>, ConvertError> {
        let extension = extension.to_ascii_lowercase();
        contained(move || {
            let damaged = |_| ConvertError::Failed(format!("the file is damaged or isn't a valid .{extension} document"));
            let office = OfficeConverter::new();
            let text = || String::from_utf8_lossy(&bytes).into_owned();
            match extension.as_str() {
                "docx" => office.convert_docx_bytes(&bytes).map_err(damaged),
                "xlsx" => office.convert_xlsx_bytes(&bytes).map_err(damaged),
                "pptx" => office.convert_pptx_bytes(&bytes).map_err(damaged),
                "html" | "htm" => Pdf::from_html(&text()).and_then(|mut p| p.to_bytes()).map_err(failed),
                "md" | "markdown" => Pdf::from_markdown(&text()).and_then(|mut p| p.to_bytes()).map_err(failed),
                other => Err(ConvertError::Unsupported(format!("can't convert .{other} to PDF"))),
            }
        })
    }
}

/// Convert a PDF. Encrypted files must be decrypted by the caller first.
#[cfg(not(target_arch = "wasm32"))]
pub fn from_pdf(pdf: Vec<u8>, target: Target, title: &str) -> Result<Vec<u8>, ConvertError> {
    native::from_pdf(pdf, target, title)
}

/// Convert a file with one of the [`TO_PDF`] extensions to PDF bytes.
#[cfg(not(target_arch = "wasm32"))]
pub fn to_pdf(extension: &str, bytes: Vec<u8>) -> Result<Vec<u8>, ConvertError> {
    native::to_pdf(extension, bytes)
}

/// The conversion core is not part of the web build.
#[cfg(target_arch = "wasm32")]
pub fn from_pdf(_pdf: Vec<u8>, _target: Target, _title: &str) -> Result<Vec<u8>, ConvertError> {
    Err(ConvertError::Unsupported("conversion is not available in the web version".into()))
}

/// The conversion core is not part of the web build.
#[cfg(target_arch = "wasm32")]
pub fn to_pdf(_extension: &str, _bytes: Vec<u8>) -> Result<Vec<u8>, ConvertError> {
    Err(ConvertError::Unsupported("conversion is not available in the web version".into()))
}
