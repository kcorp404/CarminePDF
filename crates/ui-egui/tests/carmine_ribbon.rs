use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_ui_egui::fill_sign::{FillTool, SavedSig, SigDraft};
use pdfcraft_ui_egui::{Dialog, PdfCraftApp, QuickTool};

const PAGE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >> endobj
4 0 obj << /Length 51 >> stream
BT /F1 24 Tf 72 690 Td (Carmine test page) Tj ET
endstream endobj
5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
trailer << /Root 1 0 R >>
%%EOF";

fn harness() -> Harness<'static, PdfCraftApp> {
    harness_at_width(1440.0)
}

fn harness_at_width(width: f32) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(width, 900.0)).build_eframe(|_cc| {
        let mut app = PdfCraftApp::new();
        app.open_bytes("ribbon.pdf", None, PAGE.to_vec()).expect("test document opens");
        app
    });
    h.run_steps(6);
    h
}

fn labeled<'a>(h: &'a Harness<'static, PdfCraftApp>, label: &'a str) -> Vec<egui_kittest::Node<'a>> {
    h.query_all_by_label(label).collect()
}

fn topmost<'a>(nodes: &'a [egui_kittest::Node<'a>]) -> &'a egui_kittest::Node<'a> {
    nodes.iter().min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).expect("at least one node")
}

fn bottommost<'a>(nodes: &'a [egui_kittest::Node<'a>]) -> &'a egui_kittest::Node<'a> {
    nodes.iter().max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).expect("at least one node")
}

#[test]
fn file_save_group_is_visible_at_1200_pixels() {
    let mut h = harness_at_width(1200.0);
    h.get_by_label("File").click();
    h.run_steps(2);
    let save_as = h.get_by_label("Save As");
    let rect = save_as.rect();
    assert!(rect.width() > 0.0 && rect.left() >= 0.0 && rect.right() <= 1200.0, "Save As is within the ribbon: {rect:?}");
    assert!(!save_as.accesskit_node().is_disabled(), "Save As is an enabled action");
}

#[test]
fn ribbon_tabs_are_centered_and_level_with_menu() {
    for width in [820.0, 1200.0, 1440.0, 2048.0] {
        let h = harness_at_width(width);
        let file = topmost(&labeled(&h, "File")).rect();
        let tools = topmost(&labeled(&h, "Tools")).rect();
        let menu = h.get_by_label("Menu").rect();
        let tabs_center = (file.left() + tools.right()) / 2.0;
        if width > 820.0 {
            assert!((tabs_center - width / 2.0).abs() <= 3.0, "tabs are off center at {width}: {tabs_center}");
        }
        assert!((file.center().y - menu.center().y).abs() <= 3.0, "tabs and Menu are not level at {width}");
        assert!(file.left() >= menu.right() + 8.0, "File overlaps Menu at {width}");
        assert!(tools.right() <= width, "Tools is clipped at {width}: {tools:?}");
    }
}

#[test]
fn ribbon_group_captions_are_centered_under_their_buttons() {
    for width in [1200.0, 2048.0] {
        let mut h = harness_at_width(width);
        topmost(&labeled(&h, "File")).click();
        h.run_steps(2);
        let open = bottommost(&labeled(&h, "Open")).rect();
        let close = bottommost(&labeled(&h, "Close")).rect();
        let file = bottommost(&labeled(&h, "File")).rect();
        let file_buttons_center = (open.left() + close.right()) / 2.0;
        assert!((file.center().x - file_buttons_center).abs() <= 2.0, "File caption is off center at {width}");

        let print = bottommost(&labeled(&h, "Print")).rect();
        let properties = bottommost(&labeled(&h, "Properties")).rect();
        let output = bottommost(&labeled(&h, "Output")).rect();
        let output_buttons_center = (print.left() + properties.right()) / 2.0;
        assert!((output.center().x - output_buttons_center).abs() <= 2.0, "Output caption is off center at {width}");
    }
}

#[test]
fn all_ribbon_tabs_can_be_selected_at_desktop_width() {
    let mut h = harness();
    assert_eq!(h.state().ribbon_tab, pdfcraft_ui_egui::ribbon::DEFAULT_TAB, "a window opens on Annotate");
    for (index, label) in pdfcraft_ui_egui::ribbon::TABS.into_iter().enumerate() {
        let rect = {
            let nodes = labeled(&h, label);
            assert!(!nodes.is_empty(), "{label} tab is present");
            let tab = topmost(&nodes);
            let rect = tab.rect();
            tab.click();
            rect
        };
        assert!(rect.left() >= 0.0 && rect.right() <= 1440.0, "{label} tab is visible: {rect:?}");
        h.run_steps(2);
        assert_eq!(h.state().ribbon_tab, index, "{label} tab selects its tools");
    }
}

#[test]
fn ribbon_exposes_document_workflows() {
    let mut h = harness();
    assert!(h.state().active.is_some());
    {
        topmost(&labeled(&h, "File")).click();
    }
    h.run_steps(2);
    assert!(labeled(&h, "Open").len() >= 2, "Open is in the window bar and on the File ribbon");
    h.get_by_label("Save As");
    {
        topmost(&labeled(&h, "Fill & Sign")).click();
    }
    h.run_steps(2);
    h.get_by_label("Signature");
    h.get_by_label("Check");
    {
        topmost(&labeled(&h, "Pages")).click();
    }
    h.run_steps(2);
    h.get_by_label("Organize");
    h.get_by_label("Rotate");
}

#[test]
fn about_credits_the_shipped_pdf_stack() {
    let mut h = harness();
    h.state_mut().dialog = Some(Dialog::About);
    h.run_steps(2);
    for name in ["PdfCraft", "egui / eframe", "hayro", "lopdf", "ocrs", "RTen"] {
        h.get_by_label(name);
    }
}

#[test]
fn saved_image_signature_opens_picker_and_transparency_settings() {
    let mut pixels = image::RgbaImage::from_pixel(24, 12, image::Rgba([255, 255, 255, 255]));
    for x in 7..17 {
        pixels.put_pixel(x, 6, image::Rgba([12, 18, 24, 255]));
    }
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let saved = pdfcraft_engine::SignatureImage::from_bytes(&png.into_inner()).unwrap();
    let mut h = harness();
    h.state_mut().signature = Some(SavedSig::Image(saved));
    topmost(&labeled(&h, "Fill & Sign")).click();
    h.run_steps(2);
    topmost(&labeled(&h, "Signature")).click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::SignaturePicker(false)));
    assert_eq!(h.state().quick_tool, QuickTool::Select);
    h.get_by_label("Signature settings").click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::Signature));
    assert!(h.state().signature_draft.image_mode);
    h.run_steps(6);
    h.get_by_label("Make transparent");
    // The modal has a fixed height, so this row stays at the same screen position.
    let center = egui::pos2(520.0, 475.0);
    h.hover_at(center);
    h.run_steps(1);
    h.drag_at(center);
    h.run_steps(1);
    h.drop_at(center);
    h.run_steps(2);
    if let Ok(path) = std::env::var("CARMINE_SIGNATURE_SHOT") {
        h.render().unwrap().save(path).unwrap();
    }
    assert!(h.state().signature_draft.image_options.remove_background, "the checkbox changes the draft setting");
    assert_eq!(h.state().signature_draft.image.as_ref().unwrap().rgba()[3], 0, "the white paper pixel has no alpha");
    h.get_by_label("Apply").click();
    h.run_steps(8);
    assert_eq!(h.state().dialog, Some(Dialog::SignaturePicker(false)));
    let picker_pixels = h.render().unwrap();
    let dark_tile = picker_pixels.get_pixel(468, 350).0;
    let light_tile = picker_pixels.get_pixel(480, 350).0;
    assert_ne!(dark_tile[..3], light_tile[..3], "the saved image preview shows transparency on a checkerboard");
    if let Ok(path) = std::env::var("CARMINE_PICKER_SHOT") {
        h.render().unwrap().save(path).unwrap();
    }
    let place = h.get_by_label("Place");
    let place_rect = place.rect();
    place.click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, None, "Place did not close the picker at {place_rect:?}");
    assert_eq!(h.state().quick_tool, QuickTool::Fill(FillTool::Signature));
    topmost(&labeled(&h, "Signature")).click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::SignaturePicker(false)), "the ribbon always reopens the picker");
}

#[test]
fn picker_selects_among_multiple_saved_signatures() {
    let mut h = harness();
    for name in ["Ada Lovelace", "Grace Hopper"] {
        h.state_mut().signature_draft = SigDraft::new(false, name);
        h.state_mut().dialog = Some(Dialog::Signature);
        h.run_steps(2);
        h.get_by_label("Apply").click();
        h.run_steps(2);
    }
    assert_eq!(h.state().signature, Some(SavedSig::Typed("Grace Hopper".into())));
    topmost(&labeled(&h, "Fill & Sign")).click();
    h.run_steps(2);
    topmost(&labeled(&h, "Signature")).click();
    h.run_steps(2);
    assert_eq!(h.state().dialog, Some(Dialog::SignaturePicker(false)));
    assert_eq!(labeled(&h, "Place").len(), 2);
    topmost(&labeled(&h, "Place")).click();
    h.run_steps(2);
    assert_eq!(h.state().signature, Some(SavedSig::Typed("Ada Lovelace".into())));
    assert_eq!(h.state().quick_tool, QuickTool::Fill(FillTool::Signature));
}

#[test]
fn image_settings_can_restore_original_pixels_after_restart() {
    let mut pixels = image::RgbaImage::from_pixel(24, 12, image::Rgba([255, 255, 255, 255]));
    for x in 7..17 {
        pixels.put_pixel(x, 6, image::Rgba([12, 18, 24, 255]));
    }
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let source = pdfcraft_engine::SignatureImage::from_bytes(&png.into_inner()).unwrap();

    let mut h = harness();
    h.state_mut().dialog = Some(Dialog::Signature);
    h.state_mut().signature_draft.image_mode = true;
    h.state_mut().signature_draft.source_image = Some(source);
    h.state_mut().signature_draft.image_options.remove_background = true;
    h.state_mut().signature_draft.refresh_image();
    h.run_steps(3);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let Some(SavedSig::Image(cleaned)) = h.state().signature.as_ref() else { panic!("image signature was not saved") };
    assert_eq!(cleaned.rgba()[3], 0, "the saved image has transparent paper");

    let settings = h.state().persist();
    let mut after_restart = harness();
    after_restart.state_mut().restore(&settings);
    topmost(&labeled(&after_restart, "Fill & Sign")).click();
    after_restart.run_steps(2);
    topmost(&labeled(&after_restart, "Signature")).click();
    after_restart.run_steps(2);
    after_restart.get_by_label("Signature settings").click();
    after_restart.run_steps(2);
    let draft = &after_restart.state().signature_draft;
    assert!(draft.return_to_picker, "saved image settings return to the picker");
    assert!(draft.image_options.remove_background, "the cleanup setting survives restart");
    assert_eq!(draft.source_image.as_ref().unwrap().rgba()[3], 255, "the original white pixel survives restart");
    assert_eq!(draft.image.as_ref().unwrap().rgba()[3], 0, "the cleaned preview survives restart");

    after_restart.state_mut().signature_draft.image_options.remove_background = false;
    after_restart.state_mut().signature_draft.refresh_image();
    assert_eq!(after_restart.state().signature_draft.image.as_ref().unwrap().rgba()[3], 255, "the cleanup setting is reversible");
    after_restart.run_steps(2);
    after_restart.get_by_label("Cancel").click();
    after_restart.run_steps(2);
    assert_eq!(after_restart.state().dialog, Some(Dialog::SignaturePicker(false)));
    let Some(SavedSig::Image(still_cleaned)) = after_restart.state().signature.as_ref() else { panic!("cancel removed the saved image") };
    assert_eq!(still_cleaned.rgba()[3], 0, "Cancel keeps the saved signature unchanged");
}

#[test]
fn dirty_document_marks_the_window_title() {
    let mut h = harness();
    let id = h.state().active_ids().expect("open document").1;
    assert_eq!(h.state().window_title, "ribbon.pdf · Carmine");
    h.state_mut().apply_edit(pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees: 90 });
    h.run_steps(2);
    assert!(h.state().session.get(id).expect("document").dirty);
    assert_eq!(h.state().window_title, "• ribbon.pdf · Carmine");
}

#[test]
fn render_open_document_for_visual_review() {
    let Ok(path) = std::env::var("CARMINE_SHOT") else { return };
    let mut h = harness();
    for _ in 0..60 {
        h.run_steps(2);
        if !h.state().render_pending() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.render().expect("ribbon renders").save(path).expect("screenshot saves");
}
