//! Thin `Game`-gated wrapper connecting [`fnv_oblivion::quests_dlc`] (`GAP-34`, `GAP-35`,
//! `GAP-37`, `GAP-38`) to `fnv_game::Game`.
//!
//! Every entry point strictly guards on `game.is_oblivion()` (`HeaderFormat::Tes4`) so
//! Fallout: New Vegas and TTW sessions are completely untouched.

use crate::game::Game;
use crate::oblivion_dlc::{
    dlc_mod_index, SpellTomesState, PLUGIN_KNIGHTS, PLUGIN_MEHRUNES_RAZOR,
};
use fnv_sim::FormId;
use std::collections::BTreeSet;

pub use fnv_oblivion::quests_dlc::*;

/// Checks Daedric shrine eligibility against live player inventory, gold, level, and
/// Personality on an Oblivion `Game`. Returns `None` for non-Oblivion sessions.
pub fn check_shrine_on_game(
    game: &mut Game<'_>,
    prince: DaedricPrince,
    player_level: u16,
    player_personality: i32,
    game_hour: f32,
    mq08_started: bool,
    completed_shrines: &BTreeSet<DaedricPrince>,
) -> Option<DaedricShrineCheck> {
    if !game.is_oblivion() {
        return None;
    }
    let gold = game
        .world
        .item_count(FormId::PLAYER_REF, ITEM_GOLD_001)
        .unwrap_or(0);
    Some(check_daedric_shrine_eligibility(
        prince,
        player_level,
        player_personality,
        game_hour,
        mq08_started,
        completed_shrines,
        gold,
        |fid| game.world.item_count(FormId::PLAYER_REF, fid).unwrap_or(0),
    ))
}

/// Applies the chosen *Oghma Infinium* path (`+10` to 2 attributes & 3 skills).
pub fn apply_oghma_infinium_on_game(game: &mut Game<'_>, path: OghmaInfiniumPath) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let Some(obl) = game.player.oblivion.as_mut() else {
        return false;
    };
    apply_oghma_infinium(obl, path);
    true
}

/// Checks whether `item` can be sacrificed to Martin in `MQ08` *Blood of the Daedra*,
/// resolving `DLCMehrunesRazor.esp`'s runtime mod index from `game.data`.
pub fn can_sacrifice_mq08_artifact_on_game(game: &Game<'_>, item: FormId) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let razor_idx = dlc_mod_index(game.data, PLUGIN_MEHRUNES_RAZOR);
    is_mq08_sacrificable_artifact(item, razor_idx)
}

/// Records a guild offense on an Oblivion `Game`. Returns `None` for non-Oblivion games.
pub fn record_guild_crime_on_game(
    game: &Game<'_>,
    state: &mut GuildMembershipState,
    crime: GuildCrimeKind,
    kills_count: i32,
) -> Option<GuildCrimeOutcome> {
    if !game.is_oblivion() {
        return None;
    }
    Some(record_guild_crime(state, crime, kills_count))
}

/// Resolves an Arena Raiment / Bound Armor compliance check on an Oblivion `Game`.
pub fn check_arena_raiment_on_game(
    game: &Game<'_>,
    state: &mut ArenaRulesState,
    wearing_issued_raiment: bool,
    currently_heavy: Option<bool>,
    bound_armor_active: bool,
) -> Option<ArenaDqOutcome> {
    if !game.is_oblivion() {
        return None;
    }
    Some(check_arena_raiment_and_apply_dq(
        state,
        wearing_issued_raiment,
        currently_heavy,
        bound_armor_active,
    ))
}

/// Handles SI arrest/Punishment Point justice on an Oblivion `Game`.
pub fn resolve_si_justice_on_game(
    game: &Game<'_>,
    region: SiJusticeRegion,
    attacked_sheogorath: bool,
) -> Option<SiArrestOutcome> {
    if !game.is_oblivion() {
        return None;
    }
    Some(resolve_si_justice(region, attacked_sheogorath))
}

/// Consumes the Chalice of Reversal (`0x000131C6`), curing Felldew addiction and restoring
/// lowered base attributes on `game.player.oblivion`.
pub fn take_chalice_of_reversal_on_game(
    game: &mut Game<'_>,
    state: &mut FelldewAddictionState,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let Some(obl) = game.player.oblivion.as_mut() else {
        return false;
    };
    take_chalice_of_reversal(state, obl)
}

/// Ticks Felldew addiction/withdrawal directly on `game.player.oblivion`.
pub fn tick_felldew_addiction_on_game(
    game: &mut Game<'_>,
    state: &mut FelldewAddictionState,
    dt_secs: f32,
) -> Option<u8> {
    if !game.is_oblivion() {
        return None;
    }
    let obl = game.player.oblivion.as_mut()?;
    Some(tick_felldew_addiction(state, obl, dt_secs))
}

/// Fires the Staff of Sheogorath (`0x0004FD09`) on an Oblivion `Game`.
pub fn cast_staff_of_sheogorath_on_game(
    game: &Game<'_>,
    state: &mut StaffOfSheogorathState,
    candidates: &[StaffTargetCandidate],
) -> Option<StaffCastResult> {
    if !game.is_oblivion() {
        return None;
    }
    cast_staff_of_sheogorath(state, candidates)
}

/// Consumes Mehrunes' Razor DLC *Beating Heart* (`xx001AF2`): adds `+4` Infamy and returns
/// the applied disease descriptors (`Porphyric Hemophilia` + `Cannibal's Prion`).
pub fn consume_beating_heart_on_game(game: &mut Game<'_>) -> Option<BeatingHeartEffect> {
    if !game.is_oblivion() {
        return None;
    }
    let eff = beating_heart_consumption_effect();
    game.oblivion_scripts.infamy = game.oblivion_scripts.infamy.saturating_add(eff.infamy_gain);
    Some(eff)
}

/// Upgrades a Crusader Relic on the Priory of the Nine armor stand to `player_level`
/// (resolved against `Knights.esp`'s runtime mod index) and returns `(new_form_id, 1.0)`.
pub fn upgrade_relic_at_priory_stand_on_game(
    game: &Game<'_>,
    slot: CrusaderRelicSlot,
    is_heavy: bool,
    player_level: u16,
) -> Option<(FormId, f32)> {
    if !game.is_oblivion() {
        return None;
    }
    let (local_id, health_pct) = upgrade_crusader_relic_on_priory_stand(slot, is_heavy, player_level);
    let mod_idx = dlc_mod_index(game.data, PLUGIN_KNIGHTS).unwrap_or(1);
    Some((FormId((u32::from(mod_idx) << 24) | local_id), health_pct))
}

/// Consumes a `DLCSpellTomes.esp` tome according to canonical UESP rules: **consumes the tome
/// from player inventory even when the spell is already known** [documented: UESP Oblivion:Spell Tomes].
/// Leaves `oblivion_dlc::read_spell_tome` untouched for backward compatibility with existing tests.
pub fn consume_spell_tome_even_if_known_on_game(
    game: &mut Game<'_>,
    state: &mut SpellTomesState,
    tome_form_id: FormId,
    mapped_spell_id: FormId,
) -> Option<bool> {
    if !game.is_oblivion() {
        return None;
    }
    let count = game
        .world
        .item_count(FormId::PLAYER_REF, tome_form_id)
        .unwrap_or(0);
    if count < 1 {
        return None;
    }
    let _ = game
        .world
        .remove_item(FormId::PLAYER_REF, tome_form_id, 1);
    state.used_tomes.insert(tome_form_id);
    let obl = game.player.oblivion.as_mut()?;
    let newly_learned = !obl.known_spells.contains(&mapped_spell_id);
    if newly_learned {
        obl.known_spells.push(mapped_spell_id);
    }
    Some(newly_learned)
}

/// Collects a completed Vile Lair Dark Minion run, awarding gold and `+1` Infamy.
pub fn collect_dark_minion_on_game(
    game: &mut Game<'_>,
    state: &mut DarkMinionState,
    current_day: f32,
) -> Option<(i32, i32)> {
    if !game.is_oblivion() {
        return None;
    }
    let (gold, infamy) = collect_dark_minion_run(state, current_day)?;
    let _ = game
        .world
        .add_item(FormId::PLAYER_REF, ITEM_GOLD_001, gold);
    game.oblivion_scripts.infamy = game.oblivion_scripts.infamy.saturating_add(infamy);
    Some((gold, infamy))
}

/// Computes effective brewing Alchemy skill on an Oblivion `Game`, honoring Frostcrag
/// Spire's *Alchemical Brilliance* (`+15`) while ignoring ordinary `Fortify Alchemy`.
pub fn brewing_alchemy_skill_on_game(
    game: &Game<'_>,
    base_alchemy: u8,
    fortify_alchemy_ignored: i32,
    alchemical_brilliance_active: bool,
) -> Option<u8> {
    if !game.is_oblivion() {
        return None;
    }
    Some(effective_alchemy_for_brewing(
        base_alchemy,
        fortify_alchemy_ignored,
        alchemical_brilliance_active,
    ))
}
