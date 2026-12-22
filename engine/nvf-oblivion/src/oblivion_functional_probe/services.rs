//! Test-only menu fixtures. Send clicks to existing laid-out buttons and
//! measure results separately, including rejected or unavailable actions.
use super::*;
use crate::oblivion_menu::live_submenus::{
    OblivionSubmenuOverlay, OpenOblivionSubmenu as Open, SubmenuAction as Act,
};
use bevy::picking::{
    backend::HitData,
    events::Pointer,
    pointer::{Location, PointerButton, PointerId},
};

pub(super) fn supported(id: &str) -> bool {
    matches!(
        id,
        "persuade"
            | "bribe"
            | "buy"
            | "sell"
            | "train"
            | "recharge"
            | "repair"
            | "repair_enchanted"
            | "repair_expert"
            | "ingredient_scroll"
            | "effect_scroll"
            | "alchemy"
            | "spellmake"
            | "enchant"
    )
}

pub(super) fn open(world: &mut World, id: &str) {
    if !supported(id) {
        return;
    }
    let request = match id {
        "alchemy" | "ingredient_scroll" => Open::Alchemy {
            mortar_tier: "Apprentice".into(),
        },
        "effect_scroll" | "spellmake" => Open::Spellmaking,
        "enchant" => Open::Enchanting { sigil_stone: None },
        "repair" | "repair_enchanted" | "repair_expert" => Open::Repair {
            actor: None,
            name: "Repair".into(),
        },
        _ => {
            let Some(rt) = world
                .get_resource::<nvf_play::script::ScriptState>()
                .and_then(|s| s.rt.as_ref())
            else {
                return;
            };
            // Same installed merchant fixture as the desktop UI aid.
            let actor = rt.game.dialogue_actor().unwrap_or(FormId(0x2a7e2));
            let Some(sim) = world.get_resource::<nvf_play::sim::SimState>() else {
                return;
            };
            let Some(name) = sim
                .ref_name(Some(&rt.game), actor.0)
                .map(|s| s.into_owned())
            else {
                return;
            };
            match id {
                "persuade" | "bribe" => Open::Persuasion { actor, name },
                "buy" | "sell" => Open::Barter { actor, name },
                "train" => Open::Training { actor, name },
                "recharge" => Open::Recharge {
                    actor: Some(actor),
                    soul_gem: None,
                    name,
                },
                _ => return,
            }
        }
    };
    world.write_message(request);
}

fn wanted(id: &str, tick: u16, a: &Act) -> bool {
    match (id, tick, a) {
        ("persuade", 1, Act::PersuadeStart)
        | ("bribe", 1, Act::PersuadeBribe)
        | ("buy", 1, Act::BarterTab(true))
        | ("sell", 1, Act::BarterTab(false))
        | ("buy" | "sell", 4, Act::BarterSelect(0))
        | ("buy" | "sell", 7, Act::BarterTransact)
        | ("train", 1, Act::TrainNow)
        | ("recharge", 1, Act::RechargeSelect(1))
        | ("recharge", 5, Act::RechargeApply)
        | ("repair" | "repair_enchanted" | "repair_expert", 1, Act::RepairAll)
        | ("alchemy", 7, Act::AlchemyCreate)
        | ("spellmake" | "enchant", 7, Act::AltarCreate) => true,
        ("persuade", 4 | 7 | 10 | 13, Act::PersuadeWedge(w)) => *w as u16 == (tick - 4) / 3,
        ("ingredient_scroll" | "effect_scroll", 1, Act::ScrollList { delta, .. }) => *delta > 0,
        ("alchemy", 1 | 4, Act::AlchemyToggleIngredient(..)) => true,
        _ => false,
    }
}

pub(super) fn click(world: &mut World, id: &str, tick: u16) {
    if !supported(id) {
        return;
    }
    let mut q = world.query::<(
        Entity,
        &Act,
        &ComputedNode,
        &UiGlobalTransform,
        &ComputedUiTargetCamera,
        &InheritedVisibility,
    )>();
    let mut nodes = q
        .iter(world)
        .filter(|(_, a, n, _, _, v)| v.get() && n.size().min_element() > 0. && wanted(id, tick, a))
        .collect::<Vec<_>>();
    nodes.sort_by(|a, b| a.3.translation.y.total_cmp(&b.3.translation.y));
    let Some(&(entity, _, _, t, c, _)) = nodes.get(usize::from(id == "alchemy" && tick == 4))
    else {
        return;
    };
    let Some(camera) = c.get() else { return };
    let position = t.translation;
    let primary = world
        .query_filtered::<Entity, With<bevy::window::PrimaryWindow>>()
        .iter(world)
        .next();
    let Some(target) = world
        .get::<bevy::camera::RenderTarget>(camera)
        .and_then(|t| t.normalize(primary))
    else {
        return;
    };
    world.trigger(PointerClick {
        entity,
        pointer: Pointer::new(PointerId::Mouse, Location { target, position }),
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0., None, None),
        duration: std::time::Duration::ZERO,
        count: 1,
    });
}
pub(super) fn close(world: &mut World) {
    if let Some(mut overlay) = world.get_resource_mut::<OblivionSubmenuOverlay>() {
        overlay.parent = None;
        overlay.close();
    }
}

use crate::oblivion_menu::{
    live_submenus::{collect_apparatus_loadout, ActiveOblivionSubmenu as Modal},
    OblivionMenuCache, OblivionMenuState, OblivionTab,
};
use nvf_play::menu::{
    model::{Command, Mode, Side},
    ActiveMenu, MenuInput,
};
use nvf_play::sim::SimState;

pub(super) fn tab(world: &mut World, id: &str) {
    use crate::oblivion_menu::journal_map::{set_journal_sub_tab, JournalSubTab};
    let Some(mut menu) = world.get_resource_mut::<OblivionMenuState>() else {
        return;
    };
    let tab = match id {
        key if key.starts_with("hotkey") => OblivionTab::Magic,
        "journal" | "local" | "world" => {
            set_journal_sub_tab(match id {
                "local" => JournalSubTab::LocalMap,
                "world" => JournalSubTab::WorldMap,
                _ => JournalSubTab::ActiveQuest,
            });
            OblivionTab::JournalMap
        }
        _ => OblivionTab::Inventory,
    };
    menu.pending_tab = Some(tab);
    menu.set_tab(tab);
}

type Effects = Vec<([u8; 4], u32, u32)>;
#[derive(Default)]
pub(super) struct Items {
    chosen: Option<FormId>,
    preview: Option<Effects>,
    potions: Vec<FormId>,
    container: Option<FormId>,
}
impl Items {
    pub(super) fn tick(&mut self, world: &mut World, id: &str, tick: u16) {
        if id == "alchemy" && tick == 7 {
            self.preview = preview(world);
            if let Some(m) = world.get_resource::<crate::oblivion_magic::OblivionMagicRuntime>() {
                self.potions = m.custom_potions.keys().copied().collect();
            }
        }
        if tick == 1 && id == "drop" {
            self.chosen = None;
        }
        if tick != 1 {
            return;
        }
        let Some(menu) = world
            .get_resource::<ActiveMenu>()
            .and_then(|m| m.0.as_ref())
        else {
            return;
        };
        match (id, menu.mode) {
            ("take_all", Mode::Container(key)) => {
                self.container = Some(key);
                world.write_message(MenuInput(Command::TakeAll));
            }
            ("exit", Mode::Container(_)) => {
                world.write_message(MenuInput(Command::Close));
            }
            ("weapon" | "armor" | "drop", Mode::Inventory) => {
                use fnv_sim::forms::ItemKind;
                let kind = match id {
                    "weapon" => ItemKind::Weapon,
                    "armor" => ItemKind::Armor,
                    _ => ItemKind::Misc,
                };
                let Some((index, row)) = menu
                    .list(Side::Player)
                    .rows
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r.kind == Some(kind) && !r.equipped)
                else {
                    return;
                };
                self.chosen = Some(row.item);
                world.write_message(MenuInput(Command::Hover(Side::Player, index)));
                world.write_message(MenuInput(if id == "drop" {
                    Command::DropSingle
                } else {
                    Command::Select(Side::Player, index)
                }));
            }
            _ => {}
        }
    }

    pub(super) fn report(&self, world: &World, id: &str, out: &mut Map<String, Value>) {
        let Some(sim) = world.get_resource::<SimState>() else {
            return;
        };
        if let Some(container) = self.container {
            if let Some(inv) = sim.world.peek(container).and_then(|r| r.inventory.as_ref()) {
                out.insert(
                    "remaining".into(),
                    json!(inv.groups().filter(|(_, _, c)| *c > 0).count()),
                );
            }
        }
        let Some(inv) = sim
            .world
            .peek(FormId::PLAYER_REF)
            .and_then(|r| r.inventory.as_ref())
        else {
            return;
        };
        if let Some(item) = self.chosen.filter(|_| matches!(id, "weapon" | "armor")) {
            out.insert(
                "equipped".into(),
                json!(inv
                    .groups()
                    .any(|(key, ex, c)| key == item && c > 0 && ex.equipped)),
            );
        }
        if id == "drop" {
            if let Some(dropped) = self.chosen {
                out.insert("shift".into(), json!(true));
                let drawn = sim
                    .world
                    .non_actor_created()
                    .any(|(id, state)| {
                        state.base == dropped
                            && nvf_play::activate::drawn(
                                sim,
                                world.get_resource::<nvf_play::script::ScriptState>(),
                                id.0,
                            )
                    });
                out.insert("drawn".into(), json!(drawn));
            }
        }
        if let (Some(preview), Some(rt)) = (
            &self.preview,
            world.get_resource::<crate::oblivion_magic::OblivionMagicRuntime>(),
        ) {
            if let Some((_, p)) = rt
                .custom_potions
                .iter()
                .find(|(k, _)| !self.potions.contains(k) && inv.count(**k) > 0)
            {
                let actual: Effects = p
                    .effects
                    .iter()
                    .map(|e| (e.effect_sig, e.magnitude, e.duration))
                    .collect();
                out.insert(
                    "effects_equal".into(),
                    json!(!preview.is_empty() && *preview == actual),
                );
            }
        }
    }
}
fn preview(world: &World) -> Option<Effects> {
    let Modal::Alchemy(m) = world
        .get_resource::<OblivionSubmenuOverlay>()?
        .active
        .as_ref()?
    else {
        return None;
    };
    let sim = world.get_resource::<SimState>()?;
    let magic = &world.get_resource::<OblivionMenuCache>()?.magic;
    let actor = world
        .get_resource::<nvf_play::script::ScriptState>()?
        .rt
        .as_ref()?
        .game
        .player
        .oblivion
        .as_ref()?;
    let inputs = m
        .slots
        .iter()
        .flatten()
        .map(|(id, _)| magic.ingredients.get(id))
        .collect::<Option<Vec<_>>>()?;
    let loadout = collect_apparatus_loadout(sim, magic);
    let crafted =
        fnv_game::oblivion_magic::preview_craft_alchemy(actor, &inputs, &loadout, magic).ok()?;
    Some(
        crafted
            .effects
            .iter()
            .map(|e| {
                (
                    e.effect_sig,
                    e.magnitude.round().max(1.) as u32,
                    e.duration.round().max(0.) as u32,
                )
            })
            .collect(),
    )
}
