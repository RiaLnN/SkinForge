use eframe::egui::{self, Margin};
use skinforge_core::bridge::Skin;
use skinforge_core::paths::{LazerInstallation, StableInstallation};
use std::sync::mpsc::{Receiver, Sender};

use crate::audio::AudioPlayer;
use crate::state::AppState;
use crate::textures::TextureCache;
use crate::theme;
use crate::views::{export_bar, inspector, stage, texture_viewer, top_bar};
use crate::worker::{sanitize_skin_filename, ExportOskTask, WorkerTask};

pub enum AppEvent {
    LazerInstallationUpdated(Option<LazerInstallation>),
    StableInstallationUpdated(Option<StableInstallation>),
    SkinsLoaded(Result<(Vec<Skin>, Option<String>), String>),
    MixCompleted(Result<String, String>),
}

pub struct MixerApp {
    pub state: AppState,
    pub textures: TextureCache,
    pub logo_texture: Option<egui::TextureHandle>,
    pub audio: AudioPlayer,
    pub worker_tx: Sender<WorkerTask>,
    pub rx: Receiver<AppEvent>,
}

impl MixerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        worker_tx: Sender<WorkerTask>,
        rx: Receiver<AppEvent>,
    ) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        cc.egui_ctx.set_fonts(fonts);

        theme::apply_studio_theme(&cc.egui_ctx);

        let logo_texture = image::load_from_memory(include_bytes!("../../../docs/logo-64.png"))
            .ok()
            .map(|img| {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
                cc.egui_ctx.load_texture(
                    "skinforge_logo",
                    color_image,
                    egui::TextureOptions::LINEAR,
                )
            });

        Self {
            state: AppState {
                is_working: true,
                ..AppState::default()
            },
            textures: TextureCache::new(),
            logo_texture,
            audio: AudioPlayer::new(),
            worker_tx,
            rx,
        }
    }

    fn dispatch_export_osk(&mut self) {
        let Some(plan) = self.state.build_mix_plan() else {
            return;
        };

        let safe_name = sanitize_skin_filename(&plan.new_skin_name);
        let default_filename = format!("{safe_name}.osk");

        let mut dialog = rfd::FileDialog::new()
            .set_title("Export Mixed .osk Skin")
            .add_filter("osu! Skin Package (.osk)", &["osk"])
            .set_file_name(&default_filename);

        if let Some(lazer_root) = &self.state.lazer_root {
            let exports_dir = lazer_root.join("exports");
            let _ = std::fs::create_dir_all(&exports_dir);
            if exports_dir.is_dir() {
                dialog = dialog.set_directory(&exports_dir);
            }
        } else if let Some(stable_root) = &self.state.stable_root {
            if stable_root.is_dir() {
                dialog = dialog.set_directory(stable_root);
            }
        }

        if let Some(mut output_path) = dialog.save_file() {
            let has_osk_ext = output_path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("osk"));
            if !has_osk_ext {
                let mut os = output_path.into_os_string();
                os.push(".osk");
                output_path = std::path::PathBuf::from(os);
            }
            self.state.is_working = true;
            self.state.status_message = None;

            let task = ExportOskTask {
                plan,
                combo_colours: self.state.combo_colours.clone(),
                installed_skins: self.state.installed_skins.clone(),
                files_dir: self.state.files_dir.clone(),
                stable_root: self.state.stable_root.clone(),
                output_path,
                launch_target: self.state.launch_target,
                extended_ini: self.state.extended_ini.clone(),
            };
            let _ = self.worker_tx.send(WorkerTask::ExportOsk(Box::new(task)));
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                self.state.show_texture_viewer = false;
                self.state.show_library_popover = false;
            }
        });
    }
}

impl eframe::App for MixerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                AppEvent::LazerInstallationUpdated(Some(inst)) => {
                    self.state.lazer_root = Some(inst.root);
                    self.state.files_dir = Some(inst.files_dir);
                    self.state.client_realm_path = Some(inst.client_realm);
                }
                AppEvent::LazerInstallationUpdated(None) => {
                    self.state.lazer_root = None;
                    self.state.files_dir = None;
                    self.state.client_realm_path = None;
                }
                AppEvent::StableInstallationUpdated(Some(inst)) => {
                    self.state.stable_root = Some(inst.root);
                }
                AppEvent::StableInstallationUpdated(None) => {
                    self.state.stable_root = None;
                }
                AppEvent::SkinsLoaded(Ok((skins, warning))) => {
                    self.textures.clear();
                    self.state.set_installed_skins(skins);
                    self.state.status_message = warning.map(|w| (w, true));
                    self.state.is_working = false;
                }
                AppEvent::SkinsLoaded(Err(err)) => {
                    self.textures.clear();
                    self.state.set_installed_skins(Vec::new());
                    self.state.status_message = Some((err, true));
                    self.state.is_working = false;
                }
                AppEvent::MixCompleted(Ok(msg)) => {
                    self.state.status_message = Some((msg, false));
                    self.state.is_working = false;
                }
                AppEvent::MixCompleted(Err(err)) => {
                    self.state.status_message = Some((err, true));
                    self.state.is_working = false;
                }
            }
        }

        self.textures.poll_uploads(ctx);
        self.handle_shortcuts(ctx);

        // 1. Top Studio Bar (56px)
        let top_frame = egui::Frame::none()
            .fill(theme::BG_CARD)
            .stroke(theme::hairline_stroke())
            .inner_margin(Margin::symmetric(16.0, 12.0));

        let mut base_btn_rect = None;
        egui::TopBottomPanel::top("studio_top_bar")
            .exact_height(56.0)
            .frame(top_frame)
            .show(ctx, |ui| {
                base_btn_rect = top_bar::render_top_bar(
                    ui,
                    &mut self.state,
                    &self.audio,
                    self.logo_texture.as_ref(),
                );
            });

        // 2. Bottom Export Bar (56px)
        let bottom_frame = egui::Frame::none()
            .fill(theme::BG_CARD)
            .stroke(theme::hairline_stroke())
            .inner_margin(Margin::symmetric(16.0, 10.0));

        let mut should_export = false;
        egui::TopBottomPanel::bottom("studio_export_bar")
            .exact_height(56.0)
            .frame(bottom_frame)
            .show(ctx, |ui| {
                should_export = export_bar::render_export_bar(ui, &mut self.state);
            });

        if should_export {
            self.dispatch_export_osk();
        }

        // 3. Right Slot Inspector & Visual Donor Strip (368px)
        let inspector_frame = egui::Frame::none()
            .fill(theme::BG_CARD)
            .stroke(theme::hairline_stroke())
            .inner_margin(Margin::same(0.0));

        egui::SidePanel::right("studio_inspector_panel")
            .frame(inspector_frame)
            .default_width(368.0)
            .width_range(336.0..=432.0)
            .show(ctx, |ui| {
                inspector::render_inspector(ui, &mut self.state, &mut self.textures, &self.audio);
            });

        // 4. Center Stage (Gameplay / HUD / Menus / Audio / skin.ini)
        let stage_frame = egui::Frame::none()
            .fill(theme::BG_APP)
            .inner_margin(Margin::same(16.0));

        egui::CentralPanel::default()
            .frame(stage_frame)
            .show(ctx, |ui| {
                stage::render_stage(ui, &mut self.state, &mut self.textures, &self.audio);
            });

        // 5. Floating overlays: Skin Library Popover & Texture Viewer Modal
        top_bar::render_library_popover(
            ctx,
            base_btn_rect,
            &mut self.state,
            &mut self.textures,
            &self.worker_tx,
        );
        texture_viewer::render_texture_viewer_window(ctx, &mut self.state, &mut self.textures);
    }
}
