use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::bridge::Skin;
use crate::categorize::{self, ComponentCategory, ComponentInfo, ComponentSlot};
use crate::error::{CoreError, CoreResult};
use crate::skin_ini::SkinIni;

/// Donor skin loaded from a directory: parsed `skin.ini` and categorized components.
#[derive(Debug, Clone)]
pub struct DonorSkin {
    /// Directory containing the `skin.ini`.
    pub root: PathBuf,
    pub ini: SkinIni,
    pub components: Vec<ComponentInfo>,
}

impl DonorSkin {
    pub fn components_by_category(&self, category: ComponentCategory) -> Vec<&ComponentInfo> {
        self.components
            .iter()
            .filter(|c| c.category == category)
            .collect()
    }

    pub fn grouped_by_category(&self) -> HashMap<ComponentCategory, Vec<&ComponentInfo>> {
        let mut map: HashMap<ComponentCategory, Vec<&ComponentInfo>> = HashMap::new();
        for component in &self.components {
            map.entry(component.category).or_default().push(component);
        }
        map
    }

    /// Absolute path to a donor resource file given its relative filename.
    pub fn resource_path(&self, relative_filename: &str) -> PathBuf {
        self.root.join(relative_filename)
    }
}

/// Loads a donor skin from a directory: locates `skin.ini`, parses it, and scans all components.
pub fn load_donor(extracted_root: &Path) -> CoreResult<DonorSkin> {
    let ini_path = find_skin_ini(extracted_root).ok_or_else(|| {
        CoreError::MixFailed(format!(
            "skin.ini not found in '{}'",
            extracted_root.display()
        ))
    })?;

    let effective_root = ini_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| extracted_root.to_path_buf());

    let ini = SkinIni::read_from_file(&ini_path)?;
    let components = scan_components(&effective_root, &ini_path)?;

    Ok(DonorSkin {
        root: effective_root,
        ini,
        components,
    })
}

fn find_skin_ini(root: &Path) -> Option<PathBuf> {
    let direct = root.join("skin.ini");
    if direct.is_file() {
        return Some(direct);
    }

    for entry in walkdir::WalkDir::new(root).min_depth(1).max_depth(3) {
        let Ok(entry) = entry else { continue };
        if entry.file_type().is_file() && entry.file_name().eq_ignore_ascii_case("skin.ini") {
            return Some(entry.path().to_path_buf());
        }
    }

    None
}

fn scan_components(effective_root: &Path, ini_path: &Path) -> CoreResult<Vec<ComponentInfo>> {
    let mut components = Vec::new();

    for entry in walkdir::WalkDir::new(effective_root).min_depth(1) {
        let entry = entry
            .map_err(|e| CoreError::MixFailed(format!("failed to walk donor directory: {e}")))?;
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.path() == ini_path {
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(effective_root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");

        let basename = entry.file_name().to_string_lossy().to_string();
        let mut info = categorize::classify(&basename);
        info.filename = relative;
        components.push(info);
    }

    Ok(components)
}

/// Source of a component for a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotSource {
    /// Keep the file from the base skin (default).
    Base,
    /// Take the component from another installed skin by ID.
    Donor(String),
    /// Directly imported custom file from disk.
    CustomFile(PathBuf),
    /// Completely remove the component (for optional components like cursormiddle, combobreak).
    None,
}

/// Slot assignment for mixing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotAssignment {
    pub slot: ComponentSlot,
    pub source: SlotSource,
}

/// Mix plan based on skin manifests for exporting a universal `.osk` skin package.
#[derive(Debug, Clone)]
pub struct ManifestMixPlan {
    pub base_skin_id: String,
    pub new_skin_name: String,
    pub new_skin_creator: String,
    pub slots: Vec<SlotAssignment>,
}

fn normalize_zip_path(filename: &str) -> String {
    filename.replace('\\', "/")
}

fn zip_key(filename: &str) -> String {
    normalize_zip_path(filename).to_ascii_lowercase()
}

fn insert_file(map: &mut HashMap<String, (String, PathBuf)>, filename: String, disk_path: PathBuf) {
    let normalized = normalize_zip_path(&filename);
    let key = normalized.to_ascii_lowercase();
    map.insert(key, (normalized, disk_path));
}

fn target_filename_for_custom_file(slot: ComponentSlot, source_path: &Path) -> String {
    let primary = slot.primary_filename();
    if let Some(ext) = source_path.extension().and_then(|e| e.to_str()) {
        let lower_ext = ext.to_ascii_lowercase();
        let allowed = if slot.is_audio() {
            matches!(lower_ext.as_str(), "wav" | "ogg" | "mp3")
        } else if slot == ComponentSlot::HudLayout {
            lower_ext == "json"
        } else {
            matches!(lower_ext.as_str(), "png" | "jpg" | "jpeg")
        };

        if allowed {
            if let Some((stem, _)) = primary.rsplit_once('.') {
                return format!("{stem}.{lower_ext}");
            }
        }
    }
    primary.to_string()
}

/// Exports the mixed skin as a standard `.osk` zip archive.
///
/// Gathers all component files according to the `ManifestMixPlan`:
/// - Base skin files as default foundation
/// - Replacements from donor skins
/// - Custom imported files from disk
/// - Customized or overridden `skin.ini`
/// - Optional HUD layout (`skin.json`)
///
/// Writes a compressed `.osk` archive to `output_osk_path`.
pub fn export_osk(
    files_dir: Option<&Path>,
    installed_skins: &[Skin],
    plan: &ManifestMixPlan,
    custom_skin_ini: Option<&str>,
    output_osk_path: &Path,
) -> CoreResult<()> {
    use std::io::Write;

    let base_skin = installed_skins
        .iter()
        .find(|s| s.id == plan.base_skin_id)
        .ok_or_else(|| {
            CoreError::MixFailed(format!(
                "Base skin with ID '{}' not found",
                plan.base_skin_id
            ))
        })?;

    // Case-insensitive map: lowercase normalized zip path -> (zip filename, source PathBuf on disk)
    let mut file_map: HashMap<String, (String, PathBuf)> = HashMap::new();

    // 1. Initialize with base skin files
    for file in &base_skin.files {
        // Skip skin.ini if custom content is supplied directly
        if file.filename.eq_ignore_ascii_case("skin.ini") && custom_skin_ini.is_some() {
            continue;
        }
        if let Some(disk_path) = base_skin.resolve_file_path(files_dir, file) {
            insert_file(&mut file_map, file.filename.clone(), disk_path);
        }
    }

    // 2. Apply slot assignments
    for assignment in &plan.slots {
        let slot = assignment.slot;

        if slot == ComponentSlot::HudLayout {
            match &assignment.source {
                SlotSource::Base => {}
                SlotSource::None => {
                    file_map.retain(|_, (filename, _)| {
                        !ComponentSlot::HudLayout.matches_filename(filename)
                    });
                }
                SlotSource::Donor(donor_id) => {
                    if let Some(donor_skin) = installed_skins.iter().find(|s| &s.id == donor_id) {
                        let donor_huds: Vec<_> = donor_skin
                            .files
                            .iter()
                            .filter(|f| ComponentSlot::HudLayout.matches_filename(&f.filename))
                            .collect();
                        file_map.retain(|_, (filename, _)| {
                            !ComponentSlot::HudLayout.matches_filename(filename)
                        });
                        for hud_file in donor_huds {
                            if let Some(disk_path) =
                                donor_skin.resolve_file_path(files_dir, hud_file)
                            {
                                insert_file(&mut file_map, hud_file.filename.clone(), disk_path);
                            }
                        }
                    }
                }
                SlotSource::CustomFile(path) => {
                    if !path.is_file() {
                        return Err(CoreError::MixFailed(format!(
                            "Custom file for '{}' not found: {}",
                            slot.display_name(),
                            path.display()
                        )));
                    }
                    file_map.retain(|_, (filename, _)| {
                        !ComponentSlot::HudLayout.matches_filename(filename)
                    });
                    let target_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|n| ComponentSlot::HudLayout.matches_filename(n))
                        .unwrap_or("MainHUDComponents.json")
                        .to_string();
                    insert_file(&mut file_map, target_name, path.clone());
                }
            }
            continue;
        }

        match &assignment.source {
            SlotSource::Base => {}
            SlotSource::None => {
                file_map.retain(|_, (filename, _)| {
                    let info = categorize::classify(filename);
                    !slot.matches(&info)
                });
            }
            SlotSource::Donor(donor_id) => {
                if let Some(donor_skin) = installed_skins.iter().find(|s| &s.id == donor_id) {
                    let donor_files: Vec<_> = donor_skin
                        .files
                        .iter()
                        .filter(|f| {
                            let info = categorize::classify(&f.filename);
                            slot.matches(&info)
                        })
                        .collect();

                    if !donor_files.is_empty() {
                        // Prune all current files for this slot first
                        file_map.retain(|_, (filename, _)| {
                            let info = categorize::classify(filename);
                            !slot.matches(&info)
                        });

                        if slot == ComponentSlot::ComboNumbers {
                            let donor_has_default = donor_files.iter().any(|df| {
                                let base = df
                                    .filename
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or(&df.filename)
                                    .to_ascii_lowercase();
                                base.starts_with("default-")
                            });
                            let donor_has_combo = donor_files.iter().any(|df| {
                                let base = df
                                    .filename
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or(&df.filename)
                                    .to_ascii_lowercase();
                                base.starts_with("combo-")
                            });

                            for df in donor_files {
                                if let Some(disk_path) = donor_skin.resolve_file_path(files_dir, df)
                                {
                                    let basename = df
                                        .filename
                                        .rsplit(['/', '\\'])
                                        .next()
                                        .unwrap_or(&df.filename);
                                    let lower_base = basename.to_ascii_lowercase();
                                    if let Some(rest) = lower_base.strip_prefix("default-") {
                                        insert_file(
                                            &mut file_map,
                                            format!("default-{rest}"),
                                            disk_path.clone(),
                                        );
                                        if !donor_has_combo {
                                            insert_file(
                                                &mut file_map,
                                                format!("combo-{rest}"),
                                                disk_path,
                                            );
                                        }
                                    } else if let Some(rest) = lower_base.strip_prefix("combo-") {
                                        insert_file(
                                            &mut file_map,
                                            format!("combo-{rest}"),
                                            disk_path.clone(),
                                        );
                                        if !donor_has_default {
                                            insert_file(
                                                &mut file_map,
                                                format!("default-{rest}"),
                                                disk_path,
                                            );
                                        }
                                    } else {
                                        insert_file(&mut file_map, df.filename.clone(), disk_path);
                                    }
                                }
                            }
                        } else {
                            for df in donor_files {
                                if let Some(disk_path) = donor_skin.resolve_file_path(files_dir, df)
                                {
                                    insert_file(&mut file_map, df.filename.clone(), disk_path);
                                }
                            }
                        }
                    }
                }
            }
            SlotSource::CustomFile(path) => {
                if !path.is_file() {
                    return Err(CoreError::MixFailed(format!(
                        "Custom file for '{}' not found: {}",
                        slot.display_name(),
                        path.display()
                    )));
                }

                // Prune existing base files for this slot.
                // For PauseOverlay, preserve pause-continue/pause-retry/pause-back buttons and only
                // replace pause-overlay itself.
                file_map.retain(|_, (filename, _)| {
                    let info = categorize::classify(filename);
                    if slot == ComponentSlot::PauseOverlay {
                        info.component_key != "pause-overlay"
                    } else {
                        !slot.matches(&info)
                    }
                });

                let target_filename = target_filename_for_custom_file(slot, path);
                insert_file(&mut file_map, target_filename, path.clone());
            }
        }
    }

    // 3. Create parent directory if needed
    if let Some(parent) = output_osk_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(crate::error::io_err(parent))?;
        }
    }

    // 4. Create ZIP archive
    let file =
        std::fs::File::create(output_osk_path).map_err(crate::error::io_err(output_osk_path))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    // Write custom skin.ini if provided
    if let Some(ini_text) = custom_skin_ini {
        zip.start_file("skin.ini", options)?;
        zip.write_all(ini_text.as_bytes())
            .map_err(crate::error::io_err(output_osk_path))?;
    }

    // Sort deterministically by normalized lowercase key before writing entries
    let mut entries: Vec<(String, PathBuf)> = file_map
        .into_iter()
        .filter(|(key, _)| !(key == "skin.ini" && custom_skin_ini.is_some()))
        .map(|(_, pair)| pair)
        .collect();
    entries.sort_by_key(|a| zip_key(&a.0));

    for (filename, disk_path) in entries {
        if disk_path.is_file() {
            zip.start_file(&filename, options)?;
            let mut file_content =
                std::fs::File::open(&disk_path).map_err(crate::error::io_err(&disk_path))?;
            std::io::copy(&mut file_content, &mut zip).map_err(crate::error::io_err(&disk_path))?;
        }
    }

    zip.finish()?;

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LaunchTarget {
    None,
    #[default]
    Lazer,
    Stable,
}

/// Detects the Wine prefix root directory if `path` resides inside `<prefix>/drive_c/...`
/// or has an ancestor containing `dosdevices` / `system.reg`.
pub fn detect_wine_prefix(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(dir) = current {
        if dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("drive_c"))
        {
            return dir.parent().map(|p| p.to_path_buf());
        }
        if dir.join("dosdevices").is_dir() || dir.join("system.reg").is_file() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

/// Converts a POSIX path (e.g. `/home/user/Skin.osk`) into a Wine `Z:` path (`Z:\home\user\Skin.osk`).
pub fn linux_path_to_wine_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if raw.starts_with('/') {
        format!("Z:{}", raw.replace('/', "\\"))
    } else {
        raw.replace('/', "\\")
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn find_osu_exe_in_dir(dir: &Path) -> Option<PathBuf> {
    for candidate in ["osu!.exe", "osu.exe"] {
        let p = dir.join(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("osu!.exe"))
                && entry.path().is_file()
            {
                return Some(entry.path());
            }
        }
    }
    None
}

/// Opens a file with its associated Windows application via `ShellExecuteW` without invoking `cmd.exe`,
/// preventing shell metacharacter parsing (`&`, `^`, `%`) or command injection.
#[cfg(target_os = "windows")]
fn windows_shell_open(path: &Path) -> std::io::Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if res > 32 {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("ShellExecuteW failed with code {res}"),
        ))
    }
}

/// Opens an `.osk` skin file in the selected game version (`osu!lazer` or `osu!stable`,
/// including Wine prefix support on Linux).
pub fn launch_osk_with_target(
    osk_path: &Path,
    target: LaunchTarget,
    stable_root: Option<&Path>,
) -> CoreResult<()> {
    match target {
        LaunchTarget::None => Ok(()),
        LaunchTarget::Lazer => launch_osk_in_lazer(osk_path),
        LaunchTarget::Stable => launch_osk_in_stable(osk_path, stable_root),
    }
}

fn launch_osk_in_lazer(osk_path: &Path) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for rel in ["osulazer\\current\\osu!.exe", "osulazer\\osu!.exe"] {
                let exe = local_app_data.join(rel);
                if exe.is_file()
                    && std::process::Command::new(&exe)
                        .arg(osk_path)
                        .spawn()
                        .is_ok()
                {
                    return Ok(());
                }
            }
        }
        windows_shell_open(osk_path).map_err(crate::error::io_err(osk_path))?;
    }

    #[cfg(target_os = "linux")]
    {
        if std::process::Command::new("osu-lazer")
            .arg(osk_path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }

        let flatpak_has_lazer = std::process::Command::new("flatpak")
            .args(["info", "sh.ppy.osu"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        if flatpak_has_lazer
            && std::process::Command::new("flatpak")
                .args(["run", "--file-forwarding", "sh.ppy.osu", "@@"])
                .arg(osk_path)
                .arg("@@")
                .spawn()
                .is_ok()
        {
            return Ok(());
        }

        if std::process::Command::new("osu!")
            .arg(osk_path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }

        std::process::Command::new("xdg-open")
            .arg(osk_path)
            .spawn()
            .map_err(crate::error::io_err(osk_path))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(osk_path)
            .spawn()
            .map_err(crate::error::io_err(osk_path))?;
    }

    Ok(())
}

fn launch_osk_in_stable(osk_path: &Path, stable_root: Option<&Path>) -> CoreResult<()> {
    let resolved_root = stable_root
        .map(|p| p.to_path_buf())
        .or_else(|| crate::paths::resolve_stable_root().map(|inst| inst.root));

    #[cfg(target_os = "windows")]
    {
        if let Some(root) = &resolved_root {
            if let Some(exe) = find_osu_exe_in_dir(root) {
                std::process::Command::new(&exe)
                    .current_dir(root)
                    .arg(osk_path)
                    .spawn()
                    .map_err(crate::error::io_err(&exe))?;
                return Ok(());
            }
        }
        windows_shell_open(osk_path).map_err(crate::error::io_err(osk_path))?;
    }

    #[cfg(target_os = "linux")]
    {
        let abs_osk = std::fs::canonicalize(osk_path).unwrap_or_else(|_| osk_path.to_path_buf());
        let wine_osk_arg = linux_path_to_wine_path(&abs_osk);

        if let Some(root) = &resolved_root {
            if let Some(exe) = find_osu_exe_in_dir(root) {
                let mut cmd = std::process::Command::new("wine");
                cmd.current_dir(root).arg(&exe).arg(&wine_osk_arg);
                if let Some(prefix) = detect_wine_prefix(root) {
                    cmd.env("WINEPREFIX", prefix);
                }
                if cmd.spawn().is_ok() {
                    return Ok(());
                }
            }
        }

        // Try common Linux osu!stable Wine wrappers if `osu!.exe` wasn't directly in stable_root
        for wrapper in ["osu-wine", "osu-winello"] {
            if std::process::Command::new(wrapper)
                .arg(&abs_osk)
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }

        // Fallback to system handler
        std::process::Command::new("xdg-open")
            .arg(&abs_osk)
            .spawn()
            .map_err(crate::error::io_err(osk_path))?;
    }

    #[cfg(target_os = "macos")]
    {
        let _ = resolved_root;
        std::process::Command::new("open")
            .arg(osk_path)
            .spawn()
            .map_err(crate::error::io_err(osk_path))?;
    }

    Ok(())
}

/// Opens an `.osk` skin file with the default `osu!lazer` handler.
pub fn launch_osk_file(osk_path: &Path) -> CoreResult<()> {
    launch_osk_with_target(osk_path, LaunchTarget::Lazer, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "skinforge-mixer-test-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn loads_donor_from_flat_directory() {
        let root = temp_dir("flat");
        fs::write(
            root.join("skin.ini"),
            "[General]\nName: Flat Donor\nAuthor: me\n",
        )
        .unwrap();
        fs::write(root.join("cursor.png"), b"fake").unwrap();
        fs::create_dir_all(root.join("sounds")).unwrap();
        fs::write(root.join("sounds/hitnormal.wav"), b"fake").unwrap();

        let donor = load_donor(&root).unwrap();
        assert_eq!(donor.ini.skin_name(), Some("Flat Donor"));
        assert_eq!(donor.components.len(), 2);

        let cursor = donor
            .components
            .iter()
            .find(|c| c.filename == "cursor.png")
            .unwrap();
        assert_eq!(cursor.category, ComponentCategory::Cursor);

        let hitnormal = donor
            .components
            .iter()
            .find(|c| c.filename.ends_with("hitnormal.wav"))
            .unwrap();
        assert_eq!(hitnormal.category, ComponentCategory::Audio);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn loads_donor_from_nested_single_subfolder() {
        let root = temp_dir("nested");
        let nested = root.join("My Donor Skin");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("skin.ini"), "[General]\nName: Nested Donor\n").unwrap();
        fs::write(nested.join("hitcircle.png"), b"fake").unwrap();

        let donor = load_donor(&root).unwrap();
        assert_eq!(donor.root, nested);
        assert_eq!(donor.ini.skin_name(), Some("Nested Donor"));
        assert_eq!(donor.components.len(), 1);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn missing_skin_ini_is_an_error() {
        let root = temp_dir("missing-ini");
        fs::write(root.join("cursor.png"), b"fake").unwrap();

        let result = load_donor(&root);
        assert!(result.is_err());

        fs::remove_dir_all(&root).ok();
    }

    fn make_test_skin(id: &str, name: &str, files: &[(&str, &str)]) -> Skin {
        Skin {
            id: id.to_string(),
            name: name.to_string(),
            creator: "test".to_string(),
            is_protected: false,
            instantiation_info: String::new(),
            hash: String::new(),
            delete_pending: false,
            files: files
                .iter()
                .map(|(f, h)| crate::bridge::SkinFile {
                    filename: f.to_string(),
                    file_hash: h.to_string(),
                })
                .collect(),
            source: Default::default(),
            root_dir: None,
        }
    }

    #[test]
    fn export_osk_creates_valid_zip_with_all_elements() {
        let root = temp_dir("export-osk");
        let files_dir = root.join("files");
        fs::create_dir_all(&files_dir).unwrap();

        let base_cursor_bytes = b"base-cursor-png";
        let base_cursor_stored =
            storage::store_resource_bytes(&files_dir, base_cursor_bytes).unwrap();

        let base_hitcircle_bytes = b"base-hitcircle-png";
        let base_hitcircle_stored =
            storage::store_resource_bytes(&files_dir, base_hitcircle_bytes).unwrap();

        let base_skin = make_test_skin(
            "base_id",
            "BaseSkin",
            &[
                ("cursor.png", &base_cursor_stored.hash),
                ("hitcircle.png", &base_hitcircle_stored.hash),
            ],
        );

        let donor_cursor_bytes = b"donor-cursor-png";
        let donor_cursor_stored =
            storage::store_resource_bytes(&files_dir, donor_cursor_bytes).unwrap();

        let donor_skin = make_test_skin(
            "donor_id",
            "DonorSkin",
            &[("cursor.png", &donor_cursor_stored.hash)],
        );

        let plan = ManifestMixPlan {
            base_skin_id: "base_id".to_string(),
            new_skin_name: "ExportedSkin".to_string(),
            new_skin_creator: "Mixer".to_string(),
            slots: vec![
                SlotAssignment {
                    slot: ComponentSlot::Cursor,
                    source: SlotSource::Donor("donor_id".to_string()),
                },
                SlotAssignment {
                    slot: ComponentSlot::Hitcircle,
                    source: SlotSource::Base,
                },
            ],
        };

        let osk_path = root.join("ExportedSkin.osk");
        let custom_ini = "[General]\nName: ExportedSkin\nAuthor: Mixer\n";

        export_osk(
            Some(&files_dir),
            &[base_skin, donor_skin],
            &plan,
            Some(custom_ini),
            &osk_path,
        )
        .unwrap();

        assert!(osk_path.exists());

        let file = fs::File::open(&osk_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();

        {
            let mut ini_entry = archive.by_name("skin.ini").unwrap();
            let mut ini_read = String::new();
            std::io::Read::read_to_string(&mut ini_entry, &mut ini_read).unwrap();
            assert_eq!(ini_read, custom_ini);
        }

        {
            let mut cursor_entry = archive.by_name("cursor.png").unwrap();
            let mut cursor_read = Vec::new();
            std::io::Read::read_to_end(&mut cursor_entry, &mut cursor_read).unwrap();
            assert_eq!(cursor_read, donor_cursor_bytes);
        }

        {
            let mut hitcircle_entry = archive.by_name("hitcircle.png").unwrap();
            let mut hitcircle_read = Vec::new();
            std::io::Read::read_to_end(&mut hitcircle_entry, &mut hitcircle_read).unwrap();
            assert_eq!(hitcircle_read, base_hitcircle_bytes);
        }

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn export_osk_mixes_stable_and_lazer_skins_without_lazer_files_dir() {
        let root = temp_dir("export-osk-stable");
        let stable_base_dir = root.join("StableBase");
        let stable_donor_dir = root.join("StableDonor");
        fs::create_dir_all(&stable_base_dir).unwrap();
        fs::create_dir_all(&stable_donor_dir).unwrap();

        fs::write(stable_base_dir.join("cursor.png"), b"stable-base-cursor").unwrap();
        fs::write(
            stable_base_dir.join("cursor@2x.png"),
            b"stable-base-cursor-2x",
        )
        .unwrap();
        fs::write(
            stable_base_dir.join("hitcircle.png"),
            b"stable-base-hitcircle",
        )
        .unwrap();

        // Donor only has 1x cursor.png -> must prune base cursor@2x.png in exported .osk
        fs::write(
            stable_donor_dir.join("cursor.png"),
            b"stable-donor-cursor-1x",
        )
        .unwrap();

        let skins = crate::paths::scan_stable_skins(&root);
        assert_eq!(skins.len(), 2);
        let base_id = skins
            .iter()
            .find(|s| s.name == "StableBase")
            .unwrap()
            .id
            .clone();
        let donor_id = skins
            .iter()
            .find(|s| s.name == "StableDonor")
            .unwrap()
            .id
            .clone();

        let plan = ManifestMixPlan {
            base_skin_id: base_id,
            new_skin_name: "MixedStable".to_string(),
            new_skin_creator: "SkinForge".to_string(),
            slots: vec![SlotAssignment {
                slot: ComponentSlot::Cursor,
                source: SlotSource::Donor(donor_id),
            }],
        };

        let osk_path = root.join("MixedStable.osk");
        export_osk(
            None,
            &skins,
            &plan,
            Some("[General]\nName: MixedStable\n"),
            &osk_path,
        )
        .unwrap();

        let file = fs::File::open(&osk_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert!(archive.by_name("cursor@2x.png").is_err());

        let mut cursor_read = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("cursor.png").unwrap(),
            &mut cursor_read,
        )
        .unwrap();
        assert_eq!(cursor_read, b"stable-donor-cursor-1x");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn export_osk_normalizes_combo_numbers_from_subfolders_and_prefixes() {
        let root = temp_dir("export-osk-combo-prefix");
        let stable_base_dir = root.join("BaseCombo");
        let stable_donor_dir = root.join("DonorDefaultSubfolder");
        fs::create_dir_all(&stable_base_dir).unwrap();
        fs::create_dir_all(stable_donor_dir.join("Combo")).unwrap();

        fs::write(stable_base_dir.join("combo-1.png"), b"base-combo-1").unwrap();
        fs::write(
            stable_donor_dir.join("Combo/default-1.png"),
            b"donor-default-1",
        )
        .unwrap();

        let skins = crate::paths::scan_stable_skins(&root);
        let base_id = skins
            .iter()
            .find(|s| s.name == "BaseCombo")
            .unwrap()
            .id
            .clone();
        let donor_id = skins
            .iter()
            .find(|s| s.name == "DonorDefaultSubfolder")
            .unwrap()
            .id
            .clone();

        let plan = ManifestMixPlan {
            base_skin_id: base_id,
            new_skin_name: "MixedCombo".to_string(),
            new_skin_creator: "SkinForge".to_string(),
            slots: vec![SlotAssignment {
                slot: ComponentSlot::ComboNumbers,
                source: SlotSource::Donor(donor_id),
            }],
        };

        let osk_path = root.join("MixedCombo.osk");
        export_osk(None, &skins, &plan, None, &osk_path).unwrap();

        let file = fs::File::open(&osk_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();

        // Both root default-1.png and combo-1.png must exist with donor bytes
        let mut def_bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("default-1.png").unwrap(),
            &mut def_bytes,
        )
        .unwrap();
        assert_eq!(def_bytes, b"donor-default-1");

        let mut combo_bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("combo-1.png").unwrap(),
            &mut combo_bytes,
        )
        .unwrap();
        assert_eq!(combo_bytes, b"donor-default-1");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn export_osk_does_not_clobber_separate_default_and_combo_digits() {
        let root = temp_dir("export-osk-combo-separate");
        let base_dir = root.join("Base");
        let donor_dir = root.join("DonorBoth");
        fs::create_dir_all(&base_dir).unwrap();
        fs::create_dir_all(&donor_dir).unwrap();

        fs::write(base_dir.join("hitcircle.png"), b"hc").unwrap();
        fs::write(donor_dir.join("Default-1.png"), b"donor-hitcircle-digit-1").unwrap();
        fs::write(donor_dir.join("combo-1.png"), b"donor-hud-combo-digit-1").unwrap();

        let skins = crate::paths::scan_stable_skins(&root);
        let base_id = skins.iter().find(|s| s.name == "Base").unwrap().id.clone();
        let donor_id = skins
            .iter()
            .find(|s| s.name == "DonorBoth")
            .unwrap()
            .id
            .clone();

        let plan = ManifestMixPlan {
            base_skin_id: base_id,
            new_skin_name: "MixedBoth".to_string(),
            new_skin_creator: "SkinForge".to_string(),
            slots: vec![SlotAssignment {
                slot: ComponentSlot::ComboNumbers,
                source: SlotSource::Donor(donor_id),
            }],
        };

        let osk_path = root.join("MixedBoth.osk");
        export_osk(None, &skins, &plan, None, &osk_path).unwrap();

        let file = fs::File::open(&osk_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();

        // Must NOT contain duplicate Default-1.png + default-1.png
        assert_eq!(archive.len(), 3); // hitcircle.png, default-1.png, combo-1.png

        let mut def_bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("default-1.png").unwrap(),
            &mut def_bytes,
        )
        .unwrap();
        assert_eq!(def_bytes, b"donor-hitcircle-digit-1");

        let mut combo_bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("combo-1.png").unwrap(),
            &mut combo_bytes,
        )
        .unwrap();
        assert_eq!(combo_bytes, b"donor-hud-combo-digit-1");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn export_osk_custom_pause_overlay_preserves_buttons_and_custom_image_keeps_ext() {
        let root = temp_dir("export-osk-custom-pause");
        let base_dir = root.join("BasePause");
        fs::create_dir_all(&base_dir).unwrap();

        fs::write(base_dir.join("pause-overlay.png"), b"old-overlay").unwrap();
        fs::write(base_dir.join("pause-overlay@2x.png"), b"old-overlay-2x").unwrap();
        fs::write(base_dir.join("pause-continue.png"), b"btn-continue").unwrap();
        fs::write(base_dir.join("pause-retry.png"), b"btn-retry").unwrap();
        fs::write(base_dir.join("Skin.json"), b"{\"old\":true}").unwrap();

        let custom_overlay = root.join("my_pause.png");
        fs::write(&custom_overlay, b"new-overlay").unwrap();
        let custom_bg = root.join("my_bg.png");
        fs::write(&custom_bg, b"new-png-bg").unwrap();
        let custom_hud = root.join("new_hud.json");
        fs::write(&custom_hud, b"{\"new\":true}").unwrap();

        let skins = crate::paths::scan_stable_skins(&root);
        let base_id = skins[0].id.clone();

        let plan = ManifestMixPlan {
            base_skin_id: base_id,
            new_skin_name: "CustomPause".to_string(),
            new_skin_creator: "SkinForge".to_string(),
            slots: vec![
                SlotAssignment {
                    slot: ComponentSlot::PauseOverlay,
                    source: SlotSource::CustomFile(custom_overlay),
                },
                SlotAssignment {
                    slot: ComponentSlot::MenuBackground,
                    source: SlotSource::CustomFile(custom_bg),
                },
                SlotAssignment {
                    slot: ComponentSlot::HudLayout,
                    source: SlotSource::CustomFile(custom_hud),
                },
            ],
        };

        let osk_path = root.join("CustomPause.osk");
        export_osk(None, &skins, &plan, None, &osk_path).unwrap();

        let file = fs::File::open(&osk_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();

        assert!(archive.by_name("pause-overlay@2x.png").is_err());
        assert!(archive.by_name("pause-continue.png").is_ok());
        assert!(archive.by_name("pause-retry.png").is_ok());
        assert!(archive.by_name("menu-background.png").is_ok());
        assert!(archive.by_name("Skin.json").is_err());

        let mut hud_bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut archive.by_name("MainHUDComponents.json").unwrap(),
            &mut hud_bytes,
        )
        .unwrap();
        assert_eq!(hud_bytes, b"{\"new\":true}");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn export_osk_errors_when_custom_file_is_missing() {
        let root = temp_dir("export-osk-missing-custom");
        let base_dir = root.join("Base");
        fs::create_dir_all(&base_dir).unwrap();
        fs::write(base_dir.join("cursor.png"), b"c").unwrap();

        let skins = crate::paths::scan_stable_skins(&root);
        let plan = ManifestMixPlan {
            base_skin_id: skins[0].id.clone(),
            new_skin_name: "MissingCustom".to_string(),
            new_skin_creator: "SkinForge".to_string(),
            slots: vec![SlotAssignment {
                slot: ComponentSlot::Cursor,
                source: SlotSource::CustomFile(root.join("does-not-exist.png")),
            }],
        };

        let result = export_osk(None, &skins, &plan, None, &root.join("out.osk"));
        assert!(result.is_err());

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn wine_prefix_and_path_conversion_works() {
        let fake_stable = PathBuf::from("/home/user/.wine/drive_c/Program Files/osu!");
        assert_eq!(
            detect_wine_prefix(&fake_stable),
            Some(PathBuf::from("/home/user/.wine"))
        );
        assert_eq!(
            linux_path_to_wine_path(Path::new("/home/user/exports/Mixed Skin.osk")),
            "Z:\\home\\user\\exports\\Mixed Skin.osk"
        );
    }
}
