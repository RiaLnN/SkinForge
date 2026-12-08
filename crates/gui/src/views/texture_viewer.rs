use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Rounding};

use crate::state::AppState;
use crate::textures::TextureCache;
use crate::theme;

pub fn render_texture_viewer_window(
    ctx: &egui::Context,
    state: &mut AppState,
    textures: &mut TextureCache,
) {
    if !state.show_texture_viewer {
        return;
    }

    let mut is_open = state.show_texture_viewer;
    let slot = state.inspected_slot;
    let title = format!("{}  ·  {}", slot.display_name(), slot.primary_filename());

    egui::Window::new(title)
        .id(egui::Id::new("texture_viewer_window"))
        .open(&mut is_open)
        .default_size(vec2(560.0, 500.0))
        .min_size(vec2(360.0, 320.0))
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            let opt_tex = textures.get_or_load_slot_full(ctx, state, slot);
            let Some(tex) = opt_tex else {
                let pending = textures.is_slot_pending(state, slot, None);
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    if pending {
                        ui.spinner();
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Loading full-resolution texture…")
                                .size(13.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("No texture available for this slot")
                                .size(13.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });
                return;
            };

            let tex_size = tex.handle.size_vec2();
            let tex_id = tex.handle.id();
            let native_w = tex_size.x.max(1.0);
            let native_h = tex_size.y.max(1.0);

            // Top zoom bar
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{}×{} px", native_w as u32, native_h as u32))
                        .font(FontId::monospace(12.0))
                        .color(theme::TEXT_SECONDARY),
                );

                ui.add_space(8.0);

                theme::segmented_track(ui, |ui| {
                    let is_fit = state.texture_viewer_scale <= 0.001;
                    if theme::segmented_button(ui, is_fit, "Fit").clicked() {
                        state.texture_viewer_scale = 0.0;
                    }
                    let is_100 = (state.texture_viewer_scale - 1.0).abs() < 0.01;
                    if theme::segmented_button(ui, is_100, "100%").clicked() {
                        state.texture_viewer_scale = 1.0;
                    }
                    let is_200 = (state.texture_viewer_scale - 2.0).abs() < 0.01;
                    if theme::segmented_button(ui, is_200, "200%").clicked() {
                        state.texture_viewer_scale = 2.0;
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::keycap(ui, "Esc");
                    let mut zoom_pct = if state.texture_viewer_scale <= 0.001 {
                        100.0
                    } else {
                        (state.texture_viewer_scale * 100.0).round()
                    };
                    let label = if state.texture_viewer_scale <= 0.001 {
                        "Fit".to_string()
                    } else {
                        format!("{zoom_pct:.0}%")
                    };
                    ui.label(
                        egui::RichText::new(label)
                            .font(FontId::monospace(12.0))
                            .color(theme::TEXT_SECONDARY),
                    );
                    let slider = egui::Slider::new(&mut zoom_pct, 20.0..=400.0).show_value(false);
                    if ui.add_sized([104.0, 18.0], slider).changed() {
                        state.texture_viewer_scale = zoom_pct / 100.0;
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            let avail_size = ui.available_size();
            let draw_size = if state.texture_viewer_scale <= 0.001 {
                let padding = 24.0;
                let max_w = (avail_size.x - padding).max(48.0);
                let max_h = (avail_size.y - padding).max(48.0);
                let fit_scale = (max_w / native_w).min(max_h / native_h);
                tex_size * fit_scale
            } else {
                tex_size * state.texture_viewer_scale
            };

            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.centered_and_justified(|ui| {
                        let (rect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
                        if ui.is_rect_visible(rect) {
                            let painter = ui.painter();
                            theme::draw_optical_checkerboard(painter, rect, ui.clip_rect(), 16.0);
                            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                            painter.image(tex_id, rect, uv, Color32::WHITE);
                            painter.rect_stroke(
                                rect,
                                Rounding::same(4.0),
                                theme::hairline_strong_stroke(),
                            );
                        }
                    });
                });
        });

    state.show_texture_viewer = is_open;
}
