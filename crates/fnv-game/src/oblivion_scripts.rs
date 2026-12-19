//! Oblivion (TES4) OBScript command and CTDA condition runtime handlers.
//!
//! Strictly gated on `Game::is_oblivion()` (`HeaderFormat::Tes4`) so Fallout: New Vegas
//! and TTW opcodes (`0x1059` `ShowMessage`, `0x10DB` `GetAnimAction`, `0x1075`
//! `GetMajorCrimeCount`, `0x10C0` `GetIgnoreCrime`, CTDA `224` `GetVATSMode`, etc.)
//! are completely unaffected.

use crate::cond::Condition;
use crate::functions::{Args, Ctx};
use crate::game::{Game, MessageBox};
use crate::oblivion_rpg::{OblivionSkill, BASE_SKILL_MAX, CLASS_FLAG_GUARD};
use fnv_script::oblivion as op;
use fnv_script::vm::{ArgValue, Value};
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Oblivion `Gold001` base item FormID (shared with FNV `Caps001`).
pub const GOLD_001: FormId = FormId(0x0000_000F);

/// A message emitted by Oblivion `MessageBox` (`0x1000`), `Message` (`0x1059`),
/// or `EssentialDeathReload` (`0x114D`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OblivionMessage {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<String>,
    pub is_box: bool,
    pub owner: String,
}

/// Runtime state for Oblivion-only OBScript commands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OblivionScriptState {
    pub messages: Vec<OblivionMessage>,
    pub menu_requests: Vec<String>,
    pub fame: i32,
    pub infamy: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub crime_gold: i32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub jailed_count: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub fines_paid: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub stolen_fines_paid: u32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub amount_sold_stolen: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub investment_gold: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub in_se_world: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub closed_gates: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub current_gate_closed_count: u32,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub expelled_factions: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faction_murder: BTreeMap<FormId, i32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faction_attack: BTreeMap<FormId, i32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faction_steal: BTreeMap<FormId, i32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub riding_horse: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ridden_horse: Option<FormId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub actor_copies: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub force_run_actors: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub door_default_open: BTreeMap<FormId, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub active_magic_shaders: BTreeMap<FormId, FormId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_vampire: bool,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub vampire_feed_count: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_quest_items: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_dialog_subtitles: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub no_rumors_actors: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rigid_body_mass_bits: BTreeMap<FormId, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub actor_refraction_bits: BTreeMap<FormId, u32>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub refresh_topic_list_count: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pos_world_targets: BTreeMap<FormId, FormId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub linked_pathpoints_enabled: BTreeMap<FormId, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stolen_items: BTreeMap<FormId, i32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hostile_guards: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub training_sessions_this_level: u8,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub owned_horses: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub completed_daily_packages: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub actor_class_overrides: BTreeMap<FormId, FormId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub known_crimes: BTreeSet<(i32, FormId, FormId)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub diseased_actors: BTreeSet<FormId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub player_in_jail: bool,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub last_bribe_amount: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub last_persuasion_delta: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub service_refusal_reason: i32,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl OblivionScriptState {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
            && self.menu_requests.is_empty()
            && self.fame == 0
            && self.infamy == 0
            && self.crime_gold == 0
            && self.jailed_count == 0
            && self.fines_paid == 0
            && self.stolen_fines_paid == 0
            && self.amount_sold_stolen == 0
            && self.investment_gold == 0
            && !self.in_se_world
            && self.closed_gates.is_empty()
            && self.current_gate_closed_count == 0
            && self.expelled_factions.is_empty()
            && self.faction_murder.is_empty()
            && self.faction_attack.is_empty()
            && self.faction_steal.is_empty()
            && !self.riding_horse
            && self.last_ridden_horse.is_none()
            && self.actor_copies.is_empty()
            && self.force_run_actors.is_empty()
            && self.door_default_open.is_empty()
            && self.active_magic_shaders.is_empty()
            && !self.is_vampire
            && self.vampire_feed_count == 0
            && !self.show_quest_items
            && !self.show_dialog_subtitles
            && self.no_rumors_actors.is_empty()
            && self.rigid_body_mass_bits.is_empty()
            && self.actor_refraction_bits.is_empty()
            && self.refresh_topic_list_count == 0
            && self.pos_world_targets.is_empty()
            && self.linked_pathpoints_enabled.is_empty()
            && self.stolen_items.is_empty()
            && self.hostile_guards.is_empty()
            && self.training_sessions_this_level == 0
            && self.owned_horses.is_empty()
            && self.completed_daily_packages.is_empty()
            && self.actor_class_overrides.is_empty()
            && self.known_crimes.is_empty()
            && self.diseased_actors.is_empty()
            && !self.player_in_jail
            && self.last_bribe_amount == 0
            && self.last_persuasion_delta == 0
            && self.service_refusal_reason == 0
    }

    pub fn rigid_body_mass(&self, reference: FormId) -> Option<f32> {
        self.rigid_body_mass_bits.get(&reference).copied().map(f32::from_bits)
    }

    pub fn actor_refraction(&self, reference: FormId) -> Option<f32> {
        self.actor_refraction_bits.get(&reference).copied().map(f32::from_bits)
    }
}

fn arg_form(args: &[ArgValue], index: usize) -> Option<FormId> {
    match args.get(index) {
        Some(ArgValue::Value(Value::Ref(id))) if *id != 0 => Some(FormId(*id)),
        _ => None,
    }
}

fn arg_i32(args: &[ArgValue], index: usize) -> i32 {
    match args.get(index) {
        Some(ArgValue::Value(v)) => v.num().round() as i32,
        Some(ArgValue::Int32(n)) => *n,
        Some(ArgValue::Enum(c)) => i32::from(*c),
        _ => 0,
    }
}

fn arg_f64(args: &[ArgValue], index: usize) -> f64 {
    match args.get(index) {
        Some(ArgValue::Value(v)) => v.num(),
        Some(ArgValue::Int32(n)) => f64::from(*n),
        Some(ArgValue::Enum(c)) => f64::from(*c),
        _ => 0.0,
    }
}

fn arg_code(args: &[ArgValue], index: usize) -> Option<i32> {
    match args.get(index) {
        Some(ArgValue::Enum(c)) => Some(i32::from(*c)),
        Some(ArgValue::Value(v)) => Some(v.num().round() as i32),
        Some(ArgValue::Int32(n)) => Some(*n),
        _ => None,
    }
}

fn arg_str(args: &[ArgValue], index: usize) -> String {
    match args.get(index) {
        Some(ArgValue::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

fn is_birthsign(g: &Game, form: Option<FormId>) -> f64 {
    let Some(want) = form else { return 0.0 };
    if g.player.oblivion.as_ref().and_then(|o| o.birthsign) == Some(want) {
        1.0
    } else {
        0.0
    }
}

fn is_class(g: &Game, on: Option<FormId>, form: Option<FormId>) -> f64 {
    let Some(want) = form else { return 0.0 };
    let who = on.unwrap_or(FormId::PLAYER_REF);
    if let Some(&override_class) = g.oblivion_scripts.actor_class_overrides.get(&who) {
        return if override_class == want { 1.0 } else { 0.0 };
    }
    if who == FormId::PLAYER_REF && g.player.oblivion.as_ref().and_then(|o| o.class) == Some(want) {
        return 1.0;
    }
    if g.traits_class(who) == Some(want) {
        1.0
    } else {
        0.0
    }
}

fn is_shield_out(g: &Game, on: Option<FormId>) -> f64 {
    const TES4_SHIELD_BIPED_BIT: u32 = 1 << 13;
    let who = on.unwrap_or(FormId::PLAYER_REF);
    let Ok(inv) = g.world.inspect_inventory(who) else {
        return 0.0;
    };
    let equipped = inv.equipped_iter().any(|item| {
        g.world.forms.sig(item).as_ref() == Some(b"ARMO")
            && g.world.forms.item(item).and_then(|d| d.slots).is_some_and(|s| s & TES4_SHIELD_BIPED_BIT != 0)
    });
    if equipped {
        1.0
    } else {
        0.0
    }
}

fn is_diseased(g: &Game, on: Option<FormId>) -> f64 {
    let who = on.unwrap_or(FormId::PLAYER_REF);
    if g.oblivion_scripts.diseased_actors.contains(&who) {
        1.0
    } else {
        0.0
    }
}

fn get_crime_known(g: &Game, crime_type: i32, criminal: Option<FormId>, victim: Option<FormId>) -> f64 {
    let who = criminal.unwrap_or(FormId::PLAYER_REF);
    let found = match victim {
        Some(v) => g.oblivion_scripts.known_crimes.contains(&(crime_type, who, v)),
        None => g.oblivion_scripts.known_crimes.iter().any(|&(t, c, _)| t == crime_type && c == who),
    };
    if found {
        1.0
    } else {
        0.0
    }
}

fn get_crime(g: &Game, criminal: Option<FormId>, crime_type: i32) -> f64 {
    let who = criminal.unwrap_or(FormId::PLAYER_REF);
    if g.oblivion_scripts.known_crimes.iter().any(|&(t, c, _)| c == who && t == crime_type) {
        1.0
    } else {
        0.0
    }
}

fn class_specialization(g: &Game) -> f64 {
    g.player.oblivion.as_ref().map(|o| o.specialization.as_u32() as f64).unwrap_or(0.0)
}

fn is_guard(g: &Game, on: Option<FormId>) -> f64 {
    let Some(actor) = on else { return 0.0 };
    let base = g.world.placed.get(actor).map(|p| p.base).unwrap_or(actor);
    let Some(class_id) = g.data.actors.get(&base).and_then(|d| d.class) else {
        return 0.0;
    };
    let flags = g.data.class_flags.get(&class_id).copied().unwrap_or(0);
    if flags & CLASS_FLAG_GUARD != 0 {
        1.0
    } else {
        0.0
    }
}

fn gold_count(g: &mut Game, on: Option<FormId>) -> i32 {
    let who = on.unwrap_or(FormId::PLAYER_REF);
    g.world.item_count(who, GOLD_001).unwrap_or(0).max(0)
}

fn clothing_value(g: &Game, on: Option<FormId>) -> f64 {
    let who = on.unwrap_or(FormId::PLAYER_REF);
    let Ok(inv) = g.world.inspect_inventory(who) else {
        return 0.0;
    };
    let mut total = 0i64;
    for item in inv.equipped_iter() {
        if matches!(g.world.forms.sig(item).as_ref(), Some(b"CLOT") | Some(b"ARMO")) {
            if let Some(val) = g.world.forms.item(item).and_then(|d| d.value) {
                total = total.saturating_add(i64::from(val));
            }
        }
    }
    total as f64
}

fn is_torch_out(g: &Game, on: Option<FormId>) -> f64 {
    let who = on.unwrap_or(FormId::PLAYER_REF);
    let Ok(inv) = g.world.inspect_inventory(who) else {
        return 0.0;
    };
    let lit = inv.equipped_iter().any(|item| g.world.forms.sig(item).as_ref() == Some(b"LIGH"));
    if lit {
        1.0
    } else {
        0.0
    }
}

fn same_race(g: &Game, on: Option<FormId>, other: Option<FormId>) -> f64 {
    let Some(me) = on else { return 0.0 };
    let target = other.unwrap_or(FormId::PLAYER_REF);
    let (Some(a), Some(b)) = (g.actor_race(me), g.actor_race(target)) else {
        return 0.0;
    };
    if a == b {
        1.0
    } else {
        0.0
    }
}

fn is_riding_horse(g: &Game, on: Option<FormId>) -> f64 {
    if on.is_none() || on == Some(FormId::PLAYER_REF) {
        if g.oblivion_scripts.riding_horse {
            1.0
        } else {
            0.0
        }
    } else {
        0.0
    }
}

fn is_players_last_ridden_horse(g: &Game, on: Option<FormId>) -> f64 {
    match (on, g.oblivion_scripts.last_ridden_horse) {
        (Some(r), Some(last)) if r == last => 1.0,
        _ => 0.0,
    }
}

fn can_pay_crime_gold(g: &mut Game) -> f64 {
    let gold = gold_count(g, Some(FormId::PLAYER_REF));
    if gold >= g.oblivion_scripts.crime_gold {
        1.0
    } else {
        0.0
    }
}

fn faction_murder_of(g: &Game, faction: Option<FormId>) -> f64 {
    let Some(f) = faction else { return 0.0 };
    f64::from(g.oblivion_scripts.faction_murder.get(&f).copied().unwrap_or(0))
}

fn faction_steal_of(g: &Game, faction: Option<FormId>) -> f64 {
    let Some(f) = faction else { return 0.0 };
    f64::from(g.oblivion_scripts.faction_steal.get(&f).copied().unwrap_or(0))
}

fn faction_attack_of(g: &Game, faction: Option<FormId>) -> f64 {
    let Some(f) = faction else { return 0.0 };
    f64::from(g.oblivion_scripts.faction_attack.get(&f).copied().unwrap_or(0))
}

fn pay_fine(g: &mut Game, thief: bool) {
    let owed = g.oblivion_scripts.crime_gold.max(0);
    if owed > 0 {
        let have = gold_count(g, Some(FormId::PLAYER_REF));
        let take = owed.min(have);
        if take > 0 {
            let _ = g.world.remove_item(FormId::PLAYER_REF, GOLD_001, take);
        }
    }
    g.oblivion_scripts.crime_gold = 0;
    if thief {
        g.oblivion_scripts.stolen_fines_paid = g.oblivion_scripts.stolen_fines_paid.saturating_add(1);
    } else {
        g.oblivion_scripts.fines_paid = g.oblivion_scripts.fines_paid.saturating_add(1);
    }
}

/// Evaluates Oblivion-specific `CTDA` / `CTDT` condition indices.
/// Returns `Some(value)` when handled by the Oblivion overlay, `None` to fall through
/// to shared FNV/TES4 condition evaluation.
pub(crate) fn condition_value(g: &mut Game, c: &Condition, on: Option<FormId>, _label: &str) -> Option<f64> {
    if !g.is_oblivion() {
        return None;
    }
    match c.function {
        op::CTDA_GET_DISEASE => Some(is_diseased(g, on)),
        op::CTDA_GET_CLOTHING_VALUE => Some(clothing_value(g, on)),
        op::CTDA_SAME_RACE => Some(same_race(g, on, arg_form(&c.params, 0))),
        op::CTDA_GET_GOLD => Some(f64::from(gold_count(g, on))),
        op::CTDA_IS_TORCH_OUT => Some(is_torch_out(g, on)),
        op::CTDA_IS_SHIELD_OUT => Some(is_shield_out(g, on)),
        op::CTDA_IS_YIELDING => Some(0.0),
        op::CTDA_GET_CRIME => Some(get_crime(g, arg_form(&c.params, 0), arg_i32(&c.params, 1))),
        op::CTDA_IS_GUARD => Some(is_guard(g, on)),
        op::CTDA_GET_PC_IS_CLASS => Some(is_class(g, Some(FormId::PLAYER_REF), arg_form(&c.params, 0))),
        op::CTDA_SAME_RACE_AS_PC => Some(same_race(g, on, Some(FormId::PLAYER_REF))),
        op::CTDA_IS_PLAYER_IN_JAIL => Some(if g.oblivion_scripts.player_in_jail { 1.0 } else { 0.0 }),
        op::CTDA_GET_AMOUNT_SOLD_STOLEN => Some(f64::from(g.oblivion_scripts.amount_sold_stolen)),
        op::CTDA_GET_PC_FACTION_MURDER => Some(faction_murder_of(g, arg_form(&c.params, 0))),
        op::CTDA_GET_PC_FACTION_STEAL => Some(faction_steal_of(g, arg_form(&c.params, 0))),
        op::CTDA_GET_IS_BIRTHSIGN => Some(is_birthsign(g, arg_form(&c.params, 0))),
        op::CTDA_GET_BRIBE_AMOUNT => Some(f64::from(g.oblivion_scripts.last_bribe_amount)),
        op::CTDA_GET_IS_CLASS => Some(is_class(g, on, arg_form(&c.params, 0))),
        op::CTDA_GET_PC_IS_CLASS_SPEC => Some(class_specialization(g)),
        op::CTDA_GET_PC_FAME => Some(f64::from(g.oblivion_scripts.fame)),
        op::CTDA_GET_PC_INFAMY => Some(f64::from(g.oblivion_scripts.infamy)),
        op::CTDA_GET_INVESTMENT_GOLD => Some(f64::from(g.oblivion_scripts.investment_gold)),
        op::CTDA_GET_LAST_PERSUASION => Some(f64::from(g.oblivion_scripts.last_persuasion_delta)),
        op::CTDA_IS_CONTINUING_PACKAGE_PC_NEAR => Some(0.0),
        op::CTDA_GET_SERVICE_REFUSAL => Some(f64::from(g.oblivion_scripts.service_refusal_reason)),
        op::CTDA_IS_RIDING_HORSE => Some(is_riding_horse(g, on)),
        op::CTDA_CAN_PAY_CRIME_GOLD => Some(can_pay_crime_gold(g)),
        op::CTDA_IS_PLAYERS_LAST_RIDDEN_HORSE => Some(is_players_last_ridden_horse(g, on)),
        op::CTDA_GET_PLAYER_IN_SE_WORLD => Some(if g.oblivion_scripts.in_se_world { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Dispatches Oblivion-specific OBScript opcodes.
/// Returns `Some(result)` when handled by the Oblivion overlay, `None` to fall through
/// to shared FNV/TES4 function dispatch.
pub(crate) fn dispatch_function(g: &mut Game, ctx: &Ctx, args: &[ArgValue]) -> Option<Result<Value, String>> {
    if !g.is_oblivion() {
        return None;
    }
    let subject = ctx.on.or(ctx.self_ref);
    match ctx.opcode {
        op::OP_MESSAGE_BOX => {
            let text = arg_str(args, 0);
            // args[1] is ArgValue::Vars(format_vars); args[2..] are literal button strings.
            let buttons: Vec<String> = args
                .iter()
                .skip(2)
                .filter_map(|a| match a {
                    ArgValue::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect();
            let owner = MessageBox::owner_of(ctx.inst, &ctx.unit);
            let button_count = buttons.len();
            g.oblivion_scripts.messages.push(OblivionMessage {
                text,
                buttons,
                is_box: true,
                owner: owner.clone(),
            });
            // Headless mode: pre-select button 0 so `GetButtonPressed` returns 0 once, then -1.
            g.message_box = Some(MessageBox {
                message: FormId(0),
                buttons: button_count,
                pressed: Some(0),
                owner: Some(owner),
                hidden: Vec::new(),
            });
            Some(Ok(Value::ZERO))
        }
        op::OP_MESSAGE | op::OP_ESSENTIAL_DEATH_RELOAD => {
            let text = arg_str(args, 0);
            let owner = MessageBox::owner_of(ctx.inst, &ctx.unit);
            g.oblivion_scripts.messages.push(OblivionMessage {
                text,
                buttons: Vec::new(),
                is_box: false,
                owner,
            });
            Some(Ok(Value::ZERO))
        }
        op::OP_SHOW_CLASS_MENU => {
            g.oblivion_scripts.menu_requests.push("ClassMenu".into());
            Some(Ok(Value::ZERO))
        }
        op::OP_SHOW_BIRTHSIGN_MENU => {
            g.oblivion_scripts.menu_requests.push("BirthsignMenu".into());
            Some(Ok(Value::ZERO))
        }
        op::OP_SHOW_SPELLMAKING => {
            g.oblivion_scripts.menu_requests.push("SpellmakingMenu".into());
            Some(Ok(Value::ZERO))
        }
        op::OP_SHOW_ENCHANTMENT => {
            g.oblivion_scripts.menu_requests.push("EnchantmentMenu".into());
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_IS_BIRTHSIGN => Some(Ok(Value::Num(is_birthsign(g, arg_form(args, 0))))),
        op::OP_GET_BRIBE_AMOUNT => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.last_bribe_amount)))),
        op::OP_GET_IS_CLASS => Some(Ok(Value::Num(is_class(g, subject, arg_form(args, 0))))),
        op::OP_GET_PC_IS_CLASS => Some(Ok(Value::Num(is_class(g, Some(FormId::PLAYER_REF), arg_form(args, 0))))),
        op::OP_SET_CLASS => {
            if let Some(class) = arg_form(args, 0) {
                let who = subject.unwrap_or(FormId::PLAYER_REF);
                g.oblivion_scripts.actor_class_overrides.insert(who, class);
                if who == FormId::PLAYER_REF {
                    if let Some(obl) = g.player.oblivion.as_mut() {
                        obl.class = Some(class);
                    }
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_IS_CLASS_SPEC => Some(Ok(Value::Num(class_specialization(g)))),
        op::OP_GET_DISEASE => Some(Ok(Value::Num(is_diseased(g, subject)))),
        op::OP_GET_VAMPIRE => Some(Ok(Value::Num(if g.oblivion_scripts.is_vampire { 1.0 } else { 0.0 }))),
        op::OP_VAMPIRE_FEED => {
            g.oblivion_scripts.vampire_feed_count = g.oblivion_scripts.vampire_feed_count.saturating_add(1);
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_CLOTHING_VALUE => Some(Ok(Value::Num(clothing_value(g, subject)))),
        op::OP_SAME_RACE => Some(Ok(Value::Num(same_race(g, subject, arg_form(args, 0))))),
        op::OP_SAME_RACE_AS_PC => Some(Ok(Value::Num(same_race(g, subject, Some(FormId::PLAYER_REF))))),
        op::OP_GET_GOLD => Some(Ok(Value::Num(f64::from(gold_count(g, subject))))),
        op::OP_IS_TORCH_OUT | op::OP_IS_ACTOR_USING_A_TORCH => Some(Ok(Value::Num(is_torch_out(g, subject)))),
        op::OP_IS_SHIELD_OUT => Some(Ok(Value::Num(is_shield_out(g, subject)))),
        op::OP_IS_YIELDING | op::OP_IS_CONTINUING_PACKAGE_PC_NEAR => Some(Ok(Value::ZERO)),
        op::OP_SET_CRIME_GOLD => {
            g.oblivion_scripts.crime_gold = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_MOD_CRIME_GOLD => {
            g.oblivion_scripts.crime_gold = g.oblivion_scripts.crime_gold.saturating_add(arg_i32(args, 0)).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_CRIME_KNOWN => Some(Ok(Value::Num(get_crime_known(g, arg_i32(args, 0), arg_form(args, 1), arg_form(args, 2))))),
        op::OP_GET_CRIME => Some(Ok(Value::Num(get_crime(g, arg_form(args, 0), arg_i32(args, 1))))),
        op::OP_IS_PLAYER_IN_JAIL => Some(Ok(Value::Num(if g.oblivion_scripts.player_in_jail { 1.0 } else { 0.0 }))),
        op::OP_PAY_FINE => {
            pay_fine(g, false);
            Some(Ok(Value::ZERO))
        }
        op::OP_PAY_FINE_THIEF => {
            pay_fine(g, true);
            Some(Ok(Value::ZERO))
        }
        op::OP_CAN_PAY_CRIME_GOLD => Some(Ok(Value::Num(can_pay_crime_gold(g)))),
        op::OP_GOTO_JAIL => {
            g.oblivion_scripts.crime_gold = 0;
            g.oblivion_scripts.jailed_count = g.oblivion_scripts.jailed_count.saturating_add(1);
            Some(Ok(Value::ZERO))
        }
        op::OP_POS_WORLD => {
            let who = subject.unwrap_or(FormId::PLAYER_REF);
            let pos = [arg_f64(args, 0) as f32, arg_f64(args, 1) as f32, arg_f64(args, 2) as f32];
            let angle_rad = (arg_f64(args, 3) as f32).to_radians();
            if let Ok(state) = g.world.get(who) {
                state.pos = pos;
                state.rot[2] = angle_rad;
                g.moved.insert(who);
            }
            if let Some(world) = arg_form(args, 4) {
                g.oblivion_scripts.pos_world_targets.insert(who, world);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_CLOSE_CURRENT_OBLIVION_GATE => {
            g.oblivion_scripts.current_gate_closed_count = g.oblivion_scripts.current_gate_closed_count.saturating_add(1);
            if let Some(r) = subject {
                g.oblivion_scripts.closed_gates.insert(r);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_CLOSE_OBLIVION_GATE | op::OP_FORCE_CLOSE_OBLIVION_GATE => {
            if let Some(r) = subject {
                g.oblivion_scripts.closed_gates.insert(r);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_FAME => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.fame)))),
        op::OP_MOD_PC_FAME => {
            g.oblivion_scripts.fame = g.oblivion_scripts.fame.saturating_add(arg_i32(args, 0)).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_PC_FAME => {
            g.oblivion_scripts.fame = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_INFAMY => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.infamy)))),
        op::OP_MOD_PC_INFAMY => {
            g.oblivion_scripts.infamy = g.oblivion_scripts.infamy.saturating_add(arg_i32(args, 0)).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_PC_INFAMY => {
            g.oblivion_scripts.infamy = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_MOD_PC_SKILL => {
            if let (Some(code), Some(obl)) = (arg_code(args, 0), g.player.oblivion.as_mut()) {
                if let Some(skill) = OblivionSkill::from_av(code) {
                    let delta = arg_i32(args, 1);
                    let idx = skill.index();
                    let next = i32::from(obl.skills[idx]).saturating_add(delta).clamp(0, i32::from(BASE_SKILL_MAX));
                    obl.skills[idx] = next as u8;
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_MOD_FACTION_REACTION => {
            if let (Some(f1), Some(f2)) = (arg_form(args, 0), arg_form(args, 1)) {
                let delta = i64::from(arg_i32(args, 2));
                let entry = g.forms.faction_modifiers.entry(f1).or_default().entry(f2).or_insert(0);
                *entry = entry.saturating_add(delta);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_IS_ACTOR_DETECTED => {
            let Some(who) = subject else {
                return Some(Ok(Value::ZERO));
            };
            let detected = !g.detecting_actors(who).is_empty();
            Some(Ok(Value::Num(if detected { 1.0 } else { 0.0 })))
        }
        op::OP_GET_AMOUNT_SOLD_STOLEN => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.amount_sold_stolen)))),
        op::OP_MOD_AMOUNT_SOLD_STOLEN => {
            g.oblivion_scripts.amount_sold_stolen = g.oblivion_scripts.amount_sold_stolen.saturating_add(arg_i32(args, 0)).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_INVESTMENT_GOLD => {
            g.oblivion_scripts.investment_gold = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_INVESTMENT_GOLD => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.investment_gold)))),
        op::OP_GET_LAST_PERSUASION => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.last_persuasion_delta)))),
        op::OP_GET_SERVICE_REFUSAL => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.service_refusal_reason)))),
        op::OP_SET_PLAYER_IN_SE_WORLD => {
            g.oblivion_scripts.in_se_world = arg_i32(args, 0) != 0;
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PLAYER_IN_SE_WORLD => Some(Ok(Value::Num(if g.oblivion_scripts.in_se_world { 1.0 } else { 0.0 }))),
        op::OP_SET_PC_EXPELLED => {
            if let Some(f) = arg_form(args, 0) {
                if arg_i32(args, 1) != 0 {
                    g.oblivion_scripts.expelled_factions.insert(f);
                } else {
                    g.oblivion_scripts.expelled_factions.remove(&f);
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_FACTION_MURDER => Some(Ok(Value::Num(faction_murder_of(g, arg_form(args, 0))))),
        op::OP_SET_PC_FACTION_MURDER => {
            if let Some(f) = arg_form(args, 0) {
                g.oblivion_scripts.faction_murder.insert(f, arg_i32(args, 1));
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_FACTION_STEAL => Some(Ok(Value::Num(faction_steal_of(g, arg_form(args, 0))))),
        op::OP_SET_PC_FACTION_STEAL => {
            if let Some(f) = arg_form(args, 0) {
                g.oblivion_scripts.faction_steal.insert(f, arg_i32(args, 1));
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_FACTION_ATTACK => Some(Ok(Value::Num(faction_attack_of(g, arg_form(args, 0))))),
        op::OP_SET_PC_FACTION_ATTACK => {
            if let Some(f) = arg_form(args, 0) {
                g.oblivion_scripts.faction_attack.insert(f, arg_i32(args, 1));
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_FORCE_RUN => {
            if let Some(r) = subject {
                if arg_i32(args, 0) != 0 {
                    g.oblivion_scripts.force_run_actors.insert(r);
                } else {
                    g.oblivion_scripts.force_run_actors.remove(&r);
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_DOOR_DEFAULT_OPEN => {
            if let Some(r) = subject {
                g.oblivion_scripts.door_default_open.insert(r, arg_i32(args, 0) != 0);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_PLAY_MAGIC_SHADER_VISUALS => {
            if let (Some(r), Some(shader)) = (subject, arg_form(args, 0)) {
                g.oblivion_scripts.active_magic_shaders.insert(r, shader);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_STOP_MAGIC_SHADER_VISUALS => {
            if let Some(r) = subject {
                let want = arg_form(args, 0);
                let matches = want.is_none() || g.oblivion_scripts.active_magic_shaders.get(&r).copied() == want;
                if matches {
                    g.oblivion_scripts.active_magic_shaders.remove(&r);
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_IS_RIDING_HORSE => Some(Ok(Value::Num(is_riding_horse(g, subject)))),
        op::OP_IS_PLAYERS_LAST_RIDDEN_HORSE => Some(Ok(Value::Num(is_players_last_ridden_horse(g, subject)))),
        op::OP_CREATE_FULL_ACTOR_COPY => {
            let Some(who) = subject else {
                return Some(Ok(Value::NONE));
            };
            let snapshot = g.world.peek(who).map(|s| (s.base, s.cell, s.pos, s.rot));
            if let Some((base, cell, pos, rot)) = snapshot {
                if let Ok(copy) = g.world.place(base, cell, pos, rot, 1) {
                    g.oblivion_scripts.actor_copies.insert(copy);
                    return Some(Ok(Value::Ref(copy.0)));
                }
            }
            Some(Ok(Value::NONE))
        }
        op::OP_DELETE_FULL_ACTOR_COPY => {
            if let Some(who) = subject {
                if g.oblivion_scripts.actor_copies.remove(&who) {
                    let _ = g.world.set_enabled(who, false);
                    let _ = g.world.set_deleted(who, true);
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_NO_RUMORS => {
            if let Some(r) = subject {
                if arg_i32(args, 0) != 0 {
                    g.oblivion_scripts.no_rumors_actors.insert(r);
                } else {
                    g.oblivion_scripts.no_rumors_actors.remove(&r);
                }
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_REFRESH_TOPIC_LIST => {
            g.oblivion_scripts.refresh_topic_list_count = g.oblivion_scripts.refresh_topic_list_count.saturating_add(1);
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_SHOW_QUEST_ITEMS => {
            g.oblivion_scripts.show_quest_items = arg_i32(args, 0) != 0;
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_ACTOR_REFRACTION => {
            if let Some(r) = subject {
                let val = (arg_f64(args, 0) as f32).clamp(0.0, 1.0);
                g.oblivion_scripts.actor_refraction_bits.insert(r, val.to_bits());
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_SET_RIGID_BODY_MASS => {
            if let Some(r) = subject {
                let val = (arg_f64(args, 0) as f32).max(0.0);
                g.oblivion_scripts.rigid_body_mass_bits.insert(r, val.to_bits());
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_SHOW_DIALOG_SUBTITLES => {
            g.oblivion_scripts.show_dialog_subtitles = arg_i32(args, 0) != 0;
            Some(Ok(Value::ZERO))
        }
        op::OP_IS_GUARD => Some(Ok(Value::Num(is_guard(g, subject)))),
        op::OP_SET_ACTORS_AI => Some(crate::functions::ai_state::set_actors_ai(g, ctx, &Args(args))),
        op::OP_CLEAR_OWNERSHIP => Some(crate::functions::objects::clear_ownership(g, ctx, &Args(args))),
        op::OP_ENABLE_LINKED_PATH_POINTS => {
            if let Some(r) = subject {
                g.oblivion_scripts.linked_pathpoints_enabled.insert(r, true);
            }
            Some(Ok(Value::ZERO))
        }
        op::OP_DISABLE_LINKED_PATH_POINTS => {
            if let Some(r) = subject {
                g.oblivion_scripts.linked_pathpoints_enabled.insert(r, false);
            }
            Some(Ok(Value::ZERO))
        }
        // Safe NoOps / visual stubs in headless runtime.
        op::OP_PURGE_CELL_BUFFERS
        | op::OP_RESET_FALL_DAMAGE_TIMER
        | op::OP_CAST
        | op::OP_PUSH_ACTOR_AWAY => Some(Ok(Value::ZERO)),
        _ => None,
    }
}
