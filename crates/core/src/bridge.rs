use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{CoreError, CoreResult};

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// Response envelope from the Realm bridge — mirrors C# `BridgeResult`.
#[derive(Debug, Deserialize)]
struct BridgeEnvelope<T> {
    success: bool,
    error: Option<String>,
    data: Option<T>,
}

/// A skin file entry from the Realm database — mirrors C# `SkinFileDto`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinFile {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub filename: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub file_hash: String,
}

/// Source game installation for a skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SkinSource {
    #[default]
    Lazer,
    Stable,
}

/// A skin entry from the Realm database or osu!stable Skins folder — mirrors C# `SkinDto`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skin {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub creator: String,
    #[serde(default, rename = "protected")]
    pub is_protected: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub instantiation_info: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub hash: String,
    #[serde(default)]
    pub delete_pending: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub files: Vec<SkinFile>,
    #[serde(default)]
    pub source: SkinSource,
    #[serde(default)]
    pub root_dir: Option<PathBuf>,
}

impl Skin {
    /// Resolves the physical path on disk for a `SkinFile` belonging to this skin.
    /// - For `osu!stable` skins (`root_dir` is `Some`), resolves relative to `root_dir`.
    /// - For `osu!lazer` skins (`source == Lazer`, `root_dir` is `None`), resolves inside `lazer_files_dir` via content hash.
    pub fn resolve_file_path(
        &self,
        lazer_files_dir: Option<&Path>,
        file: &SkinFile,
    ) -> Option<PathBuf> {
        if let Some(root) = &self.root_dir {
            Some(root.join(&file.filename))
        } else if self.source == SkinSource::Lazer {
            lazer_files_dir.and_then(|dir| crate::paths::hashed_storage_path(dir, &file.file_hash))
        } else {
            None
        }
    }

    /// Returns a compact lowercase badge label (`"lazer"` or `"stable"`).
    pub fn badge_label(&self) -> &'static str {
        match self.source {
            SkinSource::Lazer => "lazer",
            SkinSource::Stable => "stable",
        }
    }
}

/// Read-only wrapper around the `realm-bridge` executable.
/// Only inspects `client.realm` in read-only mode; skin import is performed via `.osk` launch.
pub struct RealmBridge {
    bridge_binary: PathBuf,
}

impl RealmBridge {
    pub fn new(bridge_binary: impl Into<PathBuf>) -> CoreResult<Self> {
        let bridge_binary = bridge_binary.into();
        if !bridge_binary.is_file() {
            return Err(CoreError::BridgeBinaryMissing(bridge_binary));
        }
        Ok(Self { bridge_binary })
    }

    /// Read-only skin list inspection from `client.realm`.
    pub fn dump_skins(&self, db_path: &Path) -> CoreResult<Vec<Skin>> {
        let output = self.run(&["dump-skins", "--db", &path_to_arg(db_path)])?;
        parse_envelope(&output)
    }

    fn run(&self, args: &[&str]) -> CoreResult<String> {
        let output = Command::new(&self.bridge_binary)
            .args(args)
            .output()
            .map_err(CoreError::BridgeSpawnFailed)?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if stdout.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let details = match (output.status.code(), stderr.is_empty()) {
                (Some(code), false) => format!(" (exit code {code}): {stderr}"),
                (Some(code), true) => format!(" (exit code {code})"),
                (None, false) => format!(": {stderr}"),
                (None, true) => String::new(),
            };
            return Err(CoreError::BridgeNoOutput { details });
        }
        Ok(stdout)
    }
}

fn parse_envelope<T: for<'de> Deserialize<'de>>(raw_json: &str) -> CoreResult<T> {
    let raw: BridgeEnvelope<serde_json::Value> = serde_json::from_str(raw_json)?;
    if !raw.success {
        return Err(CoreError::BridgeReportedError(raw.error.unwrap_or_else(
            || "bridge returned success:false without error message".to_string(),
        )));
    }
    let data = raw.data.ok_or_else(|| CoreError::BridgeNoOutput {
        details: " (envelope data field was null)".to_string(),
    })?;
    Ok(serde_json::from_value(data)?)
}

fn path_to_arg(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_binary_is_rejected_at_construction() {
        let result = RealmBridge::new("/definitely/does/not/exist/realm-bridge");
        assert!(matches!(result, Err(CoreError::BridgeBinaryMissing(_))));
    }

    #[test]
    fn deserializes_skins_with_null_nullable_fields() {
        let raw = r#"{
            "success": true,
            "data": [
                {
                    "id": "11111111-1111-1111-1111-111111111111",
                    "name": "NullCreatorSkin",
                    "creator": null,
                    "protected": false,
                    "instantiation_info": null,
                    "hash": null,
                    "delete_pending": false,
                    "files": [
                        { "filename": "cursor.png", "file_hash": "abcdef01" }
                    ]
                }
            ]
        }"#;

        let skins: Vec<Skin> = parse_envelope(raw).unwrap();
        assert_eq!(skins.len(), 1);
        assert_eq!(skins[0].name, "NullCreatorSkin");
        assert_eq!(skins[0].creator, "");
        assert_eq!(skins[0].instantiation_info, "");
        assert_eq!(skins[0].hash, "");
    }
}
