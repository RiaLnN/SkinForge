use eframe::egui::{self, pos2, vec2, Color32, FontId, Margin, Rect, Rounding, Stroke};

// Graphite Dark neutral ramp (unslop tokens)
pub const BG_DEEP: Color32 = Color32::from_rgb(15, 15, 16); // #0f0f10
pub const BG_APP: Color32 = Color32::from_rgb(20, 20, 21); // #141415
pub const BG_CARD: Color32 = Color32::from_rgb(25, 25, 27); // #19191b
pub const BG_RAISED: Color32 = Color32::from_rgb(35, 35, 37); // #232325
pub const BG_HOVER: Color32 = Color32::from_rgb(43, 43, 46); // #2b2b2e

// Quiet hairlines (primary text #ededed at 8% and 16%)
pub const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(19, 19, 19, 20);
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgba_premultiplied(38, 38, 38, 41);

// Exactly three text roles from the graphite ramp
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(237, 237, 237); // #ededed
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(161, 161, 166); // #a1a1a6
pub const TEXT_MUTED: Color32 = Color32::from_rgb(133, 133, 139); // #85858b

// Single osu! coral-rose accent (toned to sit cleanly inside graphite)
pub const ACCENT: Color32 = Color32::from_rgb(224, 90, 151); // #e05a97
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(184, 74, 124);

// Toned semantic colors
pub const POSITIVE: Color32 = Color32::from_rgb(76, 195, 138); // #4cc38a
pub const WARNING: Color32 = Color32::from_rgb(217, 160, 91); // #d9a05b
pub const NEGATIVE: Color32 = Color32::from_rgb(229, 72, 77); // #e5484d
pub const INFO_BLUE: Color32 = Color32::from_rgb(96, 165, 250); // #60a5fa

// Darkroom optical checkerboard for sprite inspection
pub const CHECKER_A: Color32 = Color32::from_rgb(17, 17, 19); // #111113
pub const CHECKER_B: Color32 = Color32::from_rgb(25, 25, 28); // #19191c

pub fn hairline_stroke() -> Stroke {
    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 20))
}

pub fn hairline_strong_stroke() -> Stroke {
    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(237, 237, 237, 42))
}

pub fn accent_stroke() -> Stroke {
    Stroke::new(1.0_f32, ACCENT_BORDER)
}

/// Applies the Graphite Dark studio theme on a 4px grid with quiet hairlines.
pub fn apply_studio_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.interaction.selectable_labels = false;
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.window_margin = Margin::same(16.0);

    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = BG_APP;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_DEEP;
    visuals.faint_bg_color = BG_CARD;
    visuals.window_stroke = hairline_strong_stroke();
    visuals.window_rounding = Rounding::same(16.0);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: vec2(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };

    // Non-interactive
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = hairline_stroke();
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    // Inactive controls
    visuals.widgets.inactive.bg_fill = BG_RAISED;
    visuals.widgets.inactive.weak_bg_fill = BG_RAISED;
    visuals.widgets.inactive.bg_stroke = hairline_stroke();
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    // Hovered controls
    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = hairline_strong_stroke();
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    // Active / pressed controls
    visuals.widgets.active.bg_fill = BG_HOVER;
    visuals.widgets.active.weak_bg_fill = BG_HOVER;
    visuals.widgets.active.bg_stroke = accent_stroke();
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    // Open popup header
    visuals.widgets.open.bg_fill = BG_RAISED;
    visuals.widgets.open.weak_bg_fill = BG_RAISED;
    visuals.widgets.open.bg_stroke = hairline_strong_stroke();
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.rounding = Rounding::same(8.0);

    // Selection (quiet surface step + accent stroke)
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(224, 90, 151, 56);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    style.visuals = visuals;
    ctx.set_style(style);
}

/// Draws a viewport-clipped darkroom checkerboard inside `rect`.
pub fn draw_optical_checkerboard(
    painter: &egui::Painter,
    rect: Rect,
    clip_rect: Rect,
    base_tile: f32,
) {
    let visible = rect.intersect(clip_rect);
    if !visible.is_positive() {
        return;
    }

    let mut check = base_tile.max(4.0);
    let est_cells = (visible.width() / check).ceil() * (visible.height() / check).ceil();
    if est_cells > 1600.0 {
        check *= (est_cells / 1600.0).sqrt().ceil();
    }

    let c_start = ((visible.min.x - rect.min.x) / check).floor().max(0.0) as usize;
    let c_end = ((visible.max.x - rect.min.x) / check).ceil().max(0.0) as usize;
    let r_start = ((visible.min.y - rect.min.y) / check).floor().max(0.0) as usize;
    let r_end = ((visible.max.y - rect.min.y) / check).ceil().max(0.0) as usize;

    for r in r_start..r_end {
        for c in c_start..c_end {
            let col = if (r + c) % 2 == 0 {
                CHECKER_A
            } else {
                CHECKER_B
            };
            let cell = Rect::from_min_max(
                pos2(
                    (rect.min.x + c as f32 * check).max(visible.min.x),
                    (rect.min.y + r as f32 * check).max(visible.min.y),
                ),
                pos2(
                    (rect.min.x + (c + 1) as f32 * check).min(visible.max.x),
                    (rect.min.y + (r + 1) as f32 * check).min(visible.max.y),
                ),
            );
            if cell.is_positive() {
                painter.rect_filled(cell, 0.0, col);
            }
        }
    }
}

/// Quiet segmented control item inside a recessed `#0f0f10` track (`2px` padding, `6px` inner radius).
pub fn segmented_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    let (fill, stroke, text_col) = if active {
        (BG_RAISED, hairline_strong_stroke(), TEXT_PRIMARY)
    } else {
        (Color32::TRANSPARENT, Stroke::NONE, TEXT_MUTED)
    };
    let btn = egui::Button::new(egui::RichText::new(label).size(12.5).color(text_col))
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(6.0))
        .min_size(vec2(0.0, 28.0));
    ui.add(btn)
}

/// Recessed segmented control track (`#0f0f10`, `8px` outer radius, `2px` inner margin).
pub fn segmented_track(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(BG_DEEP)
        .stroke(hairline_stroke())
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(add_contents);
        });
}

/// Off-white primary action button on dark graphite (`#ededed` fill, `#0f0f10` text).
pub fn primary_button(ui: &mut egui::Ui, label: &str, min_h: f32) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).size(13.0).color(BG_DEEP))
        .fill(TEXT_PRIMARY)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(8.0))
        .min_size(vec2(0.0, min_h));
    ui.add(btn)
}

/// Quiet secondary control button (`#232325` fill, 8% hairline, `32px` height).
pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).size(12.0).color(TEXT_PRIMARY))
        .fill(BG_RAISED)
        .stroke(hairline_stroke())
        .rounding(Rounding::same(8.0))
        .min_size(vec2(0.0, 32.0));
    ui.add(btn)
}

/// Renders a quiet keyboard shortcut keycap (`Space`, `Esc`).
pub fn keycap(ui: &mut egui::Ui, label: &str) {
    egui::Frame::none()
        .fill(BG_RAISED)
        .stroke(hairline_stroke())
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(FontId::monospace(11.5))
                    .color(TEXT_SECONDARY),
            );
        });
}

/// Draws a sprite texture fitted inside `target_rect` preserving aspect ratio.
pub fn draw_fitted_texture(painter: &egui::Painter, tex: &egui::TextureHandle, target_rect: Rect) {
    let tex_size = tex.size_vec2();
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 {
        return;
    }
    let scale = (target_rect.width() / tex_size.x)
        .min(target_rect.height() / tex_size.y)
        .min(2.0);
    let draw_size = (tex_size * scale).clamp(vec2(4.0, 4.0), target_rect.size());
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(
        tex.id(),
        Rect::from_center_size(target_rect.center(), draw_size),
        uv,
        Color32::WHITE,
    );
}
