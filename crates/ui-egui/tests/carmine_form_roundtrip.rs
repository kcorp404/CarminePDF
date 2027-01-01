//! A click on an AcroForm box keeps its PDF on-state through an incremental save.

use std::sync::Arc;

use egui_kittest::Harness;
use pdfcraft_cos::{Document, ObjRef};
use pdfcraft_ui_egui::PdfCraftApp;

fn fixture() -> Vec<u8> {
    let ink = "q 0 0 0 RG 2 w 3 8 m 6 3 l 12 12 l S Q\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Resources << >> /Annots [4 0 R 5 0 R] >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [80 330 95 345] /P 3 0 R /AP << /N << /Accepted 6 0 R /Off 7 0 R >> >> >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (decline) /V /Off /AS /Off /Rect [110 330 125 345] /P 3 0 R /AP << /N << /Declined 6 0 R /Off 7 0 R >> >> >>".to_owned(),
        format!("<< /Type /XObject /Subtype /Form /BBox [0 0 15 15] /Length {} >>\nstream\n{ink}endstream", ink.len()),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 15 15] /Length 0 >>\nstream\nendstream".to_owned(),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    bytes
}

fn value(app: &PdfCraftApp, name: &str) -> Vec<String> {
    let doc = app.session.get(app.views[0].id).expect("open document");
    doc.form.iter().find(|field| field.name == name).expect("named field").value.clone()
}

#[test]
fn checkbox_hit_and_appearance_survive_save_at_three_zoom_levels() {
    for zoom in [80, 100, 200] {
        let original = fixture();
        let original_for_app = original.clone();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |_cc| {
            let mut app = PdfCraftApp::new();
            app.open_bytes("checks.pdf", None, original_for_app.clone()).expect("fixture opens");
            app.set_option("left", "closed").expect("sidebar closes");
            app.set_option("zoom", &zoom.to_string()).expect("zoom sets");
            app
        });
        h.run_steps(8);
        let point = {
            let app = h.state();
            let doc = app.session.get(app.views[0].id).expect("open document");
            let field = doc.form.iter().find(|field| field.name == "agree").expect("agree field");
            pdfcraft_ui_egui::forms_ui::field_screen_rect(&app.views[0], &doc.info, field, 0).expect("widget visible").center()
        };
        h.hover_at(point);
        h.run_steps(1);
        h.drag_at(point);
        h.run_steps(1);
        h.drop_at(point);
        h.run_steps(3);
        assert_eq!(value(h.state(), "agree"), ["Accepted"], "agree at {zoom}%");
        assert!(value(h.state(), "decline").is_empty(), "neighbor stays clear at {zoom}%");

        let id = h.state().views[0].id;
        let saved = h.state().session.save_bytes(id).expect("incremental save");
        assert!(saved.starts_with(&original), "original revision stays intact at {zoom}%");
        if zoom == 100
            && let Ok(path) = std::env::var("CARMINE_FORM_ROUNDTRIP_PDF")
        {
            std::fs::write(path, &*saved).expect("roundtrip PDF writes for independent rendering");
        }
        let pdf = Document::open(saved.clone()).expect("saved PDF reopens");
        let widget = pdf.get(ObjRef::new(4, 0));
        let dict = widget.as_dict().expect("widget dictionary");
        assert_eq!(dict.name(b"V"), Some(b"Accepted".as_slice()));
        assert_eq!(dict.name(b"AS"), Some(b"Accepted".as_slice()));
        let on = dict
            .get(b"AP")
            .and_then(|object| object.as_dict())
            .and_then(|ap| ap.get(b"N"))
            .and_then(|object| object.as_dict())
            .and_then(|normal| normal.reference(b"Accepted"))
            .expect("normal on-state appearance");
        let appearance = pdf.get(on);
        let pdfcraft_cos::Object::Stream(stream) = &*appearance else { panic!("normal appearance is a stream") };
        assert!(stream.decoded().expect("decoded appearance").contains(&b'S'));

        let mut reopened = PdfCraftApp::new();
        reopened.open_bytes("saved.pdf", None, Arc::unwrap_or_clone(saved)).expect("Carmine reopens saved PDF");
        assert_eq!(value(&reopened, "agree"), ["Accepted"]);
        assert!(value(&reopened, "decline").is_empty());
    }
}
