use eframe::egui;
use skinforge_core::bridge::{Skin, SkinFile};
use skinforge_core::categorize::ComponentSlot;
use skinforge_core::mixer::SlotSource;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};

use crate::state::AppState;

const MAX_CACHED_TEXTURES: usize = 600;
const MAX_UPLOADS_PER_FRAME: usize = 6;

#[derive(Clone)]
pub struct CachedTexture {
    pub handle: egui::TextureHandle,
    /// Native uncompressed pixel dimensions of the source file before any thumbnail downscaling.
    pub original_size: [u32; 2],
}

enum TextureEntry {
    Pending,
    Loaded {
        texture: CachedTexture,
        last_used: u64,
    },
    Failed {
        last_used: u64,
    },
}

struct DecodeRequest {
    generation: u64,
    key: String,
    path: PathBuf,
    max_dim: Option<u32>,
    ctx: egui::Context,
}

struct DecodeResult {
    generation: u64,
    key: String,
    decoded: Option<(egui::ColorImage, [u32; 2])>,
}

struct QueueState {
    /// LIFO stack so the most recently visible UI textures decode first.
    requests: Vec<DecodeRequest>,
    shutdown: bool,
}

/// Asynchronous, non-blocking texture cache backed by a small pool of background decoder threads.
/// Never performs disk I/O or image decoding on the UI thread.
pub struct TextureCache {
    cache: HashMap<String, TextureEntry>,
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    res_rx: Receiver<DecodeResult>,
    generation: u64,
    frame_counter: u64,
}

impl Drop for TextureCache {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.queue;
        if let Ok(mut state) = lock.lock() {
            state.shutdown = true;
            state.requests.clear();
            cvar.notify_all();
        }
    }
}

impl Default for TextureCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TextureCache {
    pub fn new() -> Self {
        let queue = Arc::new((
            Mutex::new(QueueState {
                requests: Vec::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let (res_tx, res_rx) = mpsc::channel::<DecodeResult>();

        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);

        for idx in 0..worker_count {
            let shared_queue = Arc::clone(&queue);
            let tx = res_tx.clone();
            let _ = std::thread::Builder::new()
                .name(format!("skinforge-tex-{idx}"))
                .spawn(move || loop {
                    let req = {
                        let (lock, cvar) = &*shared_queue;
                        let Ok(mut state) = lock.lock() else { break };
                        while state.requests.is_empty() && !state.shutdown {
                            match cvar.wait(state) {
                                Ok(guard) => state = guard,
                                Err(_) => return,
                            }
                        }
                        if state.shutdown {
                            break;
                        }
                        match state.requests.pop() {
                            Some(r) => r,
                            None => continue,
                        }
                    };
                    let decoded = decode_image_off_thread(&req.path, req.max_dim);
                    let ctx = req.ctx;
                    let send_ok = tx
                        .send(DecodeResult {
                            generation: req.generation,
                            key: req.key,
                            decoded,
                        })
                        .is_ok();
                    if send_ok {
                        ctx.request_repaint();
                    } else {
                        break;
                    }
                });
        }

        Self {
            cache: HashMap::new(),
            queue,
            res_rx,
            generation: 0,
            frame_counter: 0,
        }
    }

    /// Drains finished background decodes and uploads up to `MAX_UPLOADS_PER_FRAME` textures to GPU.
    /// Must be called once per frame at the start of `MixerApp::update`.
    pub fn poll_uploads(&mut self, ctx: &egui::Context) {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let mut uploaded = 0usize;

        while uploaded < MAX_UPLOADS_PER_FRAME {
            let Ok(res) = self.res_rx.try_recv() else {
                break;
            };
            if res.generation != self.generation {
                continue;
            }
            if !matches!(self.cache.get(&res.key), Some(TextureEntry::Pending)) {
                continue;
            }

            let entry = match res.decoded {
                Some((color_image, original_size)) => {
                    let handle = ctx.load_texture(
                        format!("tex_{}", res.key),
                        color_image,
                        egui::TextureOptions::LINEAR,
                    );
                    uploaded += 1;
                    TextureEntry::Loaded {
                        texture: CachedTexture {
                            handle,
                            original_size,
                        },
                        last_used: self.frame_counter,
                    }
                }
                None => TextureEntry::Failed {
                    last_used: self.frame_counter,
                },
            };
            self.cache.insert(res.key, entry);
        }

        if uploaded >= MAX_UPLOADS_PER_FRAME {
            // More decoded images may still be queued — wake immediately on next frame.
            ctx.request_repaint();
        }
    }

    pub fn has_pending(&self) -> bool {
        self.cache
            .values()
            .any(|e| matches!(e, TextureEntry::Pending))
    }

    fn cache_key(path: &Path, max_dim: Option<u32>) -> String {
        match max_dim {
            Some(dim) => format!("thumb:{dim}:{}", path.to_string_lossy()),
            None => format!("full:{}", path.to_string_lossy()),
        }
    }

    fn evict_if_needed(&mut self) {
        if self.cache.len() < MAX_CACHED_TEXTURES {
            return;
        }
        let mut removable: Vec<(String, u64)> = self
            .cache
            .iter()
            .filter_map(|(k, v)| match v {
                TextureEntry::Loaded { last_used, .. } | TextureEntry::Failed { last_used } => {
                    Some((k.clone(), *last_used))
                }
                TextureEntry::Pending => None,
            })
            .collect();
        removable.sort_by_key(|(_, ts)| *ts);
        let evict_count = removable.len() / 2;
        for (k, _) in removable.into_iter().take(evict_count) {
            self.cache.remove(&k);
        }
    }

    /// Requests or fetches a texture asynchronously. Never blocks the UI thread.
    pub fn get_or_load_path(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        max_dim: Option<u32>,
    ) -> Option<&CachedTexture> {
        let key = Self::cache_key(path, max_dim);
        if !self.cache.contains_key(&key) {
            self.evict_if_needed();
            self.cache.insert(key.clone(), TextureEntry::Pending);
            let (lock, cvar) = &*self.queue;
            if let Ok(mut q) = lock.lock() {
                q.requests.push(DecodeRequest {
                    generation: self.generation,
                    key,
                    path: path.to_path_buf(),
                    max_dim,
                    ctx: ctx.clone(),
                });
                cvar.notify_one();
            }
            return None;
        }

        let now = self.frame_counter;
        match self.cache.get_mut(&key) {
            Some(TextureEntry::Loaded { texture, last_used }) => {
                *last_used = now;
                Some(texture)
            }
            _ => None,
        }
    }

    pub fn is_path_pending(&self, path: &Path, max_dim: Option<u32>) -> bool {
        let key = Self::cache_key(path, max_dim);
        matches!(self.cache.get(&key), Some(TextureEntry::Pending))
    }

    /// Fetches a downscaled thumbnail for the active slot (ideal for cards, rails, and previews).
    pub fn get_or_load_slot_thumb(
        &mut self,
        ctx: &egui::Context,
        state: &AppState,
        slot: ComponentSlot,
        max_dim: u32,
    ) -> Option<&CachedTexture> {
        let path = resolve_slot_file_path(state, slot)?;
        self.get_or_load_path(ctx, &path, Some(max_dim))
    }

    /// Fetches the full native-resolution texture for the active slot (playfield & Texture Viewer).
    pub fn get_or_load_slot_full(
        &mut self,
        ctx: &egui::Context,
        state: &AppState,
        slot: ComponentSlot,
    ) -> Option<&CachedTexture> {
        let path = resolve_slot_file_path(state, slot)?;
        self.get_or_load_path(ctx, &path, None)
    }

    /// Fetches a downscaled thumbnail for a specific `(skin, slot)` pair in the donor strip.
    pub fn get_or_load_for_skin_thumb(
        &mut self,
        ctx: &egui::Context,
        skin: &Skin,
        files_dir: Option<&Path>,
        slot: ComponentSlot,
        max_dim: u32,
    ) -> Option<&CachedTexture> {
        let path = resolve_skin_slot_file_path(skin, files_dir, slot)?;
        self.get_or_load_path(ctx, &path, Some(max_dim))
    }

    pub fn is_slot_pending(
        &self,
        state: &AppState,
        slot: ComponentSlot,
        max_dim: Option<u32>,
    ) -> bool {
        let Some(path) = resolve_slot_file_path(state, slot) else {
            return false;
        };
        self.is_path_pending(&path, max_dim)
    }

    pub fn is_skin_slot_pending(
        &self,
        skin: &Skin,
        files_dir: Option<&Path>,
        slot: ComponentSlot,
        max_dim: Option<u32>,
    ) -> bool {
        let Some(path) = resolve_skin_slot_file_path(skin, files_dir, slot) else {
            return false;
        };
        self.is_path_pending(&path, max_dim)
    }

    pub fn invalidate_path(&mut self, path: &Path) {
        let suffix = path.to_string_lossy().to_string();
        self.cache.retain(|k, _| !k.ends_with(&suffix));
    }

    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.cache.clear();
        let (lock, _) = &*self.queue;
        if let Ok(mut q) = lock.lock() {
            q.requests.clear();
        }
    }
}

fn decode_image_off_thread(
    path: &Path,
    max_dim: Option<u32>,
) -> Option<(egui::ColorImage, [u32; 2])> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let original_size = [img.width(), img.height()];

    let final_img = match max_dim {
        Some(limit) if img.width() > limit || img.height() > limit => img.thumbnail(limit, limit),
        _ => img,
    };

    let rgba = final_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
    Some((color_image, original_size))
}

/// Resolves the physical path on disk for a specific `(skin, slot)` pair.
pub fn resolve_skin_slot_file_path(
    skin: &Skin,
    files_dir: Option<&Path>,
    slot: ComponentSlot,
) -> Option<PathBuf> {
    let file = find_skin_file_for_slot(skin, slot)?;
    skin.resolve_file_path(files_dir, file)
}

/// Resolves the `(Skin, SkinFile)` pair to display for a slot considering the selected source
/// and automatic fallback to base skin.
pub fn resolve_slot_skin_file(state: &AppState, slot: ComponentSlot) -> Option<(&Skin, &SkinFile)> {
    match state.slot_source(slot) {
        SlotSource::None => None,
        SlotSource::CustomFile(_) => None,
        SlotSource::Base => {
            let base = state.base_skin()?;
            let file = find_skin_file_for_slot(base, slot)?;
            Some((base, file))
        }
        SlotSource::Donor(donor_id) => {
            let donor_skin = state.installed_skins.iter().find(|s| s.id == donor_id);
            if let Some(donor) = donor_skin {
                if let Some(file) = find_skin_file_for_slot(donor, slot) {
                    return Some((donor, file));
                }
            }
            // Fallback to base skin, matching osu! behavior
            let base = state.base_skin()?;
            let file = find_skin_file_for_slot(base, slot)?;
            Some((base, file))
        }
    }
}

/// Returns the absolute path to a resource file in either osu!lazer content-addressed storage
/// or an osu!stable skin folder (or custom imported file).
pub fn resolve_slot_file_path(state: &AppState, slot: ComponentSlot) -> Option<PathBuf> {
    if let SlotSource::CustomFile(path) = state.slot_source(slot) {
        return Some(path);
    }
    let (skin, skin_file) = resolve_slot_skin_file(state, slot)?;
    skin.resolve_file_path(state.files_dir.as_deref(), skin_file)
}

pub fn find_skin_file_for_slot(skin: &Skin, slot: ComponentSlot) -> Option<&SkinFile> {
    let target_name = slot.primary_filename();

    if slot.is_audio() {
        if let Some(f) = skin
            .files
            .iter()
            .find(|f| f.filename.eq_ignore_ascii_case(target_name))
        {
            return Some(f);
        }

        if let Some((stem, _)) = target_name.rsplit_once('.') {
            for ext in &["wav", "mp3", "ogg"] {
                let candidate = format!("{stem}.{ext}");
                if let Some(f) = skin
                    .files
                    .iter()
                    .find(|f| f.filename.eq_ignore_ascii_case(&candidate))
                {
                    return Some(f);
                }
            }
        }

        return skin.files.iter().find(|f| {
            let lower = f.filename.to_ascii_lowercase();
            (lower.ends_with(".wav") || lower.ends_with(".mp3") || lower.ends_with(".ogg"))
                && slot.matches_filename(&f.filename)
        });
    }

    if slot == ComponentSlot::HudLayout {
        if let Some(f) = skin
            .files
            .iter()
            .find(|f| f.filename.eq_ignore_ascii_case("MainHUDComponents.json"))
        {
            return Some(f);
        }
        return skin
            .files
            .iter()
            .find(|f| ComponentSlot::HudLayout.matches_filename(&f.filename));
    }

    let name_no_ext = target_name
        .strip_suffix(".png")
        .or_else(|| target_name.strip_suffix(".jpg"))
        .unwrap_or(target_name);
    let target_2x_png = format!("{name_no_ext}@2x.png");
    let target_2x_jpg = format!("{name_no_ext}@2x.jpg");

    if let Some(f) = skin
        .files
        .iter()
        .find(|f| f.filename.eq_ignore_ascii_case(&target_2x_png))
    {
        return Some(f);
    }

    if target_name.ends_with(".jpg") {
        if let Some(f) = skin
            .files
            .iter()
            .find(|f| f.filename.eq_ignore_ascii_case(&target_2x_jpg))
        {
            return Some(f);
        }
    }

    if let Some(f) = skin
        .files
        .iter()
        .find(|f| f.filename.eq_ignore_ascii_case(target_name))
    {
        return Some(f);
    }

    if slot == ComponentSlot::ComboNumbers {
        for candidate in &[
            "default-1@2x.png",
            "default-1.png",
            "combo-1@2x.png",
            "combo-1.png",
        ] {
            if let Some(f) = skin.files.iter().find(|f| {
                let basename = f.filename.rsplit(['/', '\\']).next().unwrap_or(&f.filename);
                basename.eq_ignore_ascii_case(candidate)
            }) {
                return Some(f);
            }
        }
    }

    skin.files
        .iter()
        .find(|f| slot.matches_filename(&f.filename))
}

#[cfg(test)]
fn find_file_hash_for_slot(skin: &Skin, slot: ComponentSlot) -> Option<&str> {
    find_skin_file_for_slot(skin, slot).map(|f| f.file_hash.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_lookup_finds_mp3_or_matching_prefix() {
        let skin = Skin {
            id: "skin1".to_string(),
            name: "Test Skin".to_string(),
            creator: "Tester".to_string(),
            is_protected: false,
            instantiation_info: String::new(),
            hash: "skin_hash".to_string(),
            delete_pending: false,
            files: vec![
                SkinFile {
                    filename: "applause.mp3".to_string(),
                    file_hash: "hash_applause".to_string(),
                },
                SkinFile {
                    filename: "section-pass.wav".to_string(),
                    file_hash: "hash_secpass".to_string(),
                },
                SkinFile {
                    filename: "soft-hitnormal.wav".to_string(),
                    file_hash: "hash_softhit".to_string(),
                },
            ],
            source: Default::default(),
            root_dir: None,
        };

        assert_eq!(
            find_file_hash_for_slot(&skin, ComponentSlot::Applause),
            Some("hash_applause")
        );
        assert_eq!(
            find_file_hash_for_slot(&skin, ComponentSlot::SectionPass),
            Some("hash_secpass")
        );
        assert_eq!(
            find_file_hash_for_slot(&skin, ComponentSlot::Hitnormal),
            Some("hash_softhit")
        );
    }

    #[test]
    fn resolve_slot_file_path_works_for_stable_skin_without_lazer_files_dir() {
        let mut state = AppState::default();
        let stable_folder = PathBuf::from("/tmp/fake-stable/Skins/WhiteCat");
        let stable_skin = Skin {
            id: "stable:WhiteCat".to_string(),
            name: "WhiteCat".to_string(),
            creator: "CK".to_string(),
            is_protected: false,
            instantiation_info: String::new(),
            hash: String::new(),
            delete_pending: false,
            files: vec![SkinFile {
                filename: "hitcircle@2x.png".to_string(),
                file_hash: "stable:WhiteCat/hitcircle@2x.png".to_string(),
            }],
            source: skinforge_core::bridge::SkinSource::Stable,
            root_dir: Some(stable_folder.clone()),
        };

        state.set_installed_skins(vec![stable_skin]);
        let resolved = resolve_slot_file_path(&state, ComponentSlot::Hitcircle);
        assert_eq!(resolved, Some(stable_folder.join("hitcircle@2x.png")));
    }

    #[test]
    fn combo_numbers_lookup_finds_digit_1_inside_subfolder() {
        let skin = Skin {
            id: "stable:Sub".to_string(),
            name: "Sub".to_string(),
            creator: "Tester".to_string(),
            is_protected: false,
            instantiation_info: String::new(),
            hash: String::new(),
            delete_pending: false,
            files: vec![
                SkinFile {
                    filename: "score/default-0.png".to_string(),
                    file_hash: "hash_0".to_string(),
                },
                SkinFile {
                    filename: "score/default-1.png".to_string(),
                    file_hash: "hash_1".to_string(),
                },
            ],
            source: skinforge_core::bridge::SkinSource::Stable,
            root_dir: None,
        };

        assert_eq!(
            find_file_hash_for_slot(&skin, ComponentSlot::ComboNumbers),
            Some("hash_1")
        );
    }

    #[test]
    fn decode_image_off_thread_downscales_thumb_and_preserves_original_size() {
        let dir = std::env::temp_dir().join(format!("skinforge_tex_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img_path = dir.join("big.png");
        let img = image::RgbaImage::from_pixel(640, 320, image::Rgba([224, 90, 151, 255]));
        img.save(&img_path).unwrap();

        let (thumb, orig) = decode_image_off_thread(&img_path, Some(160)).unwrap();
        assert_eq!(orig, [640, 320]);
        assert_eq!(thumb.size, [160, 80]);

        let (full, orig_full) = decode_image_off_thread(&img_path, None).unwrap();
        assert_eq!(orig_full, [640, 320]);
        assert_eq!(full.size, [640, 320]);

        let bad_path = dir.join("empty.png");
        std::fs::write(&bad_path, b"").unwrap();
        assert!(decode_image_off_thread(&bad_path, Some(160)).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
