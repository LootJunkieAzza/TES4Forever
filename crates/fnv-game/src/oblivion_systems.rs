//! Oblivion (TES4) Wave 2.4 gameplay systems:
//! - Radiant AI daily schedule evaluation & `PGRD` linked-pathpoint sync
//! - Crime / bounty / guard arrest loop (`PayGold`, `PayFineThief`, `GoToJail`, `ResistArrest`, `Yield`)
//! - Disposition & Speechcraft 4-wedge Persuasion Wheel + Bribe
//! - Tumbler Lockpicking minigame (Very Easy..Very Hard, NeedsKey, Skeleton Key, Auto-Attempt)
//! - Mercantile barter/haggle, Training (`5` sessions/level cap), Sleep/Wait, Horses & Fast Travel
//!
//! Strictly gated to Oblivion (`Game::is_oblivion()` / `HeaderFormat::Tes4`).
//! Fallout: New Vegas and TTW behavior is completely untouched.

use crate::game::Game;
use crate::oblivion_rpg::{
    OblivionSkill, BASE_SKILL_MAX, CLASS_FLAG_GUARD, MAJOR_SKILL_UPS_PER_LEVEL,
};
use crate::oblivion_scripts::GOLD_001;
use crate::package::{Clock, PackageCheck, Schedule};
use fnv_sim::FormId;
use fnv_world::pathgrid::PathGrid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// ============================================================================
// 1. Radiant AI Schedules & PGRD Linked-Pathpoint Integration
// ============================================================================

/// Oblivion CS `PACK` types (observed in `Oblivion.esm` `0..=11`, plus `Dialogue` / `CombatController`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum OblivionPackageType {
    Find,
    Follow,
    Escort,
    Eat,
    Sleep,
    Wander,
    Travel,
    Accompany,
    UseItemAt,
    Ambush,
    FleeNonCombat,
    CastMagic,
    CombatController,
    Dialogue,
}

impl OblivionPackageType {
    /// Maps a TES4 `PKDT.type` byte to an [`OblivionPackageType`].
    pub const fn from_oblivion_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Find),
            1 => Some(Self::Follow),
            2 => Some(Self::Escort),
            3 => Some(Self::Eat),
            4 => Some(Self::Sleep),
            5 => Some(Self::Wander),
            6 => Some(Self::Travel),
            7 => Some(Self::Accompany),
            8 => Some(Self::UseItemAt),
            9 => Some(Self::Ambush),
            10 => Some(Self::FleeNonCombat),
            11 => Some(Self::CastMagic),
            12 | 16 => Some(Self::CombatController),
            15 => Some(Self::Dialogue),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Find => "Find",
            Self::Follow => "Follow",
            Self::Escort => "Escort",
            Self::Eat => "Eat",
            Self::Sleep => "Sleep",
            Self::Wander => "Wander",
            Self::Travel => "Travel",
            Self::Accompany => "Accompany",
            Self::UseItemAt => "UseItemAt",
            Self::Ambush => "Ambush",
            Self::FleeNonCombat => "FleeNonCombat",
            Self::CastMagic => "CastMagic",
            Self::CombatController => "CombatController",
            Self::Dialogue => "Dialogue",
        }
    }

    /// True for packages whose daily schedule commonly allows merchant/service offers.
    pub const fn allows_services(self) -> bool {
        matches!(self, Self::Wander | Self::Travel | Self::Eat | Self::UseItemAt | Self::Dialogue)
    }
}

/// Candidate Oblivion AI package entry for Radiant AI schedule selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadiantPackageEntry {
    pub form_id: FormId,
    pub package_type: OblivionPackageType,
    pub schedule: Schedule,
    /// Higher explicit priority wins; equal priorities preserve list order (top-to-bottom).
    pub priority: i32,
    pub must_complete: bool,
    pub once_per_day: bool,
    pub offers_services: bool,
    pub conditions_pass: bool,
}

impl RadiantPackageEntry {
    pub fn is_eligible(&self, clock: &Clock, completed_today: &BTreeSet<FormId>) -> bool {
        if !self.conditions_pass {
            return false;
        }
        if self.once_per_day && completed_today.contains(&self.form_id) {
            return false;
        }
        self.schedule.allows(clock)
    }
}

/// Evaluates a Radiant AI package list at `clock`, picking the highest-priority
/// eligible package (breaking ties by list order, matching Oblivion's top-to-bottom
/// stack evaluation).
pub fn select_radiant_package<'a>(
    entries: &'a [RadiantPackageEntry],
    clock: &Clock,
    completed_today: &BTreeSet<FormId>,
) -> Option<&'a RadiantPackageEntry> {
    let mut best: Option<&'a RadiantPackageEntry> = None;
    for entry in entries {
        if !entry.is_eligible(clock, completed_today) {
            continue;
        }
        match best {
            None => best = Some(entry),
            Some(cur) if entry.priority > cur.priority => best = Some(entry),
            _ => {}
        }
    }
    best
}

/// Selects the active Oblivion AI package for `actor` from loaded `GameData`
/// using the existing `Game::package_list` / `Game::check_package` pipeline.
///
/// Returns `None` for FNV/TTW games or when no eligible package exists.
pub fn select_actor_oblivion_package(
    game: &mut Game<'_>,
    actor: FormId,
) -> Option<(FormId, OblivionPackageType)> {
    if !game.is_oblivion() {
        return None;
    }
    let list = game.package_list(actor);
    for pkg_id in list {
        if game.oblivion_scripts.completed_daily_packages.contains(&pkg_id) {
            continue;
        }
        if game.check_package(actor, pkg_id) == PackageCheck::Valid {
            let kind = game
                .package_def(&pkg_id)
                .and_then(|def| OblivionPackageType::from_oblivion_code(def.ty.code()))
                .unwrap_or(OblivionPackageType::Wander);
            return Some((pkg_id, kind));
        }
    }
    None
}

/// Applies all script-recorded `EnableLinkedPathPoints` (`0x112A`) and
/// `DisableLinkedPathPoints` (`0x112B`) toggles from `game.oblivion_scripts`
/// onto `grid`. Returns the total number of point enable flags changed.
pub fn apply_linked_pathpoint_states(game: &Game<'_>, grid: &mut PathGrid) -> usize {
    if !game.is_oblivion() {
        return 0;
    }
    let mut changed = 0usize;
    for (&reference, &enabled) in &game.oblivion_scripts.linked_pathpoints_enabled {
        changed = changed.saturating_add(grid.set_linked_points_enabled(reference.0, enabled));
    }
    changed
}

// ============================================================================
// 2. Crime / Bounty / Guard Arrest Loop
// ============================================================================

pub const BOUNTY_TRESPASS: i32 = 5;
pub const BOUNTY_PICKPOCKET: i32 = 25;
pub const BOUNTY_ASSAULT: i32 = 40;
pub const BOUNTY_JAILBREAK: i32 = 50;
pub const BOUNTY_HORSE_THEFT: i32 = 250;
pub const BOUNTY_MURDER: i32 = 1000;

/// Oblivion crime categories driving bounty amounts and faction crime counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrimeKind {
    Trespass,
    Pickpocket,
    Theft,
    Assault,
    Murder,
    HorseTheft,
    Jailbreak,
}

impl CrimeKind {
    /// Canonical Oblivion bounty added when this crime is witnessed.
    pub fn bounty(self, item_value: i32) -> i32 {
        match self {
            Self::Trespass => BOUNTY_TRESPASS,
            Self::Pickpocket => BOUNTY_PICKPOCKET,
            Self::Theft => (item_value.max(0) / 2).max(1),
            Self::Assault => BOUNTY_ASSAULT,
            Self::Murder => BOUNTY_MURDER,
            Self::HorseTheft => BOUNTY_HORSE_THEFT,
            Self::Jailbreak => BOUNTY_JAILBREAK,
        }
    }

    /// TES4 Oblivion `Begin OnAlarm` crime-type integer code
    /// `[documented: UESP CS OnAlarm]` (`0` Steal, `1` Pickpocket, `2` Trespass,
    /// `3` Attack, `4` Murder).
    pub const fn alarm_code(self) -> i32 {
        match self {
            Self::Theft | Self::HorseTheft => 0,
            Self::Pickpocket => 1,
            Self::Trespass | Self::Jailbreak => 2,
            Self::Assault => 3,
            Self::Murder => 4,
        }
    }
}

/// Guard arrest dialog response options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArrestChoice {
    PayGold,
    /// Thieves Guild half-bounty payoff (`0x107C` `PayFineThief`), keeping stolen goods.
    PayFineThief,
    GoToJail,
    ResistArrest,
    /// Block + Activate yield attempt during combat.
    Yield,
}

/// Result of resolving an Oblivion guard arrest interaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrestOutcome {
    NotOblivion,
    PaidFine {
        gold_paid: i32,
        stolen_confiscated: usize,
        half_bounty_thief: bool,
    },
    InsufficientGold {
        owed: i32,
        available: i32,
    },
    WentToJail {
        days_served: u32,
        bounty_cleared: i32,
        skills_lost: Vec<(OblivionSkill, u8)>,
        stolen_confiscated: usize,
    },
    ResistedArrest {
        hostile_guards: Vec<FormId>,
    },
    YieldSucceeded {
        guard: FormId,
    },
    YieldRefused {
        guard: FormId,
    },
}

/// Returns `true` when `actor`'s class has `CLASS_FLAG_GUARD` set (`GameData::class_flags`).
pub fn is_guard_actor(game: &Game<'_>, actor: FormId) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let base = game.world.placed.get(actor).map(|p| p.base).unwrap_or(actor);
    let Some(class_id) = game.data.actors.get(&base).and_then(|d| d.class) else {
        return false;
    };
    let flags = game.data.class_flags.get(&class_id).copied().unwrap_or(0);
    flags & CLASS_FLAG_GUARD != 0
}

/// Tracks a stolen item count on canonical `Game` crime state (`oblivion_scripts.stolen_items`
/// and `oblivion_world.stolen_inventory`) so arrest confiscation strips stolen goods cleanly.
pub fn record_stolen_item(game: &mut Game<'_>, item: FormId, count: i32) {
    if !game.is_oblivion() || count <= 0 {
        return;
    }
    let entry = game.oblivion_scripts.stolen_items.entry(item).or_insert(0);
    *entry = entry.saturating_add(count);
    game.oblivion_world.stolen_inventory.add(item, count as u32);
}

/// Witnesses a crime, updates `crime_gold` and faction crime counters, and returns
/// the player's new total bounty. No-op returning `0` on FNV/TTW.
pub fn report_crime(
    game: &mut Game<'_>,
    kind: CrimeKind,
    item_value: i32,
    faction: Option<FormId>,
) -> i32 {
    if !game.is_oblivion() {
        return 0;
    }
    let added = kind.bounty(item_value);
    game.oblivion_scripts.crime_gold = game.oblivion_scripts.crime_gold.saturating_add(added).max(0);
    if let Some(f) = faction {
        match kind {
            CrimeKind::Murder => {
                let c = game.oblivion_scripts.faction_murder.entry(f).or_insert(0);
                *c = c.saturating_add(1);
            }
            CrimeKind::Assault => {
                let c = game.oblivion_scripts.faction_attack.entry(f).or_insert(0);
                *c = c.saturating_add(1);
            }
            CrimeKind::Theft | CrimeKind::Pickpocket | CrimeKind::HorseTheft => {
                let c = game.oblivion_scripts.faction_steal.entry(f).or_insert(0);
                *c = c.saturating_add(1);
            }
            CrimeKind::Trespass | CrimeKind::Jailbreak => {}
        }
    }
    game.oblivion_scripts.crime_gold
}

/// Canonical crime reporting with `Begin OnAlarm` (`0x000D`) witness dispatch.
/// Updates bounty/faction counters and fires `Game::dispatch_on_alarm` for every witness.
pub fn report_crime_with_alarm(
    game: &mut Game<'_>,
    kind: CrimeKind,
    criminal: FormId,
    item_value: i32,
    faction: Option<FormId>,
    witnesses: &[FormId],
) -> i32 {
    let total = report_crime(game, kind, item_value, faction);
    if !game.is_oblivion() {
        return 0;
    }
    let code = kind.alarm_code();
    for &witness in witnesses {
        let _ = game.dispatch_on_alarm(witness, code, criminal);
    }
    total
}

/// Computes the probability (`0.0..=1.0`) that a guard accepts the player's Yield
/// (Block + Activate), scaled by guard disposition and bounty severity.
pub fn yield_chance(disposition: u8, bounty: i32, fame: i32, infamy: i32) -> f32 {
    let disp = f32::from(disposition.min(100));
    let severity_penalty = (bounty.max(0) as f32 / 1500.0).min(0.65);
    let rep_bonus = ((fame - infamy) as f32 / 500.0).clamp(-0.15, 0.15);
    let base = 0.25 + (disp / 100.0) * 0.70;
    (base - severity_penalty + rep_bonus).clamp(0.05, 0.98)
}

/// Skills eligible for Oblivion prison skill loss (all 21 EXCEPT `Alchemy`,
/// `Security`, and `Sneak`).
pub const fn is_jail_loss_eligible(skill: OblivionSkill) -> bool {
    !matches!(skill, OblivionSkill::Alchemy | OblivionSkill::Security | OblivionSkill::Sneak)
}

fn next_lcg(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *state
}

/// Imperial City Prison interior `CELL` FormID `[observed: Oblivion.esm]`.
pub const CELL_IC_PRISON: FormId = FormId(0x0003_8EE7);

/// Confiscates all tracked stolen items from `FormId::PLAYER_REF` into the canonical
/// `game.oblivion_world.evidence_chest`, returning the number of confiscated item stacks.
pub fn confiscate_stolen_to_evidence(game: &mut Game<'_>) -> usize {
    let mut merged: std::collections::BTreeMap<FormId, i32> =
        std::mem::take(&mut game.oblivion_scripts.stolen_items);
    for (item, cnt) in game.oblivion_world.stolen_inventory.take_all() {
        let entry = merged.entry(item).or_insert(0);
        *entry = (*entry).max(i32::try_from(cnt).unwrap_or(i32::MAX));
    }
    let mut confiscated = std::collections::BTreeMap::new();
    let mut removed_stacks = 0usize;
    for (item, count) in merged {
        if count > 0 {
            let have = game.world.item_count(FormId::PLAYER_REF, item).unwrap_or(0);
            let take = count.min(have.max(0));
            if take > 0 {
                let _ = game.world.remove_item(FormId::PLAYER_REF, item, take);
                confiscated.insert(item, take as u32);
            }
            removed_stacks = removed_stacks.saturating_add(1);
        }
    }
    if !confiscated.is_empty() {
        game.oblivion_world.evidence_chest.store(confiscated);
    }
    removed_stacks
}

/// Resolves the destination `(cell, pos, rot_z)` for `GoToJail` / `OP_GOTO_JAIL`:
/// 1. Explicit `game.oblivion_scripts.jail_cell_override`
/// 2. Placed `"PrisonMarker"` / `"ICPrisonMarker"` reference in the loaded data
/// 3. `CELL_IC_PRISON` (`0x00038EE7`) if present in `world.placed`
pub fn resolve_jail_destination(game: &Game<'_>) -> Option<(FormId, [f32; 3], f32)> {
    if let Some(cell) = game.oblivion_scripts.jail_cell_override {
        return Some((cell, [0.0, 0.0, 0.0], 0.0));
    }
    for edid in ["ICPrisonMarker", "PrisonMarker", "ICPrisonPlayerMarker"] {
        if let Some(marker) = game.data.by_edid(edid) {
            if let Some(placed) = game.world.placed.get(marker) {
                if let Some(cell) = placed.cell {
                    return Some((cell, placed.pos, placed.rot[2]));
                }
            }
        }
    }
    if game.world.placed.by_cell.contains_key(&CELL_IC_PRISON) {
        return Some((CELL_IC_PRISON, [0.0, 0.0, 0.0], 0.0));
    }
    None
}

/// Canonical Oblivion jail entry point shared by `OP_GOTO_JAIL` (`0x107E`) and
/// `resolve_arrest(..., ArrestChoice::GoToJail, ...)`.
/// Sets `player_in_jail = true`, clears `crime_gold`, confiscates stolen items into
/// `game.oblivion_world.evidence_chest`, teleports player to prison when a jail cell is
/// resolved, advances `GameDaysPassed`, and applies jail skill loss.
pub fn send_player_to_jail(game: &mut Game<'_>, rng_seed: u64) -> ArrestOutcome {
    if !game.is_oblivion() {
        return ArrestOutcome::NotOblivion;
    }
    let bounty = game.oblivion_scripts.crime_gold.max(0);
    let days_served = ((bounty.max(1) as u32).saturating_add(99)) / 100;
    let days_served = days_served.max(1);
    let stolen_confiscated = confiscate_stolen_to_evidence(game);
    game.oblivion_scripts.crime_gold = 0;
    game.oblivion_scripts.player_in_jail = true;
    game.oblivion_scripts.jailed_count = game.oblivion_scripts.jailed_count.saturating_add(1);
    game.set_actor_yielding(FormId::PLAYER_REF, false);

    if let Some((cell, pos, rot_z)) = resolve_jail_destination(game) {
        crate::functions::refs::put_ref(
            game,
            FormId::PLAYER_REF,
            Some(cell),
            pos,
            Some([0.0, 0.0, rot_z]),
        );
    }

    // Advance GameDaysPassed if calendar globals exist in the load order.
    if let Some((days_id, _)) = game.world.forms.global_by_edid("GameDaysPassed") {
        if let Ok(days) = game.world.global(days_id) {
            let _ = game.world.set_global(days_id, days + f32::from(days_served as u16));
        }
    }

    let mut skills_lost = Vec::new();
    if let Some(obl) = game.player.oblivion.as_mut() {
        let losses = (1 + days_served / 3).min(10) as usize;
        let mut seed = rng_seed;
        let eligible: Vec<OblivionSkill> = OblivionSkill::ALL
            .into_iter()
            .filter(|&s| is_jail_loss_eligible(s) && obl.skill(s) > 5)
            .collect();
        if !eligible.is_empty() {
            for _ in 0..losses {
                let pick = (next_lcg(&mut seed) as usize) % eligible.len();
                let skill = eligible[pick];
                let idx = skill.index();
                if obl.skills[idx] > 5 {
                    obl.skills[idx] -= 1;
                    skills_lost.push((skill, 1));
                }
            }
        }
    }
    ArrestOutcome::WentToJail {
        days_served,
        bounty_cleared: bounty,
        skills_lost,
        stolen_confiscated,
    }
}

/// Resolves an Oblivion guard arrest dialog choice against canonical `game.oblivion_scripts`,
/// `game.oblivion_world`, and `game.player.oblivion`.
pub fn resolve_arrest(
    game: &mut Game<'_>,
    guard: FormId,
    choice: ArrestChoice,
    disposition: u8,
    guards_nearby: &[FormId],
    rng_seed: u64,
) -> ArrestOutcome {
    if !game.is_oblivion() {
        return ArrestOutcome::NotOblivion;
    }

    let bounty = game.oblivion_scripts.crime_gold.max(0);
    match choice {
        ArrestChoice::PayGold => {
            let have = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0).max(0);
            if have < bounty {
                return ArrestOutcome::InsufficientGold { owed: bounty, available: have };
            }
            if bounty > 0 {
                let _ = game.world.remove_item(FormId::PLAYER_REF, GOLD_001, bounty);
            }
            let stolen_confiscated = confiscate_stolen_to_evidence(game);
            game.oblivion_scripts.crime_gold = 0;
            game.oblivion_scripts.fines_paid = game.oblivion_scripts.fines_paid.saturating_add(1);
            game.oblivion_scripts.hostile_guards.remove(&guard);
            ArrestOutcome::PaidFine {
                gold_paid: bounty,
                stolen_confiscated,
                half_bounty_thief: false,
            }
        }
        ArrestChoice::PayFineThief => {
            let half = bounty / 2;
            let have = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0).max(0);
            if have < half {
                return ArrestOutcome::InsufficientGold { owed: half, available: have };
            }
            if half > 0 {
                let _ = game.world.remove_item(FormId::PLAYER_REF, GOLD_001, half);
            }
            game.oblivion_scripts.crime_gold = 0;
            game.oblivion_scripts.stolen_fines_paid =
                game.oblivion_scripts.stolen_fines_paid.saturating_add(1);
            game.oblivion_scripts.hostile_guards.remove(&guard);
            ArrestOutcome::PaidFine {
                gold_paid: half,
                stolen_confiscated: 0,
                half_bounty_thief: true,
            }
        }
        ArrestChoice::GoToJail => {
            game.oblivion_scripts.hostile_guards.remove(&guard);
            send_player_to_jail(game, rng_seed ^ u64::from(guard.0))
        }
        ArrestChoice::ResistArrest => {
            game.set_actor_yielding(FormId::PLAYER_REF, false);
            let mut hostile = Vec::with_capacity(guards_nearby.len() + 1);
            game.oblivion_scripts.hostile_guards.insert(guard);
            hostile.push(guard);
            for &g in guards_nearby {
                if g != guard {
                    game.oblivion_scripts.hostile_guards.insert(g);
                    hostile.push(g);
                }
            }
            ArrestOutcome::ResistedArrest { hostile_guards: hostile }
        }
        ArrestChoice::Yield => {
            // Stage 4 (100%) Vampires are refused Yield by guards [documented: UESP Oblivion:Vampirism].
            if game.oblivion_world.vampirism.stage
                == crate::oblivion_living_world::VampirismStage::Stage4_100
            {
                game.set_actor_yielding(FormId::PLAYER_REF, false);
                game.oblivion_scripts.hostile_guards.insert(guard);
                return ArrestOutcome::YieldRefused { guard };
            }
            let chance = yield_chance(
                disposition,
                bounty,
                game.oblivion_scripts.fame,
                game.oblivion_scripts.infamy,
            );
            let mut seed = rng_seed ^ 0x5A5A_1234;
            let roll = ((next_lcg(&mut seed) >> 32) as f32) / (u32::MAX as f32);
            if roll <= chance {
                game.set_actor_yielding(FormId::PLAYER_REF, true);
                game.oblivion_scripts.hostile_guards.remove(&guard);
                ArrestOutcome::YieldSucceeded { guard }
            } else {
                game.set_actor_yielding(FormId::PLAYER_REF, false);
                game.oblivion_scripts.hostile_guards.insert(guard);
                ArrestOutcome::YieldRefused { guard }
            }
        }
    }
}

// ============================================================================
// 3. Disposition & Speechcraft Persuasion Wheel
// ============================================================================

/// The 4 wedges of Oblivion's Persuasion Wheel (ordered clockwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum PersuasionAction {
    Admire = 0,
    Joke = 1,
    Coerce = 2,
    Boast = 3,
}

impl PersuasionAction {
    pub const ALL: [Self; 4] = [Self::Admire, Self::Joke, Self::Coerce, Self::Boast];
}

/// An NPC's reaction to one of the four persuasion actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ReactionLevel {
    Hate,
    Dislike,
    Like,
    Love,
}

impl ReactionLevel {
    pub const fn weight(self) -> i32 {
        match self {
            Self::Hate => -2,
            Self::Dislike => -1,
            Self::Like => 1,
            Self::Love => 2,
        }
    }
}

/// NPC likes/dislikes permutation mapping each [`PersuasionAction`] to a [`ReactionLevel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcPersonality {
    reactions: [ReactionLevel; 4],
}

impl NpcPersonality {
    pub const fn new(
        admire: ReactionLevel,
        joke: ReactionLevel,
        coerce: ReactionLevel,
        boast: ReactionLevel,
    ) -> Self {
        Self {
            reactions: [admire, joke, coerce, boast],
        }
    }

    pub const fn reaction_for(&self, action: PersuasionAction) -> ReactionLevel {
        self.reactions[action as usize]
    }
}

impl Default for NpcPersonality {
    fn default() -> Self {
        Self::new(
            ReactionLevel::Love,
            ReactionLevel::Like,
            ReactionLevel::Dislike,
            ReactionLevel::Hate,
        )
    }
}

/// Result of picking one wedge on the Oblivion Persuasion Wheel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PersuasionStepResult {
    pub action: PersuasionAction,
    pub wedge_size: u8,
    pub reaction: ReactionLevel,
    pub disposition_delta: i32,
    pub new_disposition: u8,
    pub speechcraft_xp: f32,
}

/// Result of offering a bribe in Oblivion dialogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BribeResult {
    pub accepted: bool,
    pub gold_spent: i32,
    pub disposition_delta: i32,
    pub new_disposition: u8,
}

/// Canonical disposition ceiling reachable via Speechcraft / Personality.
pub fn dialogue_disposition_ceiling(speechcraft: u8, personality: u8) -> u8 {
    let cap = 60.0 + f32::from(speechcraft.min(100)) * 0.30 + f32::from(personality.min(100)) * 0.15;
    cap.round().clamp(50.0, 100.0) as u8
}

/// Price multiplier modifier derived from NPC disposition (`0..=100`).
/// High disposition improves prices (`< 1.0` for buying), low disposition worsens them.
pub fn disposition_price_modifier(disposition: u8) -> f32 {
    let d = f32::from(disposition.min(100));
    (1.25 - 0.005 * d).clamp(0.75, 1.25)
}

/// Oblivion 4-wedge Persuasion Wheel state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersuasionWheel {
    /// Wedge sizes (`1..=4`) indexed by [`PersuasionAction`] (`[Admire, Joke, Coerce, Boast]`).
    /// Rotates clockwise (`rotate_right(1)`) after every selection.
    pub wedges: [u8; 4],
    pub reactions: NpcPersonality,
    pub disposition: u8,
    pub min_disposition: u8,
    pub max_disposition: u8,
}

impl PersuasionWheel {
    pub fn new(disposition: u8, reactions: NpcPersonality, speechcraft: u8, personality: u8) -> Self {
        Self {
            wedges: [1, 2, 3, 4],
            reactions,
            disposition: disposition.min(100),
            min_disposition: 0,
            max_disposition: dialogue_disposition_ceiling(speechcraft, personality),
        }
    }

    pub fn wedge_size(&self, action: PersuasionAction) -> u8 {
        self.wedges[action as usize]
    }

    /// Selects a wedge, applies the disposition delta (clamped `0..=100` and ceiling),
    /// rotates the 4 wedges clockwise by 1 slot, and returns earned Speechcraft XP.
    pub fn pick(
        &mut self,
        action: PersuasionAction,
        speechcraft: u8,
        personality: u8,
    ) -> PersuasionStepResult {
        let wedge_size = self.wedges[action as usize];
        let reaction = self.reactions.reaction_for(action);
        let skill_factor = 0.65 + (f32::from(speechcraft.min(100)) * 0.008) + (f32::from(personality.min(100)) * 0.002);

        let raw_delta = if reaction.weight() > 0 {
            (f32::from(wedge_size) * (reaction.weight() as f32) * 1.5 * skill_factor).round() as i32
        } else {
            let mitigate = (1.5 - skill_factor * 0.45).clamp(0.55, 1.35);
            (f32::from(wedge_size) * (reaction.weight() as f32) * 1.5 * mitigate).round() as i32
        };

        let before = i32::from(self.disposition);
        let ceiling = i32::from(self.max_disposition.max(self.disposition).min(100));
        let floor = i32::from(self.min_disposition.min(100));
        let after = before.saturating_add(raw_delta).clamp(floor, ceiling);
        self.disposition = after as u8;

        // Rotate clockwise after each choice.
        self.wedges.rotate_right(1);

        let speechcraft_xp = 1.0 + f32::from(wedge_size) * 0.35;
        PersuasionStepResult {
            action,
            wedge_size,
            reaction,
            disposition_delta: after - before,
            new_disposition: self.disposition,
            speechcraft_xp,
        }
    }

    /// Offers a gold bribe raising disposition up to `max_disposition` (capped at `100`).
    pub fn bribe(&mut self, gold_available: i32, bribe_amount: i32, personality: u8) -> BribeResult {
        let cost = bribe_amount.max(10);
        if gold_available < cost || self.disposition >= self.max_disposition {
            return BribeResult {
                accepted: false,
                gold_spent: 0,
                disposition_delta: 0,
                new_disposition: self.disposition,
            };
        }
        let bonus = ((cost as f32 / 10.0) * (1.0 + f32::from(personality.min(100)) * 0.015)).round() as i32;
        let gain = bonus.clamp(4, 25);
        let before = i32::from(self.disposition);
        let after = before.saturating_add(gain).min(i32::from(self.max_disposition.min(100)));
        self.disposition = after as u8;
        BribeResult {
            accepted: true,
            gold_spent: cost,
            disposition_delta: after - before,
            new_disposition: self.disposition,
        }
    }
}

/// Awards Speechcraft XP to `game.player.oblivion` when running Oblivion.
pub fn award_speechcraft_xp(game: &mut Game<'_>, xp: f32) -> u8 {
    if !game.is_oblivion() || xp <= 0.0 {
        return 0;
    }
    game.player
        .oblivion
        .as_mut()
        .map_or(0, |obl| obl.add_skill_xp(OblivionSkill::Speechcraft, xp))
}

// ============================================================================
// 4. Tumbler Lockpicking Minigame
// ============================================================================

/// Security XP awarded upon successfully setting/unlocking a lock tier.
pub const XP_LOCKPICK_SUCCESS: f32 = 6.0;

/// Oblivion lock difficulty tiers and tumbler counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LockTier {
    VeryEasy,
    Easy,
    Average,
    Hard,
    VeryHard,
    NeedsKey,
}

impl LockTier {
    /// Maps a TES4 `XLOC.level` byte (`0..=100`, `255`) to an Oblivion [`LockTier`].
    pub const fn from_xloc_level(level: u8) -> Self {
        match level {
            0..=7 => Self::VeryEasy,
            8..=20 => Self::Easy,
            21..=40 => Self::Average,
            41..=80 => Self::Hard,
            81..=100 => Self::VeryHard,
            _ => Self::NeedsKey,
        }
    }

    pub const fn tumbler_count(self) -> usize {
        match self {
            Self::VeryEasy => 1,
            Self::Easy => 2,
            Self::Average => 3,
            Self::Hard => 4,
            Self::VeryHard => 5,
            Self::NeedsKey => 0,
        }
    }

    pub const fn difficulty_factor(self) -> f32 {
        match self {
            Self::VeryEasy => 1.0,
            Self::Easy => 1.25,
            Self::Average => 1.6,
            Self::Hard => 2.1,
            Self::VeryHard => 2.75,
            Self::NeedsKey => f32::INFINITY,
        }
    }
}

/// Outcome of a single tumbler timing attempt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TumblerResult {
    NeedsKey,
    NoPicksLeft,
    InvalidTumbler,
    AlreadySet,
    TumblerSet {
        index: usize,
        unlocked: bool,
        security_xp: f32,
    },
    Missed {
        index: usize,
        pick_broke: bool,
        picks_remaining: u32,
        tumblers_dropped: usize,
    },
}

/// Outcome of an Auto-Attempt lockpicking roll.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AutoAttemptResult {
    NeedsKey,
    NoPicksLeft,
    Unlocked {
        chance_pct: f32,
        security_xp: f32,
    },
    Failed {
        chance_pct: f32,
        pick_broke: bool,
        picks_remaining: u32,
    },
}

/// Active Oblivion tumbler lockpicking session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockpickSession {
    pub tier: LockTier,
    pub tumblers_set: Vec<bool>,
    pub has_skeleton_key: bool,
    pub picks_remaining: u32,
}

impl LockpickSession {
    pub fn new(tier: LockTier, picks_remaining: u32, has_skeleton_key: bool) -> Self {
        let count = tier.tumbler_count();
        Self {
            tier,
            tumblers_set: vec![false; count],
            has_skeleton_key,
            picks_remaining,
        }
    }

    /// Effective Security skill including the Skeleton Key's `+40` bonus (capped at `100`).
    pub fn effective_security(security: u8, has_skeleton_key: bool) -> u8 {
        let bonus = if has_skeleton_key { 40 } else { 0 };
        security.saturating_add(bonus).min(BASE_SKILL_MAX)
    }

    /// Timing window half-width (normalized `0.0..=1.0`) for catching a tumbler at its apex.
    pub fn timing_window(security: u8, has_skeleton_key: bool) -> f32 {
        let eff = f32::from(Self::effective_security(security, has_skeleton_key));
        (0.10 + eff * 0.004).clamp(0.10, 0.50)
    }

    /// Pick-break chance (`0.0..=1.0`) when missing a tumbler timing window.
    /// Always `0.0` when holding the Skeleton Key.
    pub fn break_chance(security: u8, tier: LockTier, has_skeleton_key: bool) -> f32 {
        if has_skeleton_key {
            return 0.0;
        }
        if tier == LockTier::NeedsKey {
            return 1.0;
        }
        let eff = f32::from(security.min(BASE_SKILL_MAX));
        let base = 0.72 - eff * 0.0055;
        (base * (tier.difficulty_factor() * 0.55)).clamp(0.08, 0.95)
    }

    /// Probability (`0.0..=100.0`) of an Auto-Attempt succeeding.
    pub fn auto_attempt_chance(security: u8, tier: LockTier, has_skeleton_key: bool, luck: u8) -> f32 {
        if tier == LockTier::NeedsKey {
            return 0.0;
        }
        let eff = f32::from(Self::effective_security(security, has_skeleton_key));
        let luck_bonus = (f32::from(luck.min(100)) - 50.0) * 0.25;
        let raw = (eff * 1.15 + luck_bonus) / tier.difficulty_factor();
        raw.clamp(5.0, 95.0)
    }

    pub fn is_unlocked(&self) -> bool {
        self.tier != LockTier::NeedsKey
            && !self.tumblers_set.is_empty()
            && self.tumblers_set.iter().all(|&set| set)
    }

    /// Attempts to snap tumbler `index` with normalized `timing_error` (`0.0` = dead center).
    /// `rng_roll` is a uniform sample in `[0.0, 1.0)`.
    pub fn attempt_tumbler(
        &mut self,
        index: usize,
        timing_error: f32,
        security: u8,
        rng_roll: f32,
    ) -> TumblerResult {
        if self.tier == LockTier::NeedsKey {
            return TumblerResult::NeedsKey;
        }
        if !self.has_skeleton_key && self.picks_remaining == 0 {
            return TumblerResult::NoPicksLeft;
        }
        let Some(&already) = self.tumblers_set.get(index) else {
            return TumblerResult::InvalidTumbler;
        };
        if already {
            return TumblerResult::AlreadySet;
        }

        let window = Self::timing_window(security, self.has_skeleton_key);
        if timing_error.abs() <= window {
            self.tumblers_set[index] = true;
            let unlocked = self.is_unlocked();
            let xp = if unlocked { XP_LOCKPICK_SUCCESS } else { 1.5 };
            return TumblerResult::TumblerSet {
                index,
                unlocked,
                security_xp: xp,
            };
        }

        let bc = Self::break_chance(security, self.tier, self.has_skeleton_key);
        let pick_broke = !self.has_skeleton_key && rng_roll < bc;
        let mut tumblers_dropped = 0usize;
        if pick_broke {
            self.picks_remaining = self.picks_remaining.saturating_sub(1);
            // Higher Security retains more already-set tumblers on a break (Master retains all).
            let max_drop = match security {
                100.. => 0,
                75..=99 => 1,
                50..=74 => 2,
                25..=49 => 3,
                _ => self.tumblers_set.len(),
            };
            for slot in self.tumblers_set.iter_mut().rev() {
                if tumblers_dropped >= max_drop {
                    break;
                }
                if *slot {
                    *slot = false;
                    tumblers_dropped += 1;
                }
            }
        }

        TumblerResult::Missed {
            index,
            pick_broke,
            picks_remaining: self.picks_remaining,
            tumblers_dropped,
        }
    }

    /// Executes an Auto-Attempt using `rng_roll` in `[0.0, 100.0)`.
    pub fn auto_attempt(
        &mut self,
        security: u8,
        luck: u8,
        rng_roll: f32,
    ) -> AutoAttemptResult {
        if self.tier == LockTier::NeedsKey {
            return AutoAttemptResult::NeedsKey;
        }
        if !self.has_skeleton_key && self.picks_remaining == 0 {
            return AutoAttemptResult::NoPicksLeft;
        }
        let chance_pct = Self::auto_attempt_chance(security, self.tier, self.has_skeleton_key, luck);
        if rng_roll < chance_pct {
            self.tumblers_set.fill(true);
            AutoAttemptResult::Unlocked {
                chance_pct,
                security_xp: XP_LOCKPICK_SUCCESS,
            }
        } else {
            let pick_broke = !self.has_skeleton_key;
            if pick_broke {
                self.picks_remaining = self.picks_remaining.saturating_sub(1);
            }
            AutoAttemptResult::Failed {
                chance_pct,
                pick_broke,
                picks_remaining: self.picks_remaining,
            }
        }
    }
}

/// Awards Security XP to `game.player.oblivion` when running Oblivion.
pub fn award_security_xp(game: &mut Game<'_>, xp: f32) -> u8 {
    if !game.is_oblivion() || xp <= 0.0 {
        return 0;
    }
    game.player
        .oblivion
        .as_mut()
        .map_or(0, |obl| obl.add_skill_xp(OblivionSkill::Security, xp))
}

// ============================================================================
// 5. Mercantile Barter / Haggle, Training, Sleep/Wait, Horses & Fast Travel
// ============================================================================

/// Maximum Oblivion training sessions permitted per character level.
pub const MAX_TRAINING_PER_LEVEL: u8 = 5;

/// Buy price multiplier (`>= 1.0` typically; clamped `[0.55, 2.50]`).
pub fn buy_price_mult(
    player_mercantile: u8,
    merchant_mercantile: u8,
    disposition: u8,
    haggle_pct: f32,
) -> f32 {
    let diff = f32::from(merchant_mercantile.min(100)) - f32::from(player_mercantile.min(100));
    let disp_mod = disposition_price_modifier(disposition);
    let base = (1.15 + diff * 0.005) * disp_mod;
    let haggle = 1.0 - (haggle_pct.clamp(-50.0, 50.0) / 100.0);
    (base * haggle).clamp(0.55, 2.50)
}

/// Sell price multiplier (clamped `[0.15, 1.00]`).
pub fn sell_price_mult(
    player_mercantile: u8,
    merchant_mercantile: u8,
    disposition: u8,
    haggle_pct: f32,
) -> f32 {
    let diff = f32::from(player_mercantile.min(100)) - f32::from(merchant_mercantile.min(100));
    let disp_mod = 2.0 - disposition_price_modifier(disposition);
    let base = (0.50 + diff * 0.0035) * disp_mod;
    let haggle = 1.0 + (haggle_pct.clamp(-50.0, 50.0) / 100.0);
    (base * haggle).clamp(0.15, 1.00)
}

/// Whether a merchant accepts a haggle slider percentage (`0..=50`%).
pub fn haggle_accepted(
    player_mercantile: u8,
    player_personality: u8,
    merchant_mercantile: u8,
    disposition: u8,
    haggle_pct: f32,
) -> bool {
    if haggle_pct <= 0.0 {
        return true;
    }
    let max_pct = (f32::from(player_mercantile.min(100)) * 0.35)
        + (f32::from(player_personality.min(100)) * 0.10)
        + (f32::from(disposition.min(100)) * 0.25)
        - (f32::from(merchant_mercantile.min(100)) * 0.30);
    haggle_pct <= max_pct.clamp(0.0, 50.0)
}

/// Evaluated Mercantile barter quote.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BarterQuote {
    pub unit_price: i32,
    pub total_price: i32,
    pub multiplier: f32,
    pub accepted: bool,
    pub disposition_delta: i32,
    pub mercantile_xp: f32,
}

/// Evaluates a buy or sell barter transaction with the Oblivion haggle slider.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_barter(
    base_value: i32,
    quantity: i32,
    is_buy: bool,
    player_mercantile: u8,
    player_personality: u8,
    merchant_mercantile: u8,
    disposition: u8,
    haggle_pct: f32,
) -> BarterQuote {
    let mult = if is_buy {
        buy_price_mult(player_mercantile, merchant_mercantile, disposition, haggle_pct)
    } else {
        sell_price_mult(player_mercantile, merchant_mercantile, disposition, haggle_pct)
    };
    let unit_price = (base_value.max(1) as f32 * mult).round().max(1.0) as i32;
    let total_price = unit_price.saturating_mul(quantity.max(1));
    let accepted = haggle_accepted(
        player_mercantile,
        player_personality,
        merchant_mercantile,
        disposition,
        haggle_pct,
    );
    let disposition_delta = if accepted { 0 } else { -2 };
    let mercantile_xp = if accepted { 1.0 + (quantity.max(1) as f32 * 0.1).min(3.0) } else { 0.0 };
    BarterQuote {
        unit_price,
        total_price,
        multiplier: mult,
        accepted,
        disposition_delta,
        mercantile_xp,
    }
}

/// Oblivion training gold cost scaled by the target skill level (`skill * 10..skill * 100` tiers).
pub const fn training_cost(current_skill: u8) -> i32 {
    let target = (current_skill as i32) + 1;
    let mult = match target {
        0..=24 => 10,
        25..=49 => 25,
        50..=74 => 50,
        75..=89 => 75,
        _ => 100,
    };
    target * mult
}

/// Outcome of requesting one skill training session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainingOutcome {
    NotOblivion,
    LevelCapReached { used: u8, max: u8 },
    TrainerCapReached { current_skill: u8, trainer_max: u8 },
    SkillMaxed,
    InsufficientGold { cost: i32, available: i32 },
    Trained {
        skill: OblivionSkill,
        new_level: u8,
        gold_paid: i32,
        sessions_used: u8,
    },
}

/// Attempts one Oblivion training session, enforcing the `5`/level cap, trainer mastery
/// ceiling, and gold cost.
pub fn train_skill(
    game: &mut Game<'_>,
    skill: OblivionSkill,
    trainer_max_level: u8,
) -> TrainingOutcome {
    if !game.is_oblivion() {
        return TrainingOutcome::NotOblivion;
    }
    let used = game.oblivion_scripts.training_sessions_this_level;
    if used >= MAX_TRAINING_PER_LEVEL {
        return TrainingOutcome::LevelCapReached {
            used,
            max: MAX_TRAINING_PER_LEVEL,
        };
    }
    let Some(current_skill) = game.player.oblivion.as_ref().map(|o| o.skill(skill)) else {
        return TrainingOutcome::NotOblivion;
    };
    if current_skill >= BASE_SKILL_MAX {
        return TrainingOutcome::SkillMaxed;
    }
    if current_skill >= trainer_max_level {
        return TrainingOutcome::TrainerCapReached {
            current_skill,
            trainer_max: trainer_max_level,
        };
    }
    let cost = training_cost(current_skill);
    let have = game.world.item_count(FormId::PLAYER_REF, GOLD_001).unwrap_or(0).max(0);
    if have < cost {
        return TrainingOutcome::InsufficientGold {
            cost,
            available: have,
        };
    }

    let _ = game.world.remove_item(FormId::PLAYER_REF, GOLD_001, cost);
    let Some(obl) = game.player.oblivion.as_mut() else {
        return TrainingOutcome::NotOblivion;
    };
    let idx = skill.index();
    obl.skills[idx] = obl.skills[idx].saturating_add(1).min(BASE_SKILL_MAX);
    let gov = skill.governing_attribute().index();
    obl.level_attr_skill_ups[gov] = obl.level_attr_skill_ups[gov].saturating_add(1);
    if obl.is_major_skill(skill) {
        obl.major_skill_ups_since_level = obl.major_skill_ups_since_level.saturating_add(1);
    }
    let new_level = obl.skills[idx];
    game.oblivion_scripts.training_sessions_this_level = used.saturating_add(1);

    TrainingOutcome::Trained {
        skill,
        new_level,
        gold_paid: cost,
        sessions_used: game.oblivion_scripts.training_sessions_this_level,
    }
}

/// Resets the per-level training session counter (call after completing a Sleep level-up).
pub fn reset_level_training_cap(game: &mut Game<'_>) {
    if game.is_oblivion() {
        game.oblivion_scripts.training_sessions_this_level = 0;
    }
}

/// Parameters for an Oblivion Sleep or Wait action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepWaitRequest {
    pub hours: u32,
    pub is_sleep: bool,
    pub hostile_nearby: bool,
    pub bed_allows_sleep: bool,
    pub in_air_or_water: bool,
}

/// Result of executing an Oblivion Sleep or Wait action.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SleepWaitResult {
    NotOblivion,
    BlockedHostiles,
    BlockedNotAllowed,
    Completed {
        hours_elapsed: u32,
        new_hour: f32,
        days_advanced: u32,
        health_restored: f32,
        magicka_restored: f32,
        fatigue_restored: f32,
        ready_to_level_up: bool,
    },
}

/// Advances game time by `request.hours`, regenerates Health/Magicka/Fatigue, and
/// checks Sleep-to-Level-Up readiness (`major_skill_ups_since_level >= 10`).
pub fn sleep_or_wait(game: &mut Game<'_>, request: SleepWaitRequest) -> SleepWaitResult {
    if !game.is_oblivion() {
        return SleepWaitResult::NotOblivion;
    }
    if request.hostile_nearby {
        return SleepWaitResult::BlockedHostiles;
    }
    if request.in_air_or_water || (request.is_sleep && !request.bed_allows_sleep) || request.hours == 0 {
        return SleepWaitResult::BlockedNotAllowed;
    }

    let hour_global = game.world.forms.global_by_edid("GameHour").map(|(id, _)| id);
    let current_hour = hour_global
        .and_then(|id| game.world.global(id).ok())
        .unwrap_or(8.0);
    let total_hours = current_hour + (request.hours as f32);
    let days_advanced = (total_hours / 24.0).floor().max(0.0) as u32;
    let new_hour = total_hours.rem_euclid(24.0);

    if let Some(id) = hour_global {
        let _ = game.world.set_global(id, new_hour);
    }
    if days_advanced > 0 {
        if let Some((days_id, _)) = game.world.forms.global_by_edid("GameDaysPassed") {
            if let Ok(days) = game.world.global(days_id) {
                let _ = game.world.set_global(days_id, days + (days_advanced as f32));
            }
        }
    }

    let (mut health_restored, mut magicka_restored, mut fatigue_restored) = (0.0, 0.0, 0.0);
    let mut ready_to_level_up = false;
    if let Some(obl) = game.player.oblivion.as_mut() {
        let h_before = obl.health;
        let m_before = obl.magicka;
        let f_before = obl.fatigue;
        let max_m = obl.max_magicka();
        let max_f = obl.max_fatigue();

        if request.is_sleep {
            // Sleeping restores full pools in Oblivion.
            obl.health = obl.max_health;
            obl.magicka = max_m;
            obl.fatigue = max_f;
            ready_to_level_up = obl.major_skill_ups_since_level >= MAJOR_SKILL_UPS_PER_LEVEL;
        } else {
            // Waiting restores Magicka/Fatigue fully and Health gradually (~1/3 max per hour).
            let h_gain = obl.max_health * (request.hours as f32 * 0.25).min(1.0);
            obl.health = (obl.health + h_gain).min(obl.max_health);
            obl.magicka = max_m;
            obl.fatigue = max_f;
            ready_to_level_up = false;
        }
        health_restored = (obl.health - h_before).max(0.0);
        magicka_restored = (obl.magicka - m_before).max(0.0);
        fatigue_restored = (obl.fatigue - f_before).max(0.0);
    }

    SleepWaitResult::Completed {
        hours_elapsed: request.hours,
        new_hour,
        days_advanced,
        health_restored,
        magicka_restored,
        fatigue_restored,
        ready_to_level_up,
    }
}

/// Mountable horse definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HorseDef {
    pub form_id: FormId,
    pub name: String,
    /// Relative movement speed multiplier (e.g., `1.8` Shadowmere / Paint Horse).
    pub speed_mult: f32,
}

/// Grants ownership of a horse to the player in canonical `Game` state.
pub fn own_horse(game: &mut Game<'_>, horse: FormId) {
    if game.is_oblivion() {
        game.oblivion_scripts.owned_horses.insert(horse);
        if let Some(state) = game.oblivion_world.horses.get_mut(&horse) {
            state.owned = true;
        }
    }
}

/// Mounts `horse`, updating canonical `OblivionScriptState` and `OblivionWorldState::horses`.
pub fn mount_horse(game: &mut Game<'_>, horse: FormId) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    for (id, st) in &mut game.oblivion_world.horses {
        st.mounted = *id == horse;
    }
    game.oblivion_scripts.riding_horse = true;
    game.oblivion_scripts.last_ridden_horse = Some(horse);
    true
}

/// Dismounts the player's active horse while keeping `last_ridden_horse` intact.
pub fn dismount_horse(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() || !game.oblivion_scripts.riding_horse {
        return false;
    }
    for st in game.oblivion_world.horses.values_mut() {
        st.mounted = false;
    }
    game.oblivion_scripts.riding_horse = false;
    true
}

/// Effective movement speed multiplier while riding a horse.
pub fn mounted_speed_multiplier(horse_speed_mult: f32, player_speed: u8) -> f32 {
    let base = horse_speed_mult.clamp(1.0, 3.0);
    let bonus = 1.0 + f32::from(player_speed.min(100)) * 0.002;
    base * bonus
}

/// Eligibility inputs for Oblivion fast travel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastTravelCheck {
    pub in_combat: bool,
    pub is_interior: bool,
    pub in_oblivion_gate_interior: bool,
    pub encumbered: bool,
    pub jumping_or_falling: bool,
    pub mounted: bool,
    pub cell_forbids_travel: bool,
}

/// Reasons Oblivion fast travel can be blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FastTravelBlockReason {
    InCombat,
    Interior,
    OblivionGate,
    Encumbered,
    Airborne,
    CellForbidsTravel,
}

/// Evaluates Oblivion fast-travel eligibility. Riding a horse is explicitly permitted
/// (mounted fast travel transports the player's mount with them).
pub const fn can_fast_travel(check: &FastTravelCheck) -> Result<(), FastTravelBlockReason> {
    if check.in_oblivion_gate_interior {
        return Err(FastTravelBlockReason::OblivionGate);
    }
    if check.is_interior {
        return Err(FastTravelBlockReason::Interior);
    }
    if check.cell_forbids_travel {
        return Err(FastTravelBlockReason::CellForbidsTravel);
    }
    if check.in_combat {
        return Err(FastTravelBlockReason::InCombat);
    }
    if check.encumbered {
        return Err(FastTravelBlockReason::Encumbered);
    }
    if check.jumping_or_falling {
        return Err(FastTravelBlockReason::Airborne);
    }
    Ok(())
}
