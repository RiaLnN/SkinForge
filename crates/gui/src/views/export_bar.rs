use eframe::egui::{self, vec2, FontId, Margin};
use skinforge_core::categorize::ComponentSlot;
use skinforge_core::mixer::{LaunchTarget, SlotSource};

use crate::state::AppState;
use crate::theme;

/// Renders the 56px bottom export & status dock. Returns `true` when the user clicks `Export .osk`.
pub fn render_export_bar(ui: &mut egui::Ui, state: &mut AppState) -> bool {
    let mut export_clicked = false;

    let mut base_count = 0usize;
    let mut replaced_count = 0usize;
    let mut disabled_count = 0usize;
    for slot in ComponentSlot::all() {
        match state.slot_sources.get(slot).unwrap_or(&SlotSource::Base) {
            SlotSource::Base => base_count += 1,
            SlotSource::Donor(_) | SlotSource::CustomFile(_) => replaced_count += 1,
            SlotSource::None => disabled_count += 1,
        }
    }

    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 36.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // Left: Quiet tabular diff summary + spinner / status
            let mut summary = egui::text::LayoutJob::default();
            let mono_muted = egui::TextFormat {
                font_id: FontId::monospace(12.0),
                color: theme::TEXT_MUTED,
                ..Default::default()
            };
            let mono_primary = egui::TextFormat {
                font_id: FontId::monospace(12.0),
                color: theme::TEXT_PRIMARY,
                ..Default::default()
            };
            let mono_accent = egui::TextFormat {
                font_id: FontId::monospace(12.0),
                color: if replaced_count > 0 {
                    theme::ACCENT
                } else {
                    theme::TEXT_MUTED
                },
                ..Default::default()
            };
            let mono_warn = egui::TextFormat {
                font_id: FontId::monospace(12.0),
                color: if disabled_count > 0 {
                    theme::WARNING
                } else {
                    theme::TEXT_MUTED
                },
                ..Default::default()
            };

            summary.append(&format!("{base_count}"), 0.0, mono_primary);
            summary.append(" base  ·  ", 0.0, mono_muted.clone());
            summary.append(&format!("{replaced_count}"), 0.0, mono_accent);
            summary.append(" replaced  ·  ", 0.0, mono_muted.clone());
            summary.append(&format!("{disabled_count}"), 0.0, mono_warn);
            summary.append(" disabled", 0.0, mono_muted);
            ui.label(summary);

            if state.is_working {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Processing")
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
            } else if let Some((msg, is_err)) = &state.status_message {
                let color = if *is_err {
                    theme::NEGATIVE
                } else {
                    theme::POSITIVE
                };
                ui.add(
                    egui::Label::new(egui::RichText::new(msg).size(12.0).color(color)).truncate(),
                );
            }

            // Right: Skin name + Launch target + Primary off-white Export .osk button
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                let can_export = !state.is_working && state.base_skin().is_some();
                ui.add_enabled_ui(can_export, |ui| {
                    let label = format!("{}  Export .osk", egui_phosphor::regular::DOWNLOAD_SIMPLE);
                    if theme::primary_button(ui, &label, 36.0)
                        .on_hover_text("Export mixed skin as a universal .osk package")
                        .clicked()
                    {
                        export_clicked = true;
                    }
                });

                theme::segmented_track(ui, |ui| {
                    for (target, label, tip) in [
                        (
                            LaunchTarget::None,
                            "Save",
                            "Save .osk without launching osu!",
                        ),
                        (
                            LaunchTarget::Stable,
                            "stable",
                            "Open exported .osk in osu!stable",
                        ),
                        (
                            LaunchTarget::Lazer,
                            "lazer",
                            "Open exported .osk in osu!lazer",
                        ),
                    ] {
                        if theme::segmented_button(ui, state.launch_target == target, label)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            state.launch_target = target;
                        }
                    }
                });

                ui.add_sized(
                    [188.0, 32.0],
                    egui::TextEdit::singleline(&mut state.new_skin_name)
                        .hint_text("Skin name")
                        .margin(Margin::symmetric(10.0, 6.0)),
                )
                .on_hover_text("Output skin name in skin.ini");
            });
        },
    );

    export_clicked
}
