//! Editing the catalog's XMP metadata packet (`/Root /Metadata`, ISO 32000-2 §14.3.2) as text.
//!
//! Only the property being set changes: everything else in the packet (other schemas, padding,
//! unknown properties) stays byte for byte. A packet this can't edit safely (not UTF-8, no
//! `rdf:RDF`, too large to decode) is left as it was.

use crate::{Document, Object, Stream};

/// Decoding limit for an XMP packet (they are a few kB; padding rarely takes them past 100 kB).
const MAX_XMP: usize = 16 << 20;

/// The XMP basic schema (`xmp:`).
pub const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";

/// How an XMP property holds its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmpShape {
    /// A language alternative: `rdf:Alt` with an `x-default` item.
    LangAlt,
    /// An ordered array: `rdf:Seq` (the authors).
    Seq,
    /// Plain text.
    Text,
}

/// `s` as XML character data or an attribute value: escaped, without characters XML forbids.
pub fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| (!c.is_control() || matches!(c, '\t' | '\n' | '\r')) && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Apply `edit` to the catalog's XMP packet and store the result unfiltered (as PDF/A asks of
/// metadata streams). Does nothing for files without XMP, and when `edit` returns `None`.
pub fn edit_packet(doc: &mut Document, edit: impl FnOnce(&str) -> Option<String>) {
    let Some(root) = doc.root() else { return };
    // A metadata stream is always indirect (§7.3.8); anything else is left alone.
    let Some(r) = doc.get(root).as_dict().and_then(|c| c.reference(b"Metadata")) else { return };
    let obj = doc.get(r);
    let Object::Stream(stream) = &*obj else { return };
    let Ok(bytes) = stream.decoded_within(MAX_XMP) else { return };
    let Ok(xmp) = String::from_utf8(bytes) else { return };
    let Some(updated) = edit(&xmp) else { return };
    let mut dict = stream.dict.clone();
    for k in [&b"Filter"[..], b"DecodeParms", b"DL", b"Length"] {
        dict.remove(k);
    }
    doc.set(r, Object::Stream(Stream::from_raw(dict, updated.into_bytes())));
}

/// After `/Info /ModDate` became `pdf_date`, make an existing XMP packet agree: `xmp:ModifyDate`
/// and `xmp:MetadataDate` (ISO 19005 §6.7.3 requires the dates to match). Files without XMP get
/// none, as Acrobat leaves them.
pub(crate) fn sync_mod_date(doc: &mut Document, pdf_date: &str) {
    let Some(date) = xmp_date(pdf_date) else { return };
    edit_packet(doc, |xmp| {
        let modified = set_property(xmp, "xmp:ModifyDate", XMP_NS, XmpShape::Text, &date);
        let base = modified.as_deref().unwrap_or(xmp);
        set_property(base, "xmp:MetadataDate", XMP_NS, XmpShape::Text, &date).or(modified)
    });
}

/// A PDF date (`D:YYYYMMDDHHmmSSOHH'mm'`, §7.9.4, any trailing part omitted) as an XMP date
/// (ISO 8601). `None` for anything that isn't one.
pub fn xmp_date(pdf: &str) -> Option<String> {
    let s = pdf.strip_prefix("D:").unwrap_or(pdf);
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits < 4 || digits % 2 != 0 || digits > 14 {
        return None;
    }
    let field = |at: usize, default: &'static str| s.get(at..at + 2).filter(|_| at + 2 <= digits).unwrap_or(default);
    let (year, month, day) = (s.get(..4)?, field(4, "01"), field(6, "01"));
    let (hour, minute, second) = (field(8, "00"), field(10, "00"), field(12, "00"));
    let zone = match s.get(digits..).unwrap_or_default().as_bytes() {
        [] | [b'Z', ..] => "Z".to_string(),
        [sign @ (b'+' | b'-'), rest @ ..] => {
            let rest: Vec<u8> = rest.iter().copied().filter(u8::is_ascii_digit).collect();
            let hh = rest.get(..2).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("00");
            let mm = rest.get(2..4).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("00");
            format!("{}{hh}:{mm}", char::from(*sign))
        }
        _ => return None,
    };
    let ok = |v: &str, max: u32| v.parse::<u32>().is_ok_and(|n| n <= max);
    if !(ok(month, 12) && ok(day, 31) && ok(hour, 23) && ok(minute, 59) && ok(second, 59)) {
        return None;
    }
    Some(format!("{year}-{month}-{day}T{hour}:{minute}:{second}{zone}"))
}

/// `xmp` with the property `name` (namespace `ns`) set to `value`, or removed when `value` is
/// empty; `None` when nothing changes or the packet has no `rdf:RDF` to add the property to.
pub fn set_property(xmp: &str, name: &str, ns: &str, shape: XmpShape, value: &str) -> Option<String> {
    let element = (!value.is_empty()).then(|| match shape {
        XmpShape::LangAlt => format!("<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>", escape(value)),
        XmpShape::Seq => format!("<{name}><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></{name}>", escape(value)),
        XmpShape::Text => format!("<{name}>{}</{name}>", escape(value)),
    });
    // The element form, `<dc:title>…</dc:title>` (or `<dc:title/>`): replaced where it stands, so
    // it keeps the namespace declaration of the description around it.
    if let Some((start, end)) = element_span(xmp, name) {
        let mut out = String::with_capacity(xmp.len());
        out.push_str(xmp.get(..start)?);
        out.push_str(element.as_deref().unwrap_or_default());
        out.push_str(xmp.get(end..)?);
        return (out != xmp).then_some(out);
    }
    // The attribute form, `pdf:Keywords="…"` on an `rdf:Description`: only simple text can be
    // written there; a structured value moves to an element of its own.
    if let Some((start, value_start, value_end, quote)) = attribute_span(xmp, name) {
        let mut out = String::with_capacity(xmp.len());
        if shape == XmpShape::Text && !value.is_empty() {
            let escaped = if quote == '"' { escape(value) } else { escape(value).replace('\'', "&apos;") };
            out.push_str(xmp.get(..value_start)?);
            out.push_str(&escaped);
            out.push_str(xmp.get(value_end..)?);
            return (out != xmp).then_some(out);
        }
        out.push_str(xmp.get(..start)?);
        out.push_str(xmp.get(value_end + 1..)?);
        return match element {
            Some(e) => insert_description(&out, name, ns, &e),
            None => Some(out),
        };
    }
    insert_description(xmp, name, ns, element.as_deref()?)
}

/// `xmp` with a new `rdf:Description` holding `element` (and declaring its namespace) as the last
/// description of the packet.
fn insert_description(xmp: &str, name: &str, ns: &str, element: &str) -> Option<String> {
    let prefix = name.split(':').next()?;
    let at = xmp.rfind("</rdf:RDF>")?;
    // Every description of a packet describes the same resource (XMP: one `rdf:about` value).
    let about = attribute_span(xmp, "rdf:about").and_then(|(_, s, e, _)| xmp.get(s..e)).unwrap_or_default().replace('"', "&quot;");
    let mut out = String::with_capacity(xmp.len() + element.len() + 128);
    out.push_str(xmp.get(..at)?);
    out.push_str(&format!("<rdf:Description rdf:about=\"{about}\" xmlns:{prefix}=\"{ns}\">{element}</rdf:Description>\n"));
    out.push_str(xmp.get(at..)?);
    Some(out)
}

/// Where the element `name` is in `xmp`, from its `<` to past its end tag (or past `/>`).
fn element_span(xmp: &str, name: &str) -> Option<(usize, usize)> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(i) = xmp.get(from..).and_then(|s| s.find(&open)).map(|i| i + from) {
        let after = i + open.len();
        from = after;
        // `<dc:title` must end there: not `<dc:titles`.
        match xmp.get(after..).and_then(|s| s.chars().next()) {
            Some('>' | '/') => {}
            Some(c) if c.is_whitespace() => {}
            _ => continue,
        }
        let tag_end = after + xmp.get(after..)?.find('>')?;
        if xmp.get(..tag_end)?.ends_with('/') {
            return Some((i, tag_end + 1));
        }
        let close = format!("</{name}>");
        let end = tag_end + xmp.get(tag_end..)?.find(&close)? + close.len();
        return Some((i, end));
    }
    None
}

/// Where the attribute `name` is in `xmp`: its start (including the whitespace before it), the
/// start and end of its value, and its quote character. Only matches inside a start tag.
fn attribute_span(xmp: &str, name: &str) -> Option<(usize, usize, usize, char)> {
    let mut from = 0;
    while let Some(i) = xmp.get(from..).and_then(|s| s.find(name)).map(|i| i + from) {
        from = i + name.len();
        let before = xmp.get(..i)?;
        // Preceded by whitespace, and inside a tag (the last `<` comes after the last `>`).
        if !before.ends_with(char::is_whitespace) || before.rfind('<') < before.rfind('>') || before.rfind('<').is_none() {
            continue;
        }
        let rest = xmp.get(from..)?;
        let trimmed = rest.trim_start();
        let Some(after_eq) = trimmed.strip_prefix('=') else { continue };
        let after_eq = after_eq.trim_start();
        let Some(quote) = after_eq.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        let value_start = xmp.len() - after_eq.len() + 1;
        let value_end = value_start + xmp.get(value_start..)?.find(quote)?;
        let start = before.trim_end().len();
        return Some((start, value_start, value_end, quote));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_dates_become_xmp_dates() {
        assert_eq!(xmp_date("D:20261118030322Z").as_deref(), Some("2026-11-18T03:03:22Z"));
        assert_eq!(xmp_date("D:20261117215409-05'00'").as_deref(), Some("2026-11-17T21:54:09-05:00"));
        assert_eq!(xmp_date("D:20261117215409+0530").as_deref(), Some("2026-11-17T21:54:09+05:30"));
        assert_eq!(xmp_date("D:2026").as_deref(), Some("2026-01-01T00:00:00Z"));
        for bad in ["", "D:", "D:20", "D:2026131", "D:20261340000000Z", "D:20261117256000Z", "D:20261117X", "D:202611172154090"] {
            assert_eq!(xmp_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn unchanged_values_report_no_change() {
        let packet = "<rdf:RDF><rdf:Description rdf:about=\"\"><xmp:ModifyDate>2026-01-01T00:00:00Z</xmp:ModifyDate></rdf:Description></rdf:RDF>";
        assert_eq!(set_property(packet, "xmp:ModifyDate", XMP_NS, XmpShape::Text, "2026-01-01T00:00:00Z"), None);
    }
}
