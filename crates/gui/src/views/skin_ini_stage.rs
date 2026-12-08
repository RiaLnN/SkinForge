use eframe::egui::{self, vec2, FontId, Margin, Rounding};

use crate::state::{default_combo_colours, AppState};
use crate::theme;

pub fn render_skin_ini_stage(ui: &mut egui::Ui, state: &mut AppState) {
    ui.vertical(|ui| {
        // Scene header
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("skin.ini")
                    .size(15.0)
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::secondary_button(ui, "Reset palette").clicked() {
                    state.combo_colours = default_combo_colours();
                    state.active_combo_index = 0;
                }
            });
        });

        ui.add_space(12.0);

        egui::ScrollArea::vertical()
            .id_salt("skin_ini_stage_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);

                // Row 1: Combo colours + Slider & menu colours
                ui.columns(2, |cols| {
                    render_combo_colours_card(&mut cols[0], state);
                    render_extended_colours_card(&mut cols[1], state);
                });

                ui.add_space(4.0);

                // Row 2: [General] behaviour + [Fonts] & metadata
                ui.columns(2, |cols| {
                    render_general_behaviour_card(&mut cols[0], state);
                    render_fonts_and_timing_card(&mut cols[1], state);
                });
            });
    });
}

fn ini_card(
    ui: &mut egui::Ui,
    title: &str,
    section_tag: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::none()
        .fill(theme::BG_CARD)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(14.0)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(section_tag)
                            .font(FontId::monospace(12.0))
                            .color(theme::TEXT_MUTED),
                    );
                });
            });
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            add_contents(ui);
        });
}

/// Fixed 36px row frame (`24px` inner height + `12px` vertical padding) — never expands to viewport height.
fn ini_row_frame(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(theme::BG_APP)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(12.0, 6.0))
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                add_contents,
            );
        });
}

fn render_combo_colours_card(ui: &mut egui::Ui, state: &mut AppState) {
    ini_card(ui, "Combo colours", "[Colours]", |ui| {
        let mut to_remove = None;
        let count = state.combo_colours.len();

        for (i, rgb) in state.combo_colours.iter_mut().enumerate() {
            let mut srgb = [rgb.0, rgb.1, rgb.2];
            ini_row_frame(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Combo {}", i + 1))
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(8.0);
                if ui.color_edit_button_srgb(&mut srgb).changed() {
                    *rgb = (srgb[0], srgb[1], srgb[2]);
                }
                ui.label(
                    egui::RichText::new(format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2))
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_PRIMARY),
                );
                if count > 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(egui_phosphor::regular::TRASH)
                                        .size(13.0)
                                        .color(theme::TEXT_MUTED),
                                )
                                .frame(false)
                                .min_size(vec2(24.0, 24.0)),
                            )
                            .on_hover_text("Remove colour")
                            .clicked()
                        {
                            to_remove = Some(i);
                        }
                    });
                }
            });
        }

        if let Some(idx) = to_remove {
            state.combo_colours.remove(idx);
            state.active_combo_index = 0;
        }

        if state.combo_colours.len() < 8 {
            ui.add_space(4.0);
            if theme::secondary_button(ui, "Add combo colour").clicked() {
                state.combo_colours.push((237, 237, 237));
            }
        }
    });
}

fn render_extended_colours_card(ui: &mut egui::Ui, state: &mut AppState) {
    ini_card(ui, "Slider & menu colours", "[Colours]", |ui| {
        render_color_override_row(
            ui,
            "Slider track override",
            state.extended_ini.slider_track_override(),
            (24, 24, 27),
            |v| state.extended_ini.set_slider_track_override(v),
        );
        render_color_override_row(
            ui,
            "Slider border",
            state.extended_ini.slider_border(),
            (255, 255, 255),
            |v| state.extended_ini.set_slider_border(v),
        );
        render_color_override_row(
            ui,
            "Slider ball",
            state.extended_ini.slider_ball(),
            (255, 255, 255),
            |v| state.extended_ini.set_slider_ball(v),
        );
        render_color_override_row(
            ui,
            "Menu glow",
            state.extended_ini.menu_glow(),
            (0, 78, 155),
            |v| state.extended_ini.set_menu_glow(v),
        );
        render_color_override_row(
            ui,
            "Spinner approach",
            state.extended_ini.spinner_approach_circle(),
            (77, 139, 217),
            |v| state.extended_ini.set_spinner_approach_circle(v),
        );
        render_color_override_row(
            ui,
            "Active song text",
            state.extended_ini.song_select_active_text(),
            (255, 255, 255),
            |v| state.extended_ini.set_song_select_active_text(v),
        );
        render_color_override_row(
            ui,
            "Inactive song text",
            state.extended_ini.song_select_inactive_text(),
            (161, 161, 166),
            |v| state.extended_ini.set_song_select_inactive_text(v),
        );
    });
}

fn render_color_override_row(
    ui: &mut egui::Ui,
    label: &str,
    current: Option<(u8, u8, u8)>,
    default_color: (u8, u8, u8),
    mut on_change: impl FnMut(Option<(u8, u8, u8)>),
) {
    ini_row_frame(ui, |ui| {
        let mut enabled = current.is_some();
        if ui
            .checkbox(
                &mut enabled,
                egui::RichText::new(label)
                    .size(12.0)
                    .color(theme::TEXT_PRIMARY),
            )
            .changed()
        {
            on_change(if enabled { Some(default_color) } else { None });
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(rgb) = current {
                ui.label(
                    egui::RichText::new(format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2))
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_SECONDARY),
                );
                let mut srgb = [rgb.0, rgb.1, rgb.2];
                if ui.color_edit_button_srgb(&mut srgb).changed() {
                    on_change(Some((srgb[0], srgb[1], srgb[2])));
                }
            } else {
                ui.label(
                    egui::RichText::new("Default")
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );
            }
        });
    });
}

fn render_general_behaviour_card(ui: &mut egui::Ui, state: &mut AppState) {
    ini_card(ui, "Cursor & gameplay behaviour", "[General]", |ui| {
        render_bool_row(
            ui,
            "Rotate cursor with movement",
            state.extended_ini.cursor_rotate().unwrap_or(true),
            |v| state.extended_ini.set_cursor_rotate(Some(v)),
        );
        render_bool_row(
            ui,
            "Expand cursor on click",
            state.extended_ini.cursor_expand().unwrap_or(true),
            |v| state.extended_ini.set_cursor_expand(Some(v)),
        );
        render_bool_row(
            ui,
            "Rotate cursor trail",
            state.extended_ini.cursor_trail_rotate().unwrap_or(true),
            |v| state.extended_ini.set_cursor_trail_rotate(Some(v)),
        );
        render_bool_row(
            ui,
            "Center cursor origin",
            state.extended_ini.cursor_center().unwrap_or(true),
            |v| state.extended_ini.set_cursor_center(Some(v)),
        );
        render_bool_row(
            ui,
            "Draw overlay above combo number",
            state
                .extended_ini
                .hit_circle_overlay_above_number()
                .unwrap_or(true),
            |v| {
                state
                    .extended_ini
                    .set_hit_circle_overlay_above_number(Some(v))
            },
        );
        render_bool_row(
            ui,
            "Tint slider ball with combo colour",
            state.extended_ini.allow_slider_ball_tint().unwrap_or(false),
            |v| state.extended_ini.set_allow_slider_ball_tint(Some(v)),
        );
        render_bool_row(
            ui,
            "Layer normal hitsounds",
            state.extended_ini.layered_hit_sounds().unwrap_or(true),
            |v| state.extended_ini.set_layered_hit_sounds(Some(v)),
        );
    });
}

fn render_bool_row(ui: &mut egui::Ui, label: &str, mut value: bool, on_change: impl FnOnce(bool)) {
    ini_row_frame(ui, |ui| {
        ui.label(
            egui::RichText::new(label)
                .size(12.0)
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.checkbox(&mut value, "").changed() {
                on_change(value);
            }
        });
    });
}

fn render_fonts_and_timing_card(ui: &mut egui::Ui, state: &mut AppState) {
    ini_card(ui, "Timing, fonts & author", "[Fonts]", |ui| {
        ini_row_frame(ui, |ui| {
            ui.label(
                egui::RichText::new("Skin author")
                    .size(12.0)
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_sized(
                    [140.0, 22.0],
                    egui::TextEdit::singleline(&mut state.new_skin_creator)
                        .hint_text("Author")
                        .margin(Margin::symmetric(8.0, 2.0)),
                );
            });
        });

        render_number_row(
            ui,
            "Animation framerate",
            state.extended_ini.animation_framerate().unwrap_or(-1),
            -1..=240,
            "fps",
            |v| {
                state
                    .extended_ini
                    .set_animation_framerate(if v == -1 { None } else { Some(v) })
            },
        );
        render_number_row(
            ui,
            "Hit circle overlap",
            state.extended_ini.hit_circle_overlap().unwrap_or(-2),
            -20..=50,
            "px",
            |v| state.extended_ini.set_hit_circle_overlap(Some(v)),
        );
        render_number_row(
            ui,
            "Score overlap",
            state.extended_ini.score_overlap().unwrap_or(0),
            -20..=50,
            "px",
            |v| state.extended_ini.set_score_overlap(Some(v)),
        );
        render_number_row(
            ui,
            "Combo overlap",
            state.extended_ini.combo_overlap().unwrap_or(0),
            -20..=50,
            "px",
            |v| state.extended_ini.set_combo_overlap(Some(v)),
        );
    });
}

fn render_number_row(
    ui: &mut egui::Ui,
    label: &str,
    mut value: i32,
    range: std::ops::RangeInclusive<i32>,
    unit: &str,
    on_change: impl FnOnce(i32),
) {
    ini_row_frame(ui, |ui| {
        ui.label(
            egui::RichText::new(label)
                .size(12.0)
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(unit)
                    .font(FontId::monospace(12.0))
                    .color(theme::TEXT_MUTED),
            );
            if ui
                .add(egui::DragValue::new(&mut value).range(range))
                .changed()
            {
                on_change(value);
            }
        });
    });
}
