//! Probe-only observations. A missing source stays missing. Zero is a measured
//! value, not a substitute for an unavailable counter.
use super::*;
use crate::oblivion_magic::OblivionMagicRuntime;
use crate::oblivion_menu::{
    live_submenus::{ActiveOblivionSubmenu as Modal, OblivionSubmenuOverlay},
    OblivionMenuState,
};
use nvf_play::{player::Player, script::ScriptState, sim::SimState};

#[derive(Default)]
pub(super) struct Sample {
    quests: BTreeMap<FormId, (bool, i32)>,
    tomes: std::collections::BTreeSet<FormId>,
    pub(super) spells: Vec<FormId>,
    gate: Option<FormId>,
    render: Option<(u64, u64, u64)>,
    created: Option<i64>,
    reverb: Option<u32>,
    air: Option<f32>,
    disposition: Option<i32>,
    hp: Option<f64>,
    mp: Option<f64>,
    hours: Option<f64>,
    gold: Option<i32>,
    counts: BTreeMap<[u8; 4], i32>,
    total: Option<i32>,
    level: Option<i64>,
    skills: Option<[u8; 21]>,
    attributes: Option<[u8; 8]>,
    bow: Option<(u64, u64)>,
    charges: BTreeMap<(FormId, u32), f32>,
    selected: Option<(FormId, u32)>,
    conditions: BTreeMap<FormId, Vec<f32>>,
    pub(super) feet: Option<[f32; 3]>,
}

impl Sample {
    pub(super) fn read(world: &mut World) -> Self {
        let mut s = Self {
            feet: world.get_resource::<Player>().map(|p| p.feet),
            ..default()
        };
        s.render = world
            .get_resource::<crate::magic_render::OblivionMagicRenderStats>()
            .map(|v| (v.efsh_applied, v.impact_material_updates, v.summons_spawned));
        s.air = world
            .get_resource::<nvf_play::drowning::PlayerBreath>()
            .map(|b| b.share());
        if let Some(Modal::Persuasion(p)) = modal(world) {
            s.disposition = Some(i32::from(p.wheel.disposition));
        }
        if let Some(sim) = world.get_resource::<SimState>() {
            s.created = Some(sim.world.non_actor_created().count() as i64);
            s.reverb = world
                .get_resource::<nvf_play::reverb::RoomReverb>()
                .map(|r| r.changes);
            s.hours = sim
                .world
                .calendar()
                .ok()
                .map(|c| f64::from(c.days_passed) * 24.);
            if let Some(inv) = sim
                .world
                .peek(FormId::PLAYER_REF)
                .and_then(|r| r.inventory.as_ref())
            {
                s.gold = Some(inv.count(FormId(15)));
                let mut total = 0;
                for (id, ex, count) in inv.groups().filter(|(_, _, c)| *c > 0) {
                    if id != FormId(15) {
                        total += count;
                    }
                    if world
                        .get_resource::<OblivionMagicRuntime>()
                        .is_some_and(|m| m.custom_potions.contains_key(&id))
                    {
                        *s.counts.entry(*b"ALCH").or_default() += count;
                    } else if let Some(sig) = sim.forms.sig(id) {
                        *s.counts.entry(sig).or_default() += count;
                    }
                    if let Some(c) = ex.condition {
                        s.conditions.entry(id).or_default().push(c);
                    }
                }
                s.total = Some(total);
            }
        }
        if let Some(rt) = world
            .get_resource::<ScriptState>()
            .and_then(|v| v.rt.as_ref())
        {
            s.quests = rt
                .game
                .quests
                .iter()
                .map(|(id, q)| (*id, (q.running, q.stage())))
                .collect();
            s.tomes
                .clone_from(&rt.game.oblivion_world.dlc.spell_tomes.used_tomes);
            s.gate = rt.game.oblivion_world.gates.active_gate_ref;
            if let Some(o) = &rt.game.player.oblivion {
                s.spells.clone_from(&o.known_spells);
                s.level = Some(i64::from(o.level));
                s.skills = Some(o.skills);
                s.attributes = Some(o.attributes);
            }
        }
        if let Some(stats) =
            world.get_resource::<crate::oblivion_actor_fire::OblivionActorFireStats>()
        {
            s.bow = Some((stats.launched, stats.npc_hits_player));
        }
        if let Some(rt) = world.get_resource::<OblivionMagicRuntime>() {
            s.charges.clone_from(&rt.item_instance_charges);
        }
        if let Some(Modal::Recharge(r)) = modal(world) {
            s.selected = r.selected_key.map(|k| (k.form_id, k.instance_key));
        }
        if let Some((hp, mp)) = interactions::live(world, |g| {
            use fnv_game::{actor_values as av, functions::actor_value};
            (
                actor_value(g, FormId::PLAYER_REF, av::HEALTH).ok(),
                g.player.oblivion.as_ref().map(|o| f64::from(o.magicka)),
            )
        }) {
            s.hp = hp;
            s.mp = mp;
        }
        s
    }
    pub(super) fn deltas(&self, now: &Self, id: &str, out: &mut Map<String, Value>) {
        macro_rules! delta {
            ($key:expr,$field:ident) => {
                if let Some((a, b)) = self.$field.zip(now.$field) {
                    out.insert($key.into(), json!(b - a));
                }
            };
        }
        let mut count = |key: &str, sig: &[u8; 4]| {
            if self.total.is_some() && now.total.is_some() {
                let get = |s: &Self| s.counts.get(sig).copied().unwrap_or_default();
                out.insert(key.into(), json!(get(now) - get(self)));
            }
        };
        match id {
            "take_all" => {
                delta!("player_delta", total);
            }
            "audio" => {
                if let Some((a, b)) = self.reverb.zip(now.reverb) {
                    out.insert("reverb_changed".into(), json!(b > a));
                }
            }
            "breath" => {
                delta!("air_delta", air);
            }
            "alchemy" => {
                count("ingredients_delta", b"INGR");
                count("potions_delta", b"ALCH");
            }
            "enchant" => count("gem_delta", b"SLGM"),
            "sigil" => count("sigils_delta", b"SGST"),
            "release" => count("arrows_delta", b"AMMO"),
            "buy" | "sell" | "bribe" | "train" | "spellmake" | "drop" => {
                delta!("gold_delta", gold);
                delta!("disposition_delta", disposition);
                delta!("inventory_delta", total);
                delta!("world_delta", created);
                if id == "spellmake" {
                    out.insert(
                        "learned".into(),
                        json!(now.spells.iter().any(|k| !self.spells.contains(k))),
                    );
                }
                if let Some((a, b)) = self.skills.zip(now.skills) {
                    out.insert(
                        "skill_delta".into(),
                        json!(a
                            .iter()
                            .zip(b)
                            .map(|(x, y)| i32::from(y) - i32::from(*x))
                            .sum::<i32>()),
                    );
                }
            }
            "level" => {
                delta!("level_delta", level);
                if let Some((a, b)) = self.attributes.zip(now.attributes) {
                    out.insert(
                        "attributes".into(),
                        json!(a.iter().zip(b).filter(|(x, y)| **x < *y).count()),
                    );
                }
            }
            "wait" | "sleep" | "travel" => {
                if let Some((a, b)) = self.hours.zip(now.hours) {
                    out.insert(
                        if id == "travel" {
                            "time_delta"
                        } else {
                            "hours"
                        }
                        .into(),
                        json!(((b - a) * 1000.).round() / 1000.),
                    );
                }
            }
            "npc_bow" => {
                delta!("hp_delta", hp);
                if let Some(((a, b), (c, d))) = self.bow.zip(now.bow) {
                    out.insert("npc_fire".into(), json!(c.saturating_sub(a)));
                    out.insert("incoming".into(), json!(d.saturating_sub(b)));
                }
            }
            "recharge" => {
                if let Some(k) = self.selected {
                    if let Some((a, b)) = self.charges.get(&k).zip(now.charges.get(&k)) {
                        out.insert("selected_delta".into(), json!(b - a));
                        if self.charges.len() > 1 && self.charges.keys().eq(now.charges.keys()) {
                            let other = self
                                .charges
                                .iter()
                                .filter(|(key, _)| **key != k)
                                .map(|(key, v)| (now.charges[key] - v).abs())
                                .sum::<f32>();
                            out.insert("other_delta".into(), json!(other));
                        }
                    }
                }
            }
            "repair" | "repair_expert" | "repair_enchanted" => {
                let mut changes = self.conditions.iter().filter_map(|(key, a)| {
                    let b = now.conditions.get(key)?;
                    (a.len() == 1 && b.len() == 1 && a != b).then(|| (a[0], b[0]))
                });
                if let Some((a, b)) = changes.next().filter(|_| changes.next().is_none()) {
                    out.insert("condition_before".into(), json!(a));
                    out.insert("condition_after".into(), json!(b));
                    out.insert("condition_delta".into(), json!(b - a));
                }
            }
            name if name.starts_with("cast_") => {
                delta!("magicka_delta", mp);
                if let Some(((a, b, c), (x, y, z))) = self.render.zip(now.render) {
                    out.insert("shader_requests".into(), json!(x.saturating_sub(a)));
                    out.insert("shader_draws".into(), json!(y.saturating_sub(b)));
                    out.insert("summons".into(), json!(z.saturating_sub(c)));
                }
            }
            _ => {}
        }
    }
}

fn modal(world: &World) -> Option<&Modal> {
    world
        .get_resource::<OblivionSubmenuOverlay>()?
        .active
        .as_ref()
}

pub(super) fn place(world: &World) -> Option<String> {
    let l = world.get_resource::<nvf_play::Location>()?;
    let index = &world.get_resource::<nvf_play::PlayWorld>()?.0.index;
    if let Some(id) = l.interior {
        let c = index.cells.get(&id)?;
        return c.edid.clone().or_else(|| c.name.clone());
    }
    let ws = index.worldspaces.get(&l.world)?;
    let [x, y, _] = world.get_resource::<Player>()?.feet;
    let side = nvf_play::pipboy::data::model::CELL;
    let cell = ws
        .grid
        .get(&((x / side).floor() as i32, (y / side).floor() as i32))
        .and_then(|id| index.cells.get(id));
    cell.and_then(|c| c.name.clone().or_else(|| c.edid.clone()))
        .or_else(|| ws.edid.clone())
}

pub(super) fn observe(world: &mut World, id: &str, out: &mut Map<String, Value>) {
    macro_rules! put {
        ($key:expr,$val:expr) => {{
            out.insert($key.into(), json!($val));
        }};
    }
    if let Some(place) = place(world) {
        put!("place", place);
    }
    if let Some(c) = world
        .get_resource::<nvf_play::phys::PhysState>()
        .and_then(|p| p.player.as_ref())
    {
        put!("grounded", c.grounded);
        put!("swimming", c.swimming);
    }
    if let Some(c) = world.get_resource::<nvf_play::player::Controls>() {
        put!("sneaking", c.sneaking);
    }
    if id == "goodsprings" {
        return;
    }
    if let Some(b) = world.get_resource::<nvf_play::drowning::PlayerBreath>() {
        put!("submerged", b.under());
    }
    if let Some(hud) = world.get_resource::<crate::oblivion_hud::OblivionHudState>() {
        if let Some(s) = hud.sneak {
            let hidden = matches!(s, nvf_play::hud::Sneak::Hidden);
            put!("detected", !hidden);
            if hud.shown {
                put!("eye", if hidden { "closed" } else { "open" });
            }
        }
        if let Some(a) = hud.activator.as_ref().filter(|_| hud.shown) {
            put!("label_chars", a.name.chars().count());
        }
    }
    if let Some(c) = world
        .get_resource::<crate::oblivion_combat::OblivionCombatState>()
        .filter(|_| matches!(id, "draw" | "sword" | "release"))
    {
        use fnv_combat::oblivion::{
            bow_draw_tension, OblivionWeaponKind as Kind, BOW_FULL_DRAW_SECS,
        };
        put!("bow", c.active_weapon_kind() == Kind::Bow);
        put!(
            "sword",
            matches!(c.active_weapon_kind(), Kind::Blade1H | Kind::Blade2H)
        );
        put!("shield", c.shield.is_some());
        if let Some(secs) = c.bow_draw_secs {
            put!("tension", bow_draw_tension(secs, BOW_FULL_DRAW_SECS));
        }
        if let Some(ctrl) = world.get_resource::<nvf_play::control::PlayerControl>() {
            put!(
                "pov",
                if ctrl.pov == nvf_play::control::Pov::First {
                    1
                } else {
                    3
                }
            );
        }
    }
    if id == "mq01_valen" {
        if let Some(g) = world
            .get_resource::<ScriptState>()
            .and_then(|s| s.rt.as_ref())
            .map(|rt| &rt.game)
        {
            if let Some(line) = g.speech.iter().find(|v| v.speaker == FormId(0x1fc43)) {
                put!("speaker", format!("{:08X}", line.speaker.0));
                if let Some(info) = g.data.infos.get(&line.info) {
                    put!("line_chars", info.response_chars.iter().sum::<usize>());
                }
            }
        }
    }
    if id == "mq01_uriel" {
        if let Some(ai) = world.get_resource::<crate::ai::OblivionAiSystemState>() {
            let in_cell = |key| {
                ai.npcs
                    .get(&FormId(key))
                    .filter(|n| !n.is_dead && n.cell_id == ai.player_cell_id)
            };
            put!(
                "blades",
                [0x32a15, 0x32a16, 0x32a17]
                    .iter()
                    .filter(|key| in_cell(**key).is_some())
                    .count()
            );
            if let Some(u) = in_cell(0x32a18) {
                put!("actor", format!("{:08X}", u.form_id.0));
                put!(
                    "arrival",
                    u.reported_goal_met_pkg.is_some()
                        && u.reported_goal_met_pkg == u.authoritative_package_id
                );
            }
        }
    }
    if race_open(world) {
        put!("screen", "RaceMenu");
    }
    if let Some(rt) = world
        .get_resource::<ScriptState>()
        .and_then(|s| s.rt.as_ref())
    {
        if id.starts_with("mq01_")
            && rt
                .game
                .quests
                .contains_key(&fnv_game::oblivion_chargen::QUEST_MQ01)
        {
            put!("quest", "MQ01");
        }
        if let Some(d) = &rt.game.dialogue {
            put!("topics", d.choices.len());
            put!("speaker", format!("{:08X}", d.actor.0));
            if let Some(line) = d
                .line
                .as_ref()
                .and_then(|l| rt.game.data.infos.get(&l.info))
            {
                put!("greeting_chars", line.response_chars.iter().sum::<usize>());
            }
        }
    }
    if let Some(t) = world
        .get_resource::<nvf_play::activate::Target>()
        .and_then(|t| t.0.as_ref())
    {
        put!("target", format!("{:08X}", t.form_id));

        if let Some(sim) = world.get_resource::<SimState>() {
            if let Some(sig) = sim
                .refs
                .get(FormId(t.form_id))
                .and_then(|r| sim.forms.sig(r.base))
            {
                put!("signature", String::from_utf8_lossy(&sig));
            }
        }
    }
    if let Some(m) = world.get_resource::<nvf_play::menu::ActiveMenu>() {
        use nvf_play::menu::model::{Mode, Side};
        if let Some(menu) = &m.0 {
            match menu.mode {
                Mode::Inventory => {
                    if world
                        .get_resource::<OblivionMenuState>()
                        .is_some_and(|s| s.tab == crate::oblivion_menu::OblivionTab::Inventory)
                    {
                        put!("screen", "inventory");
                        put!("rows", menu.list(Side::Player).rows.len());
                    }
                }
                Mode::Container(r) => {
                    put!("screen", "container");
                    put!("target", format!("{:08X}", r.0));
                    put!("remaining", menu.list(Side::Container).rows.len());
                }
                Mode::Barter(_) => put!("screen", "barter"),
            }
        }
        if id == "exit" {
            put!("closed", m.0.is_none());
        }
    }
    match modal(world) {
        Some(Modal::Persuasion(p)) => {
            put!("wedges", p.used_this_round.len());
            put!("action_disposition_delta", p.action_disposition_delta);
        }
        Some(Modal::Spellmaking(a)) => {
            put!("index", a.known_scroll);
            put!("selected", a.selected_known);
        }
        Some(Modal::Scroll(b)) | Some(Modal::Book(b)) => {
            put!(
                "text_chars",
                b.pages.iter().map(|p| p.chars().count()).sum::<usize>()
            );
        }
        Some(Modal::Alchemy(a)) => {
            put!("index", a.ing_scroll);
            put!("selected", a.selected_ing);
        }
        _ => {}
    }
    if let Some(g) = world
        .get_resource::<nvf_play::grab::GrabState>()
        .filter(|_| id == "grab")
    {
        put!("held", g.held.is_some());
        if let Some(h) = &g.held {
            put!("distance", h.distance);
        }
    }
    if let Some(l) = world
        .get_resource::<nvf_play::lockpick::LockpickScreen>()
        .and_then(|l| l.0.as_ref())
    {
        put!("practice", l.practice);
        if let Some(t) = &l.oblivion {
            put!(
                "pinned",
                t.session.tumblers_set.iter().filter(|x| **x).count()
            );
        }
        if let Some(sim) = world.get_resource::<SimState>() {
            if let Some(lock) = sim.world.peek(l.reference).and_then(|r| r.lock.as_ref()) {
                put!("unlocked", !lock.locked);
            }
        }
    }
    if let Some(inv) = world
        .get_resource::<SimState>()
        .and_then(|s| s.world.peek(FormId::PLAYER_REF))
        .and_then(|p| p.inventory.as_ref())
    {
        put!(
            "hammer_present",
            inv.count(fnv_game::oblivion_chargen::MISC_REPAIR_HAMMER) > 0
        );
    }
    if let Some(wheel) = world
        .get_resource::<crate::oblivion_menu::hotkey_wheel::HotkeyWheelState>()
        .filter(|_| id.starts_with("hotkey"))
    {
        put!("slot", wheel.selected_slot + 1);
        put!("bound", wheel.selected_entry().is_some());
    }
    if matches!(id, "journal" | "local" | "world") {
        let snap = crate::oblivion_menu::journal_map::read_snapshot(
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            world
                .get_resource::<OblivionMenuState>()
                .and_then(|m| m.active_quest),
        );
        put!("active", snap.quests.iter().any(|q| q.is_active));
        if let Some(q) = snap.quests.iter().find(|q| q.is_active) {
            put!("objective_chars", q.log_text.chars().count());
        }
        put!("markers", snap.markers.len());
    }
}

#[test]
fn expense_and_projectile_receipts_use_differences() {
    let before = Sample {
        gold: Some(15),
        total: Some(4),
        bow: Some((9, 5)),
        hp: Some(80.),
        ..default()
    };
    let after = Sample {
        gold: Some(10),
        total: Some(6),
        bow: Some((10, 5)),
        hp: Some(80.),
        ..default()
    };
    let mut out = Map::new();
    before.deltas(&after, "buy", &mut out);
    assert_eq!(out["gold_delta"], -5);
    assert_eq!(out["inventory_delta"], 2);
    before.deltas(&after, "npc_bow", &mut out);
    assert_eq!(out["incoming"], 0);
    assert_eq!(out["npc_fire"], 1);
    assert_eq!(out["hp_delta"], 0.);
}

pub(super) fn saved(world: &World, prefix: &str) -> bool {
    world
        .get_resource::<nvf_play::save::SaveLog>()
        .is_some_and(|log| {
            log.0.iter().any(|s| {
                s.strip_prefix(prefix).is_some_and(|path| {
                    Path::new(path)
                        .file_name()
                        .is_some_and(|f| f == "t141.nvfsave")
                })
            })
        })
}

pub(super) fn movement(
    r: Option<Res<ProbeRunner>>,
    intent: Option<ResMut<nvf_play::player::MoveIntent>>,
) {
    let (Some(r), Some(mut intent)) = (r, intent) else {
        return;
    };
    if r.stage != StepStage::Drive {
        return;
    }
    match r.request.steps[r.cursor].id.as_str() {
        "opened" | "door_collision" if (70..105).contains(&r.ticks) => {
            intent.forward = 1.;
            intent.walk = false;
        }
        "goodsprings" | "walk" | "stairs" | "run" | "swim" | "audio" => {
            intent.forward = 1.;
            intent.walk = r.request.steps[r.cursor].id != "run";
        }
        "jump" => intent.jump = r.ticks == 0,
        _ => {}
    }
}

pub(super) fn aim_nearest_activatable(world: &mut World) {
    if world
        .get_resource::<nvf_play::activate::Target>()
        .is_some_and(|t| t.0.is_some())
    {
        return;
    }
    let Some((eye, feet)) = world
        .get_resource::<Player>()
        .map(|p| (Vec3::from(p.eye()), Vec3::from(p.feet)))
    else {
        return;
    };
    let Some(sim) = world.get_resource::<SimState>() else {
        return;
    };
    let best = world
        .get_resource::<nvf_play::Location>()
        .and_then(|loc| {
            let cell = loc.interior.map(FormId).or_else(|| {
                let side = nvf_play::pipboy::data::model::CELL;
                world
                    .get_resource::<nvf_play::PlayWorld>()?
                    .0
                    .index
                    .worldspaces
                    .get(&loc.world)?
                    .grid
                    .get(&((feet.x / side).floor() as i32, (feet.y / side).floor() as i32))
                    .copied()
                    .map(FormId)
            })?;
            sim.refs
                .by_cell
                .get(&cell)
                .into_iter()
                .flatten()
                .filter_map(|&id| {
                    if id == FormId::PLAYER_REF || !nvf_play::activate::drawn(sim, None, id.0) {
                        return None;
                    }
                    let r = sim.refs.get(id)?;
                    let sig = sim.forms.sig(r.base)?;
                    if !matches!(&sig, b"DOOR" | b"CONT" | b"MISC" | b"ACTI" | b"NPC_" | b"NOTE") {
                        return None;
                    }
                    let pos = Vec3::from(r.pos);
                    let dist = pos.distance(eye);
                    (dist > 8.0 && dist <= 220.0).then_some((dist, pos))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, pos)| pos)
        });
    if let (Some(pos), Some(mut player)) = (best, world.get_resource_mut::<Player>()) {
        let (h, p) = nvf_play::dialogue_look::aim(player.eye(), [pos.x, pos.y, pos.z + 32.0]);
        player.heading = h;
        player.pitch = p;
    }
}

pub(super) fn activate(world: &mut World) -> bool {
    use fnv_sim::world::Outcome;
    use nvf_play::script::{activate_by_hand, ByHand};
    let Some(id) = world
        .get_resource::<nvf_play::activate::Target>()
        .and_then(|t| t.0.as_ref())
        .map(|t| t.form_id)
    else {
        return false;
    };
    if !world.contains_resource::<ScriptState>() {
        return false;
    }
    world.resource_scope(|world, mut script: Mut<ScriptState>| {
        let Some(mut sim) = world.get_resource_mut::<SimState>() else {
            return false;
        };
        match activate_by_hand(Some(&mut script), &mut sim, id) {
            Ok(ByHand::Default(a)) => !matches!(
                a.outcome,
                Outcome::Disabled | Outcome::Locked { .. } | Outcome::NoDefault { .. }
            ),
            Ok(ByHand::Refused) | Err(_) => false,
            Ok(_) => true,
        }
    })
}

pub(super) fn quest_events(
    world: &World,
    id: &str,
    initial: &Sample,
    now: &Sample,
    gate: &mut Option<FormId>,
    out: &mut Map<String, Value>,
) {
    use fnv_game::oblivion_dlc::*;
    let Some(rt) = world
        .get_resource::<ScriptState>()
        .and_then(|s| s.rt.as_ref())
    else {
        return;
    };
    let game = &rt.game;
    let gates = &game.oblivion_world.gates;
    if id == "gate" {
        *gate = now.gate;
        let plane = world
            .get_resource::<nvf_play::Location>()
            .is_some_and(|l| gates.active_world == Some(FormId(l.world)));
        out.insert("plane".into(), json!(plane));
        out.insert(
            "entered".into(),
            json!(plane && now.gate.is_some() && initial.gate != now.gate),
        );
    }
    if id == "return" {
        if let Some(loc) = world.get_resource::<nvf_play::Location>() {
            if let Some(ws) = world
                .get_resource::<nvf_play::PlayWorld>()
                .and_then(|p| p.0.index.worldspaces.get(&loc.world))
            {
                out.insert("world".into(), json!(ws.edid));
            }
        }
        out.insert(
            "gate_closed".into(),
            json!(gate.is_some_and(|key| gates.closed_gates.contains(&key))),
        );
    }
    let Some(stem) = id.strip_prefix("dlc_") else {
        return;
    };
    let Some(i) = dlc_mod_index(game.data, &format!("{stem}.esp")) else {
        return;
    };
    let plugin = &game.data.load_order[usize::from(i)];
    out.insert("plugin".into(), json!(plugin));
    if plugin.eq_ignore_ascii_case(PLUGIN_SPELL_TOMES) {
        let used = now.tomes.difference(&initial.tomes).next().is_some();
        out.insert("event_observed".into(), json!(used));
        out.insert(
            "tome_learned".into(),
            json!(used && now.spells.iter().any(|s| !initial.spells.contains(s))),
        );
        return;
    }
    let quest = if plugin.eq_ignore_ascii_case("DLCShiveringIsles.esp") {
        Some(QUST_SE01_DOOR)
    } else {
        [
            QUST_ND_PILGRIM,
            QUST_BATTLEHORN,
            QUST_FROSTCRAG,
            QUST_HORSE_ARMOR,
            QUST_MEHRUNES_RAZOR,
            QUST_ORRERY,
            QUST_THIEVES_DEN,
            QUST_VILE_LAIR,
        ]
        .into_iter()
        .find(|q| q.plugin.eq_ignore_ascii_case(plugin))
        .and_then(|q| q.resolve_in(game.data))
    };
    if let Some(key) = quest {
        let active = now.quests.get(&key);
        out.insert("quest_active".into(), json!(active.is_some_and(|v| v.0)));
        out.insert(
            "event_observed".into(),
            json!(active.is_some() && active != initial.quests.get(&key)),
        );
    }
}

#[test]
fn saving_and_loading_require_distinct_confirmations() {
    let mut world = World::new();
    assert!(!saved(&world, "Saved "));
    world.insert_resource(nvf_play::save::SaveLog(vec![
        "Saved another.nvfsave".into(),
        "Loaded t141.nvfsave".into(),
    ]));
    assert!(saved(&world, "Loaded "));
    assert!(!saved(&world, "Saved "));
    world
        .resource_mut::<nvf_play::save::SaveLog>()
        .0
        .push("Saved t141.nvfsave".into());
    assert!(saved(&world, "Saved "));
}

#[test]
fn recharge_tracks_same_base_different_instances() {
    let first = (FormId(7), 1);
    let second = (FormId(7), 2);
    let a = Sample {
        selected: Some(second),
        charges: BTreeMap::from([(first, 4.), (second, 1.)]),
        ..default()
    };
    let b = Sample {
        charges: BTreeMap::from([(first, 4.), (second, 6.)]),
        ..default()
    };
    let mut out = Map::new();
    a.deltas(&b, "recharge", &mut out);
    assert_eq!(out["selected_delta"], 5.);
    assert_eq!(out["other_delta"], 0.);
    out.clear();
    a.deltas(&Sample::default(), "recharge", &mut out);
    assert!(out.is_empty());
}

#[test]
fn movement_does_not_claim_activation_with_no_target() {
    let mut world = World::new();
    world.insert_resource(nvf_play::activate::Target(None));
    assert!(!activate(&mut world));
}
