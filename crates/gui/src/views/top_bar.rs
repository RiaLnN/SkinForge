use std::sync::mpsc::Sender;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Margin, Rect, Rounding, Stroke};
use skinforge_core::bridge::SkinSource;

use crate::audio::AudioPlayer;
use crate::state::{truncate_text, AppState, StudioScene};
use crate::textures::TextureCache;
use crate::theme;
use crate::worker::WorkerTask;

/// Renders the 56px top studio bar and returns the screen anchor rect of the Base picker button
/// so the floating Skin Library popover can be anchored right beneath it.
pub fn render_top_bar(
    ui: &mut egui::Ui,
    state: &mut AppState,
    audio: &AudioPlayer,
    logo: Option<&egui::TextureHandle>,
) -> Option<Rect> {
    let mut base_btn_rect = None;

    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 32.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // Left: Authentic SkinForge logo + wordmark
            if let Some(tex) = logo {
                let (logo_rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(tex.id(), logo_rect, uv, Color32::WHITE);
            }

            ui.label(
                egui::RichText::new("SkinForge")
                    .size(15.0)
                    .color(theme::TEXT_PRIMARY),
            );

            // Subtle vertical divider
            let (div_rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), egui::Sense::hover());
            ui.painter().rect_filled(
                div_rect,
                0.0,
                Color32::from_rgba_unmultiplied(237, 237, 237, 20),
            );

            // Base skin selector trigger
            let (base_name, base_badge) = state
                .base_skin()
                .map(|s| (truncate_text(&s.name, 22), s.badge_label()))
                .unwrap_or_else(|| ("Select skin".to_string(), ""));

            let mut job = egui::text::LayoutJob::default();
            job.append(
                "Base  ",
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(12.5),
                    color: theme::TEXT_MUTED,
                    ..Default::default()
                },
            );
            job.append(
                &base_name,
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(13.0),
                    color: theme::TEXT_PRIMARY,
                    ..Default::default()
                },
            );
            if !base_badge.is_empty() {
                job.append(
                    &format!("  {base_badge}"),
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::monospace(11.5),
                        color: theme::TEXT_MUTED,
                        ..Default::default()
                    },
                );
            }
            job.append(
                &format!("  {}", egui_phosphor::regular::CARET_DOWN),
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(12.0),
                    color: theme::TEXT_MUTED,
                    ..Default::default()
                },
            );

            let base_btn = egui::Button::new(job)
                .fill(if state.show_library_popover {
                    theme::BG_HOVER
                } else {
                    theme::BG_RAISED
                })
                .stroke(if state.show_library_popover {
                    theme::hairline_strong_stroke()
                } else {
                    theme::hairline_stroke()
                })
                .rounding(Rounding::same(8.0))
                .min_size(vec2(0.0, 32.0));

            let resp = ui
                .add(base_btn)
                .on_hover_text("Choose base skin or change osu! folders");
            base_btn_rect = Some(resp.rect);
            if resp.clicked() {
                state.show_library_popover = !state.show_library_popover;
            }

            // Center: 5-scene switcher
            ui.add_space(16.0);
            theme::segmented_track(ui, |ui| {
                for (scene, label) in [
                    (StudioScene::Gameplay, "Gameplay"),
                    (StudioScene::Hud, "HUD"),
                    (StudioScene::Menus, "Menus"),
                    (StudioScene::Audio, "Audio"),
                    (StudioScene::SkinIni, "skin.ini"),
                ] {
                    if theme::segmented_button(ui, state.active_scene == scene, label).clicked() {
                        state.set_scene(scene);
                    }
                }
            });

            // Right: Master preview volume
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                let mut vol_pct = (audio.volume() * 100.0).round();
                ui.label(
                    egui::RichText::new(format!("{vol_pct:>3.0}%"))
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_MUTED),
                );

                let slider = egui::Slider::new(&mut vol_pct, 0.0..=100.0)
                    .show_value(false)
                    .trailing_fill(true);
                if ui
                    .add_sized([88.0, 18.0], slider)
                    .on_hover_text("Preview volume")
                    .changed()
                {
                    let v = vol_pct / 100.0;
                    if v > 0.0 {
                        state.prev_volume = v;
                    }
                    audio.set_volume(v);
                }

                let (vol_icon, vol_col) = if vol_pct <= 0.0 {
                    (egui_phosphor::regular::SPEAKER_SLASH, theme::TEXT_MUTED)
                } else if vol_pct <= 50.0 {
                    (egui_phosphor::regular::SPEAKER_LOW, theme::TEXT_SECONDARY)
                } else {
                    (egui_phosphor::regular::SPEAKER_HIGH, theme::TEXT_SECONDARY)
                };

                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(vol_icon).size(15.0).color(vol_col))
                            .frame(false)
                            .min_size(vec2(28.0, 28.0)),
                    )
                    .on_hover_text(if vol_pct > 0.0 { "Mute" } else { "Unmute" })
                    .clicked()
                {
                    if vol_pct > 0.0 {
                        state.prev_volume = (vol_pct / 100.0).max(0.2);
                        audio.set_volume(0.0);
                    } else {
                        audio.set_volume(state.prev_volume.max(0.5));
                    }
                }
            });
        },
    );

    base_btn_rect
}

/// Renders the floating Skin Library & Sources popover anchored under the Base picker button.
pub fn render_library_popover(
    ctx: &egui::Context,
    anchor_rect: Option<Rect>,
    state: &mut AppState,
    textures: &mut TextureCache,
    worker_tx: &Sender<WorkerTask>,
) {
    if !state.show_library_popover {
        return;
    }

    let pos = anchor_rect
        .map(|r| pos2(r.min.x, r.max.y + 8.0))
        .unwrap_or_else(|| pos2(16.0, 64.0));

    let area_resp = egui::Area::new(egui::Id::new("skin_library_popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(theme::BG_CARD)
                .stroke(theme::hairline_strong_stroke())
                .rounding(Rounding::same(16.0))
                .inner_margin(Margin::same(16.0))
                .shadow(egui::epaint::Shadow {
                    offset: vec2(0.0, 12.0),
                    blur: 32.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(128),
                })
                .show(ui, |ui| {
                    ui.set_width(336.0);
                    ui.spacing_mut().item_spacing = vec2(8.0, 12.0);

                    // Header + Refresh
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Skin library")
                                .size(14.0)
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::secondary_button(
                                ui,
                                &format!("{} Refresh", egui_phosphor::regular::ARROWS_CLOCKWISE),
                            )
                            .clicked()
                            {
                                textures.clear();
                                state.status_message = None;
                                state.is_working = true;
                                let _ = worker_tx.send(WorkerTask::LoadSkins {
                                    custom_lazer_root: state.custom_lazer_root.clone(),
                                    custom_stable_root: state.custom_stable_root.clone(),
                                });
                            }
                        });
                    });

                    // Source Filter Toggles
                    let lazer_count = state.count_by_source(SkinSource::Lazer);
                    let stable_count = state.count_by_source(SkinSource::Stable);

                    ui.columns(2, |cols| {
                        if render_source_filter_btn(
                            &mut cols[0],
                            state.show_lazer_skins,
                            "osu!lazer",
                            lazer_count,
                        ) {
                            state.show_lazer_skins = !state.show_lazer_skins;
                        }
                        if render_source_filter_btn(
                            &mut cols[1],
                            state.show_stable_skins,
                            "osu!stable",
                            stable_count,
                        ) {
                            state.show_stable_skins = !state.show_stable_skins;
                        }
                    });

                    // Custom Folder Pickers
                    ui.columns(2, |cols| {
                        let lazer_tip = state
                            .lazer_root
                            .as_ref()
                            .map(|p| format!("osu!lazer: {}", p.display()))
                            .unwrap_or_else(|| "Select custom osu!lazer data folder".to_string());
                        if render_folder_btn(&mut cols[0], "lazer folder", &lazer_tip) {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_title("Select osu!lazer Data Folder")
                                .pick_folder()
                            {
                                state.custom_lazer_root = Some(folder);
                                state.is_working = true;
                                let _ = worker_tx.send(WorkerTask::LoadSkins {
                                    custom_lazer_root: state.custom_lazer_root.clone(),
                                    custom_stable_root: state.custom_stable_root.clone(),
                                });
                            }
                        }

                        let stable_tip = state
                            .stable_root
                            .as_ref()
                            .map(|p| format!("osu!stable: {}", p.display()))
                            .unwrap_or_else(|| "Select custom osu!stable Skins folder".to_string());
                        if render_folder_btn(&mut cols[1], "stable folder", &stable_tip) {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_title("Select osu!stable Folder (or Skins)")
                                .pick_folder()
                            {
                                state.custom_stable_root = Some(folder);
                                state.is_working = true;
                                let _ = worker_tx.send(WorkerTask::LoadSkins {
                                    custom_lazer_root: state.custom_lazer_root.clone(),
                                    custom_stable_root: state.custom_stable_root.clone(),
                                });
                            }
                        }
                    });

                    // Search field
                    ui.horizontal(|ui| {
                        let w = if state.skin_search_query.is_empty() {
                            336.0
                        } else {
                            300.0
                        };
                        ui.add_sized(
                            [w, 32.0],
                            egui::TextEdit::singleline(&mut state.skin_search_query)
                                .hint_text("Search")
                                .margin(Margin::symmetric(10.0, 6.0)),
                        );
                        if !state.skin_search_query.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(egui_phosphor::regular::X)
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .frame(false)
                                    .min_size(vec2(28.0, 28.0)),
                                )
                                .clicked()
                        {
                            state.skin_search_query.clear();
                        }
                    });

                    // Uniform 36px skin list rows
                    let items: Vec<(String, String, String, usize, SkinSource)> = state
                        .visible_skins()
                        .into_iter()
                        .map(|s| {
                            (
                                s.id.clone(),
                                s.name.clone(),
                                s.creator.clone(),
                                s.files.len(),
                                s.source,
                            )
                        })
                        .collect();

                    egui::ScrollArea::vertical()
                        .id_salt("library_popover_scroll")
                        .max_height(260.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            if items.is_empty() {
                                ui.label(
                                    egui::RichText::new("No skins match the current filter")
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                            for (id, name, creator, count, source) in items {
                                let is_base = state.selected_base_skin_id.as_deref() == Some(&id);
                                if render_library_skin_row(
                                    ui, 332.0, is_base, &name, &creator, count, source,
                                ) {
                                    state.select_base_skin(&id);
                                    state.show_library_popover = false;
                                }
                            }
                        });
                });
        });

    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(click_pos) = ctx.input(|i| i.pointer.interact_pos()) {
            let in_popover = area_resp.response.rect.contains(click_pos);
            let in_trigger = anchor_rect.is_some_and(|r| r.contains(click_pos));
            if !in_popover && !in_trigger {
                state.show_library_popover = false;
            }
        }
    }
}

fn render_source_filter_btn(ui: &mut egui::Ui, active: bool, label: &str, count: usize) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            theme::BG_RAISED
        } else if resp.hovered() {
            theme::BG_HOVER
        } else {
            theme::BG_APP
        };
        let stroke = if active {
            theme::hairline_strong_stroke()
        } else {
            theme::hairline_stroke()
        };
        ui.painter().rect(rect, Rounding::same(8.0), fill, stroke);
        ui.painter().text(
            pos2(rect.min.x + 12.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            if active {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            },
        );
        ui.painter().text(
            pos2(rect.max.x - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{count}"),
            FontId::monospace(12.0),
            theme::TEXT_MUTED,
        );
    }
    resp.clicked()
}

fn render_folder_btn(ui: &mut egui::Ui, label: &str, tooltip: &str) -> bool {
    let w = ui.available_width();
    let btn = egui::Button::new(
        egui::RichText::new(format!("{}  {label}", egui_phosphor::regular::FOLDER_OPEN))
            .size(12.0)
            .color(theme::TEXT_SECONDARY),
    )
    .fill(theme::BG_APP)
    .stroke(theme::hairline_stroke())
    .rounding(Rounding::same(8.0))
    .min_size(vec2(w, 32.0));
    ui.add(btn).on_hover_text(tooltip).clicked()
}

fn render_library_skin_row(
    ui: &mut egui::Ui,
    width: f32,
    is_base: bool,
    name: &str,
    creator: &str,
    count: usize,
    source: SkinSource,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, stroke) = if is_base {
            (theme::BG_RAISED, theme::hairline_strong_stroke())
        } else if resp.hovered() {
            (theme::BG_RAISED, Stroke::NONE)
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        ui.painter().rect(rect, Rounding::same(8.0), fill, stroke);

        if is_base {
            ui.painter().circle_filled(
                pos2(rect.min.x + 12.0, rect.center().y),
                3.0,
                theme::ACCENT,
            );
        }

        let name_x = rect.min.x + 24.0;
        ui.painter().text(
            pos2(name_x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            truncate_text(name, 26),
            FontId::proportional(13.0),
            if is_base {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            },
        );

        let badge = match source {
            SkinSource::Lazer => "lazer",
            SkinSource::Stable => "stable",
        };
        ui.painter().text(
            pos2(rect.max.x - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{badge}  {count}"),
            FontId::monospace(11.5),
            theme::TEXT_MUTED,
        );
    }

    let tip = if creator.is_empty() {
        format!("{name} ({count} files)")
    } else {
        format!("{name}\nBy {creator} · {count} files")
    };
    resp.on_hover_text(tip).clicked()
}
