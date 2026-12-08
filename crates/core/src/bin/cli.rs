use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use skinforge_core::{
    bridge::{RealmBridge, Skin},
    categorize::{ComponentCategory, ComponentSlot},
    mixer::{self, LaunchTarget, ManifestMixPlan, SlotAssignment, SlotSource},
    paths,
    skin_ini::SkinIni,
    CoreError, CoreResult,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliLaunchTarget {
    None,
    Lazer,
    Stable,
}

impl From<CliLaunchTarget> for LaunchTarget {
    fn from(value: CliLaunchTarget) -> Self {
        match value {
            CliLaunchTarget::None => LaunchTarget::None,
            CliLaunchTarget::Lazer => LaunchTarget::Lazer,
            CliLaunchTarget::Stable => LaunchTarget::Stable,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "skinforge-cli",
    about = "SkinForge CLI for osu!lazer & osu!stable — read-only skin inspection and .osk export"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Locate osu!lazer data directory and print detected paths.
    FindLazer {
        #[arg(long)]
        lazer_path: Option<PathBuf>,
    },
    /// Calculate SHA-256 for a file and print its osu!lazer content-addressed storage path (read-only).
    HashFile {
        path: PathBuf,
        #[arg(long)]
        files_dir: PathBuf,
    },
    /// Invoke realm-bridge dump-skins (read-only) to inspect installed osu!lazer skins.
    DumpSkins {
        #[arg(long)]
        bridge_binary: PathBuf,
        #[arg(long)]
        db: PathBuf,
    },
    /// Inspect a donor skin directory and list components by category.
    InspectDonor {
        /// Path to skin directory.
        donor: PathBuf,
    },
    /// Export a mixed skin as a universal .osk archive and optionally open it in osu!.
    ExportOsk {
        /// Path to osu!lazer client.realm (optional if using --stable-skins-dir).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Path to realm-bridge binary (required when --db is provided).
        #[arg(long)]
        bridge_binary: Option<PathBuf>,
        /// Path to osu!lazer files/ directory (defaults to sibling of --db).
        #[arg(long)]
        files_dir: Option<PathBuf>,
        /// Path to osu!stable Skins/ directory.
        #[arg(long)]
        stable_skins_dir: Option<PathBuf>,
        /// ID of the base skin.
        #[arg(long)]
        base_skin_id: String,
        /// Optional ID of a donor skin to apply for all cursor/gameplay/audio slots.
        #[arg(long)]
        donor_skin_id: Option<String>,
        /// Name of the exported skin in skin.ini.
        #[arg(long)]
        name: String,
        /// Creator of the exported skin in skin.ini.
        #[arg(long, default_value = "SkinForge")]
        creator: String,
        /// Output .osk file path.
        #[arg(long)]
        out: PathBuf,
        /// Optionally launch the exported .osk file in osu!lazer or osu!stable.
        #[arg(long, value_enum, default_value_t = CliLaunchTarget::None)]
        launch: CliLaunchTarget,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Commands::FindLazer { lazer_path } => run_find_lazer(lazer_path),
        Commands::HashFile { path, files_dir } => run_hash_file(&path, &files_dir),
        Commands::DumpSkins { bridge_binary, db } => run_dump_skins(&bridge_binary, &db),
        Commands::InspectDonor { donor } => run_inspect_donor(&donor),
        Commands::ExportOsk {
            db,
            bridge_binary,
            files_dir,
            stable_skins_dir,
            base_skin_id,
            donor_skin_id,
            name,
            creator,
            out,
            launch,
        } => run_export_osk(
            db,
            bridge_binary,
            files_dir,
            stable_skins_dir,
            base_skin_id,
            donor_skin_id,
            name,
            creator,
            &out,
            launch.into(),
        ),
    };

    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run_find_lazer(lazer_path: Option<PathBuf>) -> CoreResult<()> {
    let installation = paths::resolve_lazer_root_with_override(lazer_path)?;
    println!("root:         {}", installation.root.display());
    println!("client.realm: {}", installation.client_realm.display());
    println!("files_dir:    {}", installation.files_dir.display());
    Ok(())
}

fn run_hash_file(path: &Path, files_dir: &Path) -> CoreResult<()> {
    let hash = skinforge_core::storage::sha256_hex(path)?;
    let destination = paths::hashed_storage_path(files_dir, &hash)
        .expect("SHA-256 hex digest is always 64 ASCII chars");
    println!("hash:        {hash}");
    println!("destination: {}", destination.display());
    println!("exists:      {}", destination.is_file());
    Ok(())
}

fn run_dump_skins(bridge_binary: &Path, db: &Path) -> CoreResult<()> {
    let bridge = RealmBridge::new(bridge_binary)?;
    let skins = bridge.dump_skins(db)?;
    println!("{}", serde_json::to_string_pretty(&skins).unwrap());
    Ok(())
}

fn run_inspect_donor(donor: &Path) -> CoreResult<()> {
    if !donor.is_dir() {
        return Err(CoreError::MixFailed(format!(
            "'{}' is not a directory",
            donor.display()
        )));
    }
    let loaded = mixer::load_donor(donor)?;

    println!(
        "skin.ini Name:   {}",
        loaded.ini.skin_name().unwrap_or("(none)")
    );
    println!(
        "skin.ini Author: {}",
        loaded.ini.skin_author().unwrap_or("(none)")
    );
    println!("combo colours:   {:?}", loaded.ini.combo_colours());
    println!();

    for category in [
        ComponentCategory::Cursor,
        ComponentCategory::Gameplay,
        ComponentCategory::Hud,
        ComponentCategory::Interface,
        ComponentCategory::Audio,
        ComponentCategory::Other,
    ] {
        let items = loaded.components_by_category(category);
        println!("{category:?} ({}):", items.len());
        for item in items {
            println!("  {} -> {}", item.filename, item.component_key);
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_export_osk(
    db: Option<PathBuf>,
    bridge_binary: Option<PathBuf>,
    files_dir: Option<PathBuf>,
    stable_skins_dir: Option<PathBuf>,
    base_skin_id: String,
    donor_skin_id: Option<String>,
    name: String,
    creator: String,
    out: &Path,
    launch: LaunchTarget,
) -> CoreResult<()> {
    let mut installed_skins: Vec<Skin> = Vec::new();
    let mut resolved_files_dir = files_dir;
    let mut resolved_stable_root: Option<PathBuf> = None;

    if let Some(db_path) = db {
        let bin = bridge_binary
            .or_else(paths::find_realm_bridge_binary)
            .ok_or_else(|| CoreError::BridgeBinaryMissing(PathBuf::from("realm-bridge")))?;
        let bridge = RealmBridge::new(bin)?;
        installed_skins.extend(bridge.dump_skins(&db_path)?);
        if resolved_files_dir.is_none() {
            resolved_files_dir = db_path.parent().map(|p| p.join("files"));
        }
    }

    if let Some(stable_dir) = stable_skins_dir {
        if let Some(inst) = paths::resolve_stable_root_with_override(Some(stable_dir.clone())) {
            resolved_stable_root = Some(inst.root);
            installed_skins.extend(paths::scan_stable_skins(&inst.skins_dir));
        } else {
            installed_skins.extend(paths::scan_stable_skins(&stable_dir));
        }
    }

    let base_skin = installed_skins
        .iter()
        .find(|s| s.id == base_skin_id)
        .ok_or_else(|| CoreError::MixFailed(format!("Base skin '{base_skin_id}' not found")))?;

    let mut ini = base_skin
        .files
        .iter()
        .find(|f| f.filename.eq_ignore_ascii_case("skin.ini"))
        .and_then(|f| base_skin.resolve_file_path(resolved_files_dir.as_deref(), f))
        .and_then(|p| SkinIni::read_from_file(&p).ok())
        .unwrap_or_default();

    ini.set_general("Name", &name);
    ini.set_general("Author", &creator);
    if ini.general("Version").is_none() {
        ini.set_general("Version", "latest");
    }

    let slots = match donor_skin_id {
        Some(donor_id) => ComponentSlot::all()
            .iter()
            .map(|&slot| SlotAssignment {
                slot,
                source: SlotSource::Donor(donor_id.clone()),
            })
            .collect(),
        None => Vec::new(),
    };

    let plan = ManifestMixPlan {
        base_skin_id,
        new_skin_name: name,
        new_skin_creator: creator,
        slots,
    };

    let ini_text = ini.to_string();
    mixer::export_osk(
        resolved_files_dir.as_deref(),
        &installed_skins,
        &plan,
        Some(&ini_text),
        out,
    )?;
    println!("exported .osk to {}", out.display());

    if launch != LaunchTarget::None {
        mixer::launch_osk_with_target(out, launch, resolved_stable_root.as_deref())?;
        println!("launched {} in {:?}", out.display(), launch);
    }

    Ok(())
}
