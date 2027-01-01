//! Carmine 3.0 toolbar: a clean PDF Expert-style mode ribbon with consolidated tabs.
//! Each mode shows its tools in a flat toolbar below the tab strip.

use egui::{Align2, Rect, Sense, Stroke, vec2};
use pdfcraft_engine::commands;

use crate::{
    PdfCraftApp, icons,
    theme::{self, Tokens},
};

type Action = (&'static str, &'static str, &'static str);

pub const TABS: [&str; 10] = ["File", "Annotate", "Edit PDF", "Fill & Sign", "Insert", "Draw", "Measure", "Pages", "View", "Tools"];

/// The tab a window opens on: Annotate, the everyday work.
pub const DEFAULT_TAB: usize = 1;

const FILE: &[Action] = &[
    ("File", "Open", "file.open"),
    ("File", "Recent", "file.open_recent"),
    ("File", "Save", "file.save"),
    ("File", "Save As", "file.save_as"),
    ("File", "Revert", "file.revert"),
    ("File", "Close", "file.close"),
    ("Output", "Print", "print.dialog"),
    ("Output", "Properties", "file.properties"),
    ("Export", "To Word", "export.docx"),
    ("Export", "To PowerPoint", "export.pptx"),
    ("Export", "To Excel", "export.xlsx"),
    ("Export", "To image", "export.image"),
    ("Export", "To TXT", "export.text"),
    ("Export", "To HTML", "export.html"),
    ("Export", "To Markdown", "export.markdown"),
    ("Export", "To RTF", "export.rtf"),
    ("Export", "Extract images", "export.all_images"),
];

const VIEW: &[Action] = &[
    ("Zoom", "Fit width", "view.fit_width_scrolling"),
    ("Zoom", "Fit page", "view.fit_one_page"),
    ("Zoom", "Marquee", "view.marquee_zoom"),
    ("Layout", "Single", "view.layout.single"),
    ("Layout", "Continuous", "view.layout.continuous"),
    ("Layout", "Two pages", "view.layout.two_up"),
    ("Window", "Read", "view.read_mode"),
    ("Window", "Full screen", "view.full_screen"),
    ("Appearance", "Light", "view.theme.light"),
    ("Appearance", "Matte", "view.theme.dark"),
    ("Appearance", "Sepia", "view.theme.sepia"),
    ("Appearance", "OLED", "view.theme.oled"),
];

const ANNOTATE: &[Action] = &[
    ("Markup", "Highlight", "comment.highlight"),
    ("Markup", "Underline", "comment.underline"),
    ("Markup", "Strikeout", "comment.strikeout"),
    ("Markup", "Squiggle", "comment.squiggly"),
    ("Comments", "Note", "comment.note"),
    ("Comments", "Text box", "comment.freetext"),
    ("Stamps", "Stamp", "comment.stamp"),
    ("Review", "List", "comment.list"),
    ("Review", "Summary", "comment.summarize"),
    ("Review", "Flatten", "comment.flatten"),
];

const EDIT_PDF: &[Action] = &[
    ("Content", "Edit text", "edit.edit_text"),
    ("Content", "Add text", "edit.text"),
    ("Content", "Add image", "edit.image"),
    ("Content", "Links", "edit.link"),
    ("Content", "Snapshot", "edit.snapshot"),
    ("Redact", "Mark", "redact.mark"),
    ("Redact", "Apply", "redact.apply"),
    ("History", "Undo", "edit.undo"),
    ("History", "Redo", "edit.redo"),
    ("Layout", "Header", "edit.header_footer"),
    ("Layout", "Watermark", "edit.watermark"),
    ("Layout", "Background", "edit.background"),
];

const FILL_SIGN: &[Action] = &[
    ("Fill", "Text", "sign.fill.text"),
    ("Fill", "Check", "sign.fill.check"),
    ("Fill", "Cross", "sign.fill.cross"),
    ("Fill", "Date", "sign.fill.date"),
    ("Sign", "Signature", "sign.fill.signature"),
    ("Sign", "Initials", "sign.fill.initials"),
    ("Sign", "Digital", "sign.digital"),
    ("Forms", "Fields", "form.fields"),
    ("Forms", "Detect", "form.detect"),
    ("Forms", "Prepare", "form.prepare"),
    ("Forms", "Clear", "form.clear"),
    ("Forms", "Flatten", "form.flatten"),
];

const INSERT: &[Action] = &[
    ("Documents", "Blank PDF", "create.blank"),
    ("Documents", "From file", "create.file"),
    ("Documents", "Multiple", "create.multiple"),
    ("Images", "Images", "create.images"),
    ("Images", "Clipboard", "create.clipboard"),
    ("Pages", "Insert", "page.insert"),
    ("Pages", "Merge", "page.combine"),
    ("Forms", "Prepare", "form.prepare"),
];

const DRAW: &[Action] = &[
    ("Ink", "Pen", "comment.ink"),
    ("Ink", "Eraser", "comment.eraser"),
    ("Shapes", "Line", "comment.line"),
    ("Shapes", "Arrow", "comment.arrow"),
    ("Shapes", "Rectangle", "comment.square"),
    ("Shapes", "Ellipse", "comment.circle"),
    ("Shapes", "Polygon", "comment.polygon"),
];

const MEASURE: &[Action] = &[
    ("Measure", "Distance", "measure.distance"),
    ("Measure", "Perimeter", "measure.perimeter"),
    ("Measure", "Area", "measure.area"),
    ("Snap", "Snapshot", "edit.snapshot"),
];

const PAGES: &[Action] = &[
    ("Arrange", "Organize", "page.organize"),
    ("Arrange", "Rotate", "page.rotate"),
    ("Arrange", "Delete", "page.delete"),
    ("Arrange", "Duplicate", "page.duplicate"),
    ("Combine", "Extract", "page.extract"),
    ("Combine", "Split", "page.split"),
    ("Layout", "Crop", "page.crop"),
    ("Layout", "Page boxes", "page.boxes"),
    ("Layout", "Numbers", "page.number"),
    ("Layout", "Bates", "edit.bates"),
];

const TOOLS: &[Action] = &[
    ("OCR", "Recognize", "ocr.recognize"),
    ("OCR", "Batch OCR", "ocr.recognize_batch"),
    ("Optimize", "Compress", "optimize.reduce"),
    ("Optimize", "Advanced", "optimize.advanced"),
    ("Optimize", "PDF/A", "standards.pdfa"),
    ("Protect", "Password", "protect.password"),
    ("Protect", "Remove", "protect.remove"),
    ("Protect", "Security", "protect.properties"),
    ("Privacy", "Redact", "redact.mark"),
    ("Privacy", "Sanitize", "redact.sanitize"),
    ("Privacy", "Hidden data", "protect.remove_hidden"),
    ("Find", "Search", "edit.find"),
    ("Find", "Advanced search", "edit.advanced_search"),
    ("Find", "Commands", "view.palette"),
    ("Review", "Accessibility", "a11y.check"),
    ("Signatures", "Validate", "sign.validate"),
    ("Signatures", "Panel", "sign.panel"),
];

fn actions(tab: usize) -> &'static [Action] {
    match tab {
        0 => FILE,
        1 => ANNOTATE,
        2 => EDIT_PDF,
        3 => FILL_SIGN,
        4 => INSERT,
        5 => DRAW,
        6 => MEASURE,
        7 => PAGES,
        8 => VIEW,
        _ => TOOLS,
    }
}

#[cfg(test)]
mod tests {
    use super::{TABS, actions};

    #[test]
    fn every_ribbon_button_has_a_command() {
        for tab in 0..TABS.len() {
            for &(_, label, id) in actions(tab) {
                assert!(pdfcraft_engine::commands::command(id).is_some(), "{}: {label} ({id})", TABS[tab]);
            }
        }
    }

    /// Consolidating the ribbon must not drop a workflow: every action Carmine 2.0's ribbon had
    /// is still on some tab (3.0 first lost 24 of them, view controls and Revert among them).
    #[test]
    fn no_carmine_2_ribbon_action_is_lost() {
        const CARMINE_2: &[&str] = &[
            "a11y.check",
            "comment.arrow",
            "comment.circle",
            "comment.eraser",
            "comment.flatten",
            "comment.freetext",
            "comment.highlight",
            "comment.ink",
            "comment.line",
            "comment.list",
            "comment.note",
            "comment.polygon",
            "comment.square",
            "comment.squiggly",
            "comment.stamp",
            "comment.strikeout",
            "comment.summarize",
            "comment.underline",
            "create.blank",
            "create.clipboard",
            "create.file",
            "create.images",
            "create.multiple",
            "edit.advanced_search",
            "edit.background",
            "edit.bates",
            "edit.edit_text",
            "edit.find",
            "edit.header_footer",
            "edit.image",
            "edit.link",
            "edit.redo",
            "edit.snapshot",
            "edit.text",
            "edit.undo",
            "edit.watermark",
            "export.all_images",
            "export.docx",
            "export.html",
            "export.image",
            "export.rtf",
            "export.text",
            "file.close",
            "file.open",
            "file.open_recent",
            "file.properties",
            "file.revert",
            "file.save",
            "file.save_as",
            "form.clear",
            "form.detect",
            "form.fields",
            "form.flatten",
            "form.prepare",
            "ocr.recognize",
            "ocr.recognize_batch",
            "optimize.advanced",
            "optimize.reduce",
            "page.boxes",
            "page.combine",
            "page.crop",
            "page.delete",
            "page.duplicate",
            "page.extract",
            "page.insert",
            "page.number",
            "page.organize",
            "page.rotate",
            "page.split",
            "print.dialog",
            "protect.password",
            "protect.properties",
            "protect.remove",
            "protect.remove_hidden",
            "redact.apply",
            "redact.mark",
            "redact.sanitize",
            "sign.digital",
            "sign.fill.check",
            "sign.fill.cross",
            "sign.fill.date",
            "sign.fill.initials",
            "sign.fill.signature",
            "sign.fill.text",
            "sign.panel",
            "sign.validate",
            "standards.pdfa",
            "view.fit_one_page",
            "view.fit_width_scrolling",
            "view.full_screen",
            "view.layout.continuous",
            "view.layout.single",
            "view.layout.two_up",
            "view.marquee_zoom",
            "view.palette",
            "view.read_mode",
            "view.theme.dark",
            "view.theme.light",
            "view.theme.oled",
            "view.theme.sepia",
        ];
        let all: Vec<&str> = (0..TABS.len()).flat_map(|tab| actions(tab).iter().map(|a| a.2)).collect();
        let lost: Vec<&&str> = CARMINE_2.iter().filter(|id| !all.contains(id)).collect();
        assert!(lost.is_empty(), "missing from the ribbon: {lost:?}");
    }
}

pub(crate) fn tools(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let tab = app.ribbon_tab.min(TABS.len() - 1);
    egui::Panel::top("carmine_ribbon")
        .exact_size(79.0)
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(9, 3)).stroke(Stroke::new(1.0, t.divider)))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal().id_salt(("carmine_ribbon", tab)).auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let list = actions(tab);
                    let mut start = 0;
                    while start < list.len() {
                        let group = list[start].0;
                        let mut end = start + 1;
                        while end < list.len() && list[end].0 == group {
                            end += 1;
                        }
                        let visible: Vec<Action> = list[start..end].to_vec();
                        if visible.is_empty() {
                            start = end;
                            continue;
                        }
                        // Keep each group caption on the center of its buttons. Each button is
                        // 76 points wide with a 2-point gap between adjacent buttons.
                        let group_width = visible.len() as f32 * 76.0 + (visible.len() - 1) as f32 * 2.0;
                        ui.allocate_ui_with_layout(vec2(group_width, 69.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for &(_, label, id) in &visible {
                                    let label = tl!(label);
                                    let spec = commands::command(id);
                                    let enabled = spec.is_some_and(|s| app.command_enabled(s));
                                    let icon = spec.map_or("circle-help", |s| s.icon);
                                    let (rect, response) = ui.allocate_exact_size(vec2(76.0, 51.0), Sense::click());
                                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
                                    if enabled && response.hovered() {
                                        ui.painter().rect_filled(rect, t.radius, t.hover);
                                    }
                                    let tint = if enabled { t.icon } else { t.text_faint.gamma_multiply(0.58) };
                                    icons::paint(ui, Rect::from_center_size(rect.center_top() + vec2(0.0, 19.0), vec2(20.0, 20.0)), icon, 19.0, tint);
                                    ui.painter().text(
                                        rect.center_bottom() - vec2(0.0, 11.0),
                                        Align2::CENTER_CENTER,
                                        label,
                                        theme::medium(11.0),
                                        if enabled { t.text } else { tint },
                                    );
                                    if enabled && response.clicked() {
                                        if matches!(id, "sign.fill.signature" | "sign.fill.initials") {
                                            app.quick_tool = crate::QuickTool::Select;
                                            app.dialog = Some(crate::Dialog::SignaturePicker(id == "sign.fill.initials"));
                                        } else {
                                            app.execute(id);
                                        }
                                    }
                                    if !enabled {
                                        response.on_hover_text(if spec.is_some() { tl!("Unavailable for this document") } else { tl!("Not available yet") });
                                    }
                                }
                            });
                            ui.label(egui::RichText::new(tl!(group)).font(theme::regular(10.0)).color(t.text_faint));
                        });
                        ui.add_space(5.0);
                        ui.separator();
                        ui.add_space(5.0);
                        start = end;
                    }
                });
            });
        });
}
