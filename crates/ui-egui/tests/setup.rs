//! First-run choices and owner branding remain available after setup.

use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use pdfcraft_ui_egui::{
    Dialog, PdfCraftApp,
    theme::{Accent, ThemePreference, Tokens},
};

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1100.0, 850.0)).build_eframe(|_cc| {
        let mut app = PdfCraftApp::new();
        app.dialog = Some(Dialog::Setup);
        app
    });
    h.run_steps(4);
    h
}

#[test]
fn setup_saves_appearance_and_can_be_revisited() {
    let mut h = harness();
    h.get_by_label("Expert blue").click();
    h.run_steps(2);
    assert_eq!(h.state().accent, Accent::Expert);
    assert_eq!(Tokens::get(&h.ctx).accent, Accent::Expert.color_for(h.state().theme));
    h.get_by_label("Matte").click();
    h.run_steps(2);
    assert_eq!(h.state().theme_preference, ThemePreference::Dark);
    h.get_by_label("Next").click();
    h.run_steps(8);
    assert_eq!(h.state().setup_step, 1);
    h.get_by_label("Next").click();
    h.run_steps(10);
    assert_eq!(h.state().setup_step, 2);
    h.get_by_label("Developed & Licensed by K-Corp");
    assert!(h.get_by_label("Finish").accesskit_node().is_disabled());
    h.get_by_label("I understand the license and local-only operation").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert!(h.state().setup_agreed, "agreement checkbox did not change");
    assert!(!h.get_by_label("Finish").accesskit_node().is_disabled(), "Finish stayed disabled");
    h.get_by_label("Finish").click();
    h.run_steps(2);
    assert!(h.state().setup_complete);
    assert_eq!(h.state().dialog, None);

    let saved = h.state().persist();
    let mut restored = PdfCraftApp::new();
    restored.restore(&saved);
    assert!(restored.setup_complete);
    assert_eq!(restored.accent, Accent::Expert);
    assert_eq!(restored.theme_preference, ThemePreference::Dark);

    h.state_mut().dialog = Some(Dialog::About);
    h.run_steps(2);
    h.get_by_label("Revisit Setup Wizard").click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::Setup));
    assert_eq!(h.state().setup_step, 0);
}
