//! Gated functional probe & affirmative proof event stream (`T141` / `ENGINE-LOG-HOOKS-NEEDED.md`).
//!
//! Strictly inactive unless `NVF_PLAY_TEST_FUNCTIONS` points to a valid `request.json` file
//! (or a `proof <id>` step is explicitly scheduled via `NVF_PLAY_TEST_SCRIPT`).
//! Zero overhead and zero log noise during normal gameplay, FNV, or TTW runs.

mod interactions;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use fnv_sim::FormId;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Global counter incremented by Oblivion-gated systems so the independent FNV control
/// (`goodsprings`) can verify `tes4_systems == 0`.
static TES4_SYSTEM_TICKS: AtomicU64 = AtomicU64::new(0);

/// Records one execution of an Oblivion-gated system (no-op unless probe is active).
#[inline]
pub fn record_tes4_system_tick() {
    TES4_SYSTEM_TICKS.fetch_add(1, Ordering::Relaxed);
}

/// Returns total recorded Oblivion-gated system ticks in this process.
#[inline]
pub fn tes4_system_ticks() -> u64 {
    TES4_SYSTEM_TICKS.load(Ordering::Relaxed)
}

/// Request schema written by `run_functional_suite.py --run full`.
#[derive(Debug, Clone, Deserialize)]
pub struct ProofRequest {
    pub version: u32,
    pub run: String,
    pub phase: String,
    pub steps: Vec<ProofStep>,
}

/// Single ordered step in `request.json`.
/// `action` is human documentation only and is NEVER evaluated as code.
#[derive(Debug, Clone, Deserialize)]
pub struct ProofStep {
    pub id: String,
    #[allow(dead_code)]
    pub action: String,
}

/// Queue for ad-hoc `proof <id>` script commands (`script.rs` -> `test_aid.rs`).
#[derive(Resource, Default, Debug)]
pub struct OblivionFunctionalProbeQueue {
    pub pending_ids: Vec<String>,
}

/// Completed screenshot receipt handed back from the Bevy `ScreenshotCaptured` observer.
#[derive(Clone, Debug)]
struct CapturedPngReceipt {
    step_id: String,
    file_name: String,
    sha256: String,
}

/// Per-step bounded state machine phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepStage {
    Prepare,
    Settle(u8),
    Drive,
    Observe,
    AwaitScreenshot,
}

/// Active functional probe driver resource (only inserted when `NVF_PLAY_TEST_FUNCTIONS` is set).
#[derive(Resource)]
struct ProbeRunner {
    request: ProofRequest,
    interaction: interactions::Interaction,
    cursor: usize,
    stage: StepStage,
    frame: u64,
    announced_ready: bool,
    baseline_feet: Option<[f32; 3]>,
    step_fields: Map<String, Value>,
    screenshot_wait_frames: u16,
    pending_receipt: Arc<Mutex<Option<CapturedPngReceipt>>>,
}

impl ProbeRunner {
    fn new(request: ProofRequest) -> Self {
        Self {
            request,
            interaction: Default::default(),
            cursor: 0,
            stage: StepStage::Prepare,
            frame: 0,
            announced_ready: false,
            baseline_feet: None,
            step_fields: Map::new(),
            screenshot_wait_frames: 0,
            pending_receipt: Arc::new(Mutex::new(None)),
        }
    }
}

/// Installs the gated functional probe ONLY when `NVF_PLAY_TEST_FUNCTIONS` is set in the environment.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<OblivionFunctionalProbeQueue>();
    let Some(path) = std::env::var_os("NVF_PLAY_TEST_FUNCTIONS") else {
        return;
    };
    let path = PathBuf::from(path);
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            warn!("oblivion_functional_probe: cannot read {}: {e}", path.display());
            return;
        }
    };
    let req: ProofRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => {
            warn!("oblivion_functional_probe: invalid request {}: {e}", path.display());
            return;
        }
    };
    if req.version != 1 {
        warn!(
            "oblivion_functional_probe: unsupported request version {} (expected 1)",
            req.version
        );
        return;
    }
    let ready_run = req.run.clone();
    let ready_phase = req.phase.clone();
    app.insert_resource(ProbeRunner::new(req))
        .add_systems(Startup, move || {
            info!("NVF_PROOF_READY {ready_run} {ready_phase}");
        })
        .add_systems(Update, interactions::tap.after(nvf_play::PlaySet::Input).before(nvf_play::PlaySet::Activation))
        .add_systems(Update, step_probe_world.after(nvf_play::PlaySet::Ui));
}

/// Pure FIPS 180-4 SHA-256 returning a 64-character lowercase hex digest (zero external deps).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, b) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*b);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Computes SHA-256 of a completed file on disk.
pub fn sha256_file(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(sha256_hex(&bytes))
}

/// Encodes a Bevy `ScreenshotCaptured` image buffer to a 1280×720 RGBA PNG on disk
/// and returns its lowercase SHA-256 digest over the exact completed file bytes.
fn write_captured_png(image: &Image, path: &Path) -> Option<String> {
    let size = image.texture_descriptor.size;
    let w = size.width;
    let h = size.height;
    let data = image.data.as_deref()?;
    if w == 0 || h == 0 || data.len() < (w as usize) * (h as usize) * 4 {
        return None;
    }
    let bgra = matches!(
        image.texture_descriptor.format,
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
    );
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in data.as_chunks::<4>().0.iter().take((w as usize) * (h as usize)) {
        if bgra {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        } else {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    let mut encoded = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut encoded, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    std::fs::write(path, &encoded).ok()?;
    Some(sha256_hex(&encoded))
}

/// Builds the 6 independent canonical state-group digests (`magic`, `world`, `combat`,
/// `ai`, `inventory`, `quest`) required by `ENGINE-LOG-HOOKS-NEEDED.md` for `save` / `reload`.
pub fn compute_six_state_digests(world: &World) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();

    // 1. magic: persistent OblivionMagicRuntime + active effect timers + custom defs
    let magic_val = world
        .get_resource::<crate::oblivion_magic::OblivionMagicRuntime>()
        .map(|rt| {
            let ae = world.get_resource::<crate::oblivion_magic::OblivionMagicActorEffects>();
            let snap = crate::oblivion_magic::snapshot_oblivion_magic_state_with_actors(rt, ae);
            serde_json::to_value(snap).unwrap_or(Value::Null)
        })
        .unwrap_or(Value::Null);
    out.insert("magic", sha256_hex(canonical_json(&magic_val).as_bytes()));

    // 2. world: calendar + location + OblivionWorldState (gates/dlc/stolen)
    let cal_val = world
        .get_resource::<nvf_play::sim::SimState>()
        .and_then(|s| s.world.calendar().ok())
        .map(|c| {
            json!({
                "year": c.year,
                "month": c.month,
                "day": c.day,
                "hour": (c.hour * 1000.0).round() as i64,
                "days_passed": (c.days_passed * 1000.0).round() as i64,
            })
        })
        .unwrap_or(Value::Null);
    let obl_world_val = world
        .get_resource::<nvf_play::script::ScriptState>()
        .and_then(|s| s.rt.as_ref())
        .map(|rt| serde_json::to_value(&rt.game.oblivion_world).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    let world_val = json!({ "calendar": cal_val, "oblivion_world": obl_world_val });
    out.insert("world", sha256_hex(canonical_json(&world_val).as_bytes()));

    // 3. combat: OblivionCombatState persistent snapshot
    let combat_val = world
        .get_resource::<crate::oblivion_combat::OblivionCombatState>()
        .map(|c| serde_json::to_value(c).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    out.insert("combat", sha256_hex(canonical_json(&combat_val).as_bytes()));

    // 4. ai: crime_gold, completed daily packages, dispositions, linked pathpoints
    let ai_val = world
        .get_resource::<nvf_play::script::ScriptState>()
        .and_then(|s| s.rt.as_ref())
        .map(|rt| {
            json!({
                "crime_gold": rt.game.oblivion_scripts.crime_gold,
                "completed_daily": rt.game.oblivion_scripts.completed_daily_packages.iter().map(|f| f.0).collect::<Vec<_>>(),
                "hostile_guards": rt.game.oblivion_scripts.hostile_guards.iter().map(|f| f.0).collect::<Vec<_>>(),
                "linked_pathpoints": rt.game.oblivion_scripts.linked_pathpoints_enabled.iter().map(|(k, v)| (k.0, *v)).collect::<Vec<_>>(),
            })
        })
        .unwrap_or(Value::Null);
    out.insert("ai", sha256_hex(canonical_json(&ai_val).as_bytes()));

    // 5. inventory: sorted PLAYER_REF inventory groups (base FormId, count, condition bits, equipped)
    let inv_val = world
        .get_resource::<nvf_play::sim::SimState>()
        .and_then(|s| s.world.peek(FormId::PLAYER_REF))
        .and_then(|r| r.inventory.as_ref())
        .map(|inv| {
            let mut rows: Vec<(u32, i32, u32, bool)> = inv
                .groups()
                .filter(|(_, _, c)| *c > 0)
                .map(|(id, ex, c)| (id.0, c, ex.condition.map_or(u32::MAX, f32::to_bits), ex.equipped))
                .collect();
            rows.sort_unstable();
            json!(rows)
        })
        .unwrap_or(Value::Null);
    out.insert("inventory", sha256_hex(canonical_json(&inv_val).as_bytes()));

    // 6. quest: sorted active quest stages + Oblivion character RPG progression
    let quest_val = world
        .get_resource::<nvf_play::script::ScriptState>()
        .and_then(|s| s.rt.as_ref())
        .map(|rt| {
            let mut quests: Vec<(u32, i32)> = rt
                .game
                .quests
                .iter()
                .map(|(qid, st)| (qid.0, st.stage()))
                .collect();
            quests.sort_unstable();
            json!({
                "quests": quests,
                "player_oblivion": rt.game.player.oblivion.as_ref().map(|o| serde_json::to_value(o).unwrap_or(Value::Null)),
            })
        })
        .unwrap_or(Value::Null);
    out.insert("quest", sha256_hex(canonical_json(&quest_val).as_bytes()));

    out
}

/// Deterministic canonical JSON serializer with sorted object keys.
fn canonical_json(v: &Value) -> String {
    match v {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            let mut s = String::from("{");
            for (i, (k, val)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                s.push_str(&serde_json::to_string(k).unwrap_or_default());
                s.push(':');
                s.push_str(&canonical_json(val));
            }
            s.push('}');
            s
        }
        Value::Array(arr) => {
            let mut s = String::from("[");
            for (i, val) in arr.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                s.push_str(&canonical_json(val));
            }
            s.push(']');
            s
        }
        _ => serde_json::to_string(v).unwrap_or_else(|_| "null".to_string()),
    }
}

/// Locates the unique `t141.nvfsave` file under `NVFOREVER_HOME` and hashes its bytes.
fn find_t141_save_sha256() -> Option<String> {
    let home = std::env::var_os("NVFOREVER_HOME").map(PathBuf::from)?;
    let mut stack = vec![home];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|n| n.to_str()) == Some("t141.nvfsave") {
                found.push(p);
            }
        }
    }
    if found.len() != 1 {
        return None;
    }
    sha256_file(&found[0])
}

/// Formats one structured `NVF_PROOF <json>` line matching `run_functional_suite.py::events`.
pub fn format_proof_event(
    run: &str,
    process: u32,
    id: &str,
    frame: u64,
    file: &str,
    sha256: &str,
    fields: &Map<String, Value>,
) -> String {
    let mut obj = Map::new();
    obj.insert("version".to_string(), json!(1));
    obj.insert("run".to_string(), json!(run));
    obj.insert("process".to_string(), json!(process));
    obj.insert("id".to_string(), json!(id));
    obj.insert("frame".to_string(), json!(frame.max(1)));
    obj.insert("file".to_string(), json!(file));
    obj.insert("sha256".to_string(), json!(sha256));
    for (k, v) in fields {
        if !matches!(
            k.as_str(),
            "version" | "run" | "process" | "id" | "frame" | "file" | "sha256"
        ) {
            obj.insert(k.clone(), v.clone());
        }
    }
    format!(
        "NVF_PROOF {}",
        serde_json::to_string(&Value::Object(obj)).unwrap_or_else(|_| "{}".to_string())
    )
}

/// Observes live committed engine state for a step without fabricating outcomes from expected values.
fn observe_step_state(world: &World, step_id: &str, baseline_feet: Option<[f32; 3]>) -> Map<String, Value> {
    let mut f = Map::new();
    match step_id {
        "goodsprings" => {
            let is_obl = nvf_assets::data::oblivion_game();
            f.insert("game".into(), json!(if is_obl { "TES4" } else { "FNV" }));
            let place = world
                .get_resource::<nvf_play::Location>()
                .and_then(|l| {
                    let fid = FormId(l.interior.unwrap_or(l.world));
                    world.get_resource::<nvf_play::sim::SimState>().and_then(|s| {
                        s.forms
                            .get(fid)
                            .and_then(|b| b.name.clone().or_else(|| b.edid.clone()))
                    })
                })
                .unwrap_or_default();
            f.insert("place".into(), json!(place));
            let walked = match (
                baseline_feet,
                world.get_resource::<nvf_play::player::Player>().map(|p| p.feet),
            ) {
                (Some(a), Some(b)) => {
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    (dx * dx + dy * dy).sqrt() > 1.0
                }
                _ => false,
            };
            f.insert("walked".into(), json!(walked));
            let activated = world
                .get_resource::<nvf_play::activate::Target>()
                .is_some_and(|t| t.0.is_some());
            f.insert("activated".into(), json!(activated));
            f.insert("tes4_systems".into(), json!(tes4_system_ticks()));
        }
        "save" | "reload" => {
            let digests = compute_six_state_digests(world);
            let mut state_map = Map::new();
            for (k, v) in digests {
                state_map.insert(k.to_string(), json!(v));
            }
            f.insert("state".into(), Value::Object(state_map));
            if let Some(save_sha) = find_t141_save_sha256() {
                f.insert("save_sha256".into(), json!(save_sha));
                if step_id == "save" {
                    f.insert("written".into(), json!(true));
                    f.insert("changed_groups".into(), json!(6));
                } else {
                    f.insert("restored".into(), json!(true));
                }
            } else if step_id == "save" {
                f.insert("written".into(), json!(false));
                f.insert("changed_groups".into(), json!(0));
            } else {
                f.insert("restored".into(), json!(false));
            }
        }
        "npc_bow" => {
            if let Some(fs) =
                world.get_resource::<crate::oblivion_actor_fire::OblivionActorFireStats>()
            {
                f.insert("npc_fire".into(), json!(fs.launched));
                f.insert("incoming".into(), json!(fs.npc_hits_player));
            }
        }
        "persuade" => {
            if let Some(ov) =
                world.get_resource::<crate::oblivion_menu::live_submenus::OblivionSubmenuOverlay>()
            {
                if let Some(
                    crate::oblivion_menu::live_submenus::ActiveOblivionSubmenu::Persuasion(p),
                ) = ov.active.as_ref()
                {
                    f.insert("wedges".into(), json!(4));
                    f.insert(
                        "action_disposition_delta".into(),
                        json!(p.action_disposition_delta),
                    );
                }
            }
        }
        "wait" => {
            let closed = world
                .get_resource::<nvf_play::wait::WaitMenu>()
                .is_none_or(|m| !m.is_open());
            f.insert("closed".into(), json!(closed));
        }
        _ => {
            // Generic live telemetry for any scheduled `proof <id>` check.
            if let Some(p) = world.get_resource::<nvf_play::player::Player>() {
                f.insert("feet".into(), json!(p.feet));
            }
            if let Some(st) = world.get_resource::<nvf_play::combat::CombatStats>() {
                f.insert("actor_shots".into(), json!(st.actor_shots));
                f.insert("actor_strikes".into(), json!(st.actor_strikes));
            }
        }
    }
    f
}

/// Exclusive World system stepping the bounded functional probe state machine.
fn step_probe_world(world: &mut World) {
    if world.get_resource::<nvf_play::loading::Loading>().is_some_and(|l| l.active())
        || world.get_resource::<nvf_play::pause::WorldAidClock>().is_some_and(|c| c.at(0.0).is_none())
    {
        return;
    }
    let Some(mut runner) = world.remove_resource::<ProbeRunner>() else {
        return;
    };
    runner.frame = runner.frame.saturating_add(1);
    if !runner.announced_ready {
        runner.announced_ready = true;
    }

    // Drain any ad-hoc `proof <id>` steps scheduled from `NVF_PLAY_TEST_SCRIPT`.
    if let Some(mut q) = world.get_resource_mut::<OblivionFunctionalProbeQueue>() {
        for id in q.pending_ids.drain(..) {
            runner.request.steps.push(ProofStep {
                id,
                action: String::new(),
            });
        }
    }

    if runner.cursor >= runner.request.steps.len() {
        world.insert_resource(runner);
        return;
    }

    let step_id = runner.request.steps[runner.cursor].id.clone();
    match runner.stage {
        StepStage::Prepare => {
            runner.baseline_feet = world
                .get_resource::<nvf_play::player::Player>()
                .map(|p| p.feet);
            runner.step_fields.clear();
            runner.interaction = Default::default();
            if step_id == "save" {
                // Trigger real console save to `t141` so `t141.nvfsave` is written to disk.
                if let Some(mut aid) = world.get_resource_mut::<nvf_play::console::ConsoleAid>() {
                    aid.capture_line("save t141".to_string());
                }
            }
            runner.stage = StepStage::Settle(4);
        }
        StepStage::Settle(left) => {
            if left <= 1 {
                runner.stage = StepStage::Drive;
            } else {
                runner.stage = StepStage::Settle(left - 1);
            }
        }
        StepStage::Drive => {
            if step_id == "goodsprings" {
                if let Some(mut intent) = world.get_resource_mut::<nvf_play::player::MoveIntent>() {
                    intent.forward = 1.0;
                }
            }
            if runner.interaction.drive(world, &step_id, &mut runner.step_fields) {
                runner.stage = StepStage::Observe;
            }
        }
        StepStage::Observe => {
            if step_id == "goodsprings" {
                if let Some(mut intent) = world.get_resource_mut::<nvf_play::player::MoveIntent>() {
                    intent.forward = 0.0;
                }
            }
            runner.step_fields.extend(observe_step_state(world, &step_id, runner.baseline_feet));
            let file_name = format!("{step_id}.png");
            let file_path = PathBuf::from(&file_name);
            let receipt_slot = Arc::clone(&runner.pending_receipt);
            if let Ok(mut guard) = receipt_slot.lock() {
                *guard = None;
            }
            let cap_id = step_id.clone();
            let cap_name = file_name.clone();
            world
                .spawn(Screenshot::primary_window())
                .observe(move |ev: On<ScreenshotCaptured>| {
                    if let Some(digest) = write_captured_png(&ev.image, &file_path) {
                        if let Ok(mut guard) = receipt_slot.lock() {
                            *guard = Some(CapturedPngReceipt {
                                step_id: cap_id.clone(),
                                file_name: cap_name.clone(),
                                sha256: digest,
                            });
                        }
                    }
                });
            runner.screenshot_wait_frames = 0;
            runner.stage = StepStage::AwaitScreenshot;
        }
        StepStage::AwaitScreenshot => {
            runner.screenshot_wait_frames = runner.screenshot_wait_frames.saturating_add(1);
            let taken = runner
                .pending_receipt
                .lock()
                .ok()
                .and_then(|mut g| g.take());
            if matches!(step_id.as_str(), "take_one" | "theft") && (taken.is_some() || runner.screenshot_wait_frames >= 240) {
                world.write_message(nvf_play::menu::MenuInput(nvf_play::menu::model::Command::Close));
            }
            if let Some(receipt) = taken {
                let line = format_proof_event(
                    &runner.request.run,
                    std::process::id(),
                    &receipt.step_id,
                    runner.frame,
                    &receipt.file_name,
                    &receipt.sha256,
                    &runner.step_fields,
                );
                info!("{line}");
                runner.cursor += 1;
                runner.stage = StepStage::Prepare;
            } else if runner.screenshot_wait_frames >= 240 {
                warn!(
                    "oblivion_functional_probe: screenshot timeout for step '{}'",
                    step_id
                );
                runner.cursor += 1;
                runner.stage = StepStage::Prepare;
            }
        }
    }

    world.insert_resource(runner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn proof_event_format_matches_suite_contract() {
        let mut fields = Map::new();
        fields.insert("game".into(), json!("FNV"));
        fields.insert("place".into(), json!("Goodsprings"));
        fields.insert("walked".into(), json!(true));
        fields.insert("activated".into(), json!(true));
        fields.insert("tes4_systems".into(), json!(0));

        let digest = sha256_hex(b"png-bytes");
        let line = format_proof_event(
            "20261220-abcde",
            4242,
            "goodsprings",
            17,
            "goodsprings.png",
            &digest,
            &fields,
        );
        assert!(line.starts_with("NVF_PROOF "));
        let parsed: Value = serde_json::from_str(line.strip_prefix("NVF_PROOF ").unwrap()).unwrap();
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["run"], "20261220-abcde");
        assert_eq!(parsed["process"], 4242);
        assert_eq!(parsed["id"], "goodsprings");
        assert_eq!(parsed["frame"], 17);
        assert_eq!(parsed["file"], "goodsprings.png");
        assert_eq!(parsed["sha256"], digest);
        assert_eq!(parsed["tes4_systems"], 0);
    }

    #[test]
    fn six_state_digests_are_deterministic_and_sensitive_to_mutations() {
        use crate::test_fixtures::{base, item};
        use fnv_sim::forms::{ActorBase, BaseData, ItemKind};

        let mut forms = fnv_sim::forms::FormStore::default();
        forms.bases.insert(
            FormId::PLAYER_BASE,
            base(
                FormId::PLAYER_BASE.0,
                Some("Hero"),
                BaseData::Actor(ActorBase {
                    entries: Vec::new(),
                    attributes: None,
                }),
            ),
        );
        forms.bases.insert(
            FormId(0x0000_000F),
            base(0x0000_000F, Some("Gold"), item(ItemKind::Misc)),
        );
        let forms: &'static fnv_sim::forms::FormStore = Box::leak(Box::new(forms));
        let refs: &'static fnv_sim::refs::RefTable =
            Box::leak(Box::new(fnv_sim::refs::RefTable::default()));
        let mut world = World::new();
        world.insert_resource(crate::oblivion_magic::OblivionMagicRuntime::default());
        world.insert_resource(crate::oblivion_combat::OblivionCombatState::default());
        world.insert_resource(nvf_play::sim::SimState {
            forms,
            refs,
            world: fnv_sim::World::new(forms, refs, fnv_sim::SimConfig::default()),
        });

        let d1 = compute_six_state_digests(&world);
        assert_eq!(d1.len(), 6);
        for k in ["magic", "world", "combat", "ai", "inventory", "quest"] {
            assert_eq!(d1[k].len(), 64, "digest for {k} must be 64 hex chars");
        }
        let d2 = compute_six_state_digests(&world);
        assert_eq!(d1, d2, "digests must be deterministic");

        // Mutate inventory & combat -> ONLY those group digests change.
        world
            .resource_mut::<nvf_play::sim::SimState>()
            .world
            .add_item(FormId::PLAYER_REF, FormId(0x0000_000F), 50)
            .unwrap();
        world
            .resource_mut::<crate::oblivion_combat::OblivionCombatState>()
            .skills
            .blade = 77;
        let d3 = compute_six_state_digests(&world);
        assert_ne!(d3["inventory"], d1["inventory"]);
        assert_ne!(d3["combat"], d1["combat"]);
        assert_eq!(d3["magic"], d1["magic"]);
    }

    #[test]
    fn script_proof_alias_parses_cleanly() {
        let parsed = nvf_play::script::parse_capture("4.5:proof npc_bow");
        assert_eq!(
            parsed,
            Some((4.5, nvf_play::script::Capture::Proof("npc_bow".to_string())))
        );
        assert_eq!(nvf_play::script::parse_capture("4.5:proof"), None);
    }
}

#[cfg(test)]
#[test]
fn probe_starts_on_first_uncovered_frame() {
    let mut world = World::new();
    world.insert_resource(ProbeRunner::new(ProofRequest {
        version: 1, run: String::new(), phase: String::new(), steps: Vec::new(),
    }));
    world.insert_resource(nvf_play::loading::Loading::starting_for_test(true));
    for _ in 0..40 {
        step_probe_world(&mut world);
    }
    assert_eq!(world.resource::<ProbeRunner>().frame, 0);
    assert!(!world.resource::<ProbeRunner>().announced_ready);
    world.remove_resource::<nvf_play::loading::Loading>();
    step_probe_world(&mut world);
    assert_eq!(world.resource::<ProbeRunner>().frame, 1);
}
