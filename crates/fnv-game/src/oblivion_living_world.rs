//! Native Oblivion Living World (`Game`-gated wrappers and integration tests).
//!
//! Pure-Rust formulas, constants, perks, stealth, horses, vampirism, flora, chapel,
//! and wayshrine state live in `fnv_oblivion::living_world`.

use crate::game::Game;
use crate::oblivion_rpg::{OblivionCharacterState, OblivionSkill};
use crate::oblivion_systems::{
    dismount_horse, is_guard_actor, mount_horse, own_horse, record_stolen_item, resolve_arrest,
    ArrestChoice, ArrestOutcome,
};
use fnv_sim::FormId;
use std::collections::BTreeMap;

pub use fnv_oblivion::living_world::*;

/// Applies scaled continuous XP (e.g., per-second Athletics running/swimming or Sneak movement)
/// directly onto `game.player.oblivion`, strictly gated on `game.is_oblivion()`.
pub fn record_oblivion_skill_xp_on_game(
    game: &mut Game<'_>,
    event: SkillUseEvent,
    scale: f32,
) -> Option<(OblivionSkill, u8)> {
    if !game.is_oblivion() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let state = game.player.oblivion.get_or_insert_with(OblivionCharacterState::default);
    let (skill, base_xp) = skill_use_xp(event);
    let gained = add_skill_xp_uesp(state, skill, base_xp * scale);
    Some((skill, gained))
}

/// `evidence` on [`ArrestChoice::GoToJail`] (or clearing them on [`ArrestChoice::PayGold`]).
///
/// Strictly gated on `game.is_oblivion()`. Returns [`ArrestOutcome::NotOblivion`] with zero
/// mutations for Fallout: New Vegas / TTW.
#[allow(clippy::too_many_arguments)]
pub fn arrest_flow(
    game: &mut Game<'_>,
    guard: FormId,
    choice: ArrestChoice,
    disposition: u8,
    fame: i32,
    infamy: i32,
    stolen: &mut StolenInventory,
    evidence: &mut EvidenceChest,
    guards_nearby: &[FormId],
    rng_seed: u64,
) -> ArrestOutcome {
    if !game.is_oblivion() {
        return ArrestOutcome::NotOblivion;
    }

    // Guard classification check kept explicit for caller contracts [design].
    let _is_guard = is_guard_actor(game, guard);
    game.oblivion_scripts.fame = fame;
    game.oblivion_scripts.infamy = infamy;

    // Sync any stolen items tracked externally into game.oblivion_scripts before resolving.
    let before_stolen = game.oblivion_scripts.stolen_items.clone();
    let pending: Vec<(FormId, u32)> = stolen.iter().map(|(&id, &cnt)| (id, cnt)).collect();
    for (item, cnt) in pending {
        let already = game.oblivion_scripts.stolen_items.get(&item).copied().unwrap_or(0);
        let target = i32::try_from(cnt).unwrap_or(i32::MAX);
        if target > already {
            record_stolen_item(game, item, target - already);
        }
    }

    let outcome = resolve_arrest(game, guard, choice, disposition, guards_nearby, rng_seed);
    match &outcome {
        ArrestOutcome::WentToJail { .. } => {
            // Only move units that `resolve_arrest` actually confiscated from `stolen_items`.
            let all_tracked = stolen.take_all();
            let mut confiscated = BTreeMap::new();
            for (item, count) in all_tracked {
                let remaining = game.oblivion_scripts.stolen_items.get(&item).copied().unwrap_or(0).max(0) as u32;
                let had_before = before_stolen.get(&item).copied().unwrap_or(0).max(0) as u32;
                let delta_removed = count.max(had_before).saturating_sub(remaining);
                if delta_removed > 0 {
                    confiscated.insert(item, delta_removed.min(count));
                }
            }
            if !confiscated.is_empty() {
                evidence.store(confiscated);
            }
        }
        ArrestOutcome::PaidFine {
            half_bounty_thief: false,
            ..
        } => {
            let _ = stolen.take_all();
        }
        ArrestOutcome::PaidFine {
            half_bounty_thief: true,
            ..
        }
        | ArrestOutcome::InsufficientGold { .. }
        | ArrestOutcome::ResistedArrest { .. }
        | ArrestOutcome::YieldSucceeded { .. }
        | ArrestOutcome::YieldRefused { .. }
        | ArrestOutcome::NotOblivion => {}
    }
    outcome
}

/// Registers a horse in canonical `game.oblivion_world.horses` (and marks ownership if owned).
pub fn register_horse_on_game(game: &mut Game<'_>, horse: HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let id = horse.form_id;
    let owned = horse.owned;
    game.oblivion_world.horses.insert(id, horse);
    if owned {
        own_horse(game, id);
    }
    true
}

/// Mounts `horse` inside an Oblivion game session, reusing `oblivion_systems::mount_horse`
/// and keeping canonical `game.oblivion_world.horses` in sync.
pub fn try_mount_horse(game: &mut Game<'_>, horse: &mut HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if horse.owned {
        own_horse(game, horse.form_id);
    }
    if mount_horse(game, horse.form_id) {
        horse.mounted = true;
        game.oblivion_world.horses.insert(horse.form_id, horse.clone());
        true
    } else {
        false
    }
}

/// Dismounts `horse` inside an Oblivion game session, reusing `oblivion_systems::dismount_horse`
/// and keeping canonical `game.oblivion_world.horses` in sync.
pub fn try_dismount_horse(game: &mut Game<'_>, horse: &mut HorseState) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if dismount_horse(game) {
        horse.mounted = false;
        if let Some(stored) = game.oblivion_world.horses.get_mut(&horse.form_id) {
            stored.mounted = false;
        }
        true
    } else {
        false
    }
}

fn set_pc_vampire_global(game: &mut Game<'_>, value: f32) {
    if let Some((id, _)) = game.world.forms.global_by_edid("PCVampire") {
        let _ = game.world.set_global(id, value);
    }
}

/// Synchronizes `game.oblivion_world.vampirism` and `game.oblivion_scripts` from the
/// Oblivion `PCVampire` global (`0` = none, `1..=4` = vampirism stage, `-1` = permanently
/// cured) `[documented: UESP CS PCVampire]`. Strictly gated on `game.is_oblivion()`.
pub fn sync_pc_vampire_from_global(game: &mut Game<'_>, value: f32) {
    if !game.is_oblivion() || !value.is_finite() {
        return;
    }
    if value < 0.0 {
        game.oblivion_scripts.is_vampire = false;
        game.oblivion_scripts.vampire_has_fed = false;
        game.oblivion_world.vampirism.stage = VampirismStage::None;
        game.oblivion_world.vampirism.hours_since_feed = 0.0;
        game.oblivion_world.vampirism.permanently_cured = true;
    } else if value >= 1.0 {
        let stage = if value >= 4.0 {
            VampirismStage::Stage4_100
        } else if value >= 3.0 {
            VampirismStage::Stage3_75
        } else if value >= 2.0 {
            VampirismStage::Stage2_50
        } else {
            VampirismStage::Stage1_25
        };
        game.oblivion_scripts.is_vampire = true;
        game.oblivion_world.vampirism.stage = stage;
        game.oblivion_world.vampirism.permanently_cured = false;
    } else {
        game.oblivion_scripts.is_vampire = false;
        game.oblivion_scripts.vampire_has_fed = false;
        game.oblivion_world.vampirism.stage = VampirismStage::None;
        game.oblivion_world.vampirism.hours_since_feed = 0.0;
    }
}

/// Canonical vampire feeding on `Game`, shared by `OP_VAMPIRE_FEED`, sleeping-NPC feeding,
/// and Vile Lair cattle feeding. Resets `game.oblivion_world.vampirism` to `Stage1_25` and
/// increments `game.oblivion_scripts.vampire_feed_count`.
pub fn feed_vampire_on_game(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    if game.oblivion_world.vampirism.stage == VampirismStage::None && game.oblivion_scripts.is_vampire {
        game.oblivion_world.vampirism.stage = VampirismStage::Stage1_25;
    }
    if game.oblivion_world.vampirism.stage != VampirismStage::None {
        feed_on_sleeping_npc(&mut game.oblivion_world.vampirism);
        game.oblivion_scripts.is_vampire = true;
        game.oblivion_scripts.vampire_has_fed = true;
        game.oblivion_scripts.vampire_feed_count =
            game.oblivion_scripts.vampire_feed_count.saturating_add(1);
        set_pc_vampire_global(game, 1.0);
        true
    } else {
        // Still bump script counter if a script explicitly invoked VampireFeed while non-vampire.
        game.oblivion_scripts.vampire_has_fed = true;
        game.oblivion_scripts.vampire_feed_count =
            game.oblivion_scripts.vampire_feed_count.saturating_add(1);
        false
    }
}

/// Permanently cures vampirism on `Game` (`PCVampire = -1`), clearing active stage and
/// blocking re-infection `[documented: UESP Oblivion:Vampirism]`.
pub fn cure_vampirism_on_game(game: &mut Game<'_>) -> bool {
    if !game.is_oblivion() {
        return false;
    }
    let was_vampire = game.oblivion_scripts.is_vampire
        || game.oblivion_world.vampirism.stage != VampirismStage::None;
    game.oblivion_scripts.is_vampire = false;
    game.oblivion_scripts.vampire_has_fed = false;
    game.oblivion_world.vampirism.stage = VampirismStage::None;
    game.oblivion_world.vampirism.hours_since_feed = 0.0;
    game.oblivion_world.vampirism.permanently_cured = true;
    set_pc_vampire_global(game, -1.0);
    was_vampire
}

#[cfg(test)]
mod tests {
    use super::*;
    
    
    use fnv_esm::raw::{write_subrecords, Node, Record, Subrecord};
    use fnv_esm::Plugin;
    
    
    
    

    fn push_tes4_header(out: &mut Vec<u8>, record_count: i32) {
        let mut hedr = Vec::new();
        hedr.extend_from_slice(&1.0f32.to_le_bytes());
        hedr.extend_from_slice(&record_count.to_le_bytes());
        hedr.extend_from_slice(&0x800u32.to_le_bytes());
        let mut payload = Vec::new();
        payload.extend_from_slice(b"HEDR");
        payload.extend_from_slice(&(hedr.len() as u16).to_le_bytes());
        payload.extend_from_slice(&hedr);
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&payload);
    }

    fn push_raw_record(out: &mut Vec<u8>, sig: [u8; 4], form_id: u32, tes4: bool, subs: &[Subrecord]) {
        let raw = write_subrecords(subs);
        out.extend_from_slice(&sig);
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&form_id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        if !tes4 {
            out.extend_from_slice(&15u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&raw);
    }

    fn make_record(sig: [u8; 4], form_id: u32, subs: Vec<Subrecord>) -> Record {
        let mut buf = Vec::new();
        push_tes4_header(&mut buf, 1);
        push_raw_record(&mut buf, sig, form_id, true, &subs);
        let plugin = Plugin::parse(&buf, "test.esp".into()).unwrap();
        match plugin.nodes.into_iter().nth(1).unwrap() {
            Node::Record(r) => r,
            Node::Group(_) => panic!("expected single record node"),
        }
    }

    #[test]
    fn leveled_list_decode_12_and_8_byte_and_resolve() {
        let mut lvlo_12 = Vec::new();
        lvlo_12.extend_from_slice(&1u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0x0001_0001u32.to_le_bytes());
        lvlo_12.extend_from_slice(&2u16.to_le_bytes());
        lvlo_12.extend_from_slice(&0u16.to_le_bytes());

        let mut lvlo_8 = Vec::new();
        lvlo_8.extend_from_slice(&5u16.to_le_bytes());
        lvlo_8.extend_from_slice(&0u16.to_le_bytes());
        lvlo_8.extend_from_slice(&0x0001_0002u32.to_le_bytes());

        let rec = make_record(
            *b"LVLC",
            0x0008_F032,
            vec![
                Subrecord { sig: *b"LVLD", data: vec![0], extended: false },
                Subrecord { sig: *b"LVLF", data: vec![LeveledListFlags::CALC_ALL_LEVELS], extended: false },
                Subrecord { sig: *b"LVLO", data: lvlo_12, extended: false },
                Subrecord { sig: *b"LVLO", data: lvlo_8, extended: false },
            ],
        );

        let def = decode_leveled_list(&rec, None).unwrap();
        assert_eq!(def.kind, LeveledListKind::Creature);
        assert_eq!(def.entries.len(), 2);
        assert_eq!(def.entries[0].count, 2);
        assert_eq!(def.entries[1].count, 1);

        let pick_l1 = resolve_leveled_list(&def, 1, 42);
        assert_eq!(pick_l1, vec![(FormId(0x0001_0001), 2)]);

        let pick_l10_a = resolve_leveled_list(&def, 10, 99);
        let pick_l10_b = resolve_leveled_list(&def, 10, 99);
        assert_eq!(pick_l10_a, pick_l10_b);
        assert_eq!(pick_l10_a.len(), 1);

        let mut all_def = def.clone();
        all_def.flags = LeveledListFlags::CALC_ALL_LEVELS | LeveledListFlags::USE_ALL;
        assert_eq!(resolve_leveled_list(&all_def, 10, 1).len(), 2);

        let mut never_def = def;
        never_def.chance_none = 100;
        assert!(resolve_leveled_list(&never_def, 10, 1).is_empty());
    }

    #[test]
    fn essential_knockout_escort_chatter_and_shop_hours() {
        let mut ess = EssentialNpcState::Conscious;
        let hp = damage_essential_npc(&mut ess, 50.0, 999.0, 10.0);
        assert_eq!(hp, 1.0);
        assert!(matches!(ess, EssentialNpcState::Unconscious { .. }));
        assert!(!tick_essential_knockout(&mut ess, 5.0));
        assert!(tick_essential_knockout(&mut ess, 6.0));
        assert_eq!(ess, EssentialNpcState::Conscious);

        let mut escort = EscortFollowerState::Following;
        assert!(update_escort_across_door(&mut escort, 2, 1, false));
        assert_eq!(escort, EscortFollowerState::FollowingThroughDoor { target_cell: 2 });
        assert!(update_escort_across_door(&mut escort, 2, 2, true));
        assert_eq!(escort, EscortFollowerState::Following);

        let mut waiting = EscortFollowerState::Waiting;
        assert!(!update_escort_across_door(&mut waiting, 5, 1, false));
        assert_eq!(waiting, EscortFollowerState::Waiting);

        let mut chatter = ChatterScheduler::new(10.0);
        let topics = ["Mudcrabs", "Imperial City", "Kvatch"];
        let first = chatter.tick(0.0, &topics, 7).unwrap();
        assert!(chatter.tick(3.0, &topics, 7).is_none());
        let second = chatter.tick(10.0, &topics, 7).unwrap();
        assert_ne!(first, second);

        let shop = ShopHours::default();
        assert!(shop.is_open(12.0));
        assert!(!shop.is_open(23.0));
        assert!(shop.is_trespassing(23.0, true, false));
        assert!(!shop.is_trespassing(23.0, true, true));
    }

}
