//! What a save stamps on a file, matched to Acrobat (observed in plan/acrobat/fill-study): the
//! second `/ID` string changes with every save while the first is kept, and an XMP packet's
//! `xmp:ModifyDate` / `xmp:MetadataDate` follow `/Info /ModDate`.

use std::sync::Arc;

use pdfcraft_cos::{Document, Object, SaveOptions, write_full, write_incremental};
use pdfcraft_testkit::Pdf;

const ID: &str = "/ID [<0123456789ABCDEF0123456789ABCDEF> <0123456789ABCDEF0123456789ABCDEF>]";
const DATE: &str = "D:20261118030322Z";

/// An Acrobat-shaped packet: the dates as elements in one description, padding after it.
fn packet() -> String {
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n \
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\" \
         xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n   \
         <xmp:CreateDate>2026-01-01T00:00:00Z</xmp:CreateDate>\n   <xmp:ModifyDate>2026-01-01T00:00:00Z</xmp:ModifyDate>\n   \
         <dc:format>application/pdf</dc:format>\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n{}\n<?xpacket end=\"w\"?>",
        " ".repeat(200)
    )
}

fn file(with_xmp: bool, id: bool) -> Vec<u8> {
    let catalog = if with_xmp { "<< /Type /Catalog /Pages 2 0 R /Metadata 4 0 R >>" } else { "<< /Type /Catalog /Pages 2 0 R >>" };
    let mut pdf = Pdf::new()
        .obj(catalog)
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>");
    pdf = if with_xmp { pdf.stream("/Type /Metadata /Subtype /XML", packet()) } else { pdf.obj("null") };
    pdf = pdf.obj("<< /Title (Doc) /ModDate (D:20260101000000Z) >>").trailer_entry("/Info 5 0 R");
    if id {
        pdf = pdf.trailer_entry(ID);
    }
    pdf.build()
}

fn ids(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let doc = Document::open(Arc::new(bytes.to_vec())).unwrap();
    let Some(Object::Array(a)) = doc.trailer().get(b"ID") else { panic!("no /ID") };
    let s = |o: &Object| o.as_string().unwrap().bytes.clone();
    (s(&a[0]), s(&a[1]))
}

fn xmp(bytes: &[u8]) -> Option<String> {
    let doc = Document::open(Arc::new(bytes.to_vec())).unwrap();
    let root = doc.resolve(doc.trailer().get(b"Root").unwrap());
    let r = root.as_dict().unwrap().reference(b"Metadata")?;
    let Object::Stream(s) = &*doc.get(r) else { panic!("metadata is not a stream") };
    assert!(s.dict.get(b"Filter").is_none(), "metadata stays readable without decoding");
    Some(String::from_utf8(s.decoded().unwrap()).unwrap())
}

fn dated() -> SaveOptions {
    SaveOptions { mod_date: Some(DATE.into()), ..SaveOptions::default() }
}

#[test]
fn every_save_keeps_the_first_id_and_changes_the_second() {
    let original = file(false, true);
    let (first, second) = ids(&original);
    let doc = Document::open(Arc::new(original)).unwrap();
    let saved = write_incremental(&doc, &dated()).unwrap();
    let (first_after, second_after) = ids(&saved);
    assert_eq!(first_after, first, "the first identifier names the file and must not change");
    assert_ne!(second_after, second, "the second identifier changes with each save");
    assert_eq!(second_after.len(), 16);

    // The next save of that file changes it again.
    let again = write_incremental(&Document::open(Arc::new(saved)).unwrap(), &dated()).unwrap();
    let (first_again, second_again) = ids(&again);
    assert_eq!(first_again, first);
    assert_ne!(second_again, second_after);

    // Save As (a full rewrite) does the same.
    let full = write_full(&doc, &dated()).unwrap();
    let (first_full, second_full) = ids(&full);
    assert_eq!(first_full, first);
    assert_ne!(second_full, second);
}

#[test]
fn a_file_without_an_id_gets_two_equal_strings() {
    let doc = Document::open(Arc::new(file(false, false))).unwrap();
    for saved in [write_incremental(&doc, &dated()).unwrap(), write_full(&doc, &dated()).unwrap()] {
        let (first, second) = ids(&saved);
        assert_eq!(first, second);
        assert_eq!(first.len(), 16);
    }
}

#[test]
fn xmp_dates_follow_the_mod_date() {
    let doc = Document::open(Arc::new(file(true, true))).unwrap();
    for saved in [write_incremental(&doc, &dated()).unwrap(), write_full(&doc, &dated()).unwrap()] {
        let out = xmp(&saved).unwrap();
        assert!(out.contains("<xmp:ModifyDate>2026-11-18T03:03:22Z</xmp:ModifyDate>"), "{out}");
        assert!(out.contains("<xmp:MetadataDate>2026-11-18T03:03:22Z</xmp:MetadataDate>"), "{out}");
        // Only the dates changed: the creation date, other properties and the padding stay.
        let restored = out
            .replace("2026-11-18T03:03:22Z</xmp:ModifyDate>", "2026-01-01T00:00:00Z</xmp:ModifyDate>")
            .replace(
                "<rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"><xmp:MetadataDate>2026-11-18T03:03:22Z</xmp:MetadataDate></rdf:Description>\n",
                "",
            );
        assert_eq!(restored, packet());
    }
}

#[test]
fn without_a_date_or_without_xmp_nothing_is_added() {
    // No date to stamp: the packet is not rewritten.
    let doc = Document::open(Arc::new(file(true, true))).unwrap();
    let saved = write_incremental(&doc, &SaveOptions::default()).unwrap();
    assert_eq!(xmp(&saved).unwrap(), packet());
    // A file without XMP gets none, as Acrobat leaves it.
    let doc = Document::open(Arc::new(file(false, true))).unwrap();
    assert_eq!(xmp(&write_incremental(&doc, &dated()).unwrap()), None);
    assert_eq!(xmp(&write_full(&doc, &dated()).unwrap()), None);
}
