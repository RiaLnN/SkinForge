use skinforge_core::bridge::{RealmBridge, Skin};
use skinforge_core::mixer::{self, LaunchTarget, ManifestMixPlan};
use skinforge_core::paths::{self, find_realm_bridge_binary};
use skinforge_core::skin_ini::SkinIni;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use crate::app::AppEvent;

pub struct ExportOskTask {
    pub plan: ManifestMixPlan,
    pub combo_colours: Vec<(u8, u8, u8)>,
    pub installed_skins: Vec<Skin>,
    pub files_dir: Option<PathBuf>,
    pub stable_root: Option<PathBuf>,
    pub output_path: PathBuf,
    pub launch_target: LaunchTarget,
    pub extended_ini: SkinIni,
}

pub enum WorkerTask {
    LoadSkins {
        custom_lazer_root: Option<PathBuf>,
        custom_stable_root: Option<PathBuf>,
    },
    ExportOsk(Box<ExportOskTask>),
}

pub fn run_worker(rx: Receiver<WorkerTask>, tx: Sender<AppEvent>) {
    while let Ok(task) = rx.recv() {
        match task {
            WorkerTask::LoadSkins {
                custom_lazer_root,
                custom_stable_root,
            } => {
                let mut combined_skins: Vec<Skin> = Vec::new();
                let mut found_any_source = false;
                let mut warnings: Vec<String> = Vec::new();

                let had_custom_lazer = custom_lazer_root.is_some();
                let had_custom_stable = custom_stable_root.is_some();

                // 1. Discover osu!lazer skins (strictly read-only via realm-bridge)
                match paths::resolve_lazer_root_with_override(custom_lazer_root) {
                    Ok(installation) => {
                        let _ = tx.send(AppEvent::LazerInstallationUpdated(Some(
                            installation.clone(),
                        )));
                        match find_realm_bridge_binary() {
                            Some(bin) => match RealmBridge::new(bin) {
                                Ok(bridge) => match bridge.dump_skins(&installation.client_realm) {
                                    Ok(skins) => {
                                        found_any_source = true;
                                        combined_skins.extend(skins);
                                    }
                                    Err(err) => {
                                        warnings.push(format!(
                                            "Failed to read osu!lazer Realm DB: {err}"
                                        ));
                                    }
                                },
                                Err(err) => {
                                    warnings
                                        .push(format!("Failed to initialize RealmBridge: {err}"));
                                }
                            },
                            None => {
                                warnings.push(
                                    "realm-bridge binary not found for osu!lazer skin loading."
                                        .to_string(),
                                );
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(AppEvent::LazerInstallationUpdated(None));
                        if had_custom_lazer {
                            warnings.push(format!("Invalid osu!lazer folder: {err}"));
                        }
                    }
                }

                // 2. Discover osu!stable skins (if available)
                match paths::resolve_stable_root_with_override(custom_stable_root) {
                    Some(stable_inst) => {
                        let _ = tx.send(AppEvent::StableInstallationUpdated(Some(
                            stable_inst.clone(),
                        )));
                        let stable_skins = paths::scan_stable_skins(&stable_inst.skins_dir);
                        found_any_source = true;
                        combined_skins.extend(stable_skins);
                    }
                    None => {
                        let _ = tx.send(AppEvent::StableInstallationUpdated(None));
                        if had_custom_stable {
                            warnings.push(
                                "Selected osu!stable folder does not contain a 'Skins' directory."
                                    .to_string(),
                            );
                        }
                    }
                }

                let warning = if warnings.is_empty() {
                    None
                } else {
                    Some(warnings.join(" | "))
                };

                if found_any_source {
                    let _ = tx.send(AppEvent::SkinsLoaded(Ok((combined_skins, warning))));
                } else if let Some(err) = warning {
                    let _ = tx.send(AppEvent::SkinsLoaded(Err(err)));
                } else {
                    let _ = tx.send(AppEvent::SkinsLoaded(Err(
                        "Neither osu!lazer nor osu!stable skin directory was found. Use the folder buttons in the sidebar to select your osu! folder."
                            .to_string(),
                    )));
                }
            }
            WorkerTask::ExportOsk(task) => {
                let result = execute_export_osk(
                    &task.plan,
                    &task.combo_colours,
                    &task.installed_skins,
                    task.files_dir.as_deref(),
                    task.stable_root.as_deref(),
                    &task.output_path,
                    task.launch_target,
                    &task.extended_ini,
                );
                let _ = tx.send(AppEvent::MixCompleted(result));
            }
        }
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn sanitize_skin_filename(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "Mixed_Skin".to_string()
    } else if is_windows_reserved_name(trimmed) {
        format!("{trimmed}_skin")
    } else {
        trimmed.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_export_osk(
    plan: &ManifestMixPlan,
    combo_colours: &[(u8, u8, u8)],
    installed_skins: &[Skin],
    files_dir: Option<&Path>,
    stable_root: Option<&Path>,
    output_path: &Path,
    launch_target: LaunchTarget,
    extended_ini: &SkinIni,
) -> Result<String, String> {
    let mut skin_ini = extended_ini.clone();
    skin_ini.set_general("Name", &plan.new_skin_name);
    skin_ini.set_general("Author", &plan.new_skin_creator);
    if skin_ini.general("Version").is_none() {
        skin_ini.set_general("Version", "latest");
    }
    skin_ini.set_combo_colours(combo_colours);

    // If ComboNumbers is overridden by a donor skin, normalize HitCirclePrefix to "default"
    // so custom subfolder/prefix overrides in the base skin's [Fonts] don't break digit rendering.
    if plan.slots.iter().any(|s| {
        s.slot == skinforge_core::categorize::ComponentSlot::ComboNumbers
            && matches!(s.source, skinforge_core::mixer::SlotSource::Donor(_))
    }) {
        skin_ini
            .get_or_create_section_mut("Fonts")
            .set("HitCirclePrefix", "default");
    }

    let serialized_ini = skin_ini.to_string();

    mixer::export_osk(
        files_dir,
        installed_skins,
        plan,
        Some(&serialized_ini),
        output_path,
    )
    .map_err(|e| format!("Failed to create .osk archive: {e}"))?;

    let filename_display = output_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();

    match launch_target {
        LaunchTarget::None => Ok(format!("Exported '{filename_display}'")),
        LaunchTarget::Lazer => {
            mixer::launch_osk_with_target(output_path, LaunchTarget::Lazer, stable_root).map_err(
                |e| format!("Exported '{filename_display}', but failed to open in osu!lazer: {e}"),
            )?;
            Ok(format!(
                "Exported '{filename_display}' and opened in osu!lazer"
            ))
        }
        LaunchTarget::Stable => {
            mixer::launch_osk_with_target(output_path, LaunchTarget::Stable, stable_root).map_err(
                |e| format!("Exported '{filename_display}', but failed to open in osu!stable: {e}"),
            )?;
            Ok(format!(
                "Exported '{filename_display}' and opened in osu!stable"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_skin_filename_handles_reserved_dots_and_control_chars() {
        assert_eq!(sanitize_skin_filename("CON"), "CON_skin");
        assert_eq!(sanitize_skin_filename("nul"), "nul_skin");
        assert_eq!(sanitize_skin_filename("My Skin..."), "My Skin");
        assert_eq!(sanitize_skin_filename("A/B:C\nD"), "A_B_CD");
        assert_eq!(sanitize_skin_filename("..."), "Mixed_Skin");
    }
}
