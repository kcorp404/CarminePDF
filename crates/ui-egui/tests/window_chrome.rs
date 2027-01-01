//! The Windows title bar replacement: caption buttons in the tab strip and resize edges.
#![cfg(windows)]

use egui::{Event, Modifiers, PointerButton, ViewportCommand, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

fn harness(integrated: bool) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1000.0, 700.0)).build_eframe(move |_cc| {
        let mut app = PdfCraftApp::new();
        app.integrated_titlebar = integrated;
        app
    });
    h.run_steps(4);
    h
}

fn sent(h: &Harness<'_, PdfCraftApp>, wanted: impl Fn(&ViewportCommand) -> bool) -> bool {
    h.output().viewport_output.values().any(|v| v.commands.iter().any(&wanted))
}

fn click_and_check(h: &mut Harness<'_, PdfCraftApp>, label: &str, wanted: impl Fn(&ViewportCommand) -> bool) {
    h.get_by_label(label).click();
    let mut seen = false;
    for _ in 0..3 {
        h.step();
        seen |= sent(h, &wanted);
    }
    assert!(seen, "{label} sends its window command");
}

#[test]
fn caption_buttons_drive_the_window() {
    let mut h = harness(true);
    click_and_check(&mut h, "Minimize", |c| matches!(c, ViewportCommand::Minimized(true)));
    click_and_check(&mut h, "Maximize", |c| matches!(c, ViewportCommand::Maximized(true)));
    // Close is a close request: the app's unsaved-changes prompt still gets its say.
    click_and_check(&mut h, "Close", |c| matches!(c, ViewportCommand::Close));
}

#[test]
fn caption_buttons_only_replace_a_removed_title_bar() {
    let h = harness(false);
    assert!(h.query_by_label("Minimize").is_none());
    assert!(h.query_by_label("Maximize").is_none());
}

#[test]
fn pressing_a_window_edge_starts_a_resize() {
    let mut h = harness(true);
    let edge = pos2(998.0, 350.0);
    h.input_mut().events.push(Event::PointerMoved(edge));
    h.step();
    h.input_mut().events.push(Event::PointerButton { pos: edge, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    let mut seen = false;
    for _ in 0..2 {
        h.step();
        seen |= sent(&h, |c| matches!(c, ViewportCommand::BeginResize(egui::ResizeDirection::East)));
    }
    assert!(seen, "the right edge resizes east");
}
