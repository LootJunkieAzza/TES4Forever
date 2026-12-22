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

/// Consumes Mehrunes' Razor DLC *Beating Heart* (`xx001AF2`): adds `+4` Infamy and resolves
/// the secondary `DLCMehrunesRazor.esp` disease FormID strictly from `game.data.edids` via the
/// plugin's runtime load-order index (never guessing a local FormID).
pub fn consume_beating_heart_on_game(game: &mut Game<'_>) -> Option<BeatingHeartEffect> {
    if !game.is_oblivion() {
        return None;
    }
    let razor_idx = dlc_mod_index(game.data, PLUGIN_MEHRUNES_RAZOR);
    let secondary_disease_form_id = resolve_beating_heart_disease_id(
        razor_idx,
        game.data.edids.iter().map(|(k, &v)| (k.as_str(), v)),
    );
    let mut eff = beating_heart_consumption_effect();
    eff.secondary_disease_form_id = secondary_disease_form_id;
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
    // Validate player Oblivion character state strictly BEFORE removing the tome item.
    game.player.oblivion.as_ref()?;
    let count = game
        .world
        .item_count(FormId::PLAYER_REF, tome_form_id)
        .unwrap_or(0);
    if count < 1 {
        return None;
    }
    if game
        .world
        .remove_item(FormId::PLAYER_REF, tome_form_id, 1)
        .is_err()
    {
        return None;
    }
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

// ============================================================================
// Phase B Unified Idempotent Engine Dispatch Helpers (`GAP-34/35/37/38`, P1-19)
// ============================================================================

/// Single-call Phase B dispatch for a Spell Tome read using canonical `game.oblivion_world.dlc.spell_tomes`.
/// Idempotent: returns `None` if already consumed or outside Oblivion.
pub fn dispatch_spell_tome_read(
    game: &mut Game<'_>,
    tome_form_id: FormId,
    mapped_spell_id: FormId,
) -> Option<bool> {
    if !game.is_oblivion() {
        return None;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.spell_tomes);
    let result = consume_spell_tome_even_if_known_on_game(game, &mut state, tome_form_id, mapped_spell_id);
    game.oblivion_world.dlc.spell_tomes = state;
    result
}

/// Single-call Phase B dispatch for a Thieves Den skeleton kill against canonical DLC state.
pub fn dispatch_thieves_den_skeleton_kill(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.thieves_den);
    let cleared = crate::oblivion_dlc::record_thieves_den_skeleton_kill(game, &mut state);
    game.oblivion_world.dlc.thieves_den = state;
    cleared
}

/// Single-call Phase B dispatch for collecting Thieves Den pirate plunder against canonical DLC state.
pub fn dispatch_thieves_den_plunder_collect(game: &mut Game<'_>, current_day: f32) -> i32 {
    if !game.is_oblivion() {
        return 0;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.thieves_den);
    let payout = crate::oblivion_dlc::collect_pirate_plunder(game, &mut state, current_day);
    game.oblivion_world.dlc.thieves_den = state;
    payout
}

/// Single-call Phase B dispatch for activating the Imperial Orrery console against canonical DLC state.
pub fn dispatch_orrery_console_activate(
    game: &mut Game<'_>,
    game_days_passed: f32,
) -> Option<(FormId, &'static str)> {
    if !game.is_oblivion() {
        return None;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.orrery);
    let res = crate::oblivion_dlc::activate_orrery_console(game, &mut state, game_days_passed);
    game.oblivion_world.dlc.orrery = state;
    res
}

/// Single-call Phase B dispatch for a Mehrunes' Razor strike roll against canonical DLC state.
pub fn dispatch_mehrunes_razor_strike(
    game: &mut Game<'_>,
    is_essential: bool,
    is_oblivion_creature: bool,
    luck: u8,
    roll_0_to_99: f32,
) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.mehrunes_razor);
    let triggered = crate::oblivion_dlc::try_mehrunes_razor_banish(
        game,
        &mut state,
        is_essential,
        is_oblivion_creature,
        luck,
        roll_0_to_99,
    );
    game.oblivion_world.dlc.mehrunes_razor = state;
    triggered
}

/// Single-call Phase B dispatch for applying Horse Armor against canonical DLC state.
pub fn dispatch_horse_armor_apply(
    game: &mut Game<'_>,
    slot: crate::oblivion_dlc::ArmoredHorseSlot,
    kind: crate::oblivion_dlc::HorseArmorKind,
    fallback_mod_index: u8,
) -> Option<(FormId, f32)> {
    if !game.is_oblivion() {
        return None;
    }
    let mut state = std::mem::take(&mut game.oblivion_world.dlc.horse_armor);
    let res = crate::oblivion_dlc::apply_horse_armor(game, &mut state, slot, kind, fallback_mod_index);
    game.oblivion_world.dlc.horse_armor = state;
    res
}

/// Single-call Phase B dispatch for Daedric Shrine activation.
pub fn dispatch_shrine_activation(
    game: &mut Game<'_>,
    prince: DaedricPrince,
    player_level: u16,
    player_personality: i32,
    game_hour: f32,
    mq08_started: bool,
    completed_shrines: &BTreeSet<DaedricPrince>,
) -> Option<DaedricShrineCheck> {
    check_shrine_on_game(
        game,
        prince,
        player_level,
        player_personality,
        game_hour,
        mq08_started,
        completed_shrines,
    )
}

fn wayshrine_deity(edid: &str) -> Option<crate::oblivion_dlc::WayshrineDeity> {
    let deity = edid
        .strip_prefix("WayshrineAltar")?
        .trim_end_matches(|ch: char| ch.is_ascii_digit());
    crate::oblivion_dlc::WayshrineDeity::ALL
        .into_iter()
        .find(|d| format!("{d:?}") == deity)
}

fn upgrade_stand(game: &mut Game<'_>, stand: &str) -> bool {
    use CrusaderRelicSlot::*;
    let player = FormId::PLAYER_REF;
    let level = game
        .player
        .oblivion
        .as_ref()
        .map_or(1, |o| o.level.min(65535) as u16);
    let mut changed = false;
    for (slot, name) in [
        (Boots, "Boots"),
        (Cuirass, "Cuirass"),
        (Gauntlets, "Gauntlets"),
        (Greaves, "Greaves"),
        (Helmet, "Helm"),
        (Shield, "Shield"),
        (Mace, "Mace"),
        (Sword, "Sword"),
    ] {
        if !stand.is_empty() && name != stand {
            continue;
        }
        for heavy in [false, true] {
            let Some((new, _)) = upgrade_relic_at_priory_stand_on_game(game, slot, heavy, level)
            else {
                continue;
            };
            for old_level in 1..level.min(31) {
                let Some((old, _)) =
                    upgrade_relic_at_priory_stand_on_game(game, slot, heavy, old_level)
                else {
                    continue;
                };
                if old != new
                    && game.world.item_count(player, old).unwrap_or(0) > 0
                    && game.world.remove_item(player, old, 1).is_ok()
                {
                    if game.world.add_item(player, new, 1).is_ok() {
                        changed = true;
                    } else {
                        let _ = game.world.add_item(player, old, 1);
                    }
                    break;
                }
            }
        }
    }
    changed
}

/// Resolve expansion interactions against winning records, with no display-name matching.
pub fn dispatch_dlc_fixture(
    game: &mut Game<'_>,
    base: FormId,
    edid: &str,
    day: f32,
) -> Option<String> {
    use crate::oblivion_dlc::*;
    if !game.is_oblivion() {
        return None;
    }
    if let Some(deity) = wayshrine_deity(edid) {
        let result = pray_wayshrine_on_game(game, deity);
        return Some(format!("{deity:?} — {result:?}"));
    }
    if let Some(stand) = edid.strip_prefix("NDArmorStand") {
        dlc_mod_index(game.data, PLUGIN_KNIGHTS)?;
        return upgrade_stand(game, stand).then(|| "Crusader relic upgraded".into());
    }
    if base == NPC_SE_CUTTER || base == NPC_SE_DUMAG_GRO_BONK {
        let material = if base == NPC_SE_CUTTER {
            SiSmithMaterial::MadnessOre
        } else {
            SiSmithMaterial::Amber
        };
        return craft_carried_matrix(game, material).then(|| "Matrix forged".into());
    }
    if base == FormId(0x34eb7) {
        deliver_carried_parts(game);
        return Some(format!(
            "Orrery parts delivered {}/5",
            game.oblivion_world.dlc.orrery.delivered_parts.len()
        ));
    }
    if NPC_VILE_LAIR_PRISONER.matches(game.data, base) {
        let mut state = std::mem::take(&mut game.oblivion_world.dlc.vile_lair);
        let fed = feed_on_vampire_cattle(game, &mut state);
        game.oblivion_world.dlc.vile_lair = state;
        return fed.then(|| "Fed on vampire cattle".into());
    }
    match edid {
        "FrostcragSpellmakingingStationBefore" | "FrostcragEnchantingStationBefore" => {
            let candle = ITEM_FROSTCRAG_MAGETALLOW_CANDLE.resolve_in(game.data)?;
            let mut tower = std::mem::take(&mut game.oblivion_world.dlc.frostcrag);
            let lit = if edid.contains("Enchanting") {
                light_frostcrag_enchanting_candles(game, &mut tower, candle)
            } else {
                light_frostcrag_spellmaking_candles(game, &mut tower, candle)
            };
            game.oblivion_world.dlc.frostcrag = tower;
            lit.then(|| "Magetallow candles lit".into())
        }
        "LairVileMinion" | "LairVileMinionChest" => {
            let mut state = std::mem::take(&mut game.oblivion_world.dlc.minion);
            let payout = collect_dark_minion_on_game(game, &mut state, day);
            let sent = payout.is_none()
                && edid == "LairVileMinion"
                && dispatch_dark_minion(&mut state, day);
            game.oblivion_world.dlc.minion = state;
            if sent {
                Some("Dark Minion dispatched".into())
            } else {
                payout.map(|(gold, _)| format!("Dark Minion returned with {gold} gold"))
            }
        }
        "DLC06FirstMate" | "DLC06FirstMateChest" | "DLC06ChestCaptainsQuarters" => {
            if game.oblivion_world.dlc.thieves_den.pirates_out {
                let gold = dispatch_thieves_den_plunder_collect(game, day);
                return (gold > 0).then(|| format!("Pirates returned with {gold} gold"));
            }
            let mut state = std::mem::take(&mut game.oblivion_world.dlc.thieves_den);
            let sent = edid == "DLC06FirstMate" && dispatch_pirate_plunder(game, &mut state, day);
            game.oblivion_world.dlc.thieves_den = state;
            sent.then(|| "Pirates dispatched".into())
        }
        "DLCBattlehornTaxidermist" => {
            let trophy = [
                "BearPelt",
                "WolfPelt",
                "LionPelt",
                "MinotaurHorn",
                "OgreTeeth",
            ]
            .into_iter()
            .filter_map(|e| game.data.by_edid(e))
            .find(|&id| {
                !game
                    .oblivion_world
                    .dlc
                    .battlehorn
                    .trophies_mounted
                    .contains(&id)
                    && game.world.item_count(FormId::PLAYER_REF, id).unwrap_or(0) > 0
            })?;
            game.world.remove_item(FormId::PLAYER_REF, trophy, 1).ok()?;
            mount_battlehorn_trophy(&mut game.oblivion_world.dlc.battlehorn, trophy)
                .then(|| "Trophy mounted".into())
        }
        barrel if barrel.starts_with("BattlehornWineBarrel") => {
            let wine = match barrel.as_bytes().last() {
                Some(b'B') => ALCH_COLOVIAN_BATTLE_CRY,
                Some(b'C') => ALCH_ARGONIAN_BLOODWINE,
                _ => ALCH_FROSTDEW_BLANC,
            }
            .resolve_in(game.data)?;
            let mut state = std::mem::take(&mut game.oblivion_world.dlc.battlehorn);
            let poured = dispense_battlehorn_wine(game, &mut state, wine);
            game.oblivion_world.dlc.battlehorn = state;
            poured.then(|| "Battlehorn wine added".into())
        }
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn wayshrine_dispatch_requires_an_exact_deity() {
    use crate::oblivion_dlc::WayshrineDeity;
    assert_eq!(
        wayshrine_deity("WayshrineAltarTiberSeptim02"),
        Some(WayshrineDeity::TiberSeptim)
    );
    assert_eq!(
        wayshrine_deity("WayshrineAltarMara01"),
        Some(WayshrineDeity::Mara)
    );
    assert_eq!(wayshrine_deity("WayshrineAltarMara01Ref"), None);
}
