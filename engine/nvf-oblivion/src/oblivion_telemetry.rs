//! Opt-in read-only telemetry hooks for Oblivion.
//!
//! Strictly read-only observability gated on `--telemetry-jsonl <path>`,
//! `NVF_OBL_TELEMETRY_LOG`, or `NVF_TELEMETRY_JSONL` (plus optional
//! `NVF_OBL_PCM_TAP_DIR` for 16-bit WAV voice taps and optional
//! `NVF_OBL_TELEMETRY_WATCH_REFS` comma-separated hex FormIDs).
//!
//! Every output path is checked with [`fnv_install::guard_write`] before any
//! directory creation or file write so game installation folders are never modified.
//! Only measured runtime values are emitted.
//!
//! Wire format (one JSON object per line):
//! ```text
//! NVF_OBL_TELEMETRY|{"t":12.50,"event":"<event_name>","metrics":{...}}
//! ```

use fnv_install::{guard_write, GameInstall};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Canonical line prefix consumed by external runners.
pub const TELEMETRY_PREFIX: &str = "NVF_OBL_TELEMETRY|";
/// Optional comma-separated hex FormIDs to trace in `actor_trace_sample`.
pub const WATCH_REFS_ENV: &str = "NVF_OBL_TELEMETRY_WATCH_REFS";
/// [design] Maximum nearby actors sampled around the player when `WATCH_REFS_ENV` is unset.
const MAX_NEARBY_TRACE_ACTORS: usize = 8;
/// [design] Maximum horizontal distance (game units) for dynamic nearby actor tracing.
const NEARBY_TRACE_RADIUS: f32 = 4096.0;

static ENABLED: AtomicBool = AtomicBool::new(false);
static START_TIME: OnceLock<Instant> = OnceLock::new();
static WRITER: OnceLock<Mutex<Option<BufWriter<File>>>> = OnceLock::new();
static PCM_TAP_DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static PCM_TAP_SEQ: AtomicU64 = AtomicU64::new(0);

fn writer_cell() -> &'static Mutex<Option<BufWriter<File>>> {
    WRITER.get_or_init(|| Mutex::new(None))
}

fn pcm_tap_cell() -> &'static Mutex<Option<PathBuf>> {
    PCM_TAP_DIR.get_or_init(|| Mutex::new(None))
}

/// Validates a telemetry output path against [`fnv_install::guard_write`].
pub fn check_output_path(path: &Path, game: Option<&GameInstall>) -> std::io::Result<()> {
    guard_write(path, game).map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string()))
}

/// Parses optional comma/whitespace-separated hex FormIDs (e.g. `NVF_OBL_TELEMETRY_WATCH_REFS`).
pub fn parse_watch_refs(raw: &str) -> Vec<fnv_sim::FormId> {
    let mut out = Vec::new();
    for tok in raw.split(|c: char| c == ',' || c.is_ascii_whitespace()) {
        let trimmed = tok.trim().trim_start_matches("0x").trim_start_matches("0X");
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = u32::from_str_radix(trimmed, 16) {
            let fid = fnv_sim::FormId(v);
            if !out.contains(&fid) {
                out.push(fid);
            }
        }
    }
    out
}

/// Initialize the read-only telemetry log from an explicit CLI path (taking precedence)
/// or from `NVF_OBL_TELEMETRY_LOG` / `NVF_TELEMETRY_JSONL` environment variables.
pub fn init(cli_path: Option<&Path>) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    START_TIME.get_or_init(Instant::now);
    set_pcm_tap_dir(
        std::env::var_os("NVF_OBL_PCM_TAP_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
    );
    let resolved = cli_path
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("NVF_OBL_TELEMETRY_LOG")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| {
            std::env::var_os("NVF_TELEMETRY_JSONL")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        });
    let Some(path) = resolved else {
        ENABLED.store(false, Ordering::Release);
        return;
    };
    if let Err(err) = check_output_path(&path, None) {
        bevy::prelude::warn!("oblivion telemetry: refused log path {}: {err}", path.display());
        ENABLED.store(false, Ordering::Release);
        return;
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Err(err) = check_output_path(parent, None).and_then(|()| std::fs::create_dir_all(parent)) {
            bevy::prelude::warn!("oblivion telemetry: cannot create dir {}: {err}", parent.display());
            ENABLED.store(false, Ordering::Release);
            return;
        }
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => {
            if let Ok(mut guard) = writer_cell().lock() {
                *guard = Some(BufWriter::new(file));
                ENABLED.store(true, Ordering::Release);
            }
        }
        Err(err) => {
            bevy::prelude::warn!("oblivion telemetry: cannot open {}: {err}", path.display());
            ENABLED.store(false, Ordering::Release);
        }
    }
}

/// Flush and disable the telemetry log.
pub fn disable() {
    ENABLED.store(false, Ordering::Release);
    if let Ok(mut guard) = writer_cell().lock() {
        if let Some(ref mut w) = *guard {
            let _ = w.flush();
        }
        *guard = None;
    }
}

/// Configure the optional WAV PCM tap output directory programmatically.
/// Refuses directories inside a guarded game installation folder.
pub fn set_pcm_tap_dir(dir: Option<PathBuf>) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let checked = dir.and_then(|d| {
        if let Err(err) = check_output_path(&d, None) {
            bevy::prelude::warn!("oblivion telemetry: refused PCM tap dir {}: {err}", d.display());
            return None;
        }
        if let Err(err) = std::fs::create_dir_all(&d) {
            bevy::prelude::warn!("oblivion telemetry: cannot create PCM tap dir {}: {err}", d.display());
            return None;
        }
        Some(d)
    });
    if let Ok(mut guard) = pcm_tap_cell().lock() {
        *guard = checked;
    }
}

/// Fast-path check: `true` only when a telemetry log file is actively configured.
#[inline]
pub fn is_enabled() -> bool {
    nvf_assets::data::oblivion_game() && ENABLED.load(Ordering::Acquire)
}

/// Format a single `NVF_OBL_TELEMETRY|{...}` line without touching disk.
pub fn format_line(t_secs: f64, event: &str, metrics: &serde_json::Value) -> String {
    let t = if t_secs.is_finite() && t_secs >= 0.0 {
        (t_secs * 1000.0).round() / 1000.0
    } else {
        0.0
    };
    let payload = serde_json::json!({
        "t": t,
        "event": event,
        "metrics": metrics,
    });
    format!("{TELEMETRY_PREFIX}{payload}")
}

/// Emit one read-only telemetry JSONL event if enabled; pure no-op when disabled.
pub fn emit(event: &str, metrics: serde_json::Value) {
    if !is_enabled() {
        return;
    }
    let elapsed = START_TIME
        .get_or_init(Instant::now)
        .elapsed()
        .as_secs_f64();
    let line = format_line(elapsed, event, &metrics);
    if let Ok(mut guard) = writer_cell().lock() {
        if let Some(ref mut w) = *guard {
            let _ = writeln!(w, "{line}");
            let _ = w.flush();
        }
    }
}

/// Summary metrics for decoded voice/audio PCM buffers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PcmStats {
    pub sample_rate: u32,
    pub channels: u16,
    pub frame_count: usize,
    pub duration_secs: f64,
    pub rms: f32,
    pub peak: f32,
    pub clip_count: usize,
    pub non_finite_count: usize,
    pub max_step: f32,
}

/// Compute PCM quality metrics on interleaved `f32` samples.
pub fn compute_pcm_stats(samples: &[f32], sample_rate: u32, channels: u16) -> PcmStats {
    let ch = usize::from(channels.max(1));
    let frame_count = samples.len() / ch;
    let duration_secs = if sample_rate > 0 {
        frame_count as f64 / f64::from(sample_rate)
    } else {
        0.0
    };
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f32;
    let mut clip_count = 0usize;
    let mut non_finite_count = 0usize;
    let mut max_step = 0.0f32;
    let mut prev = [0.0f32; 8];
    let mut has_prev = false;
    for frame in samples.chunks_exact(ch) {
        for (c, &s) in frame.iter().enumerate() {
            if !s.is_finite() {
                non_finite_count += 1;
                continue;
            }
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            if a > 0.999 {
                clip_count += 1;
            }
            sum_sq += f64::from(s) * f64::from(s);
            if has_prev && c < prev.len() {
                let step = (s - prev[c]).abs();
                if step > max_step {
                    max_step = step;
                }
            }
            if c < prev.len() {
                prev[c] = s;
            }
        }
        has_prev = true;
    }
    let valid_samples = samples.len().saturating_sub(non_finite_count);
    let rms = if valid_samples > 0 {
        (sum_sq / valid_samples as f64).sqrt() as f32
    } else {
        0.0
    };
    PcmStats {
        sample_rate,
        channels,
        frame_count,
        duration_secs,
        rms,
        peak,
        clip_count,
        non_finite_count,
        max_step,
    }
}

/// Write interleaved `f32` PCM samples to a 16-bit little-endian RIFF WAVE file,
/// guarded by [`fnv_install::guard_write`].
pub fn write_pcm_wav_file(
    out_path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> std::io::Result<()> {
    write_pcm_wav_file_guarded(out_path, None, sample_rate, channels, samples)
}

fn write_pcm_wav_file_guarded(
    out_path: &Path,
    game: Option<&GameInstall>,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> std::io::Result<()> {
    if !nvf_assets::data::oblivion_game() {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    check_output_path(out_path, game)?;
    let ch = channels.max(1);
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate.saturating_mul(u32::from(ch) * 2);
    let block_align = ch * 2;
    let mut file = BufWriter::new(File::create(out_path)?);
    file.write_all(b"RIFF")?;
    file.write_all(&(36u32.saturating_add(data_bytes)).to_le_bytes())?;
    file.write_all(b"WAVE")?;
    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&ch.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?; // bits per sample
    file.write_all(b"data")?;
    file.write_all(&data_bytes.to_le_bytes())?;
    for &s in samples {
        let clamped = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        let q = (clamped * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        file.write_all(&q.to_le_bytes())?;
    }
    file.flush()
}

/// Callback wired into `nvf_play::voice::set_voice_pcm_tap`:
/// writes optional guarded WAV tap to `NVF_OBL_PCM_TAP_DIR` and emits `voice_pcm_tap` telemetry.
pub fn on_voice_pcm_decoded(path: &str, sample_rate: u32, channels: u16, samples: &[f32]) {
    if !nvf_assets::data::oblivion_game() {
        return;
    }
    let tap_dir = pcm_tap_cell().lock().ok().and_then(|g| g.clone());
    let enabled = is_enabled();
    if !enabled && tap_dir.is_none() {
        return;
    }
    let stats = compute_pcm_stats(samples, sample_rate, channels);
    let wav_name = tap_dir.and_then(|dir| {
        let seq = PCM_TAP_SEQ.fetch_add(1, Ordering::Relaxed);
        let stem = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("voice");
        let clean: String = stem
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .take(64)
            .collect();
        let file_path = dir.join(format!("{clean}_{seq:04}.wav"));
        write_pcm_wav_file(&file_path, sample_rate, channels, samples)
            .ok()
            .map(|()| file_path.file_name().unwrap_or_default().to_string_lossy().into_owned())
    });
    if enabled {
        emit(
            "voice_pcm_tap",
            serde_json::json!({
                "path": path,
                "sample_rate": stats.sample_rate,
                "channels": stats.channels,
                "rms": stats.rms,
                "peak": stats.peak,
                "clip_count": stats.clip_count,
                "clip_duration_secs": stats.duration_secs,
                "wav_file": wav_name,
            }),
        );
    }
}

/// Emit `screen_state` when active UI screen changes.
pub fn emit_screen_state(screen: &str) {
    if !is_enabled() {
        return;
    }
    emit(
        "screen_state",
        serde_json::json!({
            "screen": screen,
        }),
    );
}

fn classify_screen_for_kind(
    menu_open: bool,
    chargen_open: bool,
    oblivion_chargen_kind: Option<fnv_game::oblivion_chargen::OblivionMenuKind>,
    paused: bool,
    in_menu_state: bool,
) -> &'static str {
    if menu_open {
        "title_menu"
    } else if chargen_open {
        if oblivion_chargen_kind == Some(fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu) {
            "racemenu"
        } else {
            "chargen_menu"
        }
    } else if paused {
        "pause"
    } else if in_menu_state {
        "inventory_menu"
    } else {
        "gameplay"
    }
}

fn classify_screen(
    menu_open: bool,
    chargen_open: Option<&nvf_play::chargen::OpenMenu>,
    paused: bool,
    in_menu_state: bool,
) -> &'static str {
    let kind = chargen_open.and_then(|open| match open {
        nvf_play::chargen::OpenMenu::Oblivion(m) => Some(m.kind),
        _ => None,
    });
    classify_screen_for_kind(menu_open, chargen_open.is_some(), kind, paused, in_menu_state)
}

fn is_same_loaded_space(
    location: Option<&nvf_play::Location>,
    actor_cell: Option<fnv_sim::FormId>,
    actor_world: Option<fnv_sim::FormId>,
) -> bool {
    let Some(loc) = location else {
        return false;
    };
    if let Some(interior) = loc.interior {
        actor_cell == Some(fnv_sim::FormId(interior))
    } else {
        actor_world == Some(fnv_sim::FormId(loc.world))
    }
}

fn equipped_weapon_form_id(
    inv: &fnv_sim::inventory::Inventory,
    forms: &fnv_sim::FormStore,
) -> u32 {
    inv.equipped()
        .into_iter()
        .find(|&id| forms.sig(id) == Some(*b"WEAP"))
        .map_or(0, |id| id.0)
}

/// Emit `options_state` when live Oblivion options change.
pub fn emit_options_state(
    ui_layout: &str,
    master_volume: f32,
    voice_volume: f32,
    dialogue_subtitles: bool,
    auto_sprint: bool,
) {
    if !is_enabled() {
        return;
    }
    emit(
        "options_state",
        serde_json::json!({
            "ui_layout": ui_layout,
            "master_volume": master_volume,
            "voice_volume": voice_volume,
            "dialogue_subtitles": dialogue_subtitles,
            "auto_sprint": auto_sprint,
        }),
    );
}

/// Emit `block_event` directly from live Oblivion melee block resolution.
pub fn emit_block_event(
    blocked: bool,
    block_damage_reduction_fraction: f32,
    attacker_recoils: bool,
    defender_staggers: bool,
) {
    if !is_enabled() {
        return;
    }
    emit(
        "block_event",
        serde_json::json!({
            "blocked": blocked,
            "block_damage_reduction_fraction": block_damage_reduction_fraction,
            "attacker_recoil_triggered": attacker_recoils,
            "defender_staggers": defender_staggers,
        }),
    );
}

/// Register the opt-in read-only Oblivion telemetry observer systems and voice PCM tap.
pub fn install(app: &mut bevy::prelude::App) {
    use bevy::prelude::*;
    if nvf_assets::data::oblivion_game() {
        nvf_play::voice::set_voice_pcm_tap(Some(on_voice_pcm_decoded));
    }
    app.add_systems(
        Update,
        (
            observe_screen_and_travel,
            observe_racemenu_and_audio,
            observe_actors_and_ecology,
            observe_combat_and_spells,
        )
            .run_if(is_enabled)
            .run_if(nvf_assets::data::oblivion_game),
    );
}

type OptionsSnapshotKey = (&'static str, u32, u32, bool, bool);

#[allow(clippy::too_many_arguments)]
fn observe_screen_and_travel(
    play: Option<bevy::prelude::Res<bevy::prelude::State<nvf_play::PlayState>>>,
    menu: Option<bevy::prelude::Res<nvf_play::main_menu::MainMenu>>,
    paused: Option<bevy::prelude::Res<nvf_play::pause::Paused>>,
    chargen: Option<bevy::prelude::Res<nvf_play::chargen::ChargenMenus>>,
    location: Option<bevy::prelude::Res<nvf_play::Location>>,
    ui_settings: Option<bevy::prelude::Res<crate::oblivion_menu::assets::OblivionUiSettings>>,
    extra_settings: Option<bevy::prelude::Res<crate::oblivion_options::OblivionExtraSettings>>,
    mut last_screen: bevy::prelude::Local<Option<&'static str>>,
    mut last_location: bevy::prelude::Local<Option<(u32, Option<u32>)>>,
    mut last_options: bevy::prelude::Local<Option<OptionsSnapshotKey>>,
) {
    let screen = classify_screen(
        menu.as_deref().is_some_and(|m| m.open),
        chargen.as_deref().and_then(|c| c.open.as_ref()),
        paused.as_deref().is_some_and(|p| p.0),
        play.as_deref().is_some_and(|s| *s.get() == nvf_play::PlayState::Menu),
    );
    if *last_screen != Some(screen) {
        *last_screen = Some(screen);
        emit_screen_state(screen);
    }
    if let Some(ex) = extra_settings.as_deref() {
        let layout = match ui_settings
            .as_deref()
            .map(|u| u.layout)
            .unwrap_or_else(crate::oblivion_menu::assets::current_ui_layout)
        {
            crate::oblivion_menu::assets::OblivionUiLayout::Classic => "classic",
            crate::oblivion_menu::assets::OblivionUiLayout::Remastered => "remastered",
        };
        let key = (
            layout,
            ex.master_volume.to_bits(),
            ex.voice_volume.to_bits(),
            ex.dialogue_subtitles,
            ex.auto_sprint,
        );
        if *last_options != Some(key) {
            *last_options = Some(key);
            emit_options_state(
                layout,
                ex.master_volume,
                ex.voice_volume,
                ex.dialogue_subtitles,
                ex.auto_sprint,
            );
        }
    }
    if let Some(loc) = location.as_deref() {
        let cur = (loc.world, loc.interior);
        if *last_location != Some(cur) {
            let initial = last_location.is_none();
            *last_location = Some(cur);
            emit(
                "location_changed",
                serde_json::json!({
                    "world_form_id": format!("{:08X}", loc.world),
                    "interior_cell_form_id": loc.interior.map(|id| format!("{id:08X}")),
                    "is_exterior": loc.interior.is_none(),
                    "initial": initial,
                }),
            );
        }
    }
}

fn observe_racemenu_and_audio(
    time: bevy::prelude::Res<bevy::prelude::Time<bevy::prelude::Real>>,
    chargen: Option<bevy::prelude::Res<nvf_play::chargen::ChargenMenus>>,
    voice: Option<bevy::prelude::Res<nvf_play::voice::VoiceState>>,
    lip: Option<bevy::prelude::Res<crate::oblivion_lip_sync::OblivionLipSyncState>>,
    mut last_race_key: bevy::prelude::Local<Option<(u32, bool)>>,
    mut audio_accum: bevy::prelude::Local<f32>,
) {
    if let Some(ch) = chargen.as_deref() {
        if let Some(nvf_play::chargen::OpenMenu::Oblivion(ref m)) = ch.open {
            if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu {
                let race_idx = m.selected_race as u32;
                let key = (race_idx, m.female);
                if *last_race_key != Some(key) {
                    *last_race_key = Some(key);
                    emit(
                        "racemenu_selection",
                        serde_json::json!({
                            "selected_race_index": race_idx,
                            "female": m.female,
                        }),
                    );
                }
            }
        }
    }
    *audio_accum += time.delta_secs();
    if *audio_accum >= 2.0 {
        *audio_accum = 0.0;
        let spoken_n = voice.as_deref().map_or(0, |v| v.spoken().count());
        let lip_n = lip.as_deref().map_or(0, |l| l.active_poses().count());
        let frac = if spoken_n > 0 { (lip_n as f32 / spoken_n as f32).clamp(0.0, 1.0) } else { 0.0 };
        emit(
            "audio_idle_summary",
            serde_json::json!({
                "spoken_lines_active": spoken_n,
                "lip_sync_active_fraction": frac,
            }),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn observe_actors_and_ecology(
    time: bevy::prelude::Res<bevy::prelude::Time<bevy::prelude::Real>>,
    sim: Option<bevy::prelude::Res<nvf_play::sim::SimState>>,
    script: Option<bevy::prelude::Res<nvf_play::script::ScriptState>>,
    location: Option<bevy::prelude::Res<nvf_play::Location>>,
    player: Option<bevy::prelude::Res<nvf_play::player::Player>>,
    mut actor_accum: bevy::prelude::Local<f32>,
    mut eco_accum: bevy::prelude::Local<f32>,
    mut watch_override: bevy::prelude::Local<Option<Vec<fnv_sim::FormId>>>,
) {
    let dt = time.delta_secs();
    *actor_accum += dt;
    *eco_accum += dt;

    // 0.5s active actor trace sample: samples either caller-supplied FormIDs from
    // `NVF_OBL_TELEMETRY_WATCH_REFS` or the player plus nearest enabled actors.
    if *actor_accum >= 0.5 {
        *actor_accum = 0.0;
        if let (Some(sim), Some(rt)) = (sim.as_deref(), script.as_deref().and_then(|s| s.rt.as_ref())) {
            let explicit = watch_override.get_or_insert_with(|| {
                std::env::var(WATCH_REFS_ENV)
                    .map(|raw| parse_watch_refs(&raw))
                    .unwrap_or_default()
            });
            let sampled: Vec<fnv_sim::FormId> = if !explicit.is_empty() {
                explicit.clone()
            } else {
                let origin = player
                    .as_deref()
                    .map(|p| p.feet)
                    .or_else(|| sim.world.peek(fnv_sim::FormId::PLAYER_REF).map(|s| s.pos))
                    .unwrap_or([0.0; 3]);
                let mut nearby: Vec<(f32, fnv_sim::FormId)> = rt
                    .game
                    .extra
                    .keys()
                    .copied()
                    .filter(|&fid| fid != fnv_sim::FormId::PLAYER_REF)
                    .filter_map(|fid| {
                        let st = sim.world.peek(fid)?;
                        if !st.enabled() || !rt.game.data.actors.contains_key(&st.base) {
                            return None;
                        }
                        if !is_same_loaded_space(location.as_deref(), st.cell, sim.world.worldspace_of(fid)) {
                            return None;
                        }
                        let dist = (st.pos[0] - origin[0]).hypot(st.pos[1] - origin[1]);
                        (dist <= NEARBY_TRACE_RADIUS).then_some((dist, fid))
                    })
                    .collect();
                nearby.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.0.cmp(&b.1.0)));
                let mut refs = Vec::with_capacity(1 + MAX_NEARBY_TRACE_ACTORS);
                refs.push(fnv_sim::FormId::PLAYER_REF);
                refs.extend(nearby.into_iter().take(MAX_NEARBY_TRACE_ACTORS).map(|(_, fid)| fid));
                refs
            };
            for fid in sampled {
                let Some(st) = sim.world.peek(fid) else { continue };
                let pkg = rt.game.extra.get(&fid).and_then(|e| e.current_package).map_or(0, |p| p.0);
                let in_combat = rt.game.awareness.get(fid).is_some_and(|a| a.combat_target().is_some());
                let weap = st
                    .inventory
                    .as_ref()
                    .map_or(0, |inv| equipped_weapon_form_id(inv, sim.forms));
                emit(
                    "actor_trace_sample",
                    serde_json::json!({
                        "ref": format!("{:08X}", fid.0),
                        "base": format!("{:08X}", st.base.0),
                        "cell": format!("{:08X}", st.cell.map_or(0, |c| c.0)),
                        "x": st.pos[0],
                        "y": st.pos[1],
                        "z": st.pos[2],
                        "yaw": st.rot[2],
                        "pkg": format!("{pkg:08X}"),
                        "weap": format!("{weap:08X}"),
                        "in_combat": in_combat,
                    }),
                );
            }
        }
    }

    // 2.0s exterior nearby creature census (current loaded worldspace only).
    if *eco_accum >= 2.0 {
        *eco_accum = 0.0;
        let is_exterior = location.as_deref().is_some_and(|l| l.interior.is_none());
        if is_exterior {
            if let (Some(sim), Some(rt), Some(p)) = (
                sim.as_deref(),
                script.as_deref().and_then(|s| s.rt.as_ref()),
                player.as_deref(),
            ) {
                let mut count = 0usize;
                let mut dist_sum = 0.0f64;
                let mut species: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
                for &fid in rt.game.extra.keys() {
                    if fid == fnv_sim::FormId::PLAYER_REF {
                        continue;
                    }
                    let Some(st) = sim.world.peek(fid) else { continue };
                    if !st.enabled() {
                        continue;
                    }
                    if !is_same_loaded_space(location.as_deref(), st.cell, sim.world.worldspace_of(fid)) {
                        continue;
                    }
                    let is_crea = rt
                        .game
                        .data
                        .actors
                        .get(&st.base)
                        .is_some_and(|a| &a.sig == b"CREA")
                        || sim
                            .forms
                            .sig(st.base)
                            .is_some_and(|sig| &sig == b"CREA" || &sig == b"LVLC");
                    if !is_crea {
                        continue;
                    }
                    let d = ((st.pos[0] - p.feet[0]).powi(2) + (st.pos[1] - p.feet[1]).powi(2)).sqrt();
                    if d <= 16_384.0 {
                        count += 1;
                        dist_sum += f64::from(d);
                        let key = sim
                            .forms
                            .get(st.base)
                            .and_then(|b| b.edid.clone())
                            .unwrap_or_else(|| format!("{:08X}", st.base.0));
                        *species.entry(key).or_insert(0) += 1;
                    }
                }
                let mean_dist = if count > 0 { dist_sum / count as f64 } else { 0.0 };
                emit(
                    "nearby_creature_summary",
                    serde_json::json!({
                        "nearby_creature_count": count,
                        "mean_distance_units": mean_dist,
                        "species_distribution": species,
                    }),
                );
            }
        }
    }
}

fn observe_combat_and_spells(
    mut casts: bevy::prelude::MessageReader<crate::oblivion_magic::OblivionSpellCastRequest>,
    combat: Option<bevy::prelude::Res<crate::oblivion_combat::OblivionCombatState>>,
    mut last_weapon_sig: bevy::prelude::Local<Option<(u32, bool)>>,
) {
    for c in casts.read() {
        emit(
            "spell_cast",
            serde_json::json!({
                "caster": format!("{:08X}", c.caster.0),
                "spell_id": format!("{:08X}", c.spell_id.0),
                "magicka_cost": c.magicka_cost,
                "school": format!("{:?}", c.school),
            }),
        );
    }
    if let Some(c) = combat.as_deref() {
        let wid = c.weapon.as_ref().map_or(0, |w| w.form_id.0);
        let key = (wid, c.blocking);
        if *last_weapon_sig != Some(key) {
            *last_weapon_sig = Some(key);
            emit(
                "weapon_state_sample",
                serde_json::json!({
                    "weapon_id": format!("{wid:08X}"),
                    "weapon_kind": format!("{:?}", c.active_weapon_kind()),
                    "blocking": c.blocking,
                }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallout_condition_creates_no_artifacts() {
        // Isolate the process-wide game flag, environment and telemetry cells.
        const CHILD: &str = "NVF_TEST_FALLOUT_TELEMETRY_CHILD";
        if std::env::var_os(CHILD).is_some() {
            nvf_assets::data::set_oblivion_game(false);
            let enabled = is_enabled();
            let log = PathBuf::from(std::env::var_os("NVF_OBL_TELEMETRY_LOG").unwrap());
            let tap = PathBuf::from(std::env::var_os("NVF_OBL_PCM_TAP_DIR").unwrap());
            assert!(!log.exists() && !tap.exists() && !log.parent().unwrap().exists());
            assert!(!enabled);
            assert!(WRITER.get().is_none() && PCM_TAP_DIR.get().is_none());
            init(None);
            set_pcm_tap_dir(Some(tap));
            on_voice_pcm_decoded("clip", 48_000, 1, &[0.5]);
            assert!(!is_enabled() && !log.parent().unwrap().exists());
            println!("fallout condition checked");
            return;
        }
        let root = std::env::temp_dir().join(format!("nvf-audio-{}", std::process::id()));
        assert!(!root.exists());
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "oblivion_telemetry::tests::fallout_condition_creates_no_artifacts", "--nocapture"])
            .env(CHILD, "1")
            .env("NVF_OBL_TELEMETRY_LOG", root.join("events.jsonl"))
            .env("NVF_OBL_PCM_TAP_DIR", root.join("tap"))
            .output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && stdout.contains("fallout condition checked"), "{stdout}{stderr}");
        assert!(!root.exists());
    }

    #[test]
    fn guard_write_refuses_telemetry_and_wav_inside_game_folder() {
        let root = std::env::temp_dir().join(format!("nvf-obl-guard-{}", std::process::id()));
        let data = root.join("Data");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&data).unwrap();
        let install = GameInstall {
            root: root.clone(),
            data: data.clone(),
        };
        let forbidden_log = data.join("telemetry.jsonl");
        let forbidden_wav = data.join("tap_0000.wav");
        assert!(check_output_path(&forbidden_log, Some(&install)).is_err());
        assert!(check_output_path(&forbidden_wav, Some(&install)).is_err());
        assert!(write_pcm_wav_file_guarded(&forbidden_wav, Some(&install), 48_000, 1, &[0.25]).is_err());
        assert!(!forbidden_log.exists() && !forbidden_wav.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_watch_refs_accepts_hex_and_deduplicates() {
        let parsed = parse_watch_refs("0x14, 00000014  0x00012345, invalid");
        assert_eq!(parsed, vec![fnv_sim::FormId(0x14), fnv_sim::FormId(0x12345)]);
    }

    #[test]
    fn live_options_and_block_emitters_write_measured_jsonl_events() {
        const CHILD: &str = "NVF_TEST_OBL_TELEMETRY_LIVE_EMIT_CHILD";
        if std::env::var_os(CHILD).is_some() {
            nvf_assets::data::set_oblivion_game(true);
            let log = PathBuf::from(std::env::var_os("NVF_OBL_TELEMETRY_LOG").unwrap());
            init(Some(&log));
            assert!(is_enabled());
            let mut app = bevy::prelude::App::new();
            app.init_resource::<crate::oblivion_menu::assets::OblivionUiSettings>()
                .init_resource::<crate::oblivion_options::OblivionExtraSettings>()
                .add_systems(bevy::prelude::Update, observe_screen_and_travel);
            app.update();
            let mut combat = crate::oblivion_combat::OblivionCombatState {
                blocking: true,
                ..Default::default()
            };
            combat.skills.block = 50;
            let _ = combat.resolve_incoming_hit(
                40.0,
                25,
                false,
                fnv_combat::oblivion::OblivionWeaponMaterial::Normal,
                fnv_combat::oblivion::OblivionWeaponKind::Blade1H,
                0.0,
                0.5,
            );
            disable();
            let content = std::fs::read_to_string(&log).unwrap();
            assert!(content.contains("\"event\":\"options_state\""), "{content}");
            assert!(content.contains("\"event\":\"block_event\""), "{content}");
            assert!(content.contains("\"blocked\":true"), "{content}");
            assert!(!content.contains("new_game_auto_started"), "{content}");
            assert!(!content.contains("console_travel"), "{content}");
            println!("live emitters checked");
            return;
        }
        let dir = std::env::temp_dir().join(format!("nvf-obl-live-emit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = dir.join("events.jsonl");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "oblivion_telemetry::tests::live_options_and_block_emitters_write_measured_jsonl_events",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("NVF_OBL_TELEMETRY_LOG", &log)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            output.status.success() && stdout.contains("live emitters checked"),
            "{stdout}{stderr}"
        );
    }

    #[test]
    fn screen_and_location_telemetry_reports_only_measured_transitions() {
        const CHILD: &str = "NVF_TEST_OBL_TELEMETRY_SCREEN_LOC_CHILD";
        if std::env::var_os(CHILD).is_some() {
            nvf_assets::data::set_oblivion_game(true);
            let log = PathBuf::from(std::env::var_os("NVF_OBL_TELEMETRY_LOG").unwrap());
            init(Some(&log));
            let mut app = bevy::prelude::App::new();
            let mut menu = nvf_play::main_menu::MainMenu::default();
            menu.open = true;
            app.insert_resource(menu)
                .insert_resource(nvf_play::pause::Paused(false))
                .insert_resource(nvf_play::Location {
                    world: 0x0000_003C,
                    interior: None,
                })
                .add_systems(bevy::prelude::Update, observe_screen_and_travel);
            app.update();

            // Manual New Game closes MainMenu without any auto-start flag.
            app.world_mut().resource_mut::<nvf_play::main_menu::MainMenu>().open = false;
            app.update();

            // Pause then resume emits pause -> gameplay without fabricating auto-start.
            app.world_mut().resource_mut::<nvf_play::pause::Paused>().0 = true;
            app.update();
            app.world_mut().resource_mut::<nvf_play::pause::Paused>().0 = false;
            app.update();

            // Ordinary door transition into an interior keeps world_form_id distinct from interior_cell_form_id.
            *app.world_mut().resource_mut::<nvf_play::Location>() = nvf_play::Location {
                world: 0x0000_003C,
                interior: Some(0x0000_1234),
            };
            app.update();

            disable();
            let content = std::fs::read_to_string(&log).unwrap();
            assert!(!content.contains("new_game_auto_started"), "{content}");
            assert!(!content.contains("console_travel"), "{content}");
            assert!(content.contains("\"event\":\"location_changed\""), "{content}");
            assert!(content.contains("\"world_form_id\":\"0000003C\""), "{content}");
            assert!(content.contains("\"interior_cell_form_id\":null"), "{content}");
            assert!(content.contains("\"interior_cell_form_id\":\"00001234\""), "{content}");
            assert!(content.contains("\"initial\":true"), "{content}");
            assert!(content.contains("\"initial\":false"), "{content}");
            println!("screen location checked");
            return;
        }
        let dir = std::env::temp_dir().join(format!("nvf-obl-screen-loc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = dir.join("events.jsonl");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "oblivion_telemetry::tests::screen_and_location_telemetry_reports_only_measured_transitions",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("NVF_OBL_TELEMETRY_LOG", &log)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            output.status.success() && stdout.contains("screen location checked"),
            "{stdout}{stderr}"
        );
    }

    #[test]
    fn screen_classification_distinguishes_racemenu_from_other_chargen_menus() {
        use fnv_game::oblivion_chargen::OblivionMenuKind;
        assert_eq!(classify_screen_for_kind(false, true, Some(OblivionMenuKind::RaceMenu), false, false), "racemenu");
        assert_eq!(classify_screen_for_kind(false, true, Some(OblivionMenuKind::ClassMenu), false, false), "chargen_menu");
        assert_eq!(classify_screen_for_kind(false, true, None, false, false), "chargen_menu");
        assert_eq!(classify_screen_for_kind(true, true, Some(OblivionMenuKind::RaceMenu), false, false), "title_menu");
        assert_eq!(classify_screen_for_kind(false, false, None, true, false), "pause");
        assert_eq!(classify_screen_for_kind(false, false, None, false, true), "inventory_menu");
        assert_eq!(classify_screen_for_kind(false, false, None, false, false), "gameplay");
        assert_eq!(classify_screen(false, None, false, false), "gameplay");
    }

    #[test]
    fn loaded_space_and_equipped_weapon_filters_reject_wrong_cells_and_armor() {
        use fnv_esm::{LoadOrder, Plugin, Schema};
        use std::path::Path;

        let interior_a = nvf_play::Location {
            world: 0x0000_003C,
            interior: Some(0x0000_2001),
        };
        let exterior = nvf_play::Location {
            world: 0x0000_003C,
            interior: None,
        };
        assert!(is_same_loaded_space(Some(&interior_a), Some(fnv_sim::FormId(0x2001)), None));
        assert!(!is_same_loaded_space(Some(&interior_a), Some(fnv_sim::FormId(0x2002)), None));
        assert!(!is_same_loaded_space(Some(&interior_a), None, Some(fnv_sim::FormId(0x3C))));
        assert!(is_same_loaded_space(Some(&exterior), Some(fnv_sim::FormId(0x3001)), Some(fnv_sim::FormId(0x3C))));
        assert!(!is_same_loaded_space(Some(&exterior), Some(fnv_sim::FormId(0x2001)), None));
        assert!(!is_same_loaded_space(Some(&exterior), Some(fnv_sim::FormId(0x4001)), Some(fnv_sim::FormId(0x3D))));
        assert!(!is_same_loaded_space(None, Some(fnv_sim::FormId(0x2001)), None));

        let sub = |sig: &[u8; 4], body: &[u8]| {
            let mut out = Vec::with_capacity(6 + body.len());
            out.extend_from_slice(sig);
            out.extend_from_slice(&(body.len() as u16).to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        let rec = |sig: &[u8; 4], id: u32, body: &[u8]| {
            let mut out = Vec::with_capacity(20 + body.len());
            out.extend_from_slice(sig);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        let grup = |label: &[u8; 4], body: &[u8]| {
            let mut out = Vec::with_capacity(20 + body.len());
            out.extend_from_slice(b"GRUP");
            out.extend_from_slice(&(20 + body.len() as u32).to_le_bytes());
            out.extend_from_slice(label);
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        let mut hedr = Vec::new();
        hedr.extend_from_slice(&1.0f32.to_le_bytes());
        hedr.extend_from_slice(&1u32.to_le_bytes());
        hedr.extend_from_slice(&0x800u32.to_le_bytes());
        let armor_id = 0x0000_8101u32;
        let weapon_id = 0x0000_8102u32;
        let mut raw = rec(b"TES4", 0, &sub(b"HEDR", &hedr));
        raw.extend_from_slice(&grup(b"ARMO", &rec(b"ARMO", armor_id, &sub(b"EDID", b"TestCuirass\0"))));
        raw.extend_from_slice(&grup(b"WEAP", &rec(b"WEAP", weapon_id, &sub(b"EDID", b"TestBlade\0"))));

        let schema = Schema::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/oblivion")).unwrap();
        let plugin = Plugin::parse(&raw, "EquipFilter.esm".into()).unwrap();
        let lo = LoadOrder::new(std::slice::from_ref(&plugin)).unwrap();
        let forms = fnv_sim::FormStore::build(&lo, &schema);

        let mut inv = fnv_sim::inventory::Inventory::default();
        inv.add(fnv_sim::FormId(armor_id), 1);
        inv.set_equipped(fnv_sim::FormId(armor_id));
        assert_eq!(equipped_weapon_form_id(&inv, &forms), 0, "armor-only must not report as weap");

        inv.add(fnv_sim::FormId(weapon_id), 1);
        inv.set_equipped(fnv_sim::FormId(weapon_id));
        assert_eq!(equipped_weapon_form_id(&inv, &forms), weapon_id);
    }
}
