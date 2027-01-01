//! Local first-run setup and the same settings available later from Preferences.

use egui::{RichText, Stroke, vec2};

use crate::{
    PdfCraftApp, canvas,
    theme::{self, Accent, ThemePreference, Tokens},
    widgets,
};

const APP_ICON: &[u8] = include_bytes!("../../../assets/app-icon/carmine-256.png");
const K_CORP_LOGO: &[u8] = include_bytes!("../../../assets/brand/k-corp.png");

fn embedded_texture(ctx: &egui::Context, name: &'static str, bytes: &'static [u8]) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("carmine-embedded", name));
    if let Some(handle) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(handle);
    }
    let pixels = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    let handle = ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()), Default::default());
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    Some(handle)
}

pub(crate) fn brand_mark(ui: &mut egui::Ui, size: f32) {
    if let Some(texture) = embedded_texture(ui.ctx(), "k-corp", K_CORP_LOGO) {
        ui.add(egui::Image::new(&texture).fit_to_exact_size(vec2(size, size)).alt_text("K-Corp logo"));
    }
}

fn appearance(ui: &mut egui::Ui, app: &mut PdfCraftApp, t: &Tokens) {
    ui.label(RichText::new(tl!("Appearance")).font(theme::semibold(16.0)));
    ui.add_space(8.0);
    ui.label(tl!("Theme"));
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            (ThemePreference::System, tl!("System")),
            (ThemePreference::Light, tl!("Light")),
            (ThemePreference::Dark, tl!("Matte")),
            (ThemePreference::Sepia, tl!("Sepia")),
            (ThemePreference::Oled, tl!("OLED")),
        ] {
            if ui.selectable_label(app.theme_preference == value, label).clicked() {
                app.set_theme_preference(value);
            }
        }
    });
    ui.add_space(12.0);
    ui.label(tl!("Accent color"));
    ui.horizontal_wrapped(|ui| {
        for (accent, label) in Accent::OPTIONS {
            let label = tl!(label);
            let selected = app.accent == accent;
            let (rect, response) = ui.allocate_exact_size(vec2(110.0, 36.0), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label));
            ui.painter().rect_filled(rect, 4.0, if selected { t.accent_soft } else { t.field });
            ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, if selected { t.accent } else { t.border }), egui::StrokeKind::Inside);
            ui.painter().circle_filled(rect.left_center() + vec2(14.0, 0.0), 7.0, accent.color());
            ui.painter().text(rect.left_center() + vec2(27.0, 0.0), egui::Align2::LEFT_CENTER, label, theme::regular(11.0), t.text);
            if response.clicked() {
                app.set_accent(accent);
            }
            response.on_hover_text(label);
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(tl!("The accent changes controls. PDF pages keep their original colors.")).small().color(t.text_muted));
}

fn documents(ui: &mut egui::Ui, app: &mut PdfCraftApp, t: &Tokens) {
    ui.label(RichText::new(tl!("Documents & view")).font(theme::semibold(16.0)));
    ui.add_space(8.0);
    ui.label(tl!("Starting workspace"));
    ui.horizontal_wrapped(|ui| {
        for (mode, label) in [
            (crate::Mode::AllTools, tl!("All tools")),
            (crate::Mode::Read, tl!("Read")),
            (crate::Mode::Edit, tl!("Edit")),
            (crate::Mode::Convert, tl!("Convert")),
            (crate::Mode::Sign, tl!("Sign")),
        ] {
            ui.radio_value(&mut app.default_mode, mode, label);
        }
    });
    ui.add_space(8.0);
    ui.label(tl!("Page layout"));
    ui.horizontal_wrapped(|ui| {
        for layout in canvas::PageLayout::ORDER {
            ui.radio_value(&mut app.view_defaults.layout, layout, tl!(layout.label()));
        }
    });
    ui.add_space(8.0);
    ui.label(tl!("Starting zoom"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut app.view_defaults.fit, canvas::Fit::Width, tl!("Fit width"));
        ui.radio_value(&mut app.view_defaults.fit, canvas::Fit::Page, tl!("Fit page"));
        ui.radio_value(&mut app.view_defaults.fit, canvas::Fit::None, tl!("Custom"));
        let mut percent = app.view_defaults.zoom * 100.0;
        if ui.add(egui::DragValue::new(&mut percent).range(8.0..=6400.0).suffix("%")).changed() {
            app.view_defaults.fit = canvas::Fit::None;
            app.view_defaults.zoom = percent / 100.0;
        }
    });
    ui.add_space(8.0);
    ui.checkbox(&mut app.view_defaults.highlight_fields, tl!("Highlight fillable fields"));
    ui.label(RichText::new(tl!("These defaults apply to newly opened PDFs.")).small().color(t.text_muted));
}

/// The interface language: Auto (the system's) or one of the bundled catalogs. A change applies
/// at once, so the rest of the wizard or Settings is already shown in the chosen language.
fn language_picker(ui: &mut egui::Ui, app: &mut PdfCraftApp) {
    let label = ui.label(tl!("Interface language"));
    let auto = tl!("Auto");
    let selected = crate::i18n::Lang::from_code(&app.language).map_or(auto, crate::i18n::Lang::name);
    let before = app.language.clone();
    egui::ComboBox::from_id_salt("settings-language")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut app.language, crate::i18n::AUTO.to_string(), auto);
            for language in crate::i18n::Lang::all() {
                ui.selectable_value(&mut app.language, language.code().to_string(), language.name());
            }
        })
        .response
        .labelled_by(label.id);
    if app.language != before {
        crate::i18n::set_current(crate::i18n::Lang::from_pref(&app.language));
    }
}

fn language_and_identity(ui: &mut egui::Ui, app: &mut PdfCraftApp) {
    ui.label(RichText::new(tl!("Language & identity")).font(theme::semibold(16.0)));
    ui.add_space(8.0);
    language_picker(ui, app);
    ui.add_space(8.0);
    let name_label = ui.label(tl!("Name on new comments"));
    ui.add(egui::TextEdit::singleline(&mut app.comment_prefs.author).desired_width(250.0).char_limit(crate::MAX_AUTHOR_CHARS))
        .labelled_by(name_label.id);
}

fn privacy(ui: &mut egui::Ui, t: &Tokens) {
    ui.label(RichText::new(tl!("Privacy & files")).font(theme::semibold(16.0)));
    ui.add_space(8.0);
    for line in [
        tl!("Documents stay on this device."),
        tl!("No account, sync, telemetry, or update check."),
        tl!("PDF scripts and external links are disabled."),
        tl!("Settings and saved signatures are stored locally."),
    ] {
        ui.label(RichText::new(line).color(t.text_muted));
        ui.add_space(5.0);
    }
}

pub(crate) fn preferences_body(ui: &mut egui::Ui, app: &mut PdfCraftApp, t: &Tokens) -> bool {
    ui.set_width(700.0);
    ui.label(RichText::new(tl!("Settings")).font(theme::semibold(20.0)));
    ui.add_space(10.0);
    const GAP: f32 = 12.0;
    let mut sidebar_right = 0.0;
    // No `ui.separator()` here: in a horizontal row it takes all the height the modal offers,
    // and the modal offers last frame's height, so the dialog grew every frame off the screen.
    let row = ui.horizontal_top(|ui| {
        sidebar_right = ui
            .vertical(|ui| {
                ui.set_width(150.0);
                for (index, label) in [tl!("Appearance"), tl!("Documents"), tl!("Language"), tl!("Privacy")].into_iter().enumerate() {
                    if ui.selectable_label(app.preferences_section == index as u8, label).clicked() {
                        app.preferences_section = index as u8;
                    }
                }
            })
            .response
            .rect
            .right();
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_min_width(510.0);
            match app.preferences_section {
                0 => appearance(ui, app, t),
                1 => documents(ui, app, t),
                2 => language_and_identity(ui, app),
                _ => privacy(ui, t),
            }
        });
    });
    let x = sidebar_right + ui.spacing().item_spacing.x + GAP / 2.0;
    ui.painter().vline(x, row.response.rect.y_range(), Stroke::new(1.0, t.divider));
    ui.add_space(14.0);
    widgets::pill_button(ui, tl!("Done"), true).clicked()
}

pub(crate) fn setup_body(ui: &mut egui::Ui, app: &mut PdfCraftApp, t: &Tokens) -> bool {
    ui.set_width(640.0);
    let step = app.setup_step.min(2);
    let progress = ui.ctx().animate_value_with_time(egui::Id::new("carmine-setup-progress"), f32::from(step + 1) / 3.0, 0.12);
    let alpha = ui.ctx().animate_bool_with_time(egui::Id::new(("carmine-setup-title", step)), true, 0.12);
    ui.horizontal(|ui| {
        if let Some(texture) = embedded_texture(ui.ctx(), "carmine-icon", APP_ICON) {
            ui.add(egui::Image::new(&texture).fit_to_exact_size(vec2(52.0, 52.0)).alt_text("Carmine icon"));
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(tl!("Set up Carmine")).font(theme::semibold(22.0)).color(t.text.gamma_multiply(alpha)));
            let count = (step + 1).to_string();
            ui.label(RichText::new(crate::i18n::fmt(tl!("Step {n} of 3"), &[("n", &count)])).color(t.text_muted));
        });
    });
    ui.add_space(9.0);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
    ui.painter().rect_filled(bar, 1.0, t.divider);
    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, vec2(bar.width() * progress, 3.0)), 1.0, t.accent);
    ui.add_space(18.0);
    match step {
        0 => {
            // The language comes first: choosing it switches the rest of the wizard at once.
            language_picker(ui, app);
            ui.add_space(14.0);
            appearance(ui, app, t);
        }
        1 => documents(ui, app, t),
        _ => {
            ui.label(RichText::new(tl!("Agreement")).font(theme::semibold(16.0)));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                brand_mark(ui, 94.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(tl!("Developed & Licensed by K-Corp")).strong());
                    ui.label(tl!("Carmine is an offline desktop PDF app."));
                    ui.label(
                        RichText::new(tl!("The code includes MIT or Apache-2.0 components. Full notices are in the package licenses folder."))
                            .small()
                            .color(t.text_muted),
                    );
                });
            });
            ui.add_space(9.0);
            ui.checkbox(&mut app.setup_agreed, tl!("I understand the license and local-only operation"));
        }
    }
    ui.add_space(22.0);
    let mut finish = false;
    ui.horizontal(|ui| {
        if widgets::pill_button(ui, tl!("Skip setup"), false).clicked() {
            finish = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if step == 2 {
                if ui.add_enabled(app.setup_agreed, egui::Button::new(tl!("Finish"))).clicked() {
                    finish = true;
                }
            } else if widgets::pill_button(ui, tl!("Next"), true).clicked() {
                app.setup_step = step + 1;
            }
            if step > 0 && widgets::pill_button(ui, tl!("Back"), false).clicked() {
                app.setup_step = step - 1;
            }
        });
    });
    if finish {
        app.setup_complete = true;
    }
    finish
}
