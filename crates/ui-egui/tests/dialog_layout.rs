//! Settings and the other dialogs stay on screen and keep their size across frames and after
//! each other: a dialog body must never grow the shared modal until it slides off the window.

use egui_kittest::{Harness, kittest::Queryable};
use pdfcraft_engine::MarkKind;
use pdfcraft_ui_egui::{Dialog, PdfCraftApp, PropsTab};

const SCREEN: egui::Vec2 = egui::vec2(1100.0, 850.0);

/// A small valid PDF with text on each page.
fn fixture(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

/// Every dialog, opened over a document, keeps one size and position and stays on screen.
#[test]
fn every_dialog_is_stable_and_on_screen() {
    use Dialog as D;
    let direct = [
        D::Setup,
        D::Properties(PropsTab::Description),
        D::Properties(PropsTab::InitialView),
        D::Properties(PropsTab::Security),
        D::Properties(PropsTab::Fonts),
        D::Properties(PropsTab::Advanced),
        D::About,
        D::Shortcuts,
        D::Split,
        D::NumberPages,
        D::Protect,
        D::PageBoxes,
        D::Marks(MarkKind::HeaderFooter),
        D::Marks(MarkKind::Watermark),
        D::Marks(MarkKind::Background),
        D::Signature,
        D::SignaturePicker(false),
        D::SignaturePicker(true),
        D::CommentProps,
        D::ReplacePages,
        D::FieldProps,
        D::RedactPages,
        D::RedactSearch,
        D::RedactProps,
        D::RedactApply,
        D::Print,
        D::Revert,
        D::DeletePages,
        D::LinkProps,
        D::Extract,
        D::RotatePages,
        D::RemoveHidden,
        D::Sanitize,
        D::Recovery,
        D::SummarizeComments,
        D::Sign,
        D::Optimize,
        D::DuplicateField,
        D::AccessibilityOptions,
        D::RecognizeText,
        D::JsConsole,
        D::DocumentJs,
        D::Preferences,
        D::CompareFiles,
        D::ActionWizard,
        D::PdfA,
        D::CreateStamp,
        D::AltText,
        D::AuditSpace,
        D::CertificateViewer,
        D::Unlock,
    ];
    let mut failures = Vec::new();
    let mut measured = Vec::new();
    let mut opened = |name: String, open: &dyn Fn(&mut PdfCraftApp)| {
        let mut h = Harness::builder().with_size(SCREEN).build_eframe(|_cc| {
            let mut app = PdfCraftApp::new();
            app.setup_complete = true;
            app.open_bytes("doc.pdf", None, fixture(3)).ok();
            app
        });
        h.run_steps(2);
        open(h.state_mut());
        h.run_steps(4);
        if h.state().dialog.is_none() {
            return;
        }
        let id = egui::Id::new("dialog");
        let Some(first) = h.ctx.memory(|m| m.area_rect(id)) else { return };
        h.run_steps(30);
        let Some(later) = h.ctx.memory(|m| m.area_rect(id)) else { return };
        measured.push(name.clone());
        if (first.min - later.min).length() > 1.0 || (first.size() - later.size()).length() > 1.0 {
            failures.push(format!("{name}: moved or resized {first:?} -> {later:?}"));
        } else if !on_screen(later) {
            failures.push(format!("{name}: off screen at {later:?}"));
        }
    };
    for dialog in direct {
        opened(format!("{dialog:?}"), &move |app| app.dialog = Some(dialog));
    }
    for name in ["export-image", "export-text", "export-all-images"] {
        opened(name.to_string(), &move |app| {
            app.set_option("dialog", name).ok();
        });
    }
    eprintln!("measured {} dialogs: {}", measured.len(), measured.join(", "));
    // Some dialogs close themselves without their prerequisites (a selected field, a comment);
    // the rest must really have been measured, or this test proves nothing.
    assert!(measured.len() >= 40, "only {} dialogs were measured: {measured:?}", measured.len());
    assert!(failures.is_empty(), "unstable dialogs:\n{}", failures.join("\n"));
}

fn harness(dialog: Dialog) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(SCREEN).build_eframe(move |_cc| {
        let mut app = PdfCraftApp::new();
        app.setup_complete = true;
        app.dialog = Some(dialog);
        app
    });
    h.run_steps(4);
    h
}

fn on_screen(r: egui::Rect) -> bool {
    r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= SCREEN.x && r.max.y <= SCREEN.y
}

/// The title and the Done button of Settings, every section, over many frames.
#[test]
fn preferences_stays_on_screen_and_stable() {
    let mut h = harness(Dialog::Preferences);
    for section in ["Appearance", "Documents", "Language", "Privacy"] {
        if let Some(tab) = h.get_all_by_label(section).next() {
            tab.click();
        }
        h.run_steps(3);
        let title = h.get_by_label("Settings").rect();
        let done = h.get_by_label("Done").rect();
        h.run_steps(30);
        let title_later = h.get_by_label("Settings").rect();
        let done_later = h.get_by_label("Done").rect();
        eprintln!("{section}: title {title:?} -> {title_later:?}, done {done:?} -> {done_later:?}");
        assert!(on_screen(title_later), "{section}: title off screen at {title_later:?}");
        assert!(on_screen(done_later), "{section}: Done off screen at {done_later:?}");
        assert!((title.min.y - title_later.min.y).abs() < 1.0, "{section}: title drifted {title:?} -> {title_later:?}");
        assert!((done.min.y - done_later.min.y).abs() < 1.0, "{section}: Done drifted {done:?} -> {done_later:?}");
        // The dialog is content-sized, not a full-height sheet.
        assert!(done_later.max.y - title_later.min.y < SCREEN.y * 0.8, "{section}: dialog grew to {title_later:?}..{done_later:?}");
    }
}

/// Closing Settings leaves no stretched modal behind for the next dialog.
#[test]
fn dialog_after_preferences_is_unaffected() {
    let mut fresh = harness(Dialog::About);
    fresh.run_steps(10);
    let expected = fresh.get_by_label("Revisit Setup Wizard").rect();

    let mut h = harness(Dialog::Preferences);
    h.run_steps(30);
    h.get_by_label("Done").click();
    h.run_steps(4);
    assert_eq!(h.state().dialog, None);
    h.state_mut().dialog = Some(Dialog::About);
    h.run_steps(10);
    let after = h.get_by_label("Revisit Setup Wizard").rect();
    assert!(on_screen(after), "About off screen after Settings: {after:?}");
    assert!((after.min.y - expected.min.y).abs() < 1.0, "About moved after Settings: {expected:?} -> {after:?}");
}
