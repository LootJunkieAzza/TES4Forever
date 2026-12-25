//! Active Native Oblivion navigation mode selection, INI persistence, CLI/env
//! override, and Bevy plugin registration.
//!
//! Strictly gated on [`nvf_assets::data::oblivion_game`] so Fallout: New Vegas
//! and TTW incur zero behavior or config changes.

use bevy::prelude::*;
pub use fnv_nav::OblivionNavMode;
use fnv_install::{guard_write, ini_get, ini_set};
use nvf_play::settings::SettingsFile;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};

/// INI section and key storing the user's preferred Oblivion navigation mode in `TES4Forever.ini`.
pub const OBLIVION_INI_SECTION: &str = "Oblivion";
pub const OBLIVION_NAV_MODE_KEY: &str = "oblivion_nav_mode";
pub const OBLIVION_NAV_MODE_ENV: &str = "NVF_OBLIVION_NAV_MODE";

static NAV_MODE_ATOMIC: AtomicU8 = AtomicU8::new(OblivionNavMode::ClassicPgrd.to_u8());
static NAV_MODE_CLI_OVERRIDE: AtomicBool = AtomicBool::new(false);
static NAV_MODE_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Test serialization guard for `NAV_MODE_ATOMIC` that restores the previous mode on drop.
#[doc(hidden)]
pub struct NavModeTestGuard {
    _lock: MutexGuard<'static, ()>,
    previous: OblivionNavMode,
}

impl Drop for NavModeTestGuard {
    fn drop(&mut self) {
        NAV_MODE_ATOMIC.store(self.previous.to_u8(), Ordering::Relaxed);
    }
}

/// Serialize tests that mutate the global Oblivion navigation mode atomic and restore on drop.
#[doc(hidden)]
pub fn lock_nav_mode_for_test() -> NavModeTestGuard {
    let lock = NAV_MODE_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let previous = current_oblivion_nav_mode();
    NavModeTestGuard { _lock: lock, previous }
}

/// Read the active Oblivion navigation mode globally (lock-free, usable by AI, Pilot, and UI).
#[inline]
pub fn current_oblivion_nav_mode() -> OblivionNavMode {
    OblivionNavMode::from_u8(NAV_MODE_ATOMIC.load(Ordering::Relaxed))
}

/// Returns `true` if `--oblivion-nav-mode` (or `NVF_OBLIVION_NAV_MODE`) explicitly overrode
/// the saved INI preference for the current process.
#[inline]
pub fn is_nav_mode_cli_override() -> bool {
    NAV_MODE_CLI_OVERRIDE.load(Ordering::Relaxed)
}

/// Update the active Oblivion navigation mode globally.
pub fn set_oblivion_nav_mode(mode: OblivionNavMode) {
    NAV_MODE_ATOMIC.store(mode.to_u8(), Ordering::Relaxed);
    info!(
        "oblivion nav mode: {} ({})",
        mode.cli_name(),
        mode.label()
    );
}

/// Clap `value_parser` for `--oblivion-nav-mode <classic|hybrid|navmesh>`.
pub fn parse_cli_nav_mode(raw: &str) -> Result<OblivionNavMode, String> {
    OblivionNavMode::parse_str(raw).ok_or_else(|| {
        format!(
            "invalid --oblivion-nav-mode '{raw}': expected one of classic, hybrid, navmesh"
        )
    })
}

/// Pure startup precedence helper (testable without mutating process-global atomics):
/// CLI flag > env var > `fallback`. Returns `(mode, overridden)`.
pub fn resolve_startup_nav_mode(
    cli_mode: Option<OblivionNavMode>,
    env_raw: Option<&str>,
    fallback: OblivionNavMode,
) -> (OblivionNavMode, bool) {
    if let Some(mode) = cli_mode {
        return (mode, true);
    }
    if let Some(raw) = env_raw {
        if let Some(mode) = OblivionNavMode::parse_str(raw) {
            return (mode, true);
        }
    }
    (fallback, false)
}

/// Apply CLI flag or `NVF_OBLIVION_NAV_MODE` environment variable at Oblivion startup.
///
/// Precedence:
/// 1. Explicit `--oblivion-nav-mode` CLI flag
/// 2. `NVF_OBLIVION_NAV_MODE` environment variable
/// 3. Persisted `[Oblivion] oblivion_nav_mode` in `TES4Forever.ini` (loaded in `PostStartup`)
/// 4. Default: [`OblivionNavMode::ClassicPgrd`]
pub fn apply_startup_nav_mode(cli_mode: Option<OblivionNavMode>) -> OblivionNavMode {
    let env_val = std::env::var(OBLIVION_NAV_MODE_ENV).ok();
    if cli_mode.is_none() {
        if let Some(raw) = env_val.as_deref() {
            if OblivionNavMode::parse_str(raw).is_none() {
                warn!(
                    "oblivion nav: ignoring unrecognized {OBLIVION_NAV_MODE_ENV}='{raw}' (expected classic|hybrid|navmesh)"
                );
            }
        }
    }
    let (mode, overridden) =
        resolve_startup_nav_mode(cli_mode, env_val.as_deref(), current_oblivion_nav_mode());
    NAV_MODE_CLI_OVERRIDE.store(overridden, Ordering::Relaxed);
    if overridden {
        NAV_MODE_ATOMIC.store(mode.to_u8(), Ordering::Relaxed);
        let source = if cli_mode.is_some() {
            "cli override"
        } else {
            "env override"
        };
        info!("oblivion nav mode: {} ({source})", mode.cli_name());
    }
    mode
}

/// Read persisted `[Oblivion] oblivion_nav_mode` from `path` (typically `TES4Forever.ini`).
pub fn load_persisted_nav_mode(path: &Path) -> Option<OblivionNavMode> {
    let text = std::fs::read_to_string(path).ok()?;
    let raw = ini_get(&text, OBLIVION_INI_SECTION, OBLIVION_NAV_MODE_KEY)?;
    OblivionNavMode::parse_str(&raw)
}

/// Persist `[Oblivion] oblivion_nav_mode=<classic|hybrid|navmesh>` into `path`.
pub fn save_persisted_nav_mode(path: &Path, mode: OblivionNavMode) -> bool {
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            warn!("oblivion nav: cannot read {}: {err}", path.display());
            return false;
        }
    };
    let updated = ini_set(
        &existing,
        OBLIVION_INI_SECTION,
        OBLIVION_NAV_MODE_KEY,
        mode.cli_name(),
    );
    if let Err(err) = guard_write(path, None) {
        warn!("oblivion nav: refused write to {}: {err}", path.display());
        return false;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(path, updated.as_bytes()) {
        Ok(()) => true,
        Err(err) => {
            warn!("oblivion nav: failed to persist mode to {}: {err}", path.display());
            false
        }
    }
}

/// Bevy resource mirroring the active Oblivion navigation mode & telemetry counters.
#[derive(Resource, Clone, Debug)]
pub struct OblivionNavSettings {
    pub mode: OblivionNavMode,
    pub cli_override: bool,
    pub routes_classic: u64,
    pub routes_hybrid: u64,
    pub routes_navmesh: u64,
}

impl Default for OblivionNavSettings {
    fn default() -> Self {
        Self {
            mode: current_oblivion_nav_mode(),
            cli_override: is_nav_mode_cli_override(),
            routes_classic: 0,
            routes_hybrid: 0,
            routes_navmesh: 0,
        }
    }
}

impl OblivionNavSettings {
    pub fn set_mode(&mut self, mode: OblivionNavMode, persist_file: Option<&Path>) {
        self.mode = mode;
        set_oblivion_nav_mode(mode);
        if let Some(path) = persist_file {
            save_persisted_nav_mode(path, mode);
        }
    }

    pub fn record_route(&mut self, source: &str) {
        match source {
            "classic_pgrd" => self.routes_classic = self.routes_classic.saturating_add(1),
            "runtime_navmesh" => self.routes_navmesh = self.routes_navmesh.saturating_add(1),
            _ => self.routes_hybrid = self.routes_hybrid.saturating_add(1),
        }
    }
}

/// Bevy plugin installing Oblivion navigation settings, INI loading, and Runtime NavMesh cache.
pub struct OblivionNavPlugin;

impl Plugin for OblivionNavPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OblivionNavSettings>()
            .init_resource::<crate::navmesh::OblivionRuntimeNavCache>()
            .add_systems(
                PostStartup,
                load_nav_mode_from_ini.run_if(nvf_assets::data::oblivion_game),
            );
    }
}

fn load_nav_mode_from_ini(
    mut settings: ResMut<OblivionNavSettings>,
    file: Option<Res<SettingsFile>>,
) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let cli = is_nav_mode_cli_override();
    settings.cli_override = cli;
    if !cli {
        if let Some(path) = file.as_deref().and_then(|f| f.0.as_deref()) {
            if let Some(saved) = load_persisted_nav_mode(path) {
                settings.mode = saved;
                NAV_MODE_ATOMIC.store(saved.to_u8(), Ordering::Relaxed);
                info!(
                    "oblivion nav mode: {} (loaded from {})",
                    saved.cli_name(),
                    path.display()
                );
                return;
            }
        }
    }
    settings.mode = current_oblivion_nav_mode();
    info!(
        "oblivion nav mode: {} ({})",
        settings.mode.cli_name(),
        settings.mode.label()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_ini_preserves_existing_bytes() {
        let ini = std::env::temp_dir().join(format!("nav-invalid-{}.ini", std::process::id()));
        let original = [0xff, 0xfe, 0x41, 0x00];
        std::fs::write(&ini, original).unwrap();
        let saved = save_persisted_nav_mode(&ini, OblivionNavMode::Hybrid);
        let after = std::fs::read(&ini).unwrap();
        std::fs::remove_file(ini).unwrap();
        assert!(!saved);
        assert_eq!(after, original);
    }

    #[test]
    fn ini_round_trip_and_cli_precedence() {
        let dir = std::env::temp_dir().join(format!(
            "nvf-obl-nav-ini-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let ini = dir.join("TES4Forever.ini");

        assert!(save_persisted_nav_mode(&ini, OblivionNavMode::RuntimeNavMesh));
        assert_eq!(
            load_persisted_nav_mode(&ini),
            Some(OblivionNavMode::RuntimeNavMesh)
        );

        assert!(save_persisted_nav_mode(&ini, OblivionNavMode::ClassicPgrd));
        assert_eq!(
            load_persisted_nav_mode(&ini),
            Some(OblivionNavMode::ClassicPgrd)
        );

        // CLI parser validates all 3 modes and rejects invalid input.
        assert_eq!(parse_cli_nav_mode("classic"), Ok(OblivionNavMode::ClassicPgrd));
        assert_eq!(parse_cli_nav_mode("hybrid"), Ok(OblivionNavMode::Hybrid));
        assert_eq!(parse_cli_nav_mode("navmesh"), Ok(OblivionNavMode::RuntimeNavMesh));
        assert!(parse_cli_nav_mode("invalid_mode").is_err());

        // Startup precedence is tested purely without mutating shared global atomics.
        assert_eq!(
            resolve_startup_nav_mode(
                Some(OblivionNavMode::Hybrid),
                Some("navmesh"),
                OblivionNavMode::ClassicPgrd
            ),
            (OblivionNavMode::Hybrid, true)
        );
        assert_eq!(
            resolve_startup_nav_mode(None, Some("navmesh"), OblivionNavMode::ClassicPgrd),
            (OblivionNavMode::RuntimeNavMesh, true)
        );
        assert_eq!(
            resolve_startup_nav_mode(None, Some("bogus"), OblivionNavMode::ClassicPgrd),
            (OblivionNavMode::ClassicPgrd, false)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
