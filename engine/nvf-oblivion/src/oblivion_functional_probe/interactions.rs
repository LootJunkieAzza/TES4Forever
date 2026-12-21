//! Live, bounded interactions for the functional suite. No assertion is
//! inferred from sending an input. Observe the resulting simulation state.
use super::*;
use crate::oblivion_combat::OblivionCombatState;
use crate::oblivion_menu::live_submenus::{ActiveOblivionSubmenu, OblivionSubmenuOverlay};
use fnv_game::oblivion_systems::{self as crime, ArrestChoice, ArrestOutcome, CrimeKind};
use nvf_play::menu::{
    ActiveMenu, MenuInput,
    model::{Command, MenuModel, Mode, Side},
};
use nvf_play::{
    script::{ScriptState, with_world},
    sim::SimState,
};

#[derive(Default)]
pub(super) struct Interaction {
    witnesses: Vec<FormId>,
    ticks: u16,
    source: Option<FormId>,
    transfer: Option<(FormId, i32, i32, i32)>,
    target: Option<(FormId, f64, u8)>,
}

fn live<T>(world: &mut World, f: impl FnOnce(&mut fnv_game::Game<'_>) -> T) -> Option<T> {
    if !world.contains_resource::<ScriptState>() {
        return None;
    }
    world.resource_scope(|world, mut script: Mut<ScriptState>| {
        let rt = script.rt.as_mut()?;
        if !rt.game.is_oblivion() {
            return None;
        }
        let mut sim = world.get_resource_mut::<SimState>()?;
        Some(with_world(rt, &mut sim, |rt| f(&mut rt.game)))
    })
}

fn source_for(g: &mut fnv_game::Game<'_>, theft: bool) -> Option<FormId> {
    let feet = Vec3::from(g.world.peek(FormId::PLAYER_REF)?.pos);
    let mut candidates = Vec::new();
    for cell in &g.loaded_cells {
        for &id in g.world.placed.by_cell.get(cell).into_iter().flatten() {
            let Some(r) = g.world.placed.get(id) else {
                continue;
            };
            if g.world.forms.sig(r.base) == Some(*b"CONT")
                && g.present(id)
                && r.lock.is_none()
                && g.owned_by_other(id).is_some() == theft
            {
                candidates.push((feet.distance_squared(r.pos.into()), id));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    candidates.into_iter().find_map(|(_, id)| {
        let menu = MenuModel::open_container(&mut g.world, id).ok()?;
        menu.list(Side::Container)
            .rows
            .iter()
            .any(|r| r.count > 0 && (!theft || r.value.unwrap_or_default() > 0))
            .then_some(id)
    })
}

// Detection pairs can expire while the container pauses simulation. Capture
// witnesses at interaction time. For TES4 guards without a detection pair,
// require a live, unobstructed eye ray within the guard pursuit distance.
fn witnesses_at_open(world: &mut World) -> Vec<FormId> {
    let mut ids = live(world, |g| g.crime_witnesses()).unwrap_or_default();
    let Some(player) = world.get_resource::<nvf_play::player::Player>() else {
        return ids;
    };
    let eye = Vec3::from(player.eye());
    let Some(ai) = world.get_resource::<crate::ai::OblivionAiSystemState>() else {
        return ids;
    };
    let guards: Vec<_> = ai
        .npcs
        .values()
        .filter(|a| {
            a.is_guard && !a.is_dead && a.unconscious_timer <= 0. && a.cell_id == ai.player_cell_id
        })
        .map(|a| {
            (
                a.form_id,
                Vec3::from(a.pos) + Vec3::Z * nvf_play::player::EYE_HEIGHT,
            )
        })
        .collect();
    if let Some(mut phys) = world.get_resource_mut::<nvf_play::phys::PhysState>() {
        for (guard, position) in guards {
            let delta = eye - position;
            if !ids.contains(&guard)
                && delta.length() <= crate::ai::GUARD_ARREST_PURSUIT_DISTANCE
                && delta.length() > 0.
                && phys
                    .ray(
                        position.into(),
                        delta.normalize().into(),
                        delta.length(),
                        fnv_phys::Filter {
                            no_actors: true,
                            ..Default::default()
                        },
                    )
                    .is_none()
            {
                ids.push(guard);
            }
        }
    }
    ids
}

fn transfer_fields(before: (i32, i32), after: (i32, i32)) -> Value {
    json!({"player_delta":after.0-before.0,"source_delta":after.1-before.1})
}

fn counts(g: &mut fnv_game::Game<'_>, source: FormId, item: FormId) -> Option<(i32, i32)> {
    Some((
        g.world.item_count(FormId::PLAYER_REF, item).ok()?,
        g.world.item_count(source, item).ok()?,
    ))
}

impl Interaction {
    pub(super) fn drive(
        &mut self,
        world: &mut World,
        id: &str,
        fields: &mut Map<String, Value>,
    ) -> bool {
        self.ticks = self.ticks.saturating_add(1);
        let done = match id {
            "take_one" | "theft" => self.take(world, id == "theft", fields),
            "arrest" => self.surrender(world, fields),
            "melee" => self.attack(world, fields),
            _ => return true,
        };
        if !done && self.ticks >= 180 {
            fields.insert("timeout".into(), json!(id));
            return true;
        }
        done
    }

    fn take(&mut self, world: &mut World, theft: bool, out: &mut Map<String, Value>) -> bool {
        let Some(source) = self.source else {
            if self.ticks == 1 {
                out.extend(transfer_fields((0, 0), (0, 0)).as_object().unwrap().clone());
                out.insert("click".into(), Value::Null);
                if theft {
                    out.insert("witnesses".into(), json!(0));
                    out.insert("bounty_delta".into(), json!(0));
                }
            }
            if self.ticks % 10 != 1 {
                return false;
            }
            if theft {
                self.witnesses = witnesses_at_open(world);
                if self.witnesses.is_empty() && self.ticks < 90 {
                    return false;
                }
            }
            self.source = live(world, |g| source_for(g, theft)).flatten();
            if let Some(id) = self.source {
                world.write_message(nvf_play::OpenContainer { container: id.0 });
            }
            return false;
        };
        let Some(menu) = world
            .get_resource::<ActiveMenu>()
            .and_then(|a| a.0.as_ref())
        else {
            return false;
        };
        if !matches!(menu.mode, Mode::Container(c) if c == source) {
            return false;
        }
        if menu.quantity.is_some() {
            world.write_message(MenuInput(Command::Amount(1)));
            world.write_message(MenuInput(Command::AmountOk));
            return false;
        }
        let Some((item, player, stock, bounty)) = self.transfer else {
            let Some((idx, row)) = menu
                .list(Side::Container)
                .rows
                .iter()
                .enumerate()
                .find(|(_, r)| r.count > 0 && (!theft || r.value.unwrap_or_default() > 0))
            else {
                return false;
            };
            let item = row.item;
            self.transfer = live(world, |g| {
                let (a, b) = counts(g, source, item)?;
                Some((item, a, b, g.oblivion_scripts.crime_gold))
            })
            .flatten();
            if self.transfer.is_some() {
                world.write_message(MenuInput(Command::Hover(Side::Container, idx)));
                if world
                    .write_message(MenuInput(Command::Select(Side::Container, idx)))
                    .is_some()
                {
                    out.insert("click".into(), json!("row"));
                }
            }
            return false;
        };
        live(world, |g| {
            let Some(after) = counts(g, source, item) else {
                return false;
            };
            out.extend(
                transfer_fields((player, stock), after)
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            if after.0 <= player || after.1 >= stock {
                return false;
            }
            if theft {
                let witnesses = &self.witnesses;
                let value = g
                    .world
                    .forms
                    .item(item)
                    .and_then(|it| it.value)
                    .unwrap_or_default();
                if g.oblivion_scripts.crime_gold == bounty && g.owned_by_other(source).is_some() {
                    crime::record_stolen_item(g, item, 1);
                    crime::evaluate_theft_crime(
                        g,
                        CrimeKind::Theft,
                        FormId::PLAYER_REF,
                        value,
                        None,
                        witnesses,
                    );
                }
                out.insert("witnesses".into(), json!(witnesses.len()));
                out.insert(
                    "bounty_delta".into(),
                    json!(g.oblivion_scripts.crime_gold - bounty),
                );
            }
            true
        })
        .unwrap_or(false)
    }

    fn surrender(&mut self, world: &mut World, out: &mut Map<String, Value>) -> bool {
        for key in ["guard", "arrested", "resolved"] {
            out.insert(key.into(), json!(false));
        }
        let Some(ActiveOblivionSubmenu::GuardArrest(a)) = world
            .get_resource::<OblivionSubmenuOverlay>()
            .and_then(|s| s.active.as_ref())
        else {
            return false;
        };
        let guard = a.guard;
        let resolved = live(world, |g| {
            let valid = crime::is_guard_actor(g, guard)
                || g.world
                    .placed
                    .get(guard)
                    .is_some_and(|r| crime::is_guard_actor(g, r.base));
            out.insert("guard".into(), json!(valid));
            let arrested = valid && g.oblivion_scripts.crime_gold > 0;
            out.insert("arrested".into(), json!(arrested));
            if !arrested {
                return false;
            }
            let result =
                crime::resolve_arrest(g, guard, ArrestChoice::GoToJail, 0, &[], 0xA1E5_7001);
            matches!(result, ArrestOutcome::WentToJail { .. }) && g.oblivion_scripts.crime_gold == 0
        })
        .unwrap_or(false);
        if resolved {
            world.resource_mut::<OblivionSubmenuOverlay>().close();
        }
        out.insert("resolved".into(), json!(resolved));
        resolved
    }

    fn attack(&mut self, world: &mut World, out: &mut Map<String, Value>) -> bool {
        let Some(combat) = world.get_resource::<OblivionCombatState>() else {
            return false;
        };
        let variant = combat.swing_variant;
        let Some((target, before, initial)) = self.target else {
            out.extend(melee_fields(false, 0., 0.));
            let Some(p) = world.get_resource::<nvf_play::player::Player>() else {
                return false;
            };
            let (s, c) = p.heading.sin_cos();
            let pos = [p.feet[0] + s * 70., p.feet[1] + c * 70., p.feet[2]];
            // Explicit test encounter, using the installed CREA and WEAP records.
            // Use the real combat system's hit detection, never directly inflict damage.
            self.target = live(world, |g| {
                let sword = g.world.forms.by_edid("WeapIronLongsword")?;
                let rat = g.world.forms.by_edid("CreatureRat")?;
                let player = FormId::PLAYER_REF;
                let cell = g.world.peek(player)?.cell?;
                if g.world.item_count(player, sword).ok()? == 0 {
                    g.world.add_item(player, sword, 1).ok()?;
                }
                g.world.equip(player, sword).ok()?;
                let actor = g.world.place(rat, Some(cell), pos, [0.; 3], 1).ok()?;
                g.start_combat(actor, player);
                Some((actor, g.health_now_and_full(actor).0, variant))
            })
            .flatten();
            if let Some((id, ..)) = self.target {
                world.write_message(nvf_play::RefChanged::new(id.0));
                info!("functional probe: staged CreatureRat {id:?} and equipped WeapIronLongsword");
            }
            return false;
        };
        let Some((hp, pos)) = live(world, |g| {
            (
                g.health_now_and_full(target).0,
                g.world.peek(target).map(|a| a.pos),
            )
        }) else {
            return false;
        };
        let swung = initial != variant;
        out.extend(melee_fields(swung, before, hp));
        if swung {
            return true;
        }
        if let Some(pos) = pos {
            let mut player = world.resource_mut::<nvf_play::player::Player>();
            let (h, p) = nvf_play::dialogue_look::aim(player.eye(), [pos[0], pos[1], pos[2] + 48.]);
            player.heading = h;
            player.pitch = p;
        }
        let ready = world
            .get_resource::<nvf_play::hitvol::HitVolumes>()
            .is_some_and(|v| v.living.iter().any(|(id, _)| *id == target.0))
            || world
                .get_resource::<crate::ai::OblivionAiSystemState>()
                .is_some_and(|ai| ai.npcs.contains_key(&target));
        if (ready || self.ticks >= 90) && self.ticks.is_multiple_of(12) {
            world.insert_resource(ProbeTap(true));
        }
        false
    }
}

fn melee_fields(swung: bool, before: f64, after: f64) -> Map<String, Value> {
    let delta = after - before;
    Map::from_iter([
        ("swing".into(), json!(swung)),
        ("hit".into(), json!(swung && delta < 0.)),
        ("hp_delta".into(), json!(delta)),
    ])
}

#[derive(Resource)]
pub(super) struct ProbeTap(bool);

pub(super) fn tap(
    mut commands: Commands,
    tap: Option<ResMut<ProbeTap>>,
    control: Option<ResMut<nvf_play::control::PlayerControl>>,
) {
    if let (Some(mut tap), Some(mut control)) = (tap, control) {
        control.weapon_out = true;
        control.trigger = tap.0;
        if !tap.0 {
            commands.remove_resource::<ProbeTap>();
        }
        tap.0 = false;
    }
}

#[test]
fn proof_uses_observed_deltas_not_requested_actions() {
    let fields = transfer_fields((3, 5), (4, 4));
    assert_eq!(fields["player_delta"], 1);
    assert_eq!(fields["source_delta"], -1);
    assert_eq!(melee_fields(true, 30., 30.)["hit"], false);
    assert_eq!(melee_fields(false, 30., 20.)["hit"], false);
    assert_eq!(melee_fields(true, 30., 20.)["hp_delta"], -10.);
}

#[test]
fn installed_market_interactions() {
    use fnv_esm::{LoadOrder, Plugin, Schema};
    use fnv_game::data::GameData;
    use fnv_game::game::{Game, GameConfig};
    use fnv_script::FunctionTable;
    use fnv_sim::{FormStore, RefTable, SimConfig, World};
    use std::path::Path;
    let Ok(root) = std::env::var("NVF_OBLIVION_DATA") else {
        return;
    };

    let esm = Path::new(&root).join("Data").join("Oblivion.esm");
    let plugins = [Plugin::open(&esm).expect("open Oblivion.esm")];
    let lo = LoadOrder::new(&plugins).expect("load order builds");
    let schema_dir = fnv_esm::schema::schema_dir_for(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas"),
        fnv_esm::HeaderFormat::Tes4,
    );
    let schema = Schema::load_dir(&schema_dir).expect("oblivion schema loads");
    let forms = FormStore::build(&lo, &schema);
    let refs = RefTable::build(&lo, &schema);
    let table = FunctionTable::builtin().expect("builtin table");
    let functions: serde_json::Value =
        serde_json::from_str(fnv_script::table::FUNCTIONS_JSON).unwrap();
    let data = GameData::build(&lo, &schema, table, &functions, &refs);
    assert!(data.is_oblivion());

    let chargen_quest = FormId(0x0002_466E);
    let chargen_script = FormId(0x0002_480B);
    assert!(
        data.quests.contains_key(&chargen_quest),
        "CharacterGen quest present"
    );
    assert!(
        data.scripts.contains_key(&chargen_script),
        "CharGenQuest script present"
    );

    let world = World::new(&forms, &refs, SimConfig::default());
    let mut g = Game::new(&data, world, GameConfig::default());

    let market = &refs.world_grid[&FormId(0x2c108)];
    let cells = market.values().copied().collect();
    g.world.get(FormId::PLAYER_REF).unwrap().cell = market.values().next().copied();
    g.set_loaded(cells);
    for theft in [false, true] {
        let source = source_for(&mut g, theft).expect("occupied market container");
        let mut menu = MenuModel::open_container(&mut g.world, source).unwrap();
        let (idx, row) = menu
            .list(Side::Container)
            .rows
            .iter()
            .enumerate()
            .find(|(_, r)| r.count > 0 && (!theft || r.value.unwrap_or_default() > 0))
            .unwrap();
        let item = row.item;
        let before = counts(&mut g, source, item).unwrap();
        menu.apply(&mut g.world, Command::Hover(Side::Container, idx));
        menu.apply(&mut g.world, Command::Select(Side::Container, idx));
        if menu.quantity.is_some() {
            menu.apply(&mut g.world, Command::Amount(1));
            menu.apply(&mut g.world, Command::AmountOk);
        }
        let after = counts(&mut g, source, item).unwrap();
        assert_eq!(after, (before.0 + 1, before.1 - 1));
        if theft {
            let guard = g
                .loaded_cells
                .iter()
                .flat_map(|c| refs.by_cell.get(c).into_iter().flatten())
                .copied()
                .find(|&id| crime::is_guard_actor(&g, id))
                .expect("market guard");
            let value = forms.item(item).unwrap().value.unwrap();
            crime::record_stolen_item(&mut g, item, 1);
            crime::evaluate_theft_crime(
                &mut g,
                CrimeKind::Theft,
                FormId::PLAYER_REF,
                value,
                None,
                &[guard],
            );
            assert!(g.oblivion_scripts.crime_gold > 0);
            assert!(matches!(
                crime::resolve_arrest(&mut g, guard, ArrestChoice::GoToJail, 0, &[], 0xA1E5_7001),
                ArrestOutcome::WentToJail { .. }
            ));
            assert_eq!(g.oblivion_scripts.crime_gold, 0);
        }
    }
    assert!(forms.by_edid("WeapIronLongsword").is_some());
    assert!(forms.by_edid("CreatureRat").is_some());
}
