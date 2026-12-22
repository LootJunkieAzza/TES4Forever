//! Oblivion (TES4) Wave 9.2 core world systems:
//! - Oblivion Gate Portals, Sigil Stones (`150` `SGST` = `30` pairs x `5` tiers), and `MQ16` collapse
//! - Imperial City Arena (rank ladder, spectator betting, raiment disqualification, pit gate timer, Adoring Fan)
//! - All 8 Player Houses (deeds, merchant furniture upgrades, non-respawning safe storage)
//! - Dark Brotherhood (`Dark01Knife` / Lucien Lachance innocent-murder -> sleep trigger)
//! - Thieves Guild & Gray Cowl of Nocturnal (`CLOT 0x00022E81` identity/bounty swap + SEWorld reconciliation)
//!
//! Strictly gated on `Game::is_oblivion()` (`HeaderFormat::Tes4`) so Fallout: New Vegas
//! and TTW games are completely unaffected.

use crate::game::Game;
use crate::oblivion_scripts::{OblivionMessage, GOLD_001};
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Helper: updates quest stage via `Game::set_stage` when the `QUST` record exists in
/// `GameData`; otherwise records the stage in `Game::quest` state so headless/synthetic
/// tests without every vanilla `QUST` still track stage progression.
/// Returns `true` when the stage change succeeded.
pub(crate) fn advance_quest_stage(game: &mut Game<'_>, quest: FormId, stage: i32) -> bool {
    if game.data.is_quest(quest) {
        let ok = game.set_stage(quest, stage);
        if !ok {
            tracing::warn!(
                quest = %format_args!("0x{:08X}", quest.0),
                stage,
                "oblivion gate: set_stage returned false"
            );
        }
        ok
    } else {
        let st = game.quest(quest);
        st.running = true;
        st.stages_done.insert(stage);
        true
    }
}

/// Helper: emits a non-modal Oblivion message into `game.oblivion_scripts.messages`.
pub(crate) fn emit_oblivion_message(game: &mut Game<'_>, text: impl Into<String>, owner: &'static str) {
    game.oblivion_scripts.messages.push(OblivionMessage {
        text: text.into(),
        buttons: Vec::new(),
        is_box: false,
        owner: owner.to_string(),
    });
}

// ============================================================================
// 1. Oblivion Gate Portals & Sigil Stone Collapse
// ============================================================================

/// Main quest global tracking active Oblivion Crisis state [observed: Oblivion.esm].
pub const GLOB_OBLIVION_CRISIS: FormId = FormId(0x0003_2D45);

/// Main quest FormIDs `MQ02`..=`MQ16` [observed: Oblivion.esm].
pub const QUST_MQ02: FormId = FormId(0x0001_E724);
pub const QUST_MQ03: FormId = FormId(0x0001_E725);
pub const QUST_MQ04: FormId = FormId(0x0001_E726);
pub const QUST_MQ05: FormId = FormId(0x0001_E727);
pub const QUST_MQ06: FormId = FormId(0x0001_E728);
pub const QUST_MQ07: FormId = FormId(0x0001_E729);
pub const QUST_MQ08: FormId = FormId(0x0001_E72A);
pub const QUST_MQ09: FormId = FormId(0x0001_E72B);
pub const QUST_MQ10_BRUMA_GATE: FormId = FormId(0x0001_E72C);
pub const QUST_MQ11_ALLIES: FormId = FormId(0x0001_E72D);
pub const QUST_MQ12_MISCARCAND: FormId = FormId(0x0001_E72E);
pub const QUST_MQ13_DEFENSE: FormId = FormId(0x0001_E72F);
pub const QUST_MQ14_GREAT_GATE: FormId = FormId(0x0001_E730);
pub const QUST_MQ15_PARADISE: FormId = FormId(0x0000_C20B);
pub const QUST_MQ16_DRAGONFIRES: FormId = FormId(0x0002_A38F);

/// All 11 Oblivion plane `WRLD` FormIDs [observed: Oblivion.esm].
pub const WRLD_OBLIVION_RD001: FormId = FormId(0x0003_E50A);
pub const WRLD_OBLIVION_RD002: FormId = FormId(0x0003_F551);
pub const WRLD_OBLIVION_RD003: FormId = FormId(0x0004_A99F);
pub const WRLD_OBLIVION_RD004: FormId = FormId(0x0002_C5E4);
pub const WRLD_OBLIVION_RD005: FormId = FormId(0x0004_FAED);
pub const WRLD_OBLIVION_RD006: FormId = FormId(0x0005_222A);
pub const WRLD_OBLIVION_RD007: FormId = FormId(0x0009_9C15);
pub const WRLD_OBLIVION_MQ_KVATCH: FormId = FormId(0x0001_D0BC);
pub const WRLD_MQ10_BRUMA_GATE: FormId = FormId(0x0005_4A08);
pub const WRLD_MQ14_GREAT_GATE: FormId = FormId(0x0004_5F94);
pub const WRLD_MS13_CHEYDINHAL_GATE: FormId = FormId(0x0002_C4F8);

pub const ALL_OBLIVION_WORLDS: [FormId; 11] = [
    WRLD_OBLIVION_RD001,
    WRLD_OBLIVION_RD002,
    WRLD_OBLIVION_RD003,
    WRLD_OBLIVION_RD004,
    WRLD_OBLIVION_RD005,
    WRLD_OBLIVION_RD006,
    WRLD_OBLIVION_RD007,
    WRLD_OBLIVION_MQ_KVATCH,
    WRLD_MQ10_BRUMA_GATE,
    WRLD_MQ14_GREAT_GATE,
    WRLD_MS13_CHEYDINHAL_GATE,
];

/// Oblivion Gate portal `DOOR` base FormIDs [observed: Oblivion.esm].
pub const DOOR_GATE_TO_OBLIVION: FormId = FormId(0x0009_1C9C);
pub const DOOR_GATE_TO_TAMRIEL: FormId = FormId(0x0005_1925);
pub const DOOR_MQ11_SKINGRAD_GATE: FormId = FormId(0x000C_D337);
pub const DOOR_MQ11_CHORROL_GATE: FormId = FormId(0x000C_D338);
pub const DOOR_MQ11_LEYAWIIN_GATE: FormId = FormId(0x000C_D339);
pub const DOOR_MQ11_ANVIL_GATE: FormId = FormId(0x000C_D33A);
pub const DOOR_MQ11_BRAVIL_GATE: FormId = FormId(0x000C_D33B);
pub const DOOR_MQ13_GATE_1: FormId = FormId(0x0003_AB97);
pub const DOOR_MQ13_GATE_2: FormId = FormId(0x0003_AB98);
pub const DOOR_MQ13_GATE_3: FormId = FormId(0x0003_AB9F);
pub const DOOR_MQ16_GATE: FormId = FormId(0x0004_8AA7);
pub const DOOR_MS13_GATE: FormId = FormId(0x0005_6E64);
pub const DOOR_MS48_GATE: FormId = FormId(0x0017_78C8);
pub const DOOR_MS94_GATE: FormId = FormId(0x0005_A01A);
pub const DOOR_GATE_FROM_BRUMA: FormId = FormId(0x0009_C117);

/// All known Oblivion Gate portal `DOOR` base FormIDs [observed: Oblivion.esm].
pub const ALL_GATE_PORTAL_DOORS: [FormId; 13] = [
    DOOR_GATE_TO_OBLIVION,
    DOOR_MQ11_SKINGRAD_GATE,
    DOOR_MQ11_CHORROL_GATE,
    DOOR_MQ11_LEYAWIIN_GATE,
    DOOR_MQ11_ANVIL_GATE,
    DOOR_MQ11_BRAVIL_GATE,
    DOOR_MQ13_GATE_1,
    DOOR_MQ13_GATE_2,
    DOOR_MQ13_GATE_3,
    DOOR_MQ16_GATE,
    DOOR_MS13_GATE,
    DOOR_MS48_GATE,
    DOOR_MS94_GATE,
];

/// Returns `true` if `base_id` is an exterior Oblivion Gate portal `DOOR`
/// [observed: Oblivion.esm].
pub fn is_oblivion_gate_door(base_id: FormId) -> bool {
    ALL_GATE_PORTAL_DOORS.contains(&base_id)
}

/// Sigil Stone `ACTI` base FormIDs [observed: Oblivion.esm].
pub const ACTI_SIGIL_STONE_ACTIVE_01: FormId = FormId(0x0004_26F0);
pub const ACTI_KVATCH_SIGIL_STONE: FormId = FormId(0x0003_3537);
pub const ACTI_MQ10_SIGIL_STONE: FormId = FormId(0x0009_81C0);
pub const ACTI_MQ14_GREAT_SIGIL_STONE: FormId = FormId(0x0002_7DC9);
pub const ACTI_MS13_SIGIL_STONE_01: FormId = FormId(0x0009_C391);

/// All known Sigil Stone `ACTI` base FormIDs [observed: Oblivion.esm].
pub const ALL_SIGIL_STONE_ACTIVATORS: [FormId; 5] = [
    ACTI_SIGIL_STONE_ACTIVE_01,
    ACTI_KVATCH_SIGIL_STONE,
    ACTI_MQ10_SIGIL_STONE,
    ACTI_MQ14_GREAT_SIGIL_STONE,
    ACTI_MS13_SIGIL_STONE_01,
];

/// Returns `true` if `base_id` is a Sigil Stone activator `ACTI`
/// [observed: Oblivion.esm].
pub fn is_sigil_stone_activator(base_id: FormId) -> bool {
    ALL_SIGIL_STONE_ACTIVATORS.contains(&base_id)
}

/// Total verified `SGST` Sigil Stone records (`30` effect pairs x `5` tiers) [observed: Oblivion.esm].
pub const SIGIL_STONE_EFFECT_PAIR_COUNT: usize = 30;
pub const SIGIL_STONE_TIER_COUNT: usize = 5;
pub const SIGIL_STONE_TOTAL_COUNT: usize = SIGIL_STONE_EFFECT_PAIR_COUNT * SIGIL_STONE_TIER_COUNT;

/// Sample verified `SGST` Absorb Agility / Fortify Agility tiers 1..=5 [observed: Oblivion.esm].
pub const SGST_ABS_AGI_FOR_AGI_1: FormId = FormId(0x0004_1FB1);
pub const SGST_ABS_AGI_FOR_AGI_2: FormId = FormId(0x0004_1FB2);
pub const SGST_ABS_AGI_FOR_AGI_3: FormId = FormId(0x0004_1FB3);
pub const SGST_ABS_AGI_FOR_AGI_4: FormId = FormId(0x0004_1FB4);
pub const SGST_ABS_AGI_FOR_AGI_5: FormId = FormId(0x0004_1FB5);

/// `MQ10` stage set when activating `MQ10SigilStone` [observed: Oblivion.esm `SCPT 0x00033536`].
pub const MQ10_STAGE_GATE_CLOSED: i32 = 50;
/// `MS48` (*Breaking the Siege of Kvatch*) stage set when closing the Kvatch Gate
/// [documented: UESP Oblivion:Breaking_the_Siege_of_Kvatch].
pub const MS48_STAGE_GATE_CLOSED: i32 = 50;
/// `MQ16` stage at which `MQ11OblivionGateScript` / `MS94OblivionGateScript` force-close all gates
/// [observed: Oblivion.esm `SCPT 0x00026EAF`, `0x0005A016`].
pub const MQ16_STAGE_FORCE_CLOSE_GATES: i32 = 100;

/// Returns `true` if `world` is one of the 11 Oblivion plane worldspaces [observed: Oblivion.esm].
pub fn is_oblivion_plane_world(world: FormId) -> bool {
    ALL_OBLIVION_WORLDS.contains(&world)
}

/// The 5 Sigil Stone (`SGST`) power tiers (`30` stones per tier = `150` total)
/// [observed: Oblivion.esm; level bands documented: UESP Oblivion:Sigil_Stone].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SigilStoneTier {
    Descendent = 1,
    Subjacent = 2,
    Latent = 3,
    Ascendent = 4,
    Transcendent = 5,
}

impl SigilStoneTier {
    pub const ALL: [Self; 5] = [
        Self::Descendent,
        Self::Subjacent,
        Self::Latent,
        Self::Ascendent,
        Self::Transcendent,
    ];

    /// Maps player character level to the canonical Sigil Stone tier
    /// [documented: UESP Oblivion:Sigil_Stone].
    pub const fn for_player_level(level: u32) -> Self {
        match level {
            0..=4 => Self::Descendent,
            5..=8 => Self::Subjacent,
            9..=12 => Self::Latent,
            13..=16 => Self::Ascendent,
            _ => Self::Transcendent,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Descendent => "Descendent",
            Self::Subjacent => "Subjacent",
            Self::Latent => "Latent",
            Self::Ascendent => "Ascendent",
            Self::Transcendent => "Transcendent",
        }
    }

    /// Number of `SGST` records in this tier [observed: Oblivion.esm].
    pub const fn records_in_tier(self) -> usize {
        SIGIL_STONE_EFFECT_PAIR_COUNT
    }

    /// Representative sample FormID (`SSAbsAGIForAGI1..5`) [observed: Oblivion.esm].
    pub const fn sample_form_id(self) -> FormId {
        match self {
            Self::Descendent => SGST_ABS_AGI_FOR_AGI_1,
            Self::Subjacent => SGST_ABS_AGI_FOR_AGI_2,
            Self::Latent => SGST_ABS_AGI_FOR_AGI_3,
            Self::Ascendent => SGST_ABS_AGI_FOR_AGI_4,
            Self::Transcendent => SGST_ABS_AGI_FOR_AGI_5,
        }
    }
}

/// Saved Cyrodiil return anchor when entering an Oblivion Gate plane [design].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GateReturnAnchor {
    pub world: Option<FormId>,
    pub cell: Option<FormId>,
    pub pos: [f32; 3],
    pub rot_z: f32,
}

/// Runtime state tracking active Oblivion Gate traversal and closed gates [design].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OblivionGateState {
    pub active_gate_ref: Option<FormId>,
    pub active_world: Option<FormId>,
    pub return_anchor: Option<GateReturnAnchor>,
    pub closed_gates: BTreeSet<FormId>,
    pub sigil_stones_collected: u32,
    pub great_sigil_stone_taken: bool,
    pub crisis_ended: bool,
}

/// Outcome of activating a Sigil Stone inside an Oblivion plane or closing a gate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SigilCollapseOutcome {
    NotOblivion,
    NoActiveGate,
    AlreadyClosed(FormId),
    AwardFailed(FormId),
    Collapsed {
        gate_ref: FormId,
        stone_form: FormId,
        tier: SigilStoneTier,
        is_great_sigil_stone: bool,
        fame_awarded: i32,
        return_anchor: Option<GateReturnAnchor>,
        total_closed: u32,
    },
}

/// Captures the player's current Cyrodiil return anchor and records an active
/// gate transfer that was already performed (or is about to be performed) by
/// door activation. Never overwrites a live anchor when already inside an
/// Oblivion plane unless `target_world` differs.
pub fn record_gate_entry_anchor_on_game(
    game: &mut Game<'_>,
    gate_ref: FormId,
    target_world: FormId,
    anchor: GateReturnAnchor,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if game.oblivion_world.gates.crisis_ended
        || game.oblivion_world.gates.closed_gates.contains(&gate_ref)
        || game.oblivion_scripts.closed_gates.contains(&gate_ref)
    {
        return false;
    }
    game.oblivion_world.gates.active_gate_ref = Some(gate_ref);
    game.oblivion_world.gates.active_world = Some(target_world);
    game.oblivion_world.gates.return_anchor = Some(anchor);
    true
}

// [observed: Oblivion.esm REFR 0001E8A3 has XESP parent 00091229].
// [design] Closure overrides inherited visibility without disabling the
// parent's other children. Restore this runtime override from the closure set.
pub(crate) fn disable_closed_portal(world: &mut fnv_sim::World<'_>, gate: FormId) {
    match world.set_enabled(gate, false) {
        Ok(()) => world.keep_own_enable(gate),
        Err(err) => tracing::warn!(%gate, %err, "oblivion gate: failed to disable closed portal"),
    }
}

/// Single idempotent gate-collapse transaction shared by interactive Sigil Stone
/// activation (`activate_sigil_stone`) and scripted `CloseCurrentOblivionGate`
/// (`oblivion_scripts.rs`).
///
/// - When `award_stone` is `true`, awards the level-appropriate `SGST` Sigil Stone
///   (caller-supplied `awarded_stone` or `tier.sample_form_id()`) and grants `+1`
///   Fame (except `MQ10` which advances stage `50`).
/// - When `award_stone` is `false` (scripted `CloseCurrentOblivionGate`), preserves
///   scripted quest rewards without doubling them.
/// - Disables the exterior portal reference, records closure in BOTH
///   `state.closed_gates` and `game.oblivion_scripts.closed_gates`, increments
///   `current_gate_closed_count` exactly ONCE per unique gate, and returns the
///   player to the saved Cyrodiil `return_anchor`.
fn collapse_gate_transaction(
    game: &mut Game<'_>,
    state: &mut OblivionGateState,
    explicit_gate: Option<FormId>,
    sigil_activator_base: Option<FormId>,
    awarded_stone: Option<FormId>,
    award_stone: bool,
    no_reset: bool,
) -> SigilCollapseOutcome {
    if !game.is_oblivion() {
        return SigilCollapseOutcome::NotOblivion;
    }
    // Always prefer the stored active gate reference over a script subject
    // (a sigil activator subject may differ from the exterior portal).
    // Stage lookups WITHOUT taking active fields or mutating closed sets until
    // inventory/award prerequisites succeed.
    let Some(gate_ref) = state.active_gate_ref.or(explicit_gate) else {
        return SigilCollapseOutcome::NoActiveGate;
    };
    if state.closed_gates.contains(&gate_ref)
        || game.oblivion_scripts.closed_gates.contains(&gate_ref)
    {
        state.active_gate_ref = None;
        state.active_world = None;
        state.return_anchor = None;
        return SigilCollapseOutcome::AlreadyClosed(gate_ref);
    }

    let active_world = state.active_world;
    let return_anchor = state.return_anchor;
    let player_level = game.player.oblivion.as_ref().map_or(1, |o| o.level);
    let tier = SigilStoneTier::for_player_level(player_level);
    let is_great = sigil_activator_base == Some(ACTI_MQ14_GREAT_SIGIL_STONE)
        || active_world == Some(WRLD_MQ14_GREAT_GATE);
    let stone_form = awarded_stone.unwrap_or_else(|| tier.sample_form_id());

    // Stage item award FIRST when interactive Sigil Stone activation requests it.
    if award_stone && game.world.add_item(FormId::PLAYER_REF, stone_form, 1).is_err() {
        return SigilCollapseOutcome::AwardFailed(stone_form);
    }

    // Advance any required quest stage BEFORE mutating closure sets/counters so a
    // rejected stage rolls back the staged stone award and leaves retry clean.
    let mut stage_ok = true;
    if sigil_activator_base == Some(ACTI_MQ10_SIGIL_STONE) {
        stage_ok = advance_quest_stage(game, QUST_MQ10_BRUMA_GATE, MQ10_STAGE_GATE_CLOSED);
    } else if sigil_activator_base == Some(ACTI_KVATCH_SIGIL_STONE) {
        if let Some(ms48) = game.data.by_edid("MS48") {
            stage_ok = advance_quest_stage(game, ms48, MS48_STAGE_GATE_CLOSED);
        }
    }
    if !stage_ok {
        if award_stone {
            let _ = game.world.remove_item(FormId::PLAYER_REF, stone_form, 1);
        }
        return SigilCollapseOutcome::AwardFailed(stone_form);
    }

    // Commit closure transaction atomically once award and required quest stage succeeded.
    state.active_gate_ref = None;
    state.active_world = None;
    state.return_anchor = None;
    state.closed_gates.insert(gate_ref);
    game.oblivion_scripts.closed_gates.insert(gate_ref);

    let fame_awarded = if award_stone {
        state.sigil_stones_collected = state.sigil_stones_collected.saturating_add(1);
        if is_great {
            state.great_sigil_stone_taken = true;
        }
        if sigil_activator_base == Some(ACTI_MQ10_SIGIL_STONE) {
            0
        } else {
            game.oblivion_scripts.fame = game.oblivion_scripts.fame.saturating_add(1);
            1
        }
    } else {
        if is_great {
            state.great_sigil_stone_taken = true;
        }
        0
    };

    game.oblivion_scripts.current_gate_closed_count =
        game.oblivion_scripts.current_gate_closed_count.saturating_add(1);
    disable_closed_portal(&mut game.world, gate_ref);

    if let Some(anchor) = return_anchor {
        if !no_reset {
            crate::functions::refs::put_ref(
                game,
                FormId::PLAYER_REF,
                anchor.cell,
                anchor.pos,
                Some([0.0, 0.0, anchor.rot_z]),
            );
        }
    }

    SigilCollapseOutcome::Collapsed {
        gate_ref,
        stone_form,
        tier,
        is_great_sigil_stone: is_great,
        fame_awarded,
        return_anchor: if no_reset { None } else { return_anchor },
        total_closed: game.oblivion_scripts.current_gate_closed_count,
    }
}

/// Enters an Oblivion Gate portal, saving the player's Cyrodiil return anchor and moving
/// the player into `target_world` / `entry_cell` at `entry_pos`.
///
/// Strictly gated on `Game::is_oblivion()` (returns `false` for FNV/TTW).
pub fn enter_oblivion_gate(
    game: &mut Game<'_>,
    state: &mut OblivionGateState,
    gate_ref: FormId,
    target_world: FormId,
    entry_cell: Option<FormId>,
    entry_pos: [f32; 3],
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if state.crisis_ended
        || state.closed_gates.contains(&gate_ref)
        || game.oblivion_scripts.closed_gates.contains(&gate_ref)
    {
        return false;
    }
    let prev_world = game.world.worldspace_of(FormId::PLAYER_REF);
    let Ok(player) = game.world.get(FormId::PLAYER_REF) else {
        return false;
    };
    let anchor = GateReturnAnchor {
        world: prev_world,
        cell: player.cell,
        pos: player.pos,
        rot_z: player.rot[2],
    };
    crate::functions::refs::put_ref(game, FormId::PLAYER_REF, entry_cell, entry_pos, None);
    state.active_gate_ref = Some(gate_ref);
    state.active_world = Some(target_world);
    state.return_anchor = Some(anchor);
    true
}

/// Activates a Sigil Stone (`SigilStoneScript` `0x0001E898`, `MQ10SigilStoneScript` `0x00033536`,
/// or `MQ14GreatSigilStone` `0x00027DC9`):
/// - Awards a level-scaled `SGST` Sigil Stone (`LL2SigilStones100` equivalent or caller-supplied `awarded_stone`).
/// - Grants `+1` Fame (`modpcfame 1`).
/// - Closes & disables the gate ref, records it in `state.closed_gates` and `game.oblivion_scripts.closed_gates`.
/// - Handles `MQ10` stage `50` and `MQ14` Great Gate special cases.
/// - Teleports the player back to the saved Cyrodiil return anchor.
pub fn activate_sigil_stone(
    game: &mut Game<'_>,
    state: &mut OblivionGateState,
    sigil_activator_base: FormId,
    awarded_stone: Option<FormId>,
) -> SigilCollapseOutcome {
    collapse_gate_transaction(
        game,
        state,
        None,
        Some(sigil_activator_base),
        awarded_stone,
        true,
        false,
    )
}

/// Scripted `CloseCurrentOblivionGate` entry point sharing the single idempotent
/// collapse transaction without doubling scripted quest rewards.
///
/// Only closes the currently tracked active gate (`state.active_gate_ref`).
/// If no gate is active, returns `AlreadyClosed(subject)` when `subject` was already
/// closed (preserving idempotent repeat reporting), or `NoActiveGate` for any other
/// reference so an unrelated script subject is never disabled or counted.
pub fn close_current_gate_scripted_on_game(
    game: &mut Game<'_>,
    subject_hint: Option<FormId>,
) -> SigilCollapseOutcome {
    close_current_gate_scripted_with_flags_on_game(game, subject_hint, false)
}

/// Closes the active Oblivion Gate from OBScript `CloseCurrentOblivionGate [iNoResetFlag]`
/// `[documented: CS CloseCurrentOblivionGate syntax]`.
pub fn close_current_gate_scripted_with_flags_on_game(
    game: &mut Game<'_>,
    subject_hint: Option<FormId>,
    no_reset: bool,
) -> SigilCollapseOutcome {
    if !game.is_oblivion() {
        return SigilCollapseOutcome::NotOblivion;
    }
    if game.oblivion_world.gates.active_gate_ref.is_none() {
        if let Some(sub) = subject_hint {
            if game.oblivion_world.gates.closed_gates.contains(&sub)
                || game.oblivion_scripts.closed_gates.contains(&sub)
            {
                return SigilCollapseOutcome::AlreadyClosed(sub);
            }
        }
        return SigilCollapseOutcome::NoActiveGate;
    }
    let mut gates = std::mem::take(&mut game.oblivion_world.gates);
    let outcome = collapse_gate_transaction(game, &mut gates, None, None, None, false, no_reset);
    game.oblivion_world.gates = gates;
    outcome
}

/// Idempotently closes and disables a specific gate reference (for
/// `CloseOblivionGate` / `ForceCloseOblivionGate`). Returns `true` if newly closed.
pub fn close_specific_gate_idempotent_on_game(game: &mut Game<'_>, gate_ref: FormId) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let a = game.oblivion_world.gates.closed_gates.insert(gate_ref);
    let b = game.oblivion_scripts.closed_gates.insert(gate_ref);
    if !a && !b {
        return false;
    }
    disable_closed_portal(&mut game.world, gate_ref);
    game.oblivion_scripts.current_gate_closed_count =
        game.oblivion_scripts.current_gate_closed_count.saturating_add(1);
    if game.oblivion_world.gates.active_gate_ref == Some(gate_ref) {
        game.oblivion_world.gates.active_gate_ref = None;
        game.oblivion_world.gates.active_world = None;
        if let Some(anchor) = game.oblivion_world.gates.return_anchor.take() {
            crate::functions::refs::put_ref(
                game,
                FormId::PLAYER_REF,
                anchor.cell,
                anchor.pos,
                Some([0.0, 0.0, anchor.rot_z]),
            );
        }
    }
    true
}

/// Canonical `Game`-attached Oblivion Gate entry operating on `game.oblivion_world.gates`.
pub fn enter_oblivion_gate_on_game(
    game: &mut Game<'_>,
    gate_ref: FormId,
    target_world: FormId,
    entry_cell: Option<FormId>,
    entry_pos: [f32; 3],
) -> bool {
    let mut gates = std::mem::take(&mut game.oblivion_world.gates);
    let ok = enter_oblivion_gate(game, &mut gates, gate_ref, target_world, entry_cell, entry_pos);
    game.oblivion_world.gates = gates;
    ok
}

/// Canonical `Game`-attached Sigil Stone activation operating on `game.oblivion_world.gates`.
pub fn activate_sigil_stone_on_game(
    game: &mut Game<'_>,
    sigil_activator_base: FormId,
    awarded_stone: Option<FormId>,
) -> SigilCollapseOutcome {
    let mut gates = std::mem::take(&mut game.oblivion_world.gates);
    let outcome = activate_sigil_stone(game, &mut gates, sigil_activator_base, awarded_stone);
    game.oblivion_world.gates = gates;
    outcome
}

/// Force-closes all known open Oblivion Gates once `MQ16` reaches stage `>= 100`
/// (`MQ11OblivionGateScript` `0x00026EAF` / `MS94OblivionGateScript` `0x0005A016`)
/// [observed: Oblivion.esm].
pub fn force_close_all_gates_on_mq16(
    game: &mut Game<'_>,
    state: &mut OblivionGateState,
    open_gates: &[FormId],
) -> usize {
    if !game.is_oblivion() {
        return 0;
    }
    let mq16_stage = game
        .quests
        .get(&QUST_MQ16_DRAGONFIRES)
        .map_or(0, |q| q.stage());
    if mq16_stage < MQ16_STAGE_FORCE_CLOSE_GATES {
        return 0;
    }
    state.crisis_ended = true;
    let mut newly_closed = 0usize;
    for &gate in open_gates {
        let a = state.closed_gates.insert(gate);
        let b = game.oblivion_scripts.closed_gates.insert(gate);
        if a || b {
            disable_closed_portal(&mut game.world, gate);
            game.oblivion_scripts.current_gate_closed_count =
                game.oblivion_scripts.current_gate_closed_count.saturating_add(1);
            newly_closed = newly_closed.saturating_add(1);
        }
    }
    if let Some(active) = state.active_gate_ref.take() {
        let a = state.closed_gates.insert(active);
        let b = game.oblivion_scripts.closed_gates.insert(active);
        if a || b {
            disable_closed_portal(&mut game.world, active);
            game.oblivion_scripts.current_gate_closed_count =
                game.oblivion_scripts.current_gate_closed_count.saturating_add(1);
            newly_closed = newly_closed.saturating_add(1);
        }
        state.active_world = None;
        if let Some(anchor) = state.return_anchor.take() {
            crate::functions::refs::put_ref(
                game,
                FormId::PLAYER_REF,
                anchor.cell,
                anchor.pos,
                Some([0.0, 0.0, anchor.rot_z]),
            );
        }
    }
    newly_closed
}

/// Canonical `Game`-attached MQ16 crisis-end closure helper.
pub fn force_close_all_gates_on_mq16_on_game(
    game: &mut Game<'_>,
    open_gates: &[FormId],
) -> usize {
    let mut gates = std::mem::take(&mut game.oblivion_world.gates);
    let closed = force_close_all_gates_on_mq16(game, &mut gates, open_gates);
    game.oblivion_world.gates = gates;
    closed
}

// ============================================================================
// 2. Imperial City Arena
// ============================================================================

/// Arena quest FormIDs [observed: Oblivion.esm; `0x0002991F` overridden by `DLCThievesDen.esp`].
pub const QUST_ARENA: FormId = FormId(0x0002_991F);
pub const QUST_ARENA_DIALOGUE: FormId = FormId(0x000E_0C91);
pub const QUST_ARENA_IC: FormId = FormId(0x0003_7CE1);
pub const QUST_ARENA_GRAND_CHAMPION: FormId = FormId(0x0003_D7B0);
pub const QUST_ARENA_SPECTATOR: FormId = FormId(0x0002_8278);
pub const QUST_ARENA_DISQUALIFICATION: FormId = FormId(0x0002_2D43);

/// Arena `CELL` FormIDs [observed: Oblivion.esm].
pub const CELL_IC_ARENA: FormId = FormId(0x0003_7867);
pub const CELL_IC_ARENA_BLOODWORKS: FormId = FormId(0x0003_7868);
pub const CELL_ARENA_MATCH: FormId = FormId(0x0009_1B46);
pub const CELL_IC_ARENA_GRAND_CHAMPION: FormId = FormId(0x0003_D61B);
pub const CELL_IC_ARENA_SPECTATORS: FormId = FormId(0x0003_D61C);

/// Arena `ARMO` raiment FormIDs [observed: Oblivion.esm].
pub const ARMO_ARENA_RAIMENT_LIGHT: FormId = FormId(0x0002_9920);
pub const ARMO_ARENA_RAIMENT_HEAVY: FormId = FormId(0x0002_9921);
pub const ARMO_ARENA_RAIMENT_LIGHT_CHAMPION: FormId = FormId(0x0003_563E);
pub const ARMO_ARENA_RAIMENT_HEAVY_CHAMPION: FormId = FormId(0x0003_55FA);
pub const ARMO_ARENA_RAIMENT_AGRONAK: FormId = FormId(0x0003_B1DC);

/// Arena `NPC_` FormIDs [observed: Oblivion.esm].
pub const NPC_OWYN: FormId = FormId(0x0002_22B6);
pub const NPC_YSABEL_ANDRONICUS: FormId = FormId(0x0003_7CDD);
pub const NPC_HUNDOLIN: FormId = FormId(0x0002_9D75);
pub const NPC_ADORING_FAN: FormId = FormId(0x000A_ED40);

/// Pit gate open delay (`OpenTimer > 12`) [observed: Oblivion.esm `ArenaScript 0x0002A24A`].
pub const ARENA_PIT_GATE_OPEN_DELAY_SECS: f32 = 12.0;

/// Arena combatant rank ladder (3 matches per rank up to Champion, then Grand Champion)
/// [documented: UESP Oblivion:Arena].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ArenaRank {
    PitDog = 0,
    Brawler = 1,
    Bloodletter = 2,
    Myrmidon = 3,
    Warrior = 4,
    Gladiator = 5,
    Hero = 6,
    Champion = 7,
    GrandChampion = 8,
}

impl ArenaRank {
    pub const fn from_matches_won(matches_won: u32) -> Self {
        match matches_won {
            0..=2 => Self::PitDog,
            3..=5 => Self::Brawler,
            6..=8 => Self::Bloodletter,
            9..=11 => Self::Myrmidon,
            12..=14 => Self::Warrior,
            15..=17 => Self::Gladiator,
            18..=20 => Self::Hero,
            21 => Self::Champion,
            _ => Self::GrandChampion,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::PitDog => "Pit Dog",
            Self::Brawler => "Brawler",
            Self::Bloodletter => "Bloodletter",
            Self::Myrmidon => "Myrmidon",
            Self::Warrior => "Warrior",
            Self::Gladiator => "Gladiator",
            Self::Hero => "Hero",
            Self::Champion => "Champion",
            Self::GrandChampion => "Grand Champion",
        }
    }
}

/// Arena spectator team choice for Hundolin betting (`0x00029D75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArenaTeam {
    Yellow,
    Blue,
}

/// Active spectator bet placed with Hundolin (`25`, `50`, or `100` gold).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorBet {
    pub team: ArenaTeam,
    pub wager: i32,
}

/// Adoring Fan (`0x000AED40`) follower state after attaining Grand Champion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AdoringFanState {
    Locked,
    Following,
    Waiting,
}

/// Serializable Imperial City Arena runtime state [design].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaState {
    pub rank: ArenaRank,
    pub matches_won: u32,
    pub match_active: bool,
    pub disqualified: bool,
    pub pit_gate_timer: f32,
    pub pit_gates_open: bool,
    pub active_bet: Option<SpectatorBet>,
    pub adoring_fan: AdoringFanState,
}

impl Default for ArenaState {
    fn default() -> Self {
        Self {
            rank: ArenaRank::PitDog,
            matches_won: 0,
            match_active: false,
            disqualified: false,
            pit_gate_timer: 0.0,
            pit_gates_open: false,
            active_bet: None,
            adoring_fan: AdoringFanState::Locked,
        }
    }
}

/// Returns `true` if `item` is one of the 5 Arena raiments [observed: Oblivion.esm].
pub const fn is_arena_raiment(item: FormId) -> bool {
    matches!(
        item.0,
        0x0002_9920 | 0x0002_9921 | 0x0003_563E | 0x0003_55FA | 0x0003_B1DC
    )
}

/// Returns `true` when the player has an Arena raiment equipped.
pub fn is_wearing_arena_raiment(game: &Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let Ok(inv) = game.world.inspect_inventory(FormId::PLAYER_REF) else {
        return false;
    };
    inv.equipped_iter().any(is_arena_raiment)
}

/// Starts an Arena match inside `ArenaMatchCell` (`0x00091B46`) if the player is wearing
/// an Arena raiment; otherwise flags disqualification (`ArenaScript 0x0002A24A`).
pub fn begin_arena_match(game: &mut Game<'_>, state: &mut ArenaState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if !is_wearing_arena_raiment(game) {
        state.disqualified = true;
        state.match_active = false;
        advance_quest_stage(game, QUST_ARENA_DISQUALIFICATION, 10);
        return false;
    }
    state.disqualified = false;
    state.match_active = true;
    state.pit_gate_timer = 0.0;
    state.pit_gates_open = false;
    true
}

/// Advances the Arena match timer (`ArenaScript 0x0002A24A`):
/// disqualifies if the player removes raiment inside `ArenaMatchCell`, and opens the
/// contestant gates once `pit_gate_timer > 12.0`.
pub fn tick_arena_match(game: &mut Game<'_>, state: &mut ArenaState, dt_secs: f32) -> bool {
    if !game.is_oblivion() || !state.match_active {
        return false;
    }
    let in_match_cell = game
        .world
        .peek(FormId::PLAYER_REF)
        .and_then(|p| p.cell)
        == Some(CELL_ARENA_MATCH);
    if in_match_cell && !is_wearing_arena_raiment(game) {
        state.disqualified = true;
        state.match_active = false;
        advance_quest_stage(game, QUST_ARENA_DISQUALIFICATION, 10);
        return false;
    }
    if dt_secs > 0.0 && !state.pit_gates_open {
        state.pit_gate_timer += dt_secs;
        if state.pit_gate_timer > ARENA_PIT_GATE_OPEN_DELAY_SECS {
            state.pit_gates_open = true;
            return true;
        }
    }
    false
}

/// Completes a won Arena match, updates rank ladder, and unlocks the Adoring Fan at Grand Champion.
pub fn record_arena_victory(game: &mut Game<'_>, state: &mut ArenaState) -> ArenaRank {
    if !game.is_oblivion() {
        return state.rank;
    }
    state.match_active = false;
    state.pit_gates_open = false;
    state.pit_gate_timer = 0.0;
    state.matches_won = state.matches_won.saturating_add(1);
    state.rank = ArenaRank::from_matches_won(state.matches_won);
    if state.rank == ArenaRank::GrandChampion && state.adoring_fan == AdoringFanState::Locked {
        state.adoring_fan = AdoringFanState::Following;
        advance_quest_stage(game, QUST_ARENA_GRAND_CHAMPION, 10);
    }
    state.rank
}

/// Places a spectator bet (`25`, `50`, or `100` gold) with Hundolin (`0x00029D75`).
pub fn place_arena_bet(
    game: &mut Game<'_>,
    state: &mut ArenaState,
    team: ArenaTeam,
    wager: i32,
) -> bool {
    if !game.is_oblivion() || state.active_bet.is_some() {
        return false;
    }
    if !matches!(wager, 25 | 50 | 100) {
        return false;
    }
    let gold = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
    if gold < wager {
        return false;
    }
    if game.world.remove_item(FormId::PLAYER_REF, GOLD_001, wager).is_ok() {
        state.active_bet = Some(SpectatorBet { team, wager });
        true
    } else {
        false
    }
}

/// Settles an active spectator bet; pays `2 * wager` on a winning team pick.
pub fn settle_arena_bet(game: &mut Game<'_>, state: &mut ArenaState, winner: ArenaTeam) -> i32 {
    if !game.is_oblivion() {
        return 0;
    }
    let Some(bet) = state.active_bet.take() else {
        return 0;
    };
    if bet.team == winner {
        let payout = bet.wager.saturating_mul(2);
        let _ = game.world.add_item(FormId::PLAYER_REF, GOLD_001, payout);
        payout
    } else {
        0
    }
}

/// Commands the Adoring Fan (`0x000AED40`) once unlocked.
pub fn set_adoring_fan_following(game: &Game<'_>, state: &mut ArenaState, follow: bool) -> bool {
    if !game.is_oblivion() || state.adoring_fan == AdoringFanState::Locked {
        return false;
    }
    state.adoring_fan = if follow {
        AdoringFanState::Following
    } else {
        AdoringFanState::Waiting
    };
    true
}

// ============================================================================
// 3. All 8 Player Houses + Merchant Upgrades + Safe Storage
// ============================================================================

/// Identifier for all 8 purchasable Cyrodiil player houses [observed: Oblivion.esm].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlayerHouseId {
    Anvil,
    Bravil,
    Bruma,
    Cheydinhal,
    Chorrol,
    ImperialCity,
    Leyawiin,
    Skingrad,
}

/// Static verified metadata for each of the 8 Cyrodiil player houses [observed: Oblivion.esm].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerHouseDef {
    pub id: PlayerHouseId,
    pub city_name: &'static str,
    pub primary_cell: FormId,
    pub quest: FormId,
    pub merchant: FormId,
    pub addons_container: Option<FormId>,
    pub upgrade_receipt_count: u8,
}

pub const PLAYER_HOUSES: [PlayerHouseDef; 8] = [
    PlayerHouseDef {
        id: PlayerHouseId::Anvil,
        city_name: "Anvil (Benirus Manor)",
        primary_cell: FormId(0x0001_D35F),
        quest: FormId(0x0003_636F), // MS02
        merchant: FormId(0x0003_628D), // VelwynBenirus
        addons_container: None,
        upgrade_receipt_count: 0,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Bravil,
        city_name: "Bravil",
        primary_cell: FormId(0x0002_FF48),
        quest: FormId(0x0008_5480), // HouseBravil
        merchant: FormId(0x0000_A087), // Nilawen
        addons_container: Some(FormId(0x0009_0EB7)),
        upgrade_receipt_count: 6,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Bruma,
        city_name: "Bruma",
        primary_cell: FormId(0x0003_02EA),
        quest: FormId(0x0008_5481), // HouseBruma
        merchant: FormId(0x0003_5EB3), // Suurootan
        addons_container: Some(FormId(0x000B_1596)),
        upgrade_receipt_count: 9,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Cheydinhal,
        city_name: "Cheydinhal",
        primary_cell: FormId(0x0003_0423),
        quest: FormId(0x0008_5483), // HouseCheydinhal
        merchant: FormId(0x0000_34C4), // BorbagraUzgash
        addons_container: Some(FormId(0x000B_15BA)),
        upgrade_receipt_count: 10,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Chorrol,
        city_name: "Chorrol (Arborwatch)",
        primary_cell: FormId(0x0000_0823),
        quest: FormId(0x0008_5482), // HouseChorrol
        merchant: FormId(0x0002_34B8), // SeedNeeus
        addons_container: Some(FormId(0x000B_15E0)),
        upgrade_receipt_count: 11,
    },
    PlayerHouseDef {
        id: PlayerHouseId::ImperialCity,
        city_name: "Imperial City (Waterfront)",
        primary_cell: FormId(0x0004_77C8),
        quest: FormId(0x0008_5485), // HouseImperialCity
        merchant: FormId(0x0001_5EA6), // SergiusVerus
        addons_container: Some(FormId(0x0018_1CC1)), // ICWaterfrontACHouseChest
        upgrade_receipt_count: 5,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Leyawiin,
        city_name: "Leyawiin",
        primary_cell: FormId(0x0003_052C),
        quest: FormId(0x0008_547F), // HouseLeyawiin
        merchant: FormId(0x0003_4E68), // Gundalas
        addons_container: Some(FormId(0x000B_1586)),
        upgrade_receipt_count: 7,
    },
    PlayerHouseDef {
        id: PlayerHouseId::Skingrad,
        city_name: "Skingrad (Rosethorn Hall)",
        primary_cell: FormId(0x0002_7D51),
        quest: FormId(0x0008_5484), // HouseSkingrad
        merchant: FormId(0x0002_8F98), // Gunder
        addons_container: Some(FormId(0x000B_1630)),
        upgrade_receipt_count: 15,
    },
];

/// Verified secondary cells for multi-floor player houses [observed: Oblivion.esm].
pub const ANVIL_HOUSE_BASEMENT_CELL: FormId = FormId(0x0001_47B1);
pub const ANVIL_HOUSE_DUMMY_CELL: FormId = FormId(0x0006_E30F);
pub const CHORROL_HOUSE_2F_CELL: FormId = FormId(0x0002_6057);
pub const CHORROL_HOUSE_3F_CELL: FormId = FormId(0x0002_6056);
pub const SKINGRAD_HOUSE_UPPER_CELL: FormId = FormId(0x0002_AD5A);
pub const SKINGRAD_HOUSE_BASEMENT_CELL: FormId = FormId(0x0002_9075);

/// Verified Imperial City Waterfront player house chest [observed: Oblivion.esm].
pub const CONT_IC_WATERFRONT_HOUSE_CHEST: FormId = FormId(0x0018_1CC1);

impl PlayerHouseId {
    pub const ALL: [Self; 8] = [
        Self::Anvil,
        Self::Bravil,
        Self::Bruma,
        Self::Cheydinhal,
        Self::Chorrol,
        Self::ImperialCity,
        Self::Leyawiin,
        Self::Skingrad,
    ];

    pub const fn def(self) -> &'static PlayerHouseDef {
        match self {
            Self::Anvil => &PLAYER_HOUSES[0],
            Self::Bravil => &PLAYER_HOUSES[1],
            Self::Bruma => &PLAYER_HOUSES[2],
            Self::Cheydinhal => &PLAYER_HOUSES[3],
            Self::Chorrol => &PLAYER_HOUSES[4],
            Self::ImperialCity => &PLAYER_HOUSES[5],
            Self::Leyawiin => &PLAYER_HOUSES[6],
            Self::Skingrad => &PLAYER_HOUSES[7],
        }
    }
}

/// Serializable state for owned player houses, purchased upgrades, and safe storage [design].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerHousingState {
    pub owned_houses: BTreeSet<PlayerHouseId>,
    pub enabled_upgrades: BTreeMap<PlayerHouseId, BTreeSet<FormId>>,
    /// Containers protected from the 73-hour cell respawn wipe.
    pub safe_storage_containers: BTreeSet<FormId>,
}

impl PlayerHousingState {
    /// Returns `true` when `container` is non-respawning safe player storage.
    pub fn is_safe_storage_container(&self, container: FormId) -> bool {
        self.safe_storage_containers.contains(&container)
    }

    /// Registers a player-owned container as non-respawning safe storage.
    pub fn register_safe_storage(&mut self, container: FormId) {
        self.safe_storage_containers.insert(container);
    }

    /// Returns `true` when `house` is owned by the player.
    pub fn owns_house(&self, house: PlayerHouseId) -> bool {
        self.owned_houses.contains(&house)
    }
}

/// Purchases a Cyrodiil player house deed, advancing its quest to stage `10` (and unlocking
/// safe storage containers for that house). Returns `false` if not Oblivion, already owned,
/// or insufficient gold.
pub fn purchase_house(
    game: &mut Game<'_>,
    state: &mut PlayerHousingState,
    house: PlayerHouseId,
    cost: i32,
) -> bool {
    if !game.is_oblivion() || state.owned_houses.contains(&house) {
        return false;
    }
    let price = cost.max(0);
    if price > 0 {
        let gold = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
        if gold < price || game.world.remove_item(FormId::PLAYER_REF, GOLD_001, price).is_err() {
            return false;
        }
    }
    state.owned_houses.insert(house);
    if house == PlayerHouseId::ImperialCity {
        state.safe_storage_containers.insert(CONT_IC_WATERFRONT_HOUSE_CHEST);
    }
    advance_quest_stage(game, house.def().quest, 10);
    true
}

/// Buys a furniture upgrade receipt for an owned house, enables its upgrade marker/containers,
/// registers any provided safe storage containers, and completes quest stage `30` once all
/// upgrades (`upgrade_receipt_count`) are bought (`House*FurnScript` pattern).
pub fn buy_furniture_upgrade(
    game: &mut Game<'_>,
    state: &mut PlayerHousingState,
    house: PlayerHouseId,
    upgrade_receipt: FormId,
    cost: i32,
    safe_containers: &[FormId],
) -> bool {
    if !game.is_oblivion() || !state.owned_houses.contains(&house) {
        return false;
    }
    let already_bought = state
        .enabled_upgrades
        .get(&house)
        .is_some_and(|set| set.contains(&upgrade_receipt));
    if already_bought {
        return false;
    }
    let price = cost.max(0);
    if price > 0 {
        let gold = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0);
        if gold < price || game.world.remove_item(FormId::PLAYER_REF, GOLD_001, price).is_err() {
            return false;
        }
    }
    let _ = game.world.add_item(FormId::PLAYER_REF, upgrade_receipt, 1);
    let _ = game.world.set_enabled(upgrade_receipt, true);
    for &cont in safe_containers {
        state.safe_storage_containers.insert(cont);
    }
    let upgrades = state.enabled_upgrades.entry(house).or_default();
    upgrades.insert(upgrade_receipt);

    let def = house.def();
    let count = upgrades.len();
    if def.upgrade_receipt_count > 0 && count >= usize::from(def.upgrade_receipt_count) {
        advance_quest_stage(game, def.quest, 30);
    }
    true
}

// ============================================================================
// 4. Dark Brotherhood (`Dark01Knife` / Lucien Lachance Murder -> Sleep Trigger)
// ============================================================================

/// Dark Brotherhood `QUST`, `FACT`, `CELL`, and `NPC_` constants [observed: Oblivion.esm].
pub const QUST_DARK00_GENERAL: FormId = FormId(0x0002_3DD9);
pub const QUST_DARK01_KNIFE: FormId = FormId(0x0002_24EB);
pub const FACT_DARK_BROTHERHOOD: FormId = FormId(0x0002_F872);
pub const FACT_DARK_BROTHERHOOD_ELITE: FormId = FormId(0x0005_1788);
pub const FACT_DARK_BROTHERHOOD_NO_GUARD: FormId = FormId(0x0006_4F47);
pub const CELL_CHEYDINHAL_SANCTUARY: FormId = FormId(0x0002_5031);
pub const CELL_CHEYDINHAL_SANCTUARY_QUARTERS: FormId = FormId(0x0004_B94F);
pub const CELL_CHEYDINHAL_SANCTUARY_TRAINING: FormId = FormId(0x0004_CF47);
pub const NPC_LUCIEN_LACHANCE: FormId = FormId(0x0002_24ED);
pub const NPC_LUCIEN_LACHANCE_HUNTED: FormId = FormId(0x0000_34AF);

/// The notice shown when `DarkBrotherhoodScript (0x0002D078)` marks the player a murderer.
/// Our own wording: the script's own message is game text and is not kept here (#27); it
/// is shown from the load order once the script itself runs (#29).
pub const DB_OBSERVED_MESSAGE: &str = "Someone saw the murder.";

/// Cells excluded from Lucien Lachance's sleep visit (`RufioDieScript 0x0002505A`)
/// [observed: Oblivion.esm].
pub const DB_EXCLUDED_SLEEP_CELL_EDIDS: [&str; 5] = [
    "InnIllOmen",
    "BloatedFloat",
    "ParadiseGrotto02",
    "LakeArriusShrineDagon",
    "CloudRulerTemple",
];

/// Returns `true` if `cell_edid` is excluded from the Lucien Lachance sleep trigger.
pub fn is_db_excluded_sleep_cell(cell_edid: &str) -> bool {
    DB_EXCLUDED_SLEEP_CELL_EDIDS
        .iter()
        .any(|excluded| excluded.eq_ignore_ascii_case(cell_edid))
}

/// Serializable Dark Brotherhood initiation state [design].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DarkBrotherhoodState {
    pub murderer: bool,
    pub lachance_visited: bool,
    pub wake_player_requested: bool,
}

/// Records an innocent murder (`DarkBrotherhoodScript 0x0002D078`):
/// starts `Dark01Knife`, emits [`DB_OBSERVED_MESSAGE`],
/// and sets `murderer = true`. Returns `true` on the first qualifying murder.
pub fn record_innocent_murder(game: &mut Game<'_>, state: &mut DarkBrotherhoodState) -> bool {
    if !game.is_oblivion() || state.murderer {
        return false;
    }
    state.murderer = true;
    advance_quest_stage(game, QUST_DARK01_KNIFE, 10);
    emit_oblivion_message(game, DB_OBSERVED_MESSAGE, "DarkBrotherhoodScript");
    true
}

/// Evaluates the Lucien Lachance sleep trigger (`RufioDieScript 0x0002505A`):
/// triggers when `murderer && !lachance_visited && !in_se_world && !excluded_cell`.
/// Returns `true` when Lucien Lachance visits and wakes the player.
pub fn on_player_sleep(
    game: &mut Game<'_>,
    state: &mut DarkBrotherhoodState,
    current_cell_edid: Option<&str>,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if !state.murderer || state.lachance_visited || game.oblivion_scripts.in_se_world {
        return false;
    }
    if current_cell_edid.is_some_and(is_db_excluded_sleep_cell) {
        return false;
    }
    state.lachance_visited = true;
    state.wake_player_requested = true;
    advance_quest_stage(game, QUST_DARK01_KNIFE, 20);
    true
}

// ============================================================================
// 5. Thieves Guild & Gray Cowl of Nocturnal (`CLOT 0x00022E81`)
// ============================================================================

/// Thieves Guild `QUST`, `FACT`, `GLOB`, and `NPC_` constants [observed: Oblivion.esm].
pub const QUST_TG00_FIND_GUILD: FormId = FormId(0x0003_55DF);
pub const QUST_TG01_BEST_THIEF: FormId = FormId(0x0003_55E1);
pub const QUST_TG11_HEIST: FormId = FormId(0x0003_6338);
pub const QUST_TG_STOLEN_GOODS: FormId = FormId(0x0001_EE46);
pub const QUST_TG_EXPELLED: FormId = FormId(0x0001_E868);
pub const QUST_TG_GRAY_COWL_BLOCKER: FormId = FormId(0x000C_BD06);
pub const FACT_THIEVES_GUILD: FormId = FormId(0x0002_4164);
pub const GLOB_TG_PAYOFF_CRIME_GOLD: FormId = FormId(0x0009_82E5);

/// Thieves Guild crime price globals [observed: Oblivion.esm].
pub const TG_PRICE_STEAL: i32 = 200;
pub const TG_PRICE_ATTACK: i32 = 500;
pub const TG_PRICE_PER_KILL: i32 = 1000;

/// Gray Cowl of Nocturnal (`CLOT`, NOT `ARMO`!) [observed: Oblivion.esm].
pub const CLOT_TG_GRAY_FOX_COWL: FormId = FormId(0x0002_2E81);
/// Key Thieves Guild NPCs [observed: Oblivion.esm].
pub const NPC_ARMAND_CHRISTOPHE: FormId = FormId(0x0003_4870);
pub const NPC_SKRIVVA: FormId = FormId(0x0003_5DD6);
pub const NPC_HIERONYMUS_LEX: FormId = FormId(0x0003_486E);
pub const NPC_GRAY_FOX: FormId = FormId(0x0001_4653);
pub const NPC_GRAY_FOX_CORVUS: FormId = FormId(0x0000_C22D);
pub const NPC_GRAY_FOX_STRANGER: FormId = FormId(0x0000_A2A5);

/// Minimum Gray Fox CrimeGold / Infamy enforced by `TGGrayCowlScript (0x0003A82B)`
/// [observed: Oblivion.esm].
pub const GRAY_FOX_MIN_CRIME_GOLD: i32 = 500;
pub const GRAY_FOX_MIN_INFAMY: i32 = 100;

/// Identity separation state mirroring `TGGrayCowlScript (0x0003A82B)` locals
/// (no `PCIsGrayFox` global exists in `Oblivion.esm`!) [observed: Oblivion.esm].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrayCowlState {
    pub equipped: bool,
    pub pc_crime_gold: i32,
    pub pc_fame: i32,
    pub pc_infamy: i32,
    pub gf_crime_gold: i32,
    pub gf_fame: i32,
    pub gf_infamy: i32,
    pub entered_se_cowl_on: bool,
    pub left_se_cowl_on: bool,
}

impl Default for GrayCowlState {
    fn default() -> Self {
        Self {
            equipped: false,
            pc_crime_gold: 0,
            pc_fame: 0,
            pc_infamy: 0,
            gf_crime_gold: GRAY_FOX_MIN_CRIME_GOLD,
            gf_fame: 0,
            gf_infamy: GRAY_FOX_MIN_INFAMY,
            entered_se_cowl_on: false,
            left_se_cowl_on: false,
        }
    }
}

/// Equips the Gray Cowl of Nocturnal (`CLOT 0x00022E81`), saving the player's
/// CrimeGold/Fame/Infamy and swapping to Gray Fox values (`GFInfamy >= 100`,
/// `GFCrimeGold >= 500`). Skips CrimeGold swap inside `SEWorld` (`in_se_world == true`)
/// [observed: Oblivion.esm `SCPT 0x0003A82B`].
pub fn equip_gray_cowl(game: &mut Game<'_>, state: &mut GrayCowlState) -> bool {
    if !game.is_oblivion() || state.equipped {
        return false;
    }
    state.pc_fame = game.oblivion_scripts.fame;
    state.pc_infamy = game.oblivion_scripts.infamy;
    state.gf_infamy = state.gf_infamy.max(GRAY_FOX_MIN_INFAMY);
    state.gf_crime_gold = state.gf_crime_gold.max(GRAY_FOX_MIN_CRIME_GOLD);

    game.oblivion_scripts.fame = state.gf_fame;
    game.oblivion_scripts.infamy = state.gf_infamy;
    if !game.oblivion_scripts.in_se_world {
        state.pc_crime_gold = game.oblivion_scripts.crime_gold;
        game.oblivion_scripts.crime_gold = state.gf_crime_gold;
    }
    state.equipped = true;
    true
}

/// Unequips the Gray Cowl of Nocturnal (`CLOT 0x00022E81`), storing active stats back into
/// `GF*` and restoring saved `PC*` stats. Skips CrimeGold swap inside `SEWorld`
/// [observed: Oblivion.esm `SCPT 0x0003A82B`].
pub fn unequip_gray_cowl(game: &mut Game<'_>, state: &mut GrayCowlState) -> bool {
    if !game.is_oblivion() || !state.equipped {
        return false;
    }
    state.gf_fame = game.oblivion_scripts.fame;
    state.gf_infamy = game.oblivion_scripts.infamy;
    game.oblivion_scripts.fame = state.pc_fame;
    game.oblivion_scripts.infamy = state.pc_infamy;
    if !game.oblivion_scripts.in_se_world {
        state.gf_crime_gold = game.oblivion_scripts.crime_gold;
        game.oblivion_scripts.crime_gold = state.pc_crime_gold;
    }
    state.equipped = false;
    true
}

/// Reconciles `SECrime.EnteredSECowlOn` / `LeftSECowlOn` and Cyrodiil CrimeGold when
/// crossing the Strange Door between Tamriel and `SEWorld` (`0x00009F18`)
/// [observed: Oblivion.esm `SCPT 0x0003A82B`].
pub fn reconcile_se_cowl_transition(
    game: &mut Game<'_>,
    state: &mut GrayCowlState,
    entering_se: bool,
) {
    if !game.is_oblivion() {
        return;
    }
    if entering_se {
        state.entered_se_cowl_on = state.equipped;
        if state.equipped {
            state.gf_crime_gold = game.oblivion_scripts.crime_gold;
            game.oblivion_scripts.crime_gold = state.pc_crime_gold;
        }
    } else {
        state.left_se_cowl_on = state.equipped;
        match (state.entered_se_cowl_on, state.equipped) {
            (false, true) => {
                // Entered bare-faced, returned wearing cowl: apply Gray Fox Cyrodiil bounty.
                state.pc_crime_gold = game.oblivion_scripts.crime_gold;
                game.oblivion_scripts.crime_gold = state.gf_crime_gold.max(GRAY_FOX_MIN_CRIME_GOLD);
            }
            (true, true) => {
                // Entered and returned wearing cowl: restore Gray Fox Cyrodiil bounty.
                game.oblivion_scripts.crime_gold = state.gf_crime_gold.max(GRAY_FOX_MIN_CRIME_GOLD);
            }
            (true, false) | (false, false) => {
                // Returned without cowl: keep player Cyrodiil bounty.
                game.oblivion_scripts.crime_gold = state.pc_crime_gold;
            }
        }
        state.entered_se_cowl_on = false;
    }
}
