//! Native pilot policy. Keep world interactions on the same paths as play.
use bevy::prelude::*;
use fnv_game::Game;
use fnv_sim::FormId;

use fnv_nav::{Place, Space};
use nvf_play::pipboy::data::{
    travel::{Ask, FastTravelAsk, FastTravelConfirmed},
    DataState,
};

#[derive(Resource)]
pub struct Turbo;

/// Inserted only on explicit opt-in. Re-evaluates per `move_player` step and
/// after exiting an interior onto Tamriel without looping to the same marker.
#[derive(Resource, Default)]
pub struct FastTravel {
    step: Option<(usize, usize)>,
    used_markers: Vec<u32>,
    pending: Option<(u32, u8)>,
    markers: Option<Vec<nvf_play::pipboy::data::read::Marker>>,
}

impl FastTravel {
    fn sync_step(&mut self, step: (usize, usize)) {
        if self.step != Some(step) {
            self.step = Some(step);
            self.used_markers.clear();
        }
    }

    fn note_used(&mut self, marker: u32) {
        if !self.used_markers.contains(&marker) {
            self.used_markers.push(marker);
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct TravelAid<'w> {
    policy: Option<ResMut<'w, FastTravel>>,
    play: Option<Res<'w, nvf_play::PlayWorld>>,
    map: Option<ResMut<'w, DataState>>,
    ask: Option<ResMut<'w, Messages<FastTravelAsk>>>,
    yes: Option<ResMut<'w, Messages<FastTravelConfirmed>>>,
}

fn long_leg(enabled: bool, here: Place, dest: Place, tamriel: u32) -> bool {
    enabled
        && here.space == Space::World(tamriel)
        && dest.space == here.space
        && distance(here.pos, dest.pos) > 61_440.0
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// TES4 does not run Pip-Boy DATA preparation. Read authored XMRK flags
// as well as discoveries, just like the native map travel validator.
fn nearest_settlement(
    markers: &[nvf_play::pipboy::data::read::Marker],
    map: &DataState,
    refs: &fnv_sim::RefTable,
    world: u32,
    here: Place,
    dest: Place,
    excluded: &[u32],
) -> Option<(f32, u32)> {
    // [observed: Remastered Oblivion.esm XMRK/FULL/TNAM scan, 39 each]
    // 3 includes Bruma North Gate. 9 includes Weye and farms, so restrict
    // that mixed category to named towns [design].
    markers
        .iter()
        .filter(|m| {
            !excluded.contains(&m.form)
                && (m.world == world || refs.world_parents.get(&FormId(m.world)) == Some(&FormId(world)))
                && (m.kind == 3
                    || (m.kind == 9
                        && matches!(
                            m.name.as_str(),
                            "Weye"
                                | "Pell's Gate"
                                | "Harlun's Watch"
                                | "Blankenmarch"
                                | "Water's Edge"
                                | "Border Watch"
                                | "Brindle Home"
                                | "Bleaker's Way"
                                | "Cropsford"
                                | "Aleswell"
                                | "Hackdirt"
                        )))
                && (m.flags & 3 == 3 || map.is_discovered(m.form))
        })
        .map(|m| (distance(m.pos, dest.pos), m.form))
        .filter(|(d, _)| *d < distance(here.pos, dest.pos))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

impl TravelAid<'_> {
    pub fn ready(&self) -> bool {
        self.policy.is_some()
    }

    pub fn request(
        &mut self,
        step: (usize, usize),
        here: Place,
        dest: Place,
        script: &nvf_play::script::ScriptState,
        sim: &nvf_play::sim::SimState,
        nav: Option<(&fnv_nav::pathgrid::PathGrids, &fnv_nav::NavGraph)>,
    ) -> bool {
        let (Some(policy), Some(map), Some(ask), Some(yes), Some(rt)) = (
            self.policy.as_deref_mut(),
            self.map.as_deref_mut(),
            self.ask.as_deref_mut(),
            self.yes.as_deref_mut(),
            script.rt.as_ref(),
        ) else {
            return false;
        };
        if let Some((id, waited)) = policy.pending {
            match map.popup.as_ref().map(|p| &p.ask) {
                Some(Ask::Travel(target)) if *target == id => {
                    map.popup = None;
                    policy.pending = None;
                    policy.note_used(id);
                    yes.write(FastTravelConfirmed(id));
                    info!("pilot: confirmed fast travel to {:?}", FormId(id));
                    return true;
                }
                Some(Ask::Refused) => {
                    policy.pending = None;
                    policy.note_used(id);
                    warn!(
                        "pilot: native fast travel refused for {:?}: {:?}",
                        FormId(id),
                        map.popup.take()
                    );
                }
                _ if waited < 30 => {
                    policy.pending = Some((id, waited.saturating_add(1)));
                    return true;
                }
                _ => {
                    policy.pending = None;
                    policy.note_used(id);
                    warn!(
                        "pilot: fast travel popup timed out for {:?}",
                        FormId(id)
                    );
                }
            }
        }
        policy.sync_step(step);
        if !rt.game.is_oblivion() || map.has_popup() {
            return false;
        }
        let Some(&FormId(world)) = rt.game.data.edids.get("tamriel") else {
            return false;
        };
        if here.space != Space::World(world) {
            return false;
        }
        // For interiors or walled cities, measure the actual outdoor approach
        // to the first entrance, never the interior's local coordinates.
        let dest = if dest.space == here.space {
            dest
        } else {
            let Some((grid, graph)) = nav else {
                return false;
            };
            let mut params = fnv_nav::PathParams {
                open_locked: true,
                ..Default::default()
            };
            exclude_disabled(grid, graph, &sim.world, &[], &mut params);
            let Ok(path) = route(grid, here, dest, &params, graph) else {
                return false;
            };
            let Some(pos) = path.legs.first().and_then(|l| l.door?.door_at) else {
                return false;
            };
            Place {
                space: here.space,
                pos,
            }
        };
        if !long_leg(true, here, dest, world) {
            return false;
        }
        let Some(play) = self.play.as_deref() else {
            return false;
        };
        let markers = policy.markers.get_or_insert_with(|| {
            nvf_play::pipboy::data::read::markers(play.0.lo, play.0.schema, sim.refs)
        });
        let marker = nearest_settlement(
            markers,
            map,
            sim.refs,
            world,
            here,
            dest,
            &policy.used_markers,
        );
        let Some((remaining, id)) = marker else {
            if policy.used_markers.is_empty() {
                warn!(
                    "pilot: no eligible settlement among {} markers for {:?}, walking",
                    markers.len(),
                    dest
                );
            }
            return false;
        };
        info!(
            "pilot: requesting fast travel to {:?}, {remaining:.0} units left to walk",
            FormId(id)
        );
        policy.pending = Some((id, 0));
        ask.write(FastTravelAsk(id));
        true
    }
}

#[test]
fn settlement_travel_requires_opt_in_and_long_tamriel_leg() {
    let here = Place {
        space: Space::World(7),
        pos: [0.0; 3],
    };
    let mut dest = Place {
        space: here.space,
        pos: [61_440.0, 0.0, 0.0],
    };
    assert!(!long_leg(true, here, dest, 7));
    dest.pos[0] += 1.0;
    assert!(!long_leg(
        App::new().world().contains_resource::<FastTravel>(),
        here,
        dest,
        7
    ));
    assert!(long_leg(true, here, dest, 7));
    assert!(!long_leg(true, here, dest, 8));
    dest.space = Space::Interior(7);
    assert!(!long_leg(true, here, dest, 7));
}

/// [observed: Remastered Oblivion.esm PGRP/PGRR/PGRI flood from
/// 000133BD and 00007A67] The nearest pair between the 42-point island
/// and mainland are submerged. Walk/swim normally between them [design].
pub fn link_niben_bay(grid: &mut fnv_nav::pathgrid::PathGrids, nav: &fnv_nav::NavGraph) -> bool {
    let p = fnv_nav::PathParams {
        opens_doors: true,
        open_locked: true,
        through_disabled: true,
        ..Default::default()
    };
    let space = Space::World(60);
    if !grid
        .portals(&p, nav)
        .any(|(a, b, id)| id == 0x133bd && a.space == space && b == Space::World(73595))
    {
        return false;
    }
    let shore = Place {
        space,
        pos: [84736., -45056., -184.],
    };
    let island = Place {
        space,
        pos: [86447.625, -34587.8, -18.],
    };
    let linked = grid.link_points(shore, island);
    info!("pilot: Niben Bay PGRD swim link installed={linked}");
    linked
}

/// Include untouched, initially disabled portals as well as script changes.
/// SE08OrderFringeDoorREF overlaps SE01Door1REF at exactly the same position.
pub fn exclude_disabled(
    grid: &fnv_nav::pathgrid::PathGrids,
    nav: &fnv_nav::NavGraph,
    world: &fnv_sim::World,
    pending: &[(u32, u32)],
    params: &mut fnv_nav::PathParams,
) {
    let all = fnv_nav::PathParams { open_locked: true, through_disabled: true, ..Default::default() };
    for (_, _, id) in grid.portals(&all, nav) {
        if world.is_enabled(FormId(id)) == Ok(false) && !pending.iter().any(|&(_, d)| d == id) {
            params.refused_doors.push(id);
        }
    }
}

/// [design] Reverse breadth-first search over usable XTELs. Guide point
/// search toward the next gateway, keeping longer detours in the heap.
pub fn route(
    grid: &fnv_nav::pathgrid::PathGrids,
    from: Place,
    goal: Place,
    params: &fnv_nav::PathParams,
    nav: &fnv_nav::NavGraph,
) -> Result<fnv_nav::Path, fnv_nav::PathError> {
    use std::collections::{HashMap, VecDeque};
    let mut incoming = HashMap::<_, Vec<_>>::new();
    for (src, dest, _) in grid.portals(params, nav) {
        incoming.entry(dest).or_default().push(src);
    }
    let mut queue = VecDeque::from([goal.space]);
    let mut guide = HashMap::from([(goal.space, (0usize, vec![goal.pos]))]);
    while let Some(space) = queue.pop_front() {
        let hops = guide[&space].0 + 1;
        for src in incoming.remove(&space).unwrap_or_default() {
            let (best, points) = guide.entry(src.space).or_insert_with(|| {
                queue.push_back(src.space);
                (hops, Vec::new())
            });
            if *best == hops {
                points.push(src.pos);
            }
        }
    }
    if !guide.contains_key(&from.space) {
        return Err(fnv_nav::PathError::Unreachable { expanded: 0 });
    }
    grid.route_guided(from, goal, params, nav, |at| {
        let Some((rank, points)) = guide.get(&at.space) else {
            return (usize::MAX, 0);
        };
        let remaining = points
            .iter()
            .map(|&p| distance(at.pos, p))
            .fold(f32::INFINITY, f32::min);
        // Slightly weighted A* for long exterior walks [design].
        (*rank, (remaining * 20.0) as u64)
    })
}

/// Marker resource inserted only by `PilotPlugin` on Oblivion runs so `--pilot`
/// auto-confirms chargen cards (`RaceMenu`, `ClassMenu`, `BirthsignMenu`) while
/// real players retain the `T174` combat/AI pause during chargen.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct PilotActive;

/// Auto-confirms `RaceMenu`, `ClassMenu`, and `BirthsignMenu` when `--pilot` is active
/// so `MQ01` unfreezes immediately instead of stalling inside `ImperialDungeon01` under
/// the `T174` chargen AI pause. Real players never insert [`PilotActive`].
pub(crate) fn auto_confirm_chargen_for_pilot(
    mut menus: Option<ResMut<nvf_play::chargen::ChargenMenus>>,
    mut script: Option<ResMut<nvf_play::script::ScriptState>>,
    mut sim: Option<ResMut<nvf_play::sim::SimState>>,
    creator: Option<Res<nvf_play::creator::CreatorData>>,
) {
    use fnv_game::oblivion_chargen::OblivionMenuKind;
    use nvf_play::chargen::OpenMenu;
    let (Some(menus), Some(script), Some(sim)) =
        (menus.as_deref_mut(), script.as_deref_mut(), sim.as_deref_mut())
    else {
        return;
    };
    if menus.answered {
        return;
    }
    let Some(OpenMenu::Oblivion(menu)) = menus.open.as_mut() else {
        return;
    };
    if !matches!(
        menu.kind,
        OblivionMenuKind::RaceMenu
            | OblivionMenuKind::ClassMenu
            | OblivionMenuKind::BirthsignMenu
    ) {
        return;
    }
    let Some(rt) = script.rt.as_mut() else {
        return;
    };
    let kind = menu.kind;
    let committed = nvf_play::script::with_world(rt, sim, |rt| {
        if kind == OblivionMenuKind::RaceMenu {
            menu.apply_live_appearance(&mut rt.game, creator.as_deref());
        }
        menu.commit(&mut rt.game)
    });
    match committed {
        Ok(true) => {
            menus.answered = true;
            menus.dirty = true;
            info!("oblivion pilot: auto-confirmed {kind:?} so MQ01 proceeds");
        }
        Ok(false) => {}
        Err(err) => warn!("oblivion pilot: auto-confirm {kind:?} refused: {err}"),
    }
}

/// [design] Count completed, unsuccessful activation windows, never frames.
/// A different edge or a successful crossing starts a fresh streak.
#[derive(Default)]
pub struct DoorFailures(Option<(u32, u8)>);

impl DoorFailures {
    pub fn rejected(&mut self, door: u32, tried: &mut Vec<(u32, String)>) -> bool {
        let count = match self.0 {
            Some((previous, n)) if previous == door => n.saturating_add(1),
            _ => 1,
        };
        self.0 = Some((door, count));
        if count < 3 {
            return false;
        }
        blacklist_disabled_door(tried, door, "three failed traversals");
        true
    }
}

/// [observed: Oblivion.esm REFR 00083434 and 00056130] Both the candle
/// and handle use XESP to refer to the same hidden door, not XAPR.
pub fn secret_switch(g: &Game, switch: FormId, door: u32) -> bool {
    if !g.is_oblivion() {
        return false;
    }
    let Some(control) = g.world.placed.get(switch) else {
        return false;
    };
    control
        .enable_parent
        .is_some_and(|p| p.reference == FormId(door))
        && g.world.forms.sig(control.base) == Some(*b"ACTI")
        && g.data.edid_of.get(&control.base).is_some_and(|s| {
            let name = s.to_ascii_lowercase();
            name.contains("lever") || name.contains("switch")
        })
}

pub fn secret_door(g: &Game, door: u32) -> bool {
    g.is_oblivion()
        && g.world
            .placed
            .get(FormId(door))
            .and_then(|r| g.data.edid_of.get(&r.base))
            .is_some_and(|s| s.to_ascii_lowercase().contains("secretdoor"))
}

#[test]
fn rejected_door_streak_is_per_edge_and_idempotent() {
    let mut failed = DoorFailures::default();
    let mut refused = Vec::new();
    for id in [0x1ce2f, 0x1ce2f, 0x1e550, 0x1e550] {
        assert!(!failed.rejected(id, &mut refused));
    }
    assert!(failed.rejected(0x1e550, &mut refused));
    assert!(failed.rejected(0x1e550, &mut refused));
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, 0x1e550);
}

/// Action to take when a closed non-teleport door blocks a `PGRD` path segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDoorAction {
    PickLockThenActivate,
    Activate,
}

/// Decides whether a closed non-teleport `PGRD` door needs lockpicking first.
pub fn grid_door_action(locked: bool) -> GridDoorAction {
    if locked {
        GridDoorAction::PickLockThenActivate
    } else {
        GridDoorAction::Activate
    }
}

/// Fallback selector for closed non-teleport doors along a blocked `PGRD` segment
/// when a single chest-high ray slips between vertical bars (such as
/// `SkingradPCCellDoorRef` `0x000937E7`, `PrisonCellDoor.NIF`) or misses an offset
/// hinge pivot.
pub fn grid_door_ahead_candidate(
    feet: [f32; 3],
    dir: [f32; 2],
    doors: impl IntoIterator<Item = (u32, [f32; 3])>,
) -> Option<u32> {
    let norm = dir[0].hypot(dir[1]);
    let (fx, fy) = if norm > 1e-4 {
        (dir[0] / norm, dir[1] / norm)
    } else {
        (0.0, 1.0)
    };
    doors
        .into_iter()
        .filter_map(|(id, pos)| {
            let dx = pos[0] - feet[0];
            let dy = pos[1] - feet[1];
            let dz = (pos[2] - feet[2]).abs();
            let hdist = dx.hypot(dy);
            if hdist > 140.0 || dz > 128.0 {
                return None;
            }
            let dot = if hdist > 1e-4 {
                (dx * fx + dy * fy) / hdist
            } else {
                1.0
            };
            (dot > 0.15 || hdist <= 72.0).then_some((hdist, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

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
pub(crate) fn installed_portals(
    lo: &fnv_esm::LoadOrder,
    schema: &fnv_esm::Schema,
    forms: &fnv_sim::FormStore,
    refs: &fnv_sim::RefTable,
) {
    let ix = fnv_world::WorldIndex::build(lo, schema);
    let mut nav = fnv_nav::NavGraph::default();
    let mut grid = fnv_nav::pathgrid::PathGrids::load(lo, schema, &ix, &mut nav);
    let mut params = fnv_nav::PathParams {
        opens_doors: true,
        open_locked: true,
        ..Default::default()
    };
    assert!(link_niben_bay(&mut grid, &nav));
    let sim = fnv_sim::World::new(forms, refs, Default::default());
    exclude_disabled(&grid, &nav, &sim, &[], &mut params);
    assert!(params.refused_doors.contains(&0x8d310));
    assert!(!params.refused_doors.contains(&0x133bd));
    let at = |space, id| Place {
        space,
        pos: refs.get(FormId(id)).unwrap().pos,
    };
    let markers = nvf_play::pipboy::data::read::markers(lo, schema, refs);
    let pose = |name: &str| {
        let m = markers
            .iter()
            .find(|m| m.name == name)
            .expect("Tamriel marker");
        Place {
            space: Space::World(m.world),
            pos: m.pos,
        }
    };
    let wey = pose("Weynon Priory");
    let mut gate = pose("Leyawiin - West Gate");
    assert_eq!(gate.space, Space::World(115483));
    // The Tamriel city approach uses the child world's map coordinates.
    gate.space = wey.space;
    assert!(long_leg(true, wey, gate, 60));
    let (left, id) =
        nearest_settlement(&markers, &DataState::default(), refs, 60, wey, gate, &[]).unwrap();
    assert_eq!(left, 0.);
    assert_eq!(markers.iter().find(|m| m.form == id).unwrap().flags & 3, 3);
    let start = at(Space::World(60), 0x7a67);
    for goal in [
        at(Space::World(74469), 0x1302b),
        at(Space::Interior(77653), 0x1307c),
    ] {
        let path = route(&grid, start, goal, &params, &nav).unwrap();
        let doors: Vec<_> = path
            .legs
            .iter()
            .filter_map(|l| l.door.map(|d| d.door))
            .collect();
        eprintln!(
            "installed route {:?}: {} expanded, {doors:x?}",
            goal.space, path.expanded
        );
        assert!(doors.contains(&0x133bd));
        assert_eq!(path.legs.last().unwrap().space, goal.space);
    }
    // A rejected palace door must not reappear during the forced-lock pass.
    let palace = at(Space::World(74469), 0x1302b);
    let inside = at(Space::Interior(77653), 0x1307c);
    params.refused_doors.push(0x1302b);
    let alternate = route(&grid, palace, inside, &params, &nav).unwrap();
    assert!(alternate
        .legs
        .iter()
        .all(|l| l.door.is_none_or(|d| d.door != 0x1302b)));
    params.refused_doors.push(0x133bd);
    assert!(matches!(
        route(
            &grid,
            start,
            at(Space::World(74469), 0x1302b),
            &params,
            &nav
        ),
        Err(fnv_nav::PathError::Unreachable { expanded: 0 })
    ));
    // Verify SETheFringe (73595) routes through unlocked/forced gates into
    // SEWorld (40728) and SENSPalace (74469), SENSBliss <-> SENSCrucible
    // connects (0x12CA8 at 513.8u), and Tamriel reaches MS12 PalePass03.
    let mut se_params = fnv_nav::PathParams {
        opens_doors: true,
        open_locked: true,
        ..Default::default()
    };
    exclude_disabled(&grid, &nav, &sim, &[], &mut se_params);
    let fringe_arrival = at(Space::World(73595), 0x78c6c);
    assert!(
        grid.portals(&se_params, &nav).any(|(_, _, d)| d == 0x12ca8),
        "SENSBliss<->SENSCrucible 513.8u door 0x12CA8 must connect via 1024u fallback"
    );
    assert!(
        grid.portals(&se_params, &nav).any(|(_, _, d)| d == 0x120b2),
        "SETheFringe->SEPasswallNanettesHouse 696.5u door 0x120B2 must connect via 1024u fallback"
    );
    for (label, from, goal) in [
        ("SETheFringe->SEWorld", fringe_arrival, at(Space::World(40728), 0x13176)),
        ("SETheFringe->SENSPalace", fringe_arrival, at(Space::World(74469), 0x1302b)),
        ("SENSBliss->SENSCrucible", at(Space::World(73597), 0x12ca8), at(Space::World(73598), 0x12ca7)),
        ("Tamriel->PalePass03", wey, at(Space::Interior(0x3887d), 0x3a927)),
    ] {
        let p = route(&grid, from, goal, &se_params, &nav)
            .unwrap_or_else(|err| panic!("{label} route failed: {err:?}"));
        assert_eq!(p.legs.last().unwrap().space, goal.space, "{label} wrong goal space");
    }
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
    assert_eq!(g.data.edids.get("tamriel"), Some(&FormId(60)));
    assert!(secret_door(&g, 0x54965));
    for switch in [0x83434, 0x56130] {
        assert!(secret_switch(&g, FormId(switch), 0x54965));
        assert!(!secret_switch(&g, FormId(switch), 0x1e550));
    }
    let secret = FormId(0x54965);
    let secret_cell = refs.get(secret).unwrap().cell.unwrap();
    g.world.get(FormId::PLAYER_REF).unwrap().cell = Some(secret_cell);
    g.set_loaded([secret_cell].into_iter().collect());
    g.activate(
        FormId::PLAYER_REF,
        FormId(0x83434),
        fnv_game::game::ActMode::Hand,
    )
    .unwrap();
    assert!(
        g.world.peek(secret).is_some_and(|s| s.open) || g.anims.asked(secret).is_some(),
        "Strange Candle did not activate its secret door"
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
    // Baurus starts beyond ordinary threat range from CGAssassin03Ref.
    let feet = g.world.get(FormId::PLAYER_REF).unwrap().pos;
    let others = [FormId(0x14a30), FormId(0x14a2c), FormId(0x178c4)];
    let (last, _, at) = escort_threat(&g, feet, &others).expect("escort ambush");
    assert_eq!(last, FormId(0x178c3));
    assert!(distance(at, feet) > 2500.);
    for _ in 0..4 {
        let feet = g.world.get(FormId::PLAYER_REF).unwrap().pos;
        let (who, _, _) = escort_threat(&g, feet, &[]).expect("living ambush attacker");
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
            // [design] The four scripted ambushers attack the escort, not
            // necessarily the player. Prefer nearby enemies but keep pursuing
            // the last one across the prison room, never into another cell.
            (at == Some(cell)).then_some((distance, (id, at, pos)))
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
fn skingrad_jail_door_detected_and_unlocked_along_pgrd() {
    // Exact Oblivion.esm coordinates from `SkingradCastleDungeon` (`ShumgroYarugRef`
    // failure in `HouseSkingrad` / `HouseSkingradQuest`): player at `(1185, -310, -287)`
    // walking west toward `PGRD[12]` `(1060, -310, -288)` through locked bar door
    // `SkingradPCCellDoorRef` (`0x000937E7`) pivoted at `(1154, -362, -212)`.
    let feet = [1185.0, -310.0, -287.0];
    let dir = [-1.0, 0.0];
    let doors = [
        (0x0009_37E7, [1154.0, -362.0, -212.0]),
        (0x0002_0095, [893.0, -10.0, -209.0]),
    ];
    assert_eq!(grid_door_ahead_candidate(feet, dir, doors), Some(0x0009_37E7));
    assert_eq!(grid_door_action(true), GridDoorAction::PickLockThenActivate);
    assert_eq!(grid_door_action(false), GridDoorAction::Activate);
    // Out-of-range door is ignored.
    assert_eq!(
        grid_door_ahead_candidate(feet, dir, [(0x0002_0095, [893.0, -10.0, -209.0])]),
        None
    );
    // Far-behind door (>72u away) is ignored.
    assert_eq!(
        grid_door_ahead_candidate(feet, dir, [(0x0000_0001, [1290.0, -310.0, -287.0])]),
        None
    );
}

#[test]
fn pilot_auto_confirm_leaves_real_player_chargen_open() {
    use fnv_game::oblivion_chargen::OblivionMenuKind;
    use nvf_play::chargen::{ChargenMenus, OblivionChargenMenu, OpenMenu};
    let mut app = App::new();
    let mut menus = ChargenMenus::default();
    let card = OblivionChargenMenu {
        player_name: String::new(),
        female: false,
        kind: OblivionMenuKind::RaceMenu,
        races: Vec::new(),
        classes: Vec::new(),
        birthsigns: Vec::new(),
        selected_race: 0,
        selected_class: 0,
        selected_birthsign: 0,
        race_tab: 0,
        editing_name: false,
        hair_idx: 0,
        hair_color_idx: 0,
        eye_idx: 0,
        face_sliders: [0.0; 6],
        hair_options: Vec::new(),
        eye_options: Vec::new(),
        sewer_choice_idx: 0,
        draft: None,
        custom_class: None,
        last_error: None,
    };
    menus.open = Some(OpenMenu::Oblivion(card));
    app.insert_resource(menus);
    app.add_systems(
        Update,
        auto_confirm_chargen_for_pilot.run_if(resource_exists::<PilotActive>),
    );
    // Without PilotActive, real player's chargen stays paused (world_unheld == false).
    #[derive(Resource, Default)]
    struct Seen(Option<bool>);
    app.init_resource::<Seen>();
    app.add_systems(
        Update,
        |menus: Option<Res<ChargenMenus>>, mut seen: ResMut<Seen>| {
            seen.0 = Some(crate::world_unheld(menus));
        },
    );
    app.update();
    assert_eq!(app.world().resource::<Seen>().0, Some(false));
}

/// Idempotently blacklists a disabled load door in `tried` so route planning
/// excludes it instead of looping on `Outcome::Disabled` (e.g. `0x04000D40` in `MS05`/`MS13`).
/// Returns `true` when the door was newly added and callers should replan.
pub fn blacklist_disabled_door(tried: &mut Vec<(u32, String)>, door: u32, reason: &str) -> bool {
    if tried.iter().any(|(d, _)| *d == door) {
        return false;
    }
    tried.push((door, reason.to_string()));
    true
}

/// Returns `true` when `live` sits near world origin (`|pos| < 64u`) while the
/// authoritative ESM placement sits far away (`|placed| > 1024u`), indicating a
/// corrupted origin pose (such as `SavlianMatiusRef` `0x00028A7A` resolving to
/// `(-9, -1, 1)` instead of `(-144866.2, -20019.7, 11366.6)` in `MQ03`).
pub fn is_corrupted_origin_pose(live: [f32; 3], placed: [f32; 3]) -> bool {
    let live_mag = live[0].hypot(live[1]).hypot(live[2]);
    let placed_mag = placed[0].hypot(placed[1]).hypot(placed[2]);
    live_mag < 64.0 && placed_mag > 1024.0
}

/// Resolves an Oblivion actor's cell and position, rejecting corrupted near-origin
/// live poses unless the actor was explicitly moved there via script `teleported`.
pub fn resolve_actor_pos(
    live: Option<(Option<FormId>, [f32; 3])>,
    placed: Option<(Option<FormId>, [f32; 3])>,
    teleported: bool,
) -> Option<(Option<FormId>, [f32; 3])> {
    match (live, placed) {
        (Some(l), Some(p)) if !teleported && is_corrupted_origin_pose(l.1, p.1) => Some(p),
        (Some(l), _) => Some(l),
        (None, Some(p)) => Some(p),
        (None, None) => None,
    }
}

/// Pure classifier for whether an Oblivion actor should be treated as a hostile
/// pilot combat target. Rejects passive livestock (`WeynonPriorySheepRam`,
/// `AIDT.aggression <= 5`) and friendly non-hostile NPCs (`Eronor`, `aggr <= 5`,
/// `responsibility >= 50`) unless scripted into combat against the player via
/// `StartCombat` (`forced == true`).
pub fn classify_oblivion_threat(
    aggression: i64,
    responsibility: i64,
    base_edid: &str,
    forced_against_player: bool,
) -> bool {
    if forced_against_player {
        return true;
    }
    if aggression <= 5 {
        let lower = base_edid.to_ascii_lowercase();
        let passive_livestock = ["sheep", "ram", "deer", "doe", "stag", "buck", "cow", "pig", "goat", "horse"]
            .iter()
            .any(|k| lower.contains(k));
        if passive_livestock || responsibility >= 50 {
            return false;
        }
        return false;
    }
    true
}

/// Checks whether `actor` is a genuine hostile Oblivion threat for pilot combat
/// (excluding passive sheep `0x00027389` and friendly monk Eronor `0x00028C8E` in `MQ04`).
pub fn is_valid_oblivion_threat(game: &Game<'_>, actor: FormId) -> bool {
    if !game.is_oblivion() {
        return true;
    }
    let forced = game.awareness.forced.contains(&(actor, FormId::PLAYER_REF));
    if forced {
        return true;
    }
    let base = game
        .world
        .peek(actor)
        .map(|s| s.base)
        .or_else(|| game.world.placed.get(actor).map(|p| p.base));
    let Some(base_id) = base else {
        return true;
    };
    let edid = game
        .world
        .forms
        .get(base_id)
        .and_then(|b| b.edid.clone())
        .unwrap_or_default();
    let (aggr, resp) = game
        .data
        .actors
        .get(&base_id)
        .map(|d| (d.aggression.unwrap_or(5), d.responsibility.unwrap_or(0)))
        .unwrap_or((5, 0));
    classify_oblivion_threat(aggr, resp, &edid, false)
}

#[test]
fn disabled_door_is_excluded_and_blacklisted_without_looping() {
    let mut tried = Vec::new();
    let door = 0x0400_0D40;
    assert!(blacklist_disabled_door(&mut tried, door, "activation returned disabled"));
    assert!(!blacklist_disabled_door(&mut tried, door, "activation returned disabled"));
    assert_eq!(tried.len(), 1);
    assert_eq!(tried[0].0, door);
}

#[test]
fn savlian_origin_pose_falls_back_to_esm_placement() {
    let esm = (Some(FormId(0x0003_C3D8)), [-144866.2, -20019.7, 11366.6]);
    let bad_live = (Some(FormId(0x0003_C3D8)), [-9.0, -1.0, 1.0]);
    assert_eq!(resolve_actor_pos(Some(bad_live), Some(esm), false), Some(esm));
    // Explicitly teleported actor keeps its live position.
    assert_eq!(resolve_actor_pos(Some(bad_live), Some(esm), true), Some(bad_live));
    // Normally moved actor (far from origin) keeps its live position.
    let moved = (Some(FormId(0x0003_C3D8)), [-144200.0, -19800.0, 11400.0]);
    assert_eq!(resolve_actor_pos(Some(moved), Some(esm), false), Some(moved));
    // Actor legitimately placed near world origin keeps its live position.
    let origin_esm = (Some(FormId(0x1000)), [10.0, 20.0, 0.0]);
    assert_eq!(resolve_actor_pos(Some(bad_live), Some(origin_esm), false), Some(bad_live));
}

#[test]
fn mq04_sheep_and_eronor_excluded_while_mythic_dawn_and_hostiles_kept() {
    // MQ04MythicDawnAgent03Ref: AIDT aggr=0, resp=0, scripted StartCombat -> valid threat.
    assert!(classify_oblivion_threat(0, 0, "MQ04MythicDawnAgent03", true));
    // EronorRef: AIDT aggr=0, conf=10, resp=80, not forced -> excluded.
    assert!(!classify_oblivion_threat(0, 80, "Eronor", false));
    // CreatureRamWeynonPrioryRef: AIDT aggr=5, conf=35, resp=0, sheep -> excluded.
    assert!(!classify_oblivion_threat(5, 0, "WeynonPriorySheepRam", false));
    // Genuine aggressive hostile (e.g. wolf/bandit aggr=80) -> valid threat.
    assert!(classify_oblivion_threat(80, 0, "CreatureWolf", false));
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

/// Decides whether a moving target has shifted far enough to discard the
/// current PGRD path and run a full replan. Prevents stop-and-replan churn
/// behind patrolling exterior NPCs (e.g. Hieronymus Lex in `TG03Elven`).
pub fn should_replan_moving_target(
    feet: [f32; 3],
    old_goal: [f32; 3],
    new_pos: [f32; 3],
    same_space: bool,
) -> bool {
    if !same_space {
        return true;
    }
    let drift = (new_pos[0] - old_goal[0]).hypot(new_pos[1] - old_goal[1]);
    let dist = (old_goal[0] - feet[0]).hypot(old_goal[1] - feet[1]);
    let threshold = if dist <= 512.0 {
        160.0
    } else {
        (dist * 0.25).clamp(256.0, 1024.0)
    };
    drift > threshold
}

#[test]
fn multi_leg_fast_travel_resets_per_step_and_skips_used_markers() {
    let mut ft = FastTravel::default();
    let refs = fnv_sim::RefTable::default();
    let map = DataState::default();
    let m1 = nvf_play::pipboy::data::read::Marker {
        form: 0x101,
        world: 60,
        pos: [100_000.0, 0.0, 0.0],
        kind: 3,
        flags: 3,
        name: "Anvil".into(),
        radius: 0.0,
        reputation: None,
    };
    let m2 = nvf_play::pipboy::data::read::Marker {
        form: 0x102,
        world: 60,
        pos: [200_000.0, 0.0, 0.0],
        kind: 3,
        flags: 3,
        name: "Cheydinhal".into(),
        radius: 0.0,
        reputation: None,
    };
    let here = Place { space: Space::World(60), pos: [0.0, 0.0, 0.0] };
    let dest = Place { space: Space::World(60), pos: [205_000.0, 0.0, 0.0] };
    // Step 1 selects the closest eligible marker (m2).
    ft.sync_step((0, 1));
    assert_eq!(
        nearest_settlement(&[m1.clone(), m2.clone()], &map, &refs, 60, here, dest, &ft.used_markers)
            .map(|(_, id)| id),
        Some(0x102)
    );
    // Marking m2 used on step 1 prevents re-jumping to m2 on the same step.
    ft.note_used(0x102);
    assert_eq!(
        nearest_settlement(&[m1.clone(), m2.clone()], &map, &refs, 60, here, dest, &ft.used_markers)
            .map(|(_, id)| id),
        Some(0x101)
    );
    // Advancing to step 2 clears used_markers so a subsequent long leg jumps again.
    ft.sync_step((0, 2));
    assert!(ft.used_markers.is_empty());
    assert_eq!(
        nearest_settlement(&[m1, m2], &map, &refs, 60, here, dest, &ft.used_markers)
            .map(|(_, id)| id),
        Some(0x102)
    );
}

#[test]
fn moving_target_pursuit_avoids_churn_and_replans_on_space_or_large_drift() {
    let feet = [0.0, 0.0, 0.0];
    let old = [2000.0, 0.0, 0.0];
    // Small patrol step (120u) at 2000u distance must NOT trigger a PGRD replan.
    assert!(!should_replan_moving_target(feet, old, [2120.0, 0.0, 0.0], true));
    // Large shift (>500u at 2000u distance) MUST replan.
    assert!(should_replan_moving_target(feet, old, [2600.0, 0.0, 0.0], true));
    // Space change (entering/exiting a cell/city) ALWAYS replans.
    assert!(should_replan_moving_target(feet, old, [2010.0, 0.0, 0.0], false));
    // Close range (<=512u) skips minor 100u shifts so dialogue closes cleanly.
    assert!(!should_replan_moving_target(feet, [300.0, 0.0, 0.0], [400.0, 0.0, 0.0], true));
    assert!(should_replan_moving_target(feet, [300.0, 0.0, 0.0], [480.0, 0.0, 0.0], true));
}

#[test]
fn pilot_melee_reach_fits_within_live_oblivion_weapon_reach() {
    let mut world = fnv_sim::World::new(
        Box::leak(Box::new(fnv_sim::forms::FormStore::default())),
        Box::leak(Box::new(fnv_sim::refs::RefTable::default())),
        fnv_sim::SimConfig::default(),
    );
    let reach = crate::oblivion_combat::pilot_melee_reach(&mut world, false);
    assert!(
        reach >= 90.0 && reach.hypot(48.0) <= 110.0,
        "melee reach {reach} must land inside 110u 3D strike sphere (hypot={})",
        reach.hypot(48.0)
    );
}
