//! Native pilot policy. Keep world interactions on the same paths as play.
use fnv_game::Game;
use fnv_sim::FormId;

/// Nav records describe one side. The simulation also resolves an XTEL
/// partner's lock, including changes made since the route was planned.
pub fn paired_lock(game: &Game<'_>, door: u32) -> Option<String> {
    let door = FormId(door);
    if !game.is_oblivion() || !game.world.locked_against(FormId::PLAYER_REF, door) {
        return None;
    }
    let source = game.world.lock_source(door);
    let lock = game.world.lock_of(door)?;
    Some(format!(
        "locked, level {}, source {source}, key {:?}",
        lock.level, lock.key
    ))
}

#[cfg(test)]
pub(crate) fn installed_routes(
    data: &fnv_game::data::GameData,
    forms: &fnv_sim::FormStore,
    refs: &fnv_sim::RefTable,
) {
    let mut g = Game::new(
        data,
        fnv_sim::World::new(forms, refs, Default::default()),
        Default::default(),
    );
    let door = FormId(0x2c3dd);
    let inside = FormId(0x2c246);
    let outer = refs.get(door).unwrap();
    assert!(outer.lock.is_none());
    assert_eq!(outer.teleport.unwrap().door, inside);
    g.world.get(FormId::PLAYER_REF).unwrap().cell = outer.cell;
    g.set_loaded([outer.cell.unwrap()].into_iter().collect());
    assert_eq!(g.world.lock_source(door), inside);
    assert_eq!(refs.get(inside).unwrap().teleport.unwrap().door, door);
    assert!(paired_lock(&g, door.0).is_some());
    let lock = g.world.lock_of(door).unwrap();
    assert_eq!((lock.level, lock.key), (40, Some(FormId(0x1d155))));
    use fnv_sim::world::Outcome;
    assert!(matches!(
        g.default_activation_by_hand(door)
            .unwrap()
            .unwrap()
            .activation
            .outcome,
        Outcome::Locked { level: 40 }
    ));
    fnv_game::lockpick::opened(
        &mut g,
        door,
        fnv_game::lockpick::Level::of(lock.level),
        true,
    );
    assert!(paired_lock(&g, door.0).is_none());
    assert!(!g.world.lock_of(inside).unwrap().locked);
    let result = g.default_activation_by_hand(door).unwrap().unwrap();
    assert!(
        matches!(result.activation.outcome,Outcome::Teleported{to_door,cell:Some(FormId(0x2c16e)),..} if to_door==inside)
    );
    let mut g = Game::new(
        data,
        fnv_sim::World::new(forms, refs, Default::default()),
        Default::default(),
    );
    let rat = FormId(0x37e41);
    let wall = FormId(0x3e31c);
    let q = fnv_game::oblivion_chargen::QUEST_CHARACTERGEN;
    let cell = refs.get(wall).unwrap().cell.unwrap();
    g.world.get(FormId::PLAYER_REF).unwrap().cell = Some(cell);
    g.set_loaded([cell].into_iter().collect());
    g.start_chargen_quest(q);
    g.start_quest(fnv_game::oblivion_chargen::QUEST_MQ01);
    use crate::ai::*;
    let mut state = OblivionAiSystemState {
        player_cell_id: cell.0,
        player_pos: refs.get(wall).unwrap().pos,
        ..Default::default()
    };
    g.cfg.frame_seconds = 0.1;
    let baurus = FormId(0x32a17);
    g.world.get(FormId::PLAYER_REF).unwrap().pos = refs.get(baurus).unwrap().pos;
    assert!(g.set_stage(q, 22));
    assert!(g.set_stage(q, 23));
    for _ in 0..4 {
        let feet = g.world.get(FormId::PLAYER_REF).unwrap().pos;
        let (who, _, _) = escort_threat(&g, feet, &[], 10000.).expect("living ambush attacker");
        let hit = g.hit(
            who,
            10000.,
            fnv_game::combat::HitInfo {
                attacker: Some(FormId::PLAYER_REF),
                ..Default::default()
            },
        );
        assert!(hit.died, "{who} survived {hit:?}");
        g.tick();
    }
    // OnDeath follows the dying animation, not the lethal hit.
    for _ in 0..100 {
        if g.quest_state(q).stage() >= 26 {
            break;
        }
        g.tick();
    }
    assert_eq!(g.quest_state(q).stage(), 26);
    sync_prison_packages(&mut g, &mut state);
    assert_eq!(g.extra[&baurus].current_package, Some(FormId(0x4ea4c)));
    let approach = FormId(0x4ea4c);
    let emperor = FormId(0x32a18);
    let def = g.package_def(&approach).unwrap();
    assert_eq!(g.package_target(baurus, def), Some(emperor));
    let mut blade = OblivionNpcAiState {
        form_id: baurus,
        cell_id: cell.0,
        pos: refs.get(baurus).unwrap().pos,
        ..Default::default()
    };
    apply_authoritative_game_sync(
        &mut blade,
        Some(approach),
        map_package_type(def.ty),
        Some(emperor),
        Some(cell.0),
        Some(refs.get(emperor).unwrap().pos),
        None,
    );
    state.npcs.insert(baurus, blade);
    for _ in 0..300 {
        step_oblivion_ai_state(&mut state, 0.1);
        let out = consume_pending_ai_outputs(&mut state);
        assert!(!out.package_activations.contains(&(baurus, emperor)));
        if out.completed_packages.contains(&(baurus, approach)) {
            g.world.get(baurus).unwrap().pos = state.npcs[&baurus].pos;
            finish_tes4_package(&mut g, baurus, approach);
            break;
        }
    }
    assert_eq!(g.quest_state(q).stage(), 27);
    assert!(g
        .speech
        .iter()
        .any(|line| line.speaker == baurus && line.info == FormId(0x5144a)));
    for _ in 0..900 {
        g.tick();
        if g.quest_state(q).stage() >= 29 {
            break;
        }
    }
    assert_eq!(g.quest_state(q).stage(), 29);
    assert!(!g
        .quest_state(fnv_game::oblivion_chargen::QUEST_MQ01)
        .stages_done
        .contains(&24));
    sync_prison_packages(&mut g, &mut state);
    let package = g.extra[&rat].current_package.unwrap();
    assert_eq!(package, FormId(0x7303d));
    let def = g.package_def(&package).unwrap();
    assert_eq!(g.package_target(rat, def), Some(wall));
    let mut npc = OblivionNpcAiState {
        form_id: rat,
        cell_id: cell.0,
        pos: refs.get(rat).unwrap().pos,
        provoked: true,
        ..Default::default()
    };
    apply_authoritative_game_sync(
        &mut npc,
        Some(package),
        map_package_type(def.ty),
        Some(wall),
        Some(cell.0),
        Some(state.player_pos),
        None,
    );
    state.npcs.insert(rat, npc);
    g.activate(FormId::PLAYER_REF, wall, fnv_game::game::ActMode::Hand)
        .unwrap();
    assert!(!g.activation_refused(wall));
    assert!(g.anims.asked(wall).is_none());
    for _ in 0..300 {
        step_oblivion_ai_state(&mut state, 0.1);
        let out = consume_pending_ai_outputs(&mut state);
        if out.package_activations.contains(&(rat, wall)) {
            activate_package(&mut g, rat, wall).unwrap();
            break;
        }
    }
    assert!(g.activation_refused(wall));
    let mq01 = g.quest_state(fnv_game::oblivion_chargen::QUEST_MQ01);
    assert!(mq01.stages_done.contains(&24), "{mq01:?}");
    assert_eq!(g.anims.asked(wall), Some((18, "Unequip")));
    assert!(g
        .anims
        .requests
        .iter()
        .any(|r| r.on == wall && r.name.as_deref() == Some("Unequip")));
    check_crumble_collision(&g);
}

/// The ambush scripts start combat against the escort. These attackers
/// need not appear in the player's own awareness table. Offer them to the
/// existing pilot defense loop; actual hits/deaths still drive the quest.
pub fn escort_threat(
    game: &Game<'_>,
    feet: [f32; 3],
    excluded: &[FormId],
    range: f32,
) -> Option<(FormId, Option<FormId>, [f32; 3])> {
    if !game.is_oblivion()
        || !game
            .quests
            .get(&fnv_game::oblivion_chargen::QUEST_CHARACTERGEN)
            .is_some_and(|q| q.running && (23..26).contains(&q.stage()))
    {
        return None;
    }
    let cell = game.world.peek(FormId::PLAYER_REF)?.cell?;
    if cell != FormId(0x1fbb9) {
        return None;
    }
    [0x14a30, 0x14a2c, 0x178c3, 0x178c4]
        .into_iter()
        .map(FormId)
        .filter_map(|id| {
            if excluded.contains(&id) || !game.present(id) || game.is_dead(id) || game.is_immune(id)
            {
                return None;
            }
            let (at, pos) = game
                .world
                .peek(id)
                .map(|s| (s.cell, s.pos))
                .or_else(|| game.world.placed.get(id).map(|r| (r.cell, r.pos)))?;
            let distance = (pos[0] - feet[0]).hypot(pos[1] - feet[1]);
            (at == Some(cell) && distance < range).then_some((distance, (id, at, pos)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, threat)| threat)
}

/// [design] Credit net ground gained per exterior leg. Revisiting a point,
/// menu time and interior transitions cannot keep a stalled walk alive.
/// The pilot's ordinary short replan timer and stall checks remain in force.
#[derive(Default)]
pub struct ExteriorProgress {
    origin: Option<(u32, [f32; 3])>,
    best: f32,
    previous: f32,
}
impl ExteriorProgress {
    pub fn limit(&mut self, base: f64, place: &nvf_play::Location, feet: [f32; 3]) -> f64 {
        if !nvf_assets::data::oblivion_game() {
            return base;
        }
        self.update(base, place.interior.is_none().then_some(place.world), feet)
    }
    fn update(&mut self, base: f64, world: Option<u32>, feet: [f32; 3]) -> f64 {
        if self.origin.map(|(id, _)| id) != world {
            self.previous += self.best;
            self.best = 0.;
            self.origin = world.map(|id| (id, feet));
        }
        if let Some((_, from)) = self.origin {
            let distance = (feet[0] - from[0]).hypot(feet[1] - from[1]);
            if distance.is_finite() {
                self.best = self.best.max(distance);
            }
        }
        // [design] Allow a conservative 80 game units/s beyond three
        // exterior cells of progress, capped at one simulated hour.
        base + f64::from((self.previous + self.best - 12288.).max(0.) / 80.).min(3600.)
    }
}
/// [design] Oblivion melee flank steering around a friendly actor blocking the
/// direct line to a hostile target. Instead of toggling left/right every second
/// (which yields zero net displacement behind allies during `MQ04` Weynon Priory),
/// commit to the open lateral side derived from the 2D cross product of
/// `(target - eye)` and `(blocker - eye)`, push forward to circle around the
/// ally, and flip sides only after staying blocked for a full flank cycle.
pub fn avoid_blocker(
    eye: [f32; 3],
    target: [f32; 3],
    blocker: [f32; 3],
    stuck_secs: f64,
    prev_side: Option<f32>,
    is_melee: bool,
) -> (f32, f32, f32) {
    const FLIP_AFTER_SECS: f64 = 2.5;
    let dx = target[0] - eye[0];
    let dy = target[1] - eye[1];
    let bx = blocker[0] - eye[0];
    let by = blocker[1] - eye[1];
    // Positive cross => blocker lies to the left of player->target line (in XY where
    // +heading turns clockwise: forward = (sin h, cos h), right = (cos h, -sin h)).
    // So blocker on left => strafe right (+1.0); blocker on right => strafe left (-1.0).
    let cross = dx * by - dy * bx;
    let preferred = if cross.abs() > 1e-2 {
        if cross > 0.0 { 1.0 } else { -1.0 }
    } else {
        1.0
    };
    let cycle = (stuck_secs.max(0.0) / FLIP_AFTER_SECS).floor() as i64;
    let base_side = prev_side.filter(|s| s.abs() > 0.5).unwrap_or(preferred);
    let side = if cycle % 2 == 0 { base_side } else { -base_side };
    let forward = if is_melee { 0.85 } else { 0.0 };
    (side, forward, base_side)
}

#[test]
fn ally_blocker_flanks_without_oscillating_and_advances_in_melee() {
    let eye = [0.0, 0.0, 112.0];
    let target = [0.0, 300.0, 112.0];
    // Blocker offset slightly left (-X) -> choose right flank (+1.0) and push forward.
    let (s0, f0, base) = avoid_blocker(eye, target, [-25.0, 120.0, 112.0], 0.0, None, true);
    assert_eq!(s0, 1.0);
    assert_eq!(base, 1.0);
    assert!(f0 > 0.5);
    // Remains committed through 1.0s and 2.0s instead of oscillating back left!
    let (s1, _, _) = avoid_blocker(eye, target, [-25.0, 120.0, 112.0], 1.1, Some(base), true);
    let (s2, _, _) = avoid_blocker(eye, target, [-25.0, 120.0, 112.0], 2.2, Some(base), true);
    assert_eq!(s1, 1.0);
    assert_eq!(s2, 1.0);
    // After a full 2.5s flank cycle still blocked, flips cleanly to break corner traps.
    let (s3, _, _) = avoid_blocker(eye, target, [-25.0, 120.0, 112.0], 2.6, Some(base), true);
    assert_eq!(s3, -1.0);
    // Blocker on right (+X) -> choose left flank (-1.0).
    let (sr, _, _) = avoid_blocker(eye, target, [30.0, 120.0, 112.0], 0.0, None, true);
    assert_eq!(sr, -1.0);
    // Ranged keeps forward 0.0.
    let (_, fr, _) = avoid_blocker(eye, target, [-10.0, 120.0, 112.0], 0.0, None, false);
    assert_eq!(fr, 0.0);
}

#[test]
fn long_walk_earns_bounded_time_without_credit_for_loops() {
    let mut p = ExteriorProgress::default();
    let mut at = |world, x| p.update(240., world, [x, 0., 0.]);
    assert_eq!(at(None, -100000.), 240.);
    assert_eq!(at(Some(60), 0.), 240.);
    assert_eq!(at(Some(60), 1000.), 240.);
    let long = at(Some(60), 65000.);
    assert!(long > 650.);
    assert_eq!(at(Some(60), 0.), long);
    assert_eq!(at(Some(60), 65000.), long);
    assert_eq!(at(None, -99999.), long);
    assert_eq!(at(Some(42), -99999.), long);
    assert_eq!(at(Some(42), 1e9), 3840.);
}
