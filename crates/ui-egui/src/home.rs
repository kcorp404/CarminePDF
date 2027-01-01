//! Local file entry when no document is open.

use egui::{Align2, CornerRadius, Rect, Sense, vec2};

use crate::theme::{self, Tokens};
use crate::{PdfCraftApp, icons, panels::human_size};

pub fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::NONE.inner_margin(egui::Margin { left: 38, right: 38, top: 32, bottom: 28 }).show(ui, |ui| {
            ui.label(egui::RichText::new("Carmine").font(theme::semibold(25.0)).color(t.text));
            ui.label(egui::RichText::new(tl!("Offline PDF fill and sign.")).font(theme::regular(13.0)).color(t.text_muted));
            ui.add_space(20.0);
            let open = ui.add(egui::Button::new(egui::RichText::new(tl!("Open PDF")).color(egui::Color32::WHITE)).fill(t.accent));
            if open.clicked() {
                app.open_dialog();
            }
            ui.add_space(30.0);
            ui.separator();
            ui.add_space(14.0);
            ui.label(egui::RichText::new(tl!("Recent files")).font(theme::semibold(16.0)).color(t.text));
            ui.add_space(8.0);
            if app.recent.is_empty() {
                ui.label(egui::RichText::new(tl!("No recent files")).color(t.text_muted));
            }
            let mut open_recent = None;
            for file in &app.recent {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &file.name));
                if response.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(4), t.hover);
                }
                icons::paint(ui, Rect::from_min_size(rect.min + vec2(10.0, 13.0), vec2(22.0, 22.0)), "file-text", 20.0, t.accent);
                ui.painter().text(rect.min + vec2(43.0, 17.0), Align2::LEFT_CENTER, crate::bidi::visual(&file.name), theme::medium(13.0), t.text);
                ui.painter().text(
                    rect.min + vec2(43.0, 35.0),
                    Align2::LEFT_CENTER,
                    crate::bidi::visual(&file.path),
                    theme::regular(11.0),
                    t.text_faint,
                );
                ui.painter().text(
                    rect.right_center() - vec2(10.0, 0.0),
                    Align2::RIGHT_CENTER,
                    format!("{} pages · {}", file.pages, human_size(file.size)),
                    theme::regular(11.0),
                    t.text_muted,
                );
                if response.clicked() {
                    open_recent = Some(file.path.clone());
                }
            }
            if let Some(path) = open_recent {
                app.open_recent(&path);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                ui.add_space(22.0);
                crate::folders_ui::section(app, ui);
            }
        });
    });
}
