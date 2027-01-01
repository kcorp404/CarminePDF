//! Repeatable 1.0.0 corpus check. The fixtures are generated here, so their license is this
//! crate's MIT OR Apache-2.0 license. Output goes to `CARMINE_RELEASE_GATE_DIR` or
//! `target/release-gate`. An external script then runs qpdf and Windows.Data.Pdf.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use image::ImageEncoder;
use pdfcraft_render::{PageRenderer, RenderConfig, RenderPool, RenderRequest, RequestKind, Tile};

use super::*;

struct Case {
    name: String,
    class: String,
    /// Saved file an external structural check should accept. Malformed inputs have none.
    saved: Option<String>,
    password: String,
    pages: usize,
    text: String,
    pixels_match: bool,
    note: String,
}

#[test]
fn release_gate_saves_reopens_and_measures() {
    let dir = output_dir();
    std::fs::create_dir_all(&dir).expect("gate directory");
    let mut cases = Vec::new();
    let mut failures = Vec::new();

    cases.push(run_case(&dir, &mut failures, "text", "latin-text", || text_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "non-latin", "non-latin", || non_latin_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "form", "acroform", || form_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "encrypted", "encrypted", || encrypted_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "encrypted-aes128", "encrypted", || encrypted_aes128_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "signed", "signature", || signed_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "scan", "image-scan", || scan_case(&dir)));
    cases.push(run_case(&dir, &mut failures, "malformed-truncated", "malformed", || {
        malformed_case(&dir, "malformed-truncated.pdf", &fixture(2)[..40])
    }));
    cases.push(run_case(&dir, &mut failures, "malformed-body", "malformed", || {
        malformed_case(&dir, "malformed-body.pdf", b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n")
    }));

    let timings = measure(&dir, &mut failures);
    write_report(&dir, &cases, &timings);
    assert!(failures.is_empty(), "release gate failed:\n{}", failures.join("\n"));
}

fn run_case(_dir: &Path, failures: &mut Vec<String>, name: &str, class: &str, body: impl FnOnce() -> Result<Case, String>) -> Case {
    match body() {
        Ok(case) => case,
        Err(error) => {
            failures.push(format!("{name}: {error}"));
            Case {
                name: name.to_string(),
                class: class.to_string(),
                saved: None,
                password: String::new(),
                pages: 0,
                text: String::new(),
                pixels_match: false,
                note: error,
            }
        }
    }
    .named(name, class)
}

impl Case {
    fn named(mut self, name: &str, class: &str) -> Self {
        self.name = name.to_string();
        self.class = class.to_string();
        self
    }
}

fn text_case(dir: &Path) -> Result<Case, String> {
    let session = Session::new().with_clock(|| 1_700_000_000);
    let bytes = session.create_from_text("Notes", "Caf\u{e9} na\u{ef}ve resume").map_err(|e| e.to_string())?;
    std::fs::write(dir.join("text-original.pdf"), bytes.as_ref()).map_err(|e| e.to_string())?;
    roundtrip(dir, "text-saved.pdf", bytes, None, Edit::SetInfo { key: "Title".into(), value: "Gate notes".into() }, "Caf\u{e9} na\u{ef}ve resume")
}

fn non_latin_case(dir: &Path) -> Result<Case, String> {
    let bytes = Arc::new(cyrillic_pdf());
    std::fs::write(dir.join("non-latin-original.pdf"), bytes.as_ref()).map_err(|e| e.to_string())?;
    roundtrip(
        dir,
        "non-latin-saved.pdf",
        bytes,
        None,
        Edit::SetInfo { key: "Title".into(), value: "\u{41c}\u{438}\u{440}".into() },
        "\u{41c}\u{438}\u{440}\u{03a9}",
    )
}

fn form_case(dir: &Path) -> Result<Case, String> {
    let bytes = Arc::new(fixture(1));
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    let id = session.open("form.pdf", None, bytes, None).map_err(|e| format!("{e:?}"))?;
    session
        .apply(
            id,
            Edit::AddField { page: 0, rect: [72.0, 700.0, 320.0, 730.0], kind: NewField::Text { multiline: false }, name: Some("Name".into()) },
        )
        .map_err(|e| e.to_string())?;
    session.apply(id, Edit::SetFieldValue { name: "Name".into(), value: FieldValue::Text("Ada Lovelace".into()) }).map_err(|e| e.to_string())?;
    let saved = session.save_bytes(id).map_err(|e| e.to_string())?;
    let path = dir.join("form-saved.pdf");
    std::fs::write(&path, saved.as_ref()).map_err(|e| e.to_string())?;
    let mut again = Session::new().with_clock(|| 1_700_000_000);
    let id2 = again.open("form.pdf", None, saved, None).map_err(|e| format!("reopen: {e:?}"))?;
    let doc = again.get(id2).ok_or("reopen lost the document")?;
    let value = doc.form.iter().find(|field| field.name == "Name").map(|field| field.value.join("\n")).unwrap_or_default();
    if value != "Ada Lovelace" {
        return Err(format!("field value is {value:?}"));
    }
    let working = session.get(id).ok_or("missing working form")?.bytes.clone();
    let reopened = doc.bytes.clone();
    if render_hash(&working, None)? != render_hash(&reopened, None)? {
        return Err("form appearance changed between save and reopen".into());
    }
    Ok(Case {
        name: "form".into(),
        class: "acroform".into(),
        saved: Some(path.display().to_string()),
        password: String::new(),
        pages: doc.info.pages.len(),
        text: value,
        pixels_match: true,
        note: "filled Name and reopened".into(),
    })
}

fn encrypted_case(dir: &Path) -> Result<Case, String> {
    let bytes = protected(pdfcraft_cos::Algorithm::Aes256, "pw", "owner");
    std::fs::write(dir.join("encrypted-original.pdf"), bytes.as_ref()).map_err(|e| e.to_string())?;
    roundtrip(dir, "encrypted-saved.pdf", bytes, Some("pw"), Edit::RotatePages { pages: vec![0], degrees: 90 }, "Page 1")
}

/// Windows.Data.Pdf can open AES-128 and cannot open AES-256. Both stay in the corpus.
fn encrypted_aes128_case(dir: &Path) -> Result<Case, String> {
    let bytes = protected(pdfcraft_cos::Algorithm::Aes128, "pw", "owner");
    std::fs::write(dir.join("encrypted-aes128-original.pdf"), bytes.as_ref()).map_err(|e| e.to_string())?;
    roundtrip(dir, "encrypted-aes128-saved.pdf", bytes, Some("pw"), Edit::RotatePages { pages: vec![0], degrees: 90 }, "Page 1")
}

fn signed_case(dir: &Path) -> Result<Case, String> {
    let p12_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sign/tests/data/rsa-aes.p12");
    let p12 = std::fs::read(&p12_path).map_err(|e| format!("test identity {}: {e}", p12_path.display()))?;
    let identity = pdfcraft_sign::pkcs12::open(&p12, "test").map_err(|e| e.to_string())?;
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    let id = session.open("sign.pdf", None, Arc::new(fixture(1)), None).map_err(|e| format!("{e:?}"))?;
    let signed = session
        .sign(
            id,
            &identity,
            SignOptions {
                page: 0,
                rect: Some([72.0, 80.0, 280.0, 140.0]),
                reason: Some("Release gate".into()),
                date: "D:20231114221320Z".into(),
                ..SignOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
    let path = dir.join("signed-saved.pdf");
    std::fs::write(&path, signed.as_ref()).map_err(|e| e.to_string())?;
    let mut again = Session::new().with_clock(|| 1_700_000_000);
    let id2 = again.open("signed.pdf", None, signed.clone(), None).map_err(|e| format!("reopen: {e:?}"))?;
    let (pages, signer, status) = {
        let doc = again.get(id2).ok_or("reopen lost the document")?;
        let signature = doc.signatures.iter().find(|sig| sig.signed).ok_or("saved file has no signature")?;
        let signer = signature.signer.clone().unwrap_or_default();
        if !signer.contains("Test Signer") {
            return Err(format!("signer is {signer:?}"));
        }
        (doc.info.pages.len(), signer, format!("{:?}", signature.status))
    };
    let texts = page_texts(&again, id2);
    let working = again.get(id2).ok_or("missing signed document")?.bytes.clone();
    if render_hash(&signed, None)? != render_hash(&working, None)? {
        return Err("signature appearance changed between save and reopen".into());
    }
    // A later metadata edit must keep the page text. The signature may then show a change.
    again.apply(id2, Edit::SetInfo { key: "Title".into(), value: "Signed notes".into() }).map_err(|e| e.to_string())?;
    let edited = again.save_bytes(id2).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("signed-edited.pdf"), edited.as_ref()).map_err(|e| e.to_string())?;
    let mut third = Session::new().with_clock(|| 1_700_000_000);
    let id3 = third.open("signed-edited.pdf", None, edited, None).map_err(|e| format!("edited reopen: {e:?}"))?;
    let edited_text = page_texts(&third, id3).join("\n");
    if edited_text != texts.join("\n") {
        return Err(format!("text changed after a metadata edit: {edited_text:?}"));
    }
    Ok(Case {
        name: "signed".into(),
        class: "signature".into(),
        saved: Some(path.display().to_string()),
        password: String::new(),
        pages,
        text: texts.join("\n"),
        pixels_match: true,
        note: format!("signer {signer}; status {status}; metadata edit kept the page text"),
    })
}

fn scan_case(dir: &Path) -> Result<Case, String> {
    let images: Vec<(String, Vec<u8>)> = (0..4).map(|i| (format!("scan-{i}.png"), png_page(i))).collect();
    let doc = pdfcraft_create::from_images_with_resolution(&images, pdfcraft_create::ImageResolution::Dpi(144.0)).map_err(|e| e.to_string())?;
    let bytes = Arc::new(pdfcraft_cos::write_full(&doc, &Default::default()).map_err(|e| e.to_string())?);
    std::fs::write(dir.join("scan-original.pdf"), bytes.as_ref()).map_err(|e| e.to_string())?;
    let mut case = roundtrip(dir, "scan-saved.pdf", bytes.clone(), None, Edit::RotatePages { pages: vec![0], degrees: 90 }, "")?;
    let pan = measure_pan(&bytes)?;
    case.note = format!("{}; {pan}", case.note);
    Ok(case)
}

fn malformed_case(dir: &Path, name: &str, bytes: &[u8]) -> Result<Case, String> {
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let mut session = Session::new();
    let opened = session.open(name, None, Arc::new(bytes.to_vec()), None);
    if opened.is_ok() {
        return Err(format!("{name} opened; a truncated or catalog-only file must be refused"));
    }
    Ok(Case {
        name: "malformed".into(),
        class: "malformed".into(),
        saved: None,
        password: String::new(),
        pages: 0,
        text: String::new(),
        pixels_match: true,
        note: format!("refused: {opened:?}"),
    })
}

fn roundtrip(dir: &Path, saved_name: &str, bytes: Arc<Vec<u8>>, password: Option<&str>, edit: Edit, expect_text: &str) -> Result<Case, String> {
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    let id = session.open(saved_name, None, bytes, password).map_err(|e| format!("open: {e:?}"))?;
    let before_text = page_texts(&session, id).join("\n");
    if !expect_text.is_empty() && !before_text.contains(expect_text) {
        return Err(format!("opened text {before_text:?} does not contain {expect_text:?}"));
    }
    session.apply(id, edit).map_err(|e| format!("edit: {e}"))?;
    let saved = session.save_bytes(id).map_err(|e| format!("save: {e}"))?;
    let path = dir.join(saved_name);
    std::fs::write(&path, saved.as_ref()).map_err(|e| e.to_string())?;
    let mut again = Session::new().with_clock(|| 1_700_000_000);
    let id2 = again.open(saved_name, None, saved.clone(), password).map_err(|e| format!("reopen: {e:?}"))?;
    let after_text = page_texts(&again, id2).join("\n");
    let edited_text = page_texts(&session, id).join("\n");
    if after_text != edited_text {
        return Err(format!("reopen text {after_text:?} != saved text {edited_text:?}"));
    }
    let working = session.get(id).ok_or("missing working document")?.bytes.clone();
    let reopened = again.get(id2).ok_or("missing reopened document")?.bytes.clone();
    let (hash, ink) = render_hash(&working, password)?;
    let (hash2, ink2) = render_hash(&reopened, password)?;
    if ink == 0 || ink2 == 0 {
        return Err("render has no ink".into());
    }
    if hash != hash2 {
        return Err(format!("appearance changed on reopen ({hash:016x} vs {hash2:016x})"));
    }
    let pages = again.get(id2).map(|doc| doc.info.pages.len()).unwrap_or(0);
    Ok(Case {
        name: saved_name.to_string(),
        class: String::new(),
        saved: Some(path.display().to_string()),
        password: password.unwrap_or("").to_string(),
        pages,
        text: after_text,
        pixels_match: true,
        note: format!("ink {ink}; pixel hash {hash:016x}; text kept"),
    })
}

fn render_hash(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<(u64, u32), String> {
    let config = RenderConfig { password: password.map(Arc::<str>::from), ..RenderConfig::default() };
    let mut renderer = PageRenderer::new(bytes.clone(), config);
    let first = renderer.render(RenderRequest { page: 0, kind: RequestKind::Pixels, tile: None, scale: 1.0, tag: 0, preview: false });
    if let Some(error) = &first.error {
        return Err(format!("render: {error}"));
    }
    if first.rgba.len() != (first.width as usize).saturating_mul(first.height as usize).saturating_mul(4) {
        return Err(format!("render size {}x{} does not match {} bytes", first.width, first.height, first.rgba.len()));
    }
    Ok(ink_hash(&first.rgba))
}

fn measure(dir: &Path, failures: &mut Vec<String>) -> String {
    let bytes = match std::fs::read(dir.join("text-original.pdf")) {
        Ok(bytes) => Arc::new(bytes),
        Err(error) => {
            failures.push(format!("timings: {error}"));
            return String::new();
        }
    };
    let cold = Instant::now();
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    if session.open("text-original.pdf", None, bytes.clone(), None).is_err() {
        failures.push("timings: cold open failed".into());
        return String::new();
    }
    let cold_ms = cold.elapsed().as_secs_f64() * 1000.0;
    let warm = Instant::now();
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    if session.open("text-original.pdf", None, bytes.clone(), None).is_err() {
        failures.push("timings: warm open failed".into());
        return String::new();
    }
    let warm_ms = warm.elapsed().as_secs_f64() * 1000.0;
    let pan = measure_pan(&bytes).unwrap_or_else(|error| {
        failures.push(format!("pan: {error}"));
        String::new()
    });
    format!("cold_open_ms={cold_ms:.1} warm_open_ms={warm_ms:.1} {pan}")
}

fn measure_pan(bytes: &Arc<Vec<u8>>) -> Result<String, String> {
    let pool = RenderPool::new(bytes.clone(), 1, RenderConfig::default());
    let tile = |x| RenderRequest { page: 0, kind: RequestKind::Pixels, tile: Some(Tile { x, y: 0, w: 128, h: 128 }), scale: 1.5, tag: 1, preview: false };
    pool.set_queue(vec![tile(0)]);
    let first = recv(&pool).ok_or("first pan tile produced no result")?;
    if let Some(error) = &first.error {
        return Err(format!("first tile: {error}"));
    }
    pool.set_queue(vec![tile(96)]);
    let second = recv(&pool).ok_or("warm pan tile produced no result")?;
    if let Some(error) = &second.error {
        return Err(format!("warm tile: {error}"));
    }
    Ok(format!("pan_first_ms={} pan_warm_ms={}", first.millis, second.millis))
}

fn recv(pool: &RenderPool) -> Option<pdfcraft_render::RenderedPage> {
    let start = Instant::now();
    while start.elapsed().as_secs() < 30 {
        if let Some(page) = pool.try_recv() {
            return Some(page);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    None
}

fn write_report(dir: &Path, cases: &[Case], timings: &str) {
    let mut json = String::from("{\n  \"cases\": [\n");
    for (index, case) in cases.iter().enumerate() {
        if index > 0 {
            json.push_str(",\n");
        }
        let saved = case.saved.as_deref().unwrap_or("");
        json.push_str(&format!(
            "    {{\"name\":{},\"class\":{},\"saved\":{},\"password\":{},\"pages\":{},\"text\":{},\"pixels_match\":{},\"note\":{}}}",
            js(&case.name),
            js(&case.class),
            js(saved),
            js(&case.password),
            case.pages,
            js(&case.text),
            case.pixels_match,
            js(&case.note)
        ));
    }
    json.push_str(&format!("\n  ],\n  \"timings\": {}\n}}\n", js(timings)));
    let _ = std::fs::write(dir.join("report.json"), json);
}

fn js(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn output_dir() -> PathBuf {
    std::env::var_os("CARMINE_RELEASE_GATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/release-gate"))
}

fn fixture(n: usize) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")).into_bytes());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    for i in 0..n {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i).into_bytes());
        let body = format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1);
        objects.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()).into_bytes());
    }
    assemble(&objects)
}

fn protected(algorithm: pdfcraft_cos::Algorithm, user: &str, owner: &str) -> Arc<Vec<u8>> {
    let mut doc = pdfcraft_cos::Document::open(Arc::new(fixture(1))).expect("fixture opens");
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm,
        user_password: user,
        owner_password: owner,
        permissions: -1,
        encrypt_metadata: true,
        seed: [7; 32],
    })
    .expect("encrypt");
    Arc::new(pdfcraft_cos::write_full(&doc, &Default::default()).expect("write encrypted"))
}

/// Type3 glyphs for Cyrillic "Мир" and Greek omega, with a ToUnicode map.
fn cyrillic_pdf() -> Vec<u8> {
    let chars: [(u8, &str, &str); 4] = [(1, "g01", "041C"), (2, "g02", "0438"), (3, "g03", "0440"), (4, "g04", "03A9")];
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<01> <04>\nendcodespacerange\n4 beginbfchar\n",
    );
    for (code, _, unicode) in chars {
        cmap.push_str(&format!("<{code:02X}> <{unicode}>\n"));
    }
    cmap.push_str("endbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let glyph = b"600 0 0 0 0 800 d1\n40 0 560 700 re f\n";
    let content = b"BT /F1 36 Tf 72 700 Td (\\001\\002\\003\\004) Tj ET\n";
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream_object(content),
        b"<< /Type /Font /Subtype /Type3 /FontBBox [0 -200 1000 800] /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 1 /LastChar 4 /Widths [600 600 600 600] /Encoding 6 0 R /CharProcs 7 0 R /ToUnicode 8 0 R >>".to_vec(),
        b"<< /Type /Encoding /Differences [1 /g01 /g02 /g03 /g04] >>".to_vec(),
        b"<< /g01 9 0 R /g02 10 0 R /g03 11 0 R /g04 12 0 R >>".to_vec(),
        stream_object(cmap.as_bytes()),
    ];
    for _ in chars {
        objects.push(stream_object(glyph));
    }
    assemble(&objects)
}

fn stream_object(data: &[u8]) -> Vec<u8> {
    let mut object = format!("<< /Length {} >>\nstream\n", data.len()).into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"endstream");
    object
}

fn assemble(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

fn png_page(seed: u8) -> Vec<u8> {
    let width = 480u32;
    let height = 640u32;
    let mut pixels = vec![0u8; (width * height) as usize];
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let x = (index as u32) % width;
        let y = (index as u32) / width;
        *pixel = (x.wrapping_mul(3).wrapping_add(y).wrapping_add(u32::from(seed) * 40) % 180) as u8;
    }
    for y in 40..90 {
        for x in 30..440 {
            pixels[(y * width + x) as usize] = 8;
        }
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder.write_image(&pixels, width, height, image::ExtendedColorType::L8).expect("png");
    out
}

fn page_texts(session: &Session, id: DocId) -> Vec<String> {
    let Some(doc) = session.get(id) else { return Vec::new() };
    let config = RenderConfig { password: doc.password.as_deref().map(Arc::<str>::from), ..RenderConfig::default() };
    let mut renderer = PageRenderer::new(doc.bytes.clone(), config);
    (0..doc.info.pages.len())
        .map(|page| {
            let rendered = renderer.render(RenderRequest { page, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false });
            rendered.text.map(|text| text.plain_text().trim().to_string()).unwrap_or_default()
        })
        .collect()
}

fn ink_hash(rgba: &[u8]) -> (u64, u32) {
    let mut hash = 0xcbf29ce484222325u64;
    let mut ink = 0u32;
    for pixel in rgba.chunks(4) {
        for byte in pixel {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        if pixel.len() == 4 && (pixel[0] < 250 || pixel[1] < 250 || pixel[2] < 250) {
            ink += 1;
        }
    }
    (hash, ink)
}
