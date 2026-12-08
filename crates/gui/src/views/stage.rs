use eframe::egui::{self, pos2, vec2, Color32, FontId, Margin, Pos2, Rect, Rounding, Stroke};
use skinforge_core::categorize::{ComponentCategory, ComponentSlot, ComponentSubgroup};
use skinforge_core::mixer::SlotSource;

use crate::audio::AudioPlayer;
use crate::state::{truncate_text, AppState, HitJudgementKind, StudioScene};
use crate::textures::{resolve_slot_file_path, TextureCache};
use crate::theme;
use crate::views::inspector::{active_hud_json_names, short_subgroup_name};
use crate::views::skin_ini_stage::render_skin_ini_stage;

pub fn render_stage(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    audio: &AudioPlayer,
) {
    match state.active_scene {
        StudioScene::Gameplay => render_gameplay_stage(ui, state, textures, audio),
        StudioScene::Hud => render_hud_stage(ui, state, textures),
        StudioScene::Menus => render_menus_stage(ui, state, textures),
        StudioScene::Audio => render_audio_stage(ui, state, audio),
        StudioScene::SkinIni => render_skin_ini_stage(ui, state),
    }
}

// ==================== 1. GAMEPLAY DARKROOM STAGE ====================

fn render_gameplay_stage(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    audio: &AudioPlayer,
) {
    ui.spacing_mut().item_spacing = vec2(8.0, 12.0);

    // Compact top status line: instruction + live timing readout
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                egui::RichText::new("Click the circle to test timing and hitsounds")
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let readout = match (state.last_hit_judgement, state.last_hit_offset_ms) {
                    (Some((HitJudgementKind::Miss, _)), _) => "Miss".to_string(),
                    (Some((kind, _)), Some(ms)) => {
                        let sign = if ms > 0 { "+" } else { "" };
                        format!("{sign}{ms} ms  ·  {}", kind.fallback_text())
                    }
                    _ => "Ready".to_string(),
                };
                ui.label(
                    egui::RichText::new(readout)
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_SECONDARY),
                );
            });
        },
    );

    // Explicitly reserve 112px for the bottom Gameplay slot rail + 12px gap so it is ALWAYS visible
    let slot_rail_reserve = 124.0;
    let footer_h = 40.0;
    let canvas_h = (ui.available_height() - slot_rail_reserve - footer_h).max(180.0);

    // Main Playfield Card (darkroom canvas + fixed 40px combo/hit-error footer)
    egui::Frame::none()
        .fill(theme::BG_DEEP)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;

            let canvas_size = vec2(ui.available_width(), canvas_h);
            render_playfield_canvas(ui, state, textures, audio, canvas_size);

            // Fixed 40px Optical Footer (Combo colour preview + Hit-Error bar)
            egui::Frame::none()
                .fill(theme::BG_APP)
                .stroke(theme::hairline_stroke())
                .rounding(Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 12.0,
                    se: 12.0,
                })
                .inner_margin(Margin::symmetric(16.0, 8.0))
                .show(ui, |ui| {
                    let row_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(row_w, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new("Combo")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(4.0);

                            let count = state.combo_colours.len();
                            for idx in 0..count {
                                let (r, g, b) = state.combo_colours[idx];
                                let is_cur = idx == state.active_combo_index % count.max(1);
                                let (dot_rect, dot_resp) =
                                    ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::click());
                                if is_cur {
                                    ui.painter().circle_stroke(
                                        dot_rect.center(),
                                        8.5,
                                        Stroke::new(1.5_f32, theme::TEXT_PRIMARY),
                                    );
                                }
                                ui.painter().circle_filled(
                                    dot_rect.center(),
                                    6.0,
                                    Color32::from_rgb(r, g, b),
                                );
                                if dot_resp
                                    .on_hover_text(format!(
                                        "Preview combo {} (#{r:02X}{g:02X}{b:02X})",
                                        idx + 1
                                    ))
                                    .clicked()
                                {
                                    state.active_combo_index = idx;
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("+150 ms")
                                            .font(FontId::monospace(11.5))
                                            .color(theme::TEXT_MUTED),
                                    );
                                    render_hit_error_bar(ui, &state.hit_error_history);
                                    ui.label(
                                        egui::RichText::new("−150 ms")
                                            .font(FontId::monospace(11.5))
                                            .color(theme::TEXT_MUTED),
                                    );
                                },
                            );
                        },
                    );
                });
        });

    // Bottom Gameplay Slot Rail (ALWAYS visible: 6 subgroups + horizontal slot tiles)
    render_gameplay_slot_rail(ui, state, textures);
}

fn render_playfield_canvas(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    audio: &AudioPlayer,
    canvas_size: egui::Vec2,
) {
    let (response, painter) = ui.allocate_painter(canvas_size, egui::Sense::click());
    let rect = response.rect;
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

    painter.rect_filled(
        rect,
        Rounding {
            nw: 12.0,
            ne: 12.0,
            sw: 0.0,
            se: 0.0,
        },
        theme::BG_DEEP,
    );

    // Subtle 4:3 osu! playfield optical frame
    let pf_h = (rect.height() - 28.0).max(80.0);
    let pf_w = (rect.width() - 28.0).min(pf_h * (4.0 / 3.0));
    let pf_rect = Rect::from_center_size(rect.center(), vec2(pf_w, pf_h));
    painter.rect_stroke(
        pf_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 13)),
    );

    let center = pos2(
        rect.min.x + rect.width() * 0.42,
        rect.min.y + rect.height() * 0.50,
    );
    let radius = (rect.width().min(rect.height()) * 0.18).clamp(34.0, 62.0);

    // Subtle optical center crosshair
    let cross_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 12));
    painter.line_segment(
        [
            pos2(center.x - 14.0, center.y),
            pos2(center.x + 14.0, center.y),
        ],
        cross_stroke,
    );
    painter.line_segment(
        [
            pos2(center.x, center.y - 14.0),
            pos2(center.x, center.y + 14.0),
        ],
        cross_stroke,
    );

    let time = ui.input(|i| i.time);
    let cycle = if let Some(hit_time) = state.last_hit_time {
        ((time - hit_time).max(0.0) % 1.25) as f32 / 1.25
    } else {
        (time % 1.25) as f32 / 1.25
    };

    let combo_rgb = state.active_combo_colour();
    let combo_tint = Color32::from_rgb(combo_rgb.0, combo_rgb.1, combo_rgb.2);

    // Secondary animated slider on the right half of the stage
    render_stage_slider(
        ui, &painter, rect, radius, time, combo_tint, state, textures,
    );

    // Register clicks ONLY when pointer hits the note itself; clicks outside do nothing
    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if (pos - center).length() <= radius * 1.15 {
                let (judgement, _) = state.record_note_hit(cycle, time);
                let sound_slot = if judgement == HitJudgementKind::Miss {
                    ComponentSlot::Combobreak
                } else {
                    ComponentSlot::Hitnormal
                };
                if !matches!(state.slot_source(sound_slot), SlotSource::None) {
                    let path = resolve_slot_file_path(state, sound_slot);
                    audio.play_slot(sound_slot, path.as_deref());
                }
            }
        }
    }

    // 1. Approach Circle
    let scale = 2.35 - cycle * 1.35;
    let alpha = ((cycle * 215.0 + 40.0).min(255.0)) as u8;
    let approach_radius = radius * scale;
    if let Some(tex) =
        textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::ApproachCircle)
    {
        painter.image(
            tex.handle.id(),
            Rect::from_center_size(center, vec2(approach_radius * 2.0, approach_radius * 2.0)),
            uv,
            Color32::from_rgba_unmultiplied(combo_rgb.0, combo_rgb.1, combo_rgb.2, alpha),
        );
    } else {
        painter.circle_stroke(
            center,
            approach_radius,
            Stroke::new(
                2.5_f32,
                Color32::from_rgba_unmultiplied(combo_rgb.0, combo_rgb.1, combo_rgb.2, alpha),
            ),
        );
    }

    // 2. Hit Circle body
    if let Some(tex) = textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::Hitcircle) {
        painter.image(
            tex.handle.id(),
            Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
            uv,
            combo_tint,
        );
    } else {
        painter.circle_filled(center, radius, combo_tint);
    }

    // 3 & 4. Hitcircle Overlay & Combo number "1" (respecting HitCircleOverlayAboveNumber)
    let overlay_above = state
        .extended_ini
        .hit_circle_overlay_above_number()
        .unwrap_or(true);

    let draw_overlay = |textures: &mut TextureCache| {
        if let Some(tex) =
            textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::HitcircleOverlay)
        {
            painter.image(
                tex.handle.id(),
                Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
                uv,
                Color32::WHITE,
            );
        } else {
            painter.circle_stroke(center, radius, Stroke::new(3.0_f32, Color32::WHITE));
        }
    };

    let draw_number = |textures: &mut TextureCache| {
        if let Some(tex) =
            textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::ComboNumbers)
        {
            let num_size = vec2(radius * 0.56, radius * 0.80);
            painter.image(
                tex.handle.id(),
                Rect::from_center_size(center, num_size),
                uv,
                Color32::WHITE,
            );
        } else {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                "1",
                FontId::monospace(radius * 0.72),
                Color32::WHITE,
            );
        }
    };

    if overlay_above {
        draw_number(textures);
        draw_overlay(textures);
    } else {
        draw_overlay(textures);
        draw_number(textures);
    }

    // Hit Judgement pop animation
    if let Some((judgement, hit_time)) = state.last_hit_judgement {
        let age = (time - hit_time) as f32;
        let duration = 0.48;
        if (0.0..duration).contains(&age) {
            let progress = age / duration;
            let burst_radius = radius + progress * 28.0;
            let burst_alpha = ((1.0 - progress) * 240.0) as u8;
            let ring_col = judgement.fallback_color();
            painter.circle_stroke(
                center,
                burst_radius,
                Stroke::new(
                    2.4 * (1.0 - progress),
                    Color32::from_rgba_unmultiplied(
                        ring_col.r(),
                        ring_col.g(),
                        ring_col.b(),
                        burst_alpha,
                    ),
                ),
            );

            let pop_scale = if progress < 0.2 {
                1.0 + (1.0 - progress / 0.2) * 0.24
            } else {
                1.0
            };
            let judge_pos = center - vec2(0.0, 18.0 + progress * 24.0);
            if let Some(tex) = textures.get_or_load_slot_full(ui.ctx(), state, judgement.slot()) {
                let sz = vec2(60.0, 32.0) * pop_scale;
                painter.image(
                    tex.handle.id(),
                    Rect::from_center_size(judge_pos, sz),
                    uv,
                    Color32::from_rgba_unmultiplied(255, 255, 255, burst_alpha),
                );
            } else {
                painter.text(
                    judge_pos,
                    egui::Align2::CENTER_CENTER,
                    judgement.fallback_text(),
                    FontId::proportional(20.0 * pop_scale),
                    Color32::from_rgba_unmultiplied(
                        ring_col.r(),
                        ring_col.g(),
                        ring_col.b(),
                        burst_alpha,
                    ),
                );
            }
        }
    }

    // 5. Cursor & Trail
    let cursor_pos = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos())
        .unwrap_or_else(|| {
            center
                + vec2(
                    radius * 1.2 + (time * 1.45).cos() as f32 * (radius * 1.1),
                    (time * 1.45).sin() as f32 * (radius * 0.75),
                )
        });

    let trail_disabled = matches!(
        state.slot_source(ComponentSlot::CursorTrail),
        SlotSource::None
    );
    if !trail_disabled {
        state.record_cursor_pos(cursor_pos, time);
        let trail_tex = textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::CursorTrail);
        for &(trail_pos, t) in &state.cursor_trail_history {
            let age = ((time - t) / 0.25).clamp(0.0, 1.0) as f32;
            if age > 0.04 {
                let a = ((1.0 - age) * 150.0) as u8;
                let s = 1.0 - age * 0.35;
                if let Some(tex) = trail_tex {
                    painter.image(
                        tex.handle.id(),
                        Rect::from_center_size(trail_pos, vec2(26.0, 26.0) * s),
                        uv,
                        Color32::from_rgba_unmultiplied(255, 255, 255, a),
                    );
                } else {
                    painter.circle_filled(
                        trail_pos,
                        9.0 * s,
                        Color32::from_rgba_unmultiplied(237, 237, 237, (a as f32 * 0.35) as u8),
                    );
                }
            }
        }
    }

    let expand_enabled = state.extended_ini.cursor_expand().unwrap_or(true);
    let click_expand = if expand_enabled
        && state
            .last_hit_time
            .is_some_and(|ht| (time - ht) >= 0.0 && (time - ht) < 0.12)
    {
        1.18
    } else {
        1.0
    };

    if let Some(tex) = textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::Cursor) {
        painter.image(
            tex.handle.id(),
            Rect::from_center_size(cursor_pos, vec2(38.0, 38.0) * click_expand),
            uv,
            Color32::WHITE,
        );
    } else {
        painter.circle_filled(
            cursor_pos,
            14.0 * click_expand,
            Color32::from_rgba_unmultiplied(224, 90, 151, 56),
        );
        painter.circle_stroke(
            cursor_pos,
            14.0 * click_expand,
            Stroke::new(2.0_f32, theme::TEXT_PRIMARY),
        );
    }

    if let Some(tex) = textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::CursorMiddle)
    {
        painter.image(
            tex.handle.id(),
            Rect::from_center_size(cursor_pos, vec2(10.0, 10.0)),
            uv,
            Color32::WHITE,
        );
    }

    ui.ctx().request_repaint();
}

#[allow(clippy::too_many_arguments)]
fn render_stage_slider(
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    time: f64,
    combo_tint: Color32,
    state: &AppState,
    textures: &mut TextureCache,
) {
    if matches!(
        state.slot_source(ComponentSlot::SliderTrack),
        SlotSource::None
    ) {
        return;
    }

    let p0 = pos2(
        rect.min.x + rect.width() * 0.64,
        rect.min.y + rect.height() * 0.34,
    );
    let p1 = pos2(
        rect.min.x + rect.width() * 0.79,
        rect.min.y + rect.height() * 0.42,
    );
    let p2 = pos2(
        rect.min.x + rect.width() * 0.76,
        rect.min.y + rect.height() * 0.68,
    );

    let steps = 18usize;
    let mut pts: Vec<Pos2> = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let omt = 1.0 - t;
        let x = omt * omt * p0.x + 2.0 * omt * t * p1.x + t * t * p2.x;
        let y = omt * omt * p0.y + 2.0 * omt * t * p1.y + t * t * p2.y;
        pts.push(pos2(x, y));
    }

    let border_col = state
        .extended_ini
        .slider_border()
        .map(|(r, g, b)| Color32::from_rgb(r, g, b))
        .unwrap_or(Color32::from_rgba_unmultiplied(237, 237, 237, 145));
    let track_col = state
        .extended_ini
        .slider_track_override()
        .map(|(r, g, b)| Color32::from_rgb(r, g, b))
        .unwrap_or(theme::BG_APP);

    let outer_r = radius * 0.56;
    let inner_r = radius * 0.48;
    for &p in &[p0, p2] {
        painter.circle_filled(p, outer_r, border_col);
    }
    painter.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(outer_r * 2.0, border_col),
    ));
    for &p in &[p0, p2] {
        painter.circle_filled(p, inner_r, track_col);
    }
    painter.add(egui::Shape::line(
        pts,
        Stroke::new(inner_r * 2.0, track_col),
    ));

    let bt = ((time * 1.5).sin() as f32 + 1.0) * 0.5;
    let omt = 1.0 - bt;
    let ball_pos = pos2(
        omt * omt * p0.x + 2.0 * omt * bt * p1.x + bt * bt * p2.x,
        omt * omt * p0.y + 2.0 * omt * bt * p1.y + bt * bt * p2.y,
    );

    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if !matches!(
        state.slot_source(ComponentSlot::SliderFollowCircle),
        SlotSource::None
    ) {
        if let Some(tex) =
            textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::SliderFollowCircle)
        {
            painter.image(
                tex.handle.id(),
                Rect::from_center_size(ball_pos, vec2(radius * 1.65, radius * 1.65)),
                uv,
                Color32::from_rgba_unmultiplied(255, 255, 255, 110),
            );
        } else {
            painter.circle_stroke(
                ball_pos,
                radius * 0.80,
                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 85)),
            );
        }
    }

    let ball_tint = if state.extended_ini.allow_slider_ball_tint().unwrap_or(false) {
        combo_tint
    } else if let Some((r, g, b)) = state.extended_ini.slider_ball() {
        Color32::from_rgb(r, g, b)
    } else {
        Color32::WHITE
    };

    if let Some(tex) = textures.get_or_load_slot_full(ui.ctx(), state, ComponentSlot::SliderBall) {
        painter.image(
            tex.handle.id(),
            Rect::from_center_size(ball_pos, vec2(radius * 0.92, radius * 0.92)),
            uv,
            ball_tint,
        );
    } else {
        painter.circle_stroke(ball_pos, radius * 0.44, Stroke::new(3.0_f32, ball_tint));
    }
}

fn render_hit_error_bar(ui: &mut egui::Ui, history: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(vec2(176.0, 16.0), egui::Sense::hover());
    let painter = ui.painter();
    let cy = rect.center().y;
    let bar_h = 3.0;

    let w = rect.width();
    let draw_zone = |x0_frac: f32, x1_frac: f32, color: Color32| {
        let zr = Rect::from_min_max(
            pos2(rect.min.x + w * x0_frac, cy - bar_h * 0.5),
            pos2(rect.min.x + w * x1_frac, cy + bar_h * 0.5),
        );
        painter.rect_filled(zr, Rounding::same(1.5), color);
    };
    draw_zone(0.0, 1.0, Color32::from_rgba_unmultiplied(217, 160, 91, 110));
    draw_zone(
        0.22,
        0.78,
        Color32::from_rgba_unmultiplied(76, 195, 138, 135),
    );
    draw_zone(
        0.40,
        0.60,
        Color32::from_rgba_unmultiplied(96, 165, 250, 175),
    );

    painter.rect_filled(
        Rect::from_center_size(rect.center(), vec2(2.0, 12.0)),
        Rounding::same(1.0),
        theme::ACCENT,
    );

    let len = history.len().max(1);
    for (i, &offset_ms) in history.iter().enumerate() {
        let frac = (0.5 + (offset_ms / 150.0) * 0.5).clamp(0.02, 0.98);
        let alpha = ((0.25 + ((i + 1) as f32 / len as f32) * 0.75) * 255.0) as u8;
        let x = rect.min.x + w * frac;
        painter.rect_filled(
            Rect::from_center_size(pos2(x, cy), vec2(2.0, 11.0)),
            Rounding::same(1.0),
            Color32::from_rgba_unmultiplied(237, 237, 237, alpha),
        );
    }
}

fn render_gameplay_slot_rail(ui: &mut egui::Ui, state: &mut AppState, textures: &mut TextureCache) {
    let gp_subgroups = [
        ComponentSubgroup::CursorElements,
        ComponentSubgroup::HitCircles,
        ComponentSubgroup::HitJudgements,
        ComponentSubgroup::ComboNumbers,
        ComponentSubgroup::Sliders,
        ComponentSubgroup::Spinners,
    ];

    egui::Frame::none()
        .fill(theme::BG_CARD)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;

            let cur_sub_modified = state
                .active_gameplay_subgroup
                .slots()
                .iter()
                .any(|s| !matches!(state.slot_source(*s), SlotSource::Base));

            // Subgroup tabs + conditional Reset button
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for sub in gp_subgroups {
                    let slots = sub.slots();
                    let mod_count = slots
                        .iter()
                        .filter(|s| !matches!(state.slot_source(**s), SlotSource::Base))
                        .count();
                    let active = state.active_gameplay_subgroup == sub;

                    let mut job = egui::text::LayoutJob::default();
                    job.append(
                        short_subgroup_name(sub),
                        0.0,
                        egui::TextFormat {
                            font_id: FontId::proportional(12.0),
                            color: if active {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_SECONDARY
                            },
                            ..Default::default()
                        },
                    );
                    let count_str = if mod_count > 0 {
                        format!("  {mod_count}")
                    } else {
                        format!("  {}", slots.len())
                    };
                    job.append(
                        &count_str,
                        0.0,
                        egui::TextFormat {
                            font_id: FontId::monospace(11.5),
                            color: if mod_count > 0 {
                                theme::ACCENT
                            } else {
                                theme::TEXT_MUTED
                            },
                            ..Default::default()
                        },
                    );

                    let btn = egui::Button::new(job)
                        .fill(if active {
                            theme::BG_RAISED
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            theme::hairline_strong_stroke()
                        } else {
                            Stroke::NONE
                        })
                        .rounding(Rounding::same(6.0))
                        .min_size(vec2(0.0, 28.0));

                    if ui.add(btn).clicked() {
                        state.active_gameplay_subgroup = sub;
                        if !slots.contains(&state.inspected_slot) {
                            if let Some(&first) = slots.first() {
                                state.inspected_slot = first;
                            }
                        }
                    }
                }

                if cur_sub_modified {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new("Reset")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        )
                        .fill(theme::BG_RAISED)
                        .stroke(theme::hairline_stroke())
                        .rounding(Rounding::same(6.0))
                        .min_size(vec2(0.0, 28.0));
                        if ui
                            .add(btn)
                            .on_hover_text("Reset slots in this group to base skin")
                            .clicked()
                        {
                            state.reset_subgroup_to_base(state.active_gameplay_subgroup);
                        }
                    });
                }
            });

            // Horizontal row of uniform 44px slot tiles
            let slots = state.active_gameplay_subgroup.slots();
            egui::ScrollArea::horizontal()
                .id_salt("gameplay_slot_rail_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for slot in slots {
                            render_slot_rail_tile(ui, state, textures, slot);
                        }
                    });
                });
        });
}

fn render_slot_rail_tile(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    slot: ComponentSlot,
) {
    let selected = state.inspected_slot == slot;
    let src = state.slot_source(slot);

    let source_label = short_source_label(state, &src);
    let tile_w =
        (slot.display_name().len().max(source_label.len()) as f32 * 6.8 + 52.0).clamp(124.0, 210.0);

    let (rect, resp) = ui.allocate_exact_size(vec2(tile_w, 44.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, stroke) = if selected {
            (theme::BG_RAISED, theme::accent_stroke())
        } else if resp.hovered() {
            (theme::BG_RAISED, theme::hairline_strong_stroke())
        } else {
            (theme::BG_APP, theme::hairline_stroke())
        };
        ui.painter().rect(rect, Rounding::same(8.0), fill, stroke);

        let thumb_rect =
            Rect::from_min_size(pos2(rect.min.x + 8.0, rect.min.y + 8.0), vec2(28.0, 28.0));
        theme::draw_optical_checkerboard(ui.painter(), thumb_rect, ui.clip_rect(), 7.0);
        if let Some(tex) = textures.get_or_load_slot_thumb(ui.ctx(), state, slot, 96) {
            theme::draw_fitted_texture(ui.painter(), &tex.handle, thumb_rect.shrink(2.0));
        } else {
            let placeholder = if textures.is_slot_pending(state, slot, Some(96)) {
                "…"
            } else {
                "—"
            };
            ui.painter().text(
                thumb_rect.center(),
                egui::Align2::CENTER_CENTER,
                placeholder,
                FontId::proportional(11.0),
                theme::TEXT_MUTED,
            );
        }
        ui.painter()
            .rect_stroke(thumb_rect, Rounding::same(4.0), theme::hairline_stroke());

        let tx = thumb_rect.max.x + 8.0;
        let has_dot = !matches!(src, SlotSource::Base);
        if has_dot {
            let dot_col = if matches!(src, SlotSource::None) {
                theme::WARNING
            } else {
                theme::ACCENT
            };
            ui.painter()
                .circle_filled(pos2(tx + 3.0, rect.min.y + 15.0), 3.0, dot_col);
        }
        let name_x = if has_dot { tx + 10.0 } else { tx };
        ui.painter().text(
            pos2(name_x, rect.min.y + 15.0),
            egui::Align2::LEFT_CENTER,
            truncate_text(slot.display_name(), 20),
            FontId::proportional(12.0),
            if selected {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            },
        );
        ui.painter().text(
            pos2(tx, rect.min.y + 31.0),
            egui::Align2::LEFT_CENTER,
            truncate_text(&source_label, 18),
            FontId::monospace(11.0),
            theme::TEXT_MUTED,
        );
    }

    if resp.clicked() {
        state.select_slot(slot);
    }
}

// ==================== 2. HUD SPATIAL STAGE ====================

fn render_hud_stage(ui: &mut egui::Ui, state: &mut AppState, textures: &mut TextureCache) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("HUD & playfield")
                .size(15.0)
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("7 slots  ·  3 subgroups")
                    .font(FontId::monospace(12.0))
                    .color(theme::TEXT_MUTED),
            );
        });
    });

    ui.add_space(12.0);

    egui::Frame::none()
        .fill(theme::BG_DEEP)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(20.0))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.vertical(|ui| {
                // Top row: Health bar (left) + Score digits (right)
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            render_hud_slot_card(
                                ui,
                                state,
                                textures,
                                ComponentSlot::ScorebarBg,
                                vec2(240.0, 44.0),
                            );
                            render_hud_slot_card(
                                ui,
                                state,
                                textures,
                                ComponentSlot::ScorebarKi,
                                vec2(56.0, 44.0),
                            );
                        });
                        render_hud_slot_card(
                            ui,
                            state,
                            textures,
                            ComponentSlot::ScorebarColour,
                            vec2(240.0, 28.0),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        render_hud_slot_card(
                            ui,
                            state,
                            textures,
                            ComponentSlot::ScoreNumbers,
                            vec2(190.0, 52.0),
                        );
                    });
                });

                ui.add_space(28.0);

                // Center: osu!lazer HUD Layout (MainHUDComponents.json / Playfield.json / SongSelect.json)
                ui.vertical_centered(|ui| {
                    let selected = state.inspected_slot == ComponentSlot::HudLayout;
                    let src = state.slot_source(ComponentSlot::HudLayout);
                    let json_names = active_hud_json_names(state);

                    let files_line = if json_names.is_empty() {
                        "No HUD layout JSON files".to_string()
                    } else {
                        json_names.join(" · ")
                    };

                    let status = match &src {
                        SlotSource::None => "Disabled (uses default osu!lazer HUD)".to_string(),
                        SlotSource::Donor(id) => state
                            .installed_skins
                            .iter()
                            .find(|s| &s.id == id)
                            .map(|s| format!("From {}", s.name))
                            .unwrap_or_else(|| "Donor HUD layout".to_string()),
                        SlotSource::CustomFile(p) => format!(
                            "Custom: {}",
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("MainHUDComponents.json")
                        ),
                        SlotSource::Base => state
                            .base_skin()
                            .map(|s| format!("From {}", s.name))
                            .unwrap_or_else(|| "From base skin".to_string()),
                    };

                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(380.0, 88.0), egui::Sense::click());
                    let fill = if selected || resp.hovered() {
                        theme::BG_RAISED
                    } else {
                        theme::BG_CARD
                    };
                    let stroke = if selected {
                        theme::accent_stroke()
                    } else {
                        theme::hairline_strong_stroke()
                    };
                    ui.painter().rect(rect, Rounding::same(12.0), fill, stroke);
                    ui.painter().text(
                        pos2(rect.center().x, rect.min.y + 22.0),
                        egui::Align2::CENTER_CENTER,
                        "osu!lazer HUD layout",
                        FontId::proportional(14.0),
                        theme::TEXT_PRIMARY,
                    );
                    ui.painter().text(
                        pos2(rect.center().x, rect.min.y + 45.0),
                        egui::Align2::CENTER_CENTER,
                        truncate_text(&files_line, 48),
                        FontId::monospace(11.5),
                        if json_names.is_empty() {
                            theme::TEXT_MUTED
                        } else {
                            theme::TEXT_SECONDARY
                        },
                    );
                    ui.painter().text(
                        pos2(rect.center().x, rect.min.y + 66.0),
                        egui::Align2::CENTER_CENTER,
                        truncate_text(&status, 42),
                        FontId::proportional(12.0),
                        match &src {
                            SlotSource::None => theme::WARNING,
                            SlotSource::Donor(_) | SlotSource::CustomFile(_) => theme::ACCENT,
                            SlotSource::Base => theme::TEXT_MUTED,
                        },
                    );
                    if resp.clicked() {
                        state.select_slot(ComponentSlot::HudLayout);
                    }
                });

                ui.add_space(28.0);

                // Bottom-right: Input overlay
                ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM), |ui| {
                    render_hud_slot_card(
                        ui,
                        state,
                        textures,
                        ComponentSlot::InputOverlayKey,
                        vec2(84.0, 56.0),
                    );
                    render_hud_slot_card(
                        ui,
                        state,
                        textures,
                        ComponentSlot::InputOverlayBackground,
                        vec2(120.0, 56.0),
                    );
                });
            });
        });
}

fn render_hud_slot_card(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    slot: ComponentSlot,
    preview_size: egui::Vec2,
) {
    let selected = state.inspected_slot == slot;
    let src = state.slot_source(slot);
    let card_size = vec2(preview_size.x + 24.0, preview_size.y + 44.0);
    let (rect, resp) = ui.allocate_exact_size(card_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let fill = if selected || resp.hovered() {
            theme::BG_RAISED
        } else {
            theme::BG_CARD
        };
        let stroke = if selected {
            theme::accent_stroke()
        } else {
            theme::hairline_stroke()
        };
        ui.painter().rect(rect, Rounding::same(12.0), fill, stroke);

        let has_dot = !matches!(src, SlotSource::Base);
        if has_dot {
            let dot_col = if matches!(src, SlotSource::None) {
                theme::WARNING
            } else {
                theme::ACCENT
            };
            ui.painter()
                .circle_filled(pos2(rect.max.x - 14.0, rect.min.y + 18.0), 3.0, dot_col);
        }

        ui.painter().text(
            pos2(rect.min.x + 12.0, rect.min.y + 18.0),
            egui::Align2::LEFT_CENTER,
            truncate_text(slot.display_name(), 22),
            FontId::proportional(12.0),
            theme::TEXT_PRIMARY,
        );

        let p_rect = Rect::from_min_size(pos2(rect.min.x + 12.0, rect.min.y + 32.0), preview_size);
        theme::draw_optical_checkerboard(ui.painter(), p_rect, ui.clip_rect(), 8.0);
        if let Some(tex) = textures.get_or_load_slot_thumb(ui.ctx(), state, slot, 256) {
            theme::draw_fitted_texture(ui.painter(), &tex.handle, p_rect.shrink(4.0));
        } else {
            let placeholder = if textures.is_slot_pending(state, slot, Some(256)) {
                "Loading…"
            } else {
                slot.primary_filename()
            };
            ui.painter().text(
                p_rect.center(),
                egui::Align2::CENTER_CENTER,
                placeholder,
                FontId::monospace(11.0),
                theme::TEXT_MUTED,
            );
        }
        ui.painter()
            .rect_stroke(p_rect, Rounding::same(4.0), theme::hairline_stroke());
    }

    if resp.clicked() {
        state.select_slot(slot);
    }
}

// ==================== 3. MENUS & SCREENS STAGE ====================

fn render_menus_stage(ui: &mut egui::Ui, state: &mut AppState, textures: &mut TextureCache) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Menus & screens")
                .size(15.0)
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("13 slots  ·  4 subgroups")
                    .font(FontId::monospace(12.0))
                    .color(theme::TEXT_MUTED),
            );
        });
    });

    ui.add_space(12.0);

    let subgroups = ComponentSubgroup::subgroups_for_category(ComponentCategory::Interface);
    egui::ScrollArea::vertical()
        .id_salt("menus_stage_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for pair in subgroups.chunks(2) {
                ui.columns(2, |cols| {
                    for (ci, &sub) in pair.iter().enumerate() {
                        render_menu_subgroup_card(&mut cols[ci], state, textures, sub);
                    }
                });
            }
        });
}

fn render_menu_subgroup_card(
    ui: &mut egui::Ui,
    state: &mut AppState,
    textures: &mut TextureCache,
    sub: ComponentSubgroup,
) {
    let slots = sub.slots();
    egui::Frame::none()
        .fill(theme::BG_CARD)
        .stroke(theme::hairline_stroke())
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(short_subgroup_name(sub))
                        .size(14.0)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{}", slots.len()))
                            .font(FontId::monospace(12.0))
                            .color(theme::TEXT_MUTED),
                    );
                });
            });
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.y = 8.0;

            let row_w = ui.available_width();
            for slot in slots {
                let selected = state.inspected_slot == slot;
                let src = state.slot_source(slot);

                let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 48.0), egui::Sense::click());
                if ui.is_rect_visible(rect) {
                    let (fill, stroke) = if selected {
                        (theme::BG_RAISED, theme::accent_stroke())
                    } else if resp.hovered() {
                        (theme::BG_RAISED, theme::hairline_strong_stroke())
                    } else {
                        (theme::BG_APP, theme::hairline_stroke())
                    };
                    ui.painter().rect(rect, Rounding::same(8.0), fill, stroke);

                    let thumb_rect = Rect::from_min_size(
                        pos2(rect.min.x + 8.0, rect.min.y + 8.0),
                        vec2(48.0, 32.0),
                    );
                    theme::draw_optical_checkerboard(ui.painter(), thumb_rect, ui.clip_rect(), 8.0);
                    if let Some(tex) = textures.get_or_load_slot_thumb(ui.ctx(), state, slot, 160) {
                        theme::draw_fitted_texture(
                            ui.painter(),
                            &tex.handle,
                            thumb_rect.shrink(3.0),
                        );
                    } else {
                        let placeholder = if textures.is_slot_pending(state, slot, Some(160)) {
                            "…"
                        } else {
                            "—"
                        };
                        ui.painter().text(
                            thumb_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            placeholder,
                            FontId::proportional(11.0),
                            theme::TEXT_MUTED,
                        );
                    }
                    ui.painter().rect_stroke(
                        thumb_rect,
                        Rounding::same(4.0),
                        theme::hairline_stroke(),
                    );

                    let tx = thumb_rect.max.x + 12.0;
                    ui.painter().text(
                        pos2(tx, rect.min.y + 17.0),
                        egui::Align2::LEFT_CENTER,
                        truncate_text(slot.display_name(), 22),
                        FontId::proportional(12.5),
                        theme::TEXT_PRIMARY,
                    );
                    ui.painter().text(
                        pos2(tx, rect.min.y + 33.0),
                        egui::Align2::LEFT_CENTER,
                        slot.primary_filename(),
                        FontId::monospace(11.0),
                        theme::TEXT_MUTED,
                    );

                    let status_col = match &src {
                        SlotSource::Base => theme::TEXT_MUTED,
                        SlotSource::None => theme::WARNING,
                        SlotSource::Donor(_) | SlotSource::CustomFile(_) => theme::ACCENT,
                    };
                    ui.painter().text(
                        pos2(rect.max.x - 12.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        truncate_text(&short_source_label(state, &src), 12),
                        FontId::proportional(11.5),
                        status_col,
                    );
                }

                if resp.clicked() {
                    state.select_slot(slot);
                }
            }
        });
}

// ==================== 4. AUDIO PAD STAGE ====================

fn render_audio_stage(ui: &mut egui::Ui, state: &mut AppState, audio: &AudioPlayer) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Audio")
                .size(15.0)
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("13 slots  ·  2 subgroups")
                    .font(FontId::monospace(12.0))
                    .color(theme::TEXT_MUTED),
            );
        });
    });

    ui.add_space(12.0);

    let subgroups = ComponentSubgroup::subgroups_for_category(ComponentCategory::Audio);
    egui::ScrollArea::vertical()
        .id_salt("audio_stage_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for &sub in subgroups {
                ui.label(
                    egui::RichText::new(sub.display_name())
                        .size(14.0)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(8.0);

                let slots = sub.slots();
                for row_slots in slots.chunks(3) {
                    ui.columns(3, |cols| {
                        for (ci, &slot) in row_slots.iter().enumerate() {
                            render_audio_pad_card(&mut cols[ci], state, audio, slot);
                        }
                    });
                    ui.add_space(8.0);
                }
                ui.add_space(12.0);
            }
        });
}

fn render_audio_pad_card(
    ui: &mut egui::Ui,
    state: &mut AppState,
    audio: &AudioPlayer,
    slot: ComponentSlot,
) {
    let selected = state.inspected_slot == slot;
    let src = state.slot_source(slot);
    let is_none = matches!(src, SlotSource::None);
    let is_playing = audio.is_playing_slot(slot);

    let card_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, 84.0), egui::Sense::click());

    let play_rect =
        Rect::from_min_size(pos2(rect.max.x - 40.0, rect.min.y + 12.0), vec2(28.0, 28.0));
    let play_resp = ui.interact(
        play_rect,
        ui.id().with(("audio_pad_play", slot)),
        egui::Sense::click(),
    );

    if ui.is_rect_visible(rect) {
        let (fill, stroke) = if selected {
            (theme::BG_RAISED, theme::accent_stroke())
        } else if resp.hovered() {
            (theme::BG_RAISED, theme::hairline_strong_stroke())
        } else {
            (theme::BG_CARD, theme::hairline_stroke())
        };
        ui.painter().rect(rect, Rounding::same(12.0), fill, stroke);

        ui.painter().text(
            pos2(rect.min.x + 12.0, rect.min.y + 20.0),
            egui::Align2::LEFT_CENTER,
            truncate_text(slot.display_name(), 18),
            FontId::proportional(13.0),
            theme::TEXT_PRIMARY,
        );
        ui.painter().text(
            pos2(rect.min.x + 12.0, rect.min.y + 38.0),
            egui::Align2::LEFT_CENTER,
            slot.primary_filename(),
            FontId::monospace(11.0),
            theme::TEXT_MUTED,
        );

        let play_fill = if is_none {
            theme::BG_DEEP
        } else if play_resp.hovered() {
            theme::BG_HOVER
        } else {
            theme::BG_APP
        };
        ui.painter().rect(
            play_rect,
            Rounding::same(6.0),
            play_fill,
            theme::hairline_stroke(),
        );
        let play_icon = if is_playing {
            egui_phosphor::regular::STOP
        } else {
            egui_phosphor::regular::PLAY
        };
        let play_col = if is_none {
            theme::TEXT_MUTED
        } else if is_playing {
            theme::ACCENT
        } else {
            theme::TEXT_PRIMARY
        };
        ui.painter().text(
            play_rect.center(),
            egui::Align2::CENTER_CENTER,
            play_icon,
            FontId::proportional(12.0),
            play_col,
        );

        let src_col = match &src {
            SlotSource::Base => theme::TEXT_MUTED,
            SlotSource::None => theme::WARNING,
            SlotSource::Donor(_) | SlotSource::CustomFile(_) => theme::ACCENT,
        };
        ui.painter().text(
            pos2(rect.min.x + 12.0, rect.max.y - 16.0),
            egui::Align2::LEFT_CENTER,
            truncate_text(&short_source_label(state, &src), 22),
            FontId::proportional(12.0),
            src_col,
        );
    }

    if play_resp.clicked() && !is_none {
        let path = resolve_slot_file_path(state, slot);
        audio.toggle_slot(slot, path.as_deref());
    } else if resp.clicked() {
        state.select_slot(slot);
    }
}

fn short_source_label(state: &AppState, src: &SlotSource) -> String {
    match src {
        SlotSource::Base => "Base".to_string(),
        SlotSource::None => "Disabled".to_string(),
        SlotSource::CustomFile(p) => p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Custom")
            .to_string(),
        SlotSource::Donor(id) => state
            .installed_skins
            .iter()
            .find(|s| &s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Donor".to_string()),
    }
}
