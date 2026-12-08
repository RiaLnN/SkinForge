use eframe::egui::{self, pos2, vec2, FontId, Margin, Rect, Rounding, Stroke};
use skinforge_core::categorize::{ComponentSlot, ComponentSubgroup};
use skinforge_core::mixer::SlotSource;

use crate::audio::AudioPlayer;
use crate::state::{truncate_text, AppState};
use crate::textures::{resolve_skin_slot_file_path, resolve_slot_file_path, TextureCache};
use crate::theme;

/// Renders the 368px right slot inspector with a single-purpose header and visual donor list.
pub fn render_inspector(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    audio: &AudioPlayer,
) {
    let slot = state.inspected_slot;
    let current_source = state.slot_source(slot);

    let mut new_custom_file = None;

    // 1. Selected Slot Header (16px padding)
    egui::Frame::none()
        .fill(theme::BG_CARD)
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            let opt_tex = if !slot.is_audio() && slot != ComponentSlot::HudLayout {
                textures
                    .get_or_load_slot_thumb(ui.ctx(), state, slot, 160)
                    .cloned()
            } else {
                None
            };
            let is_loading = opt_tex.is_none()
                && !slot.is_audio()
                && slot != ComponentSlot::HudLayout
                && textures.is_slot_pending(state, slot, Some(160));
            let dims_text = if let Some(tex) = &opt_tex {
                format!("{}×{}", tex.original_size[0], tex.original_size[1])
            } else if is_loading {
                "Loading".to_string()
            } else if slot == ComponentSlot::HudLayout {
                let count = active_hud_json_names(state).len();
                if count > 0 {
                    format!("{count} JSON")
                } else {
                    "None".to_string()
                }
            } else if slot.is_audio() {
                "Audio".to_string()
            } else {
                "Default".to_string()
            };
            let has_tex = opt_tex.is_some();

            ui.horizontal(|ui| {
                // 64x64 preview box: single unified interaction (click image to inspect full res; click audio to play/stop)
                let (box_rect, box_resp) =
                    ui.allocate_exact_size(vec2(64.0, 64.0), egui::Sense::click());
                let box_hovered = box_resp.hovered();
                theme::draw_optical_checkerboard(ui.painter(), box_rect, ui.clip_rect(), 8.0);

                if slot == ComponentSlot::HudLayout {
                    ui.painter().text(
                        box_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "{ }",
                        FontId::monospace(15.0),
                        theme::TEXT_SECONDARY,
                    );
                } else if slot.is_audio() {
                    let is_none = matches!(current_source, SlotSource::None);
                    let is_playing = audio.is_playing_slot(slot);
                    let (icon, col) = if is_none {
                        (egui_phosphor::regular::SPEAKER_SLASH, theme::WARNING)
                    } else if is_playing {
                        (egui_phosphor::regular::STOP, theme::ACCENT)
                    } else {
                        (egui_phosphor::regular::PLAY, theme::TEXT_PRIMARY)
                    };
                    ui.painter().text(
                        box_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        icon,
                        FontId::proportional(20.0),
                        col,
                    );
                    if !is_none && box_resp.clicked() {
                        let path = resolve_slot_file_path(state, slot);
                        audio.toggle_slot(slot, path.as_deref());
                    }
                    let tip = if is_none {
                        "Audio disabled"
                    } else if is_playing {
                        "Click to stop"
                    } else {
                        "Click to preview sound"
                    };
                    box_resp.on_hover_text(tip);
                } else if let Some(tex) = opt_tex {
                    theme::draw_fitted_texture(ui.painter(), &tex.handle, box_rect.shrink(6.0));
                    if box_resp.clicked() {
                        state.show_texture_viewer = true;
                    }
                    box_resp.on_hover_text("Click to view full resolution");
                } else if is_loading {
                    ui.painter().text(
                        box_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "…",
                        FontId::proportional(18.0),
                        theme::TEXT_MUTED,
                    );
                } else {
                    ui.painter().text(
                        box_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        egui_phosphor::regular::IMAGE,
                        FontId::proportional(18.0),
                        theme::TEXT_MUTED,
                    );
                }

                let interactive =
                    has_tex || (slot.is_audio() && !matches!(current_source, SlotSource::None));
                let border = if box_hovered && interactive {
                    theme::accent_stroke()
                } else {
                    theme::hairline_strong_stroke()
                };
                ui.painter()
                    .rect_stroke(box_rect, Rounding::same(8.0), border);

                ui.add_space(4.0);

                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(slot.display_name())
                                .size(15.0)
                                .color(theme::TEXT_PRIMARY),
                        )
                        .truncate(),
                    );

                    ui.label(
                        egui::RichText::new(format!(
                            "{}  ·  {}",
                            slot.primary_filename(),
                            dims_text
                        ))
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_MUTED),
                    );

                    ui.add_space(4.0);
                    render_current_source_line(ui, state, &current_source);
                });
            });

            // Action row: only non-duplicate actions (Import file + Disable if optional)
            let show_import = slot.supports_single_file_import();
            let show_disable = slot.can_be_none();
            if show_import || show_disable {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if show_import
                        && theme::secondary_button(
                            ui,
                            &format!("{}  Import file", egui_phosphor::regular::UPLOAD_SIMPLE),
                        )
                        .on_hover_text("Import custom file from disk")
                        .clicked()
                    {
                        let mut dialog = rfd::FileDialog::new();
                        if slot == ComponentSlot::HudLayout {
                            dialog = dialog.add_filter("osu!lazer HUD Layout", &["json"]);
                        } else if slot.is_audio() {
                            dialog = dialog.add_filter("Audio files", &["wav", "ogg", "mp3"]);
                        } else {
                            dialog = dialog.add_filter("Image files", &["png", "jpg", "jpeg"]);
                        }
                        if let Some(path) = dialog.pick_file() {
                            new_custom_file = Some(path);
                        }
                    }

                    if show_disable {
                        let is_disabled = matches!(current_source, SlotSource::None);
                        let btn = egui::Button::new(
                            egui::RichText::new(if is_disabled { "Disabled" } else { "Disable" })
                                .size(12.0)
                                .color(if is_disabled {
                                    theme::WARNING
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .fill(theme::BG_RAISED)
                        .stroke(if is_disabled {
                            Stroke::new(1.0_f32, theme::WARNING)
                        } else {
                            theme::hairline_stroke()
                        })
                        .rounding(Rounding::same(8.0))
                        .min_size(vec2(0.0, 32.0));
                        if ui
                            .add(btn)
                            .on_hover_text("Remove this component from the exported skin")
                            .clicked()
                        {
                            if is_disabled {
                                state.set_slot_source(slot, SlotSource::Base);
                            } else {
                                state.set_slot_source(slot, SlotSource::None);
                            }
                        }
                    }
                });
            }
        });

    if let Some(path) = new_custom_file {
        textures.invalidate_path(&path);
        state.set_slot_custom_file(slot, path);
    }

    // 2. Skin Source Strip Header
    egui::Frame::none()
        .fill(theme::BG_APP)
        .stroke(theme::hairline_stroke())
        .inner_margin(Margin::symmetric(16.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Choose from skin")
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_sized(
                        [144.0, 28.0],
                        egui::TextEdit::singleline(&mut state.donor_search_query)
                            .hint_text("Filter")
                            .margin(Margin::symmetric(8.0, 4.0)),
                    );
                });
            });
        });

    // 3. Visual Skin Strip (Base skin pinned first, followed by all matching donors)
    let mut visible_indices: Vec<usize> = {
        let query = state.donor_search_query.trim().to_lowercase();
        state
            .installed_skins
            .iter()
            .enumerate()
            .filter(|(_, s)| match s.source {
                skinforge_core::bridge::SkinSource::Lazer => state.show_lazer_skins,
                skinforge_core::bridge::SkinSource::Stable => state.show_stable_skins,
            })
            .filter(|(_, s)| {
                if query.is_empty() {
                    true
                } else {
                    s.name.to_lowercase().contains(&query)
                        || s.creator.to_lowercase().contains(&query)
                }
            })
            .filter(|(_, s)| {
                if slot == ComponentSlot::HudLayout {
                    s.files
                        .iter()
                        .any(|f| ComponentSlot::HudLayout.matches_filename(&f.filename))
                } else {
                    true
                }
            })
            .map(|(i, _)| i)
            .collect()
    };

    // Pin the Base skin to the top of the list so reverting to Base is always 1 click away
    if let Some(base_id) = &state.selected_base_skin_id {
        if let Some(pos) = visible_indices
            .iter()
            .position(|&i| &state.installed_skins[i].id == base_id)
        {
            let base_idx = visible_indices.remove(pos);
            visible_indices.insert(0, base_idx);
        }
    }

    let mut chosen_source: Option<SlotSource> = None;
    let mut audition_skin_idx: Option<usize> = None;

    egui::Frame::none()
        .fill(theme::BG_CARD)
        .inner_margin(Margin::symmetric(12.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("donor_contact_strip_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;

                    if visible_indices.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No matching skins")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        return;
                    }

                    let row_w = (ui.available_width() - 4.0).max(200.0);
                    let files_dir = state.files_dir.clone();
                    let base_id = state.selected_base_skin_id.clone();

                    for idx in visible_indices {
                        let skin = &state.installed_skins[idx];
                        let is_base = base_id.as_deref() == Some(skin.id.as_str());
                        let is_active = match &current_source {
                            SlotSource::Base => is_base,
                            SlotSource::Donor(d) => d == &skin.id,
                            _ => false,
                        };

                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(row_w, 56.0), egui::Sense::click());

                        if ui.is_rect_visible(rect) {
                            let (fill, stroke) = if is_active {
                                (theme::BG_RAISED, theme::accent_stroke())
                            } else if resp.hovered() {
                                (theme::BG_RAISED, theme::hairline_strong_stroke())
                            } else {
                                (theme::BG_APP, theme::hairline_stroke())
                            };
                            ui.painter().rect(rect, Rounding::same(12.0), fill, stroke);

                            // 40x40 optical sprite preview
                            let thumb_rect = Rect::from_min_size(
                                pos2(rect.min.x + 8.0, rect.min.y + 8.0),
                                vec2(40.0, 40.0),
                            );
                            theme::draw_optical_checkerboard(
                                ui.painter(),
                                thumb_rect,
                                ui.clip_rect(),
                                8.0,
                            );

                            if slot == ComponentSlot::HudLayout {
                                let json_cnt = skin
                                    .files
                                    .iter()
                                    .filter(|f| {
                                        ComponentSlot::HudLayout.matches_filename(&f.filename)
                                    })
                                    .count();
                                ui.painter().text(
                                    thumb_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    format!("{json_cnt}"),
                                    FontId::monospace(13.0),
                                    theme::TEXT_SECONDARY,
                                );
                            } else if slot.is_audio() {
                                let has_audio =
                                    resolve_skin_slot_file_path(skin, files_dir.as_deref(), slot)
                                        .is_some();
                                ui.painter().text(
                                    thumb_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    egui_phosphor::regular::WAVEFORM,
                                    FontId::proportional(16.0),
                                    if has_audio {
                                        theme::TEXT_SECONDARY
                                    } else {
                                        theme::TEXT_MUTED
                                    },
                                );
                            } else if let Some(tex) = textures.get_or_load_for_skin_thumb(
                                ui.ctx(),
                                skin,
                                files_dir.as_deref(),
                                slot,
                                96,
                            ) {
                                theme::draw_fitted_texture(
                                    ui.painter(),
                                    &tex.handle,
                                    thumb_rect.shrink(3.0),
                                );
                            } else {
                                let placeholder = if textures.is_skin_slot_pending(
                                    skin,
                                    files_dir.as_deref(),
                                    slot,
                                    Some(96),
                                ) {
                                    "…"
                                } else {
                                    "—"
                                };
                                ui.painter().text(
                                    thumb_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    placeholder,
                                    FontId::proportional(13.0),
                                    theme::TEXT_MUTED,
                                );
                            }

                            ui.painter().rect_stroke(
                                thumb_rect,
                                Rounding::same(4.0),
                                theme::hairline_stroke(),
                            );

                            let text_x = thumb_rect.max.x + 12.0;
                            let right_pad = if slot.is_audio() { 44.0 } else { 24.0 };
                            let avail_w = (rect.max.x - text_x - right_pad).max(40.0);
                            let max_chars = ((avail_w / 7.0) as usize).clamp(12, 34);

                            ui.painter().text(
                                pos2(text_x, rect.min.y + 20.0),
                                egui::Align2::LEFT_CENTER,
                                truncate_text(&skin.name, max_chars),
                                FontId::proportional(13.0),
                                if is_active {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_SECONDARY
                                },
                            );

                            let creator_str = if skin.creator.is_empty() {
                                "Unknown"
                            } else {
                                skin.creator.as_str()
                            };
                            let meta = if is_base {
                                format!(
                                    "{} · {} · base",
                                    truncate_text(creator_str, 16),
                                    skin.badge_label()
                                )
                            } else {
                                format!(
                                    "{} · {}",
                                    truncate_text(creator_str, 20),
                                    skin.badge_label()
                                )
                            };
                            ui.painter().text(
                                pos2(text_x, rect.min.y + 39.0),
                                egui::Align2::LEFT_CENTER,
                                meta,
                                FontId::proportional(11.5),
                                theme::TEXT_MUTED,
                            );

                            if slot.is_audio() {
                                let play_rect = Rect::from_center_size(
                                    pos2(rect.max.x - 22.0, rect.center().y),
                                    vec2(28.0, 28.0),
                                );
                                let play_resp = ui.interact(
                                    play_rect,
                                    ui.id().with(("donor_audio_play", idx)),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect(
                                    play_rect,
                                    Rounding::same(6.0),
                                    if play_resp.hovered() {
                                        theme::BG_HOVER
                                    } else {
                                        theme::BG_CARD
                                    },
                                    theme::hairline_stroke(),
                                );
                                ui.painter().text(
                                    play_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    egui_phosphor::regular::PLAY,
                                    FontId::proportional(12.0),
                                    theme::TEXT_PRIMARY,
                                );
                                if play_resp.clicked() {
                                    audition_skin_idx = Some(idx);
                                }
                            } else if is_active {
                                ui.painter().circle_filled(
                                    pos2(rect.max.x - 16.0, rect.center().y),
                                    3.5,
                                    theme::ACCENT,
                                );
                            }
                        }

                        if resp.clicked() && audition_skin_idx != Some(idx) {
                            chosen_source = if is_base {
                                Some(SlotSource::Base)
                            } else {
                                Some(SlotSource::Donor(skin.id.clone()))
                            };
                        }
                    }
                });
        });

    if let Some(idx) = audition_skin_idx {
        let skin = &state.installed_skins[idx];
        let path = resolve_skin_slot_file_path(skin, state.files_dir.as_deref(), slot);
        audio.play_slot(slot, path.as_deref());
    }
    if let Some(src) = chosen_source {
        state.set_slot_source(slot, src);
    }
}

pub fn active_hud_json_names(state: &AppState) -> Vec<String> {
    let skin = match state.slot_source(ComponentSlot::HudLayout) {
        SlotSource::None => return Vec::new(),
        SlotSource::CustomFile(p) => {
            return vec![p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("MainHUDComponents.json")
                .to_string()];
        }
        SlotSource::Base => state.base_skin(),
        SlotSource::Donor(id) => state.installed_skins.iter().find(|s| s.id == id),
    };
    let Some(skin) = skin else {
        return Vec::new();
    };
    let mut names: Vec<String> = skin
        .files
        .iter()
        .filter(|f| ComponentSlot::HudLayout.matches_filename(&f.filename))
        .map(|f| f.filename.clone())
        .collect();
    names.sort();
    names
}

fn render_current_source_line(ui: &mut egui::Ui, state: &AppState, source: &SlotSource) {
    let mut job = egui::text::LayoutJob::default();
    let muted = egui::TextFormat {
        font_id: FontId::proportional(12.0),
        color: theme::TEXT_MUTED,
        ..Default::default()
    };
    let primary = egui::TextFormat {
        font_id: FontId::proportional(12.0),
        color: theme::TEXT_PRIMARY,
        ..Default::default()
    };
    let accent = egui::TextFormat {
        font_id: FontId::proportional(12.0),
        color: theme::ACCENT,
        ..Default::default()
    };
    let warn = egui::TextFormat {
        font_id: FontId::proportional(12.0),
        color: theme::WARNING,
        ..Default::default()
    };

    match source {
        SlotSource::Base => {
            let name = state
                .base_skin()
                .map(|s| truncate_text(&s.name, 22))
                .unwrap_or_else(|| "None".to_string());
            job.append("Base · ", 0.0, muted);
            job.append(&name, 0.0, primary);
        }
        SlotSource::None => {
            job.append("Disabled", 0.0, warn);
        }
        SlotSource::CustomFile(path) => {
            let fname = path
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("custom");
            job.append("Custom · ", 0.0, accent);
            job.append(&truncate_text(fname, 20), 0.0, primary);
        }
        SlotSource::Donor(id) => {
            let name = state
                .installed_skins
                .iter()
                .find(|s| &s.id == id)
                .map(|s| truncate_text(&s.name, 22))
                .unwrap_or_else(|| "Unknown".to_string());
            job.append("Donor · ", 0.0, accent);
            job.append(&name, 0.0, primary);
        }
    }
    ui.label(job);
}

pub fn short_subgroup_name(sub: ComponentSubgroup) -> &'static str {
    use ComponentSubgroup as S;
    match sub {
        S::CursorElements => "Cursor",
        S::HitCircles => "Hit circles",
        S::HitJudgements => "Judgements",
        S::ComboNumbers => "Combo",
        S::Sliders => "Sliders",
        S::Spinners => "Spinners",
        S::ScorebarHealth => "Health",
        S::ScoreAndInput => "Score & input",
        S::LazerHud => "HUD layout",
        S::MenuSongSelect => "Song select",
        S::RankingResults => "Results",
        S::PauseFail => "Pause & fail",
        S::ModIcons => "Mod icons",
        S::GameplayAudio => "Hitsounds",
        S::MenuAudio => "Menu sounds",
    }
}
