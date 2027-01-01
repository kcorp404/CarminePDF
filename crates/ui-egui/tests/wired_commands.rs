//! Commands that were registered (menus, palette, ribbon) but did nothing: each now does what it
//! says, checked by its effect rather than by `execute` returning true.

use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};
use pdfcraft_ui_egui::{Dialog, LeftPanel, PdfCraftApp, RightPanel};

/// An `n`-page document with a proper xref table; page `i` shows "Page i+1".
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

fn app_with(pages: usize) -> PdfCraftApp {
    let mut app = PdfCraftApp::new();
    app.system_clipboard = false;
    app.open_bytes("doc.pdf", None, fixture(pages)).expect("fixture opens");
    app
}

fn page_texts(app: &PdfCraftApp, view: usize) -> Vec<String> {
    let doc = app.session.get(app.views[view].id).unwrap();
    let mut r = PageRenderer::new(doc.bytes.clone(), Default::default());
    (0..r.page_count())
        .map(|p| {
            let out = r.render(RenderRequest { page: p, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
            out.text.map(|t| t.plain_text().trim().to_string()).unwrap_or_default()
        })
        .collect()
}

fn toast(app: &PdfCraftApp) -> String {
    app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
}

#[test]
fn reverse_pages_reverses_the_document_and_undoes() {
    let mut app = app_with(3);
    assert!(app.execute("page.reverse"));
    assert_eq!(page_texts(&app, 0), ["Page 3", "Page 2", "Page 1"]);
    app.undo();
    assert_eq!(page_texts(&app, 0), ["Page 1", "Page 2", "Page 3"]);
}

#[test]
fn next_and_previous_tab_cycle_through_open_documents() {
    let mut app = app_with(1);
    app.open_bytes("second.pdf", None, fixture(2)).unwrap();
    app.open_bytes("third.pdf", None, fixture(3)).unwrap();
    assert_eq!(app.active, Some(2));
    assert!(app.execute("view.next_tab"));
    assert_eq!(app.active, Some(0), "next wraps around to the first tab");
    assert!(app.execute("view.previous_tab"));
    assert_eq!(app.active, Some(2), "previous wraps around to the last tab");
    assert!(app.execute("view.previous_tab"));
    assert_eq!(app.active, Some(1));
}

#[test]
fn word_count_reports_words_and_characters() {
    let mut app = app_with(2);
    assert!(app.execute("file.word_count"));
    // "Page 1" and "Page 2": four words and twelve characters.
    assert_eq!(toast(&app), "4 words, 12 characters");
}

#[test]
fn reset_panel_layout_closes_the_panels() {
    let mut app = app_with(1);
    app.left_open = true;
    app.right = Some(RightPanel::Comments);
    assert!(app.execute("ui.dock.reset"));
    assert!(!app.left_open);
    assert_eq!(app.left, LeftPanel::AllTools);
    assert_eq!(app.right, None);
}

#[test]
fn tags_panel_and_untagged_check_open_their_panels() {
    let mut app = app_with(1);
    assert!(app.execute("a11y.tags"));
    assert_eq!(app.right, Some(RightPanel::Tags));
    let rules_before = app.a11y_options.rules.clone();
    assert!(app.execute("a11y.find_untagged"));
    assert_eq!(app.right, Some(RightPanel::Accessibility), "the results show in the checker panel");
    assert!(app.a11y.report.is_some(), "the check ran");
    assert_eq!(app.a11y_options.rules, rules_before, "the checker's own options are left as they were");
}

#[test]
fn copy_without_a_selection_says_so() {
    let mut app = app_with(1);
    assert!(app.execute("edit.copy"));
    assert_eq!(toast(&app), "Select some text first");
    assert_eq!(app.last_copied_text, None);
}

#[test]
fn column_select_is_a_tool() {
    let mut app = app_with(1);
    assert!(app.execute("edit.column_select"));
    assert_eq!(app.quick_tool, pdfcraft_ui_egui::QuickTool::ColumnSelect);
}

/// `pdf` encrypted with the open password "open" and the permissions password "perms", with
/// changes restricted (printing allowed).
fn restricted(pdf: &[u8]) -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(pdf.to_vec())).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "open",
        owner_password: "perms",
        permissions: 0b0100,
        encrypt_metadata: true,
        seed: [7; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

#[test]
fn an_unencrypted_document_has_nothing_to_unlock() {
    let mut app = app_with(1);
    assert!(!app.execute("protect.unlock"), "disabled: there are no restrictions to lift");
    assert_eq!(app.dialog, None);
}

#[test]
fn the_permissions_password_lifts_restrictions_and_a_wrong_one_is_refused() {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    let mut h = Harness::builder().with_size(egui::vec2(1100.0, 800.0)).build_eframe(|_cc| {
        let mut app = PdfCraftApp::new();
        app.open_bytes("locked.pdf", None, restricted(&fixture(1))).unwrap();
        app.submit_password(Some("open".into()));
        app
    });
    h.run_steps(3);
    let id = h.state().views[0].id;
    assert!(!h.state().session.get(id).unwrap().allows_modification(), "opened with the open password: restricted");
    h.state_mut().unlock_password = "stale".into();
    assert!(h.state_mut().execute("protect.unlock"));
    assert_eq!(h.state().dialog, Some(Dialog::Unlock));
    assert!(h.state().unlock_password.is_empty(), "the box starts empty");
    h.run_steps(2);

    // The open password isn't the permissions password.
    h.state_mut().unlock_password = "open".into();
    h.run_steps(1);
    h.get_by_label("Unlock").click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::Unlock), "a wrong password keeps the dialog open");
    assert_eq!(h.state().unlock_error.as_deref(), Some("That isn't the permissions password"));
    assert!(!h.state().session.get(id).unwrap().allows_modification());

    h.state_mut().unlock_password = "perms".into();
    h.run_steps(1);
    h.get_by_label("Unlock").click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, None);
    assert!(h.state().session.get(id).unwrap().allows_modification(), "the restrictions are lifted");
}
