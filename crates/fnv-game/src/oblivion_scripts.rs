//! Oblivion (TES4) OBScript command and CTDA condition runtime handlers.
//!
//! Strictly gated on `Game::is_oblivion()` (`HeaderFormat::Tes4`) so Fallout: New Vegas
//! and TTW opcodes (`0x1059` `ShowMessage`, `0x10DB` `GetAnimAction`, CTDA `224`
//! `GetVATSMode`, etc.) are completely unaffected.

use crate::cond::Condition;
use crate::functions::Ctx;
use crate::game::{Game, MessageBox};
use crate::oblivion_rpg::CLASS_FLAG_GUARD;
use fnv_script::oblivion as op;
use fnv_script::vm::{ArgValue, Value};
use fnv_sim::FormId;
use serde::{Deserialize, Serialize};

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
}

impl OblivionScriptState {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.menu_requests.is_empty() && self.fame == 0 && self.infamy == 0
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
        _ => 0,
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

fn is_class(g: &Game, form: Option<FormId>) -> f64 {
    let Some(want) = form else { return 0.0 };
    if g.player.oblivion.as_ref().and_then(|o| o.class) == Some(want) {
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
    let Some(def) = g.data.actors.get(&base) else { return 0.0 };
    let class_id = def.class;
    let _ = class_id;
    let _ = CLASS_FLAG_GUARD;
    // ActorDef currently stores class FormID; full Oblivion class flag lookup lands with W2 Radiant AI/Crime.
    0.0
}

/// Evaluates Oblivion-specific `CTDA` / `CTDT` condition indices.
/// Returns `Some(value)` when handled by the Oblivion overlay, `None` to fall through
/// to shared FNV/TES4 condition evaluation.
pub(crate) fn condition_value(g: &mut Game, c: &Condition, on: Option<FormId>, _label: &str) -> Option<f64> {
    if !g.is_oblivion() {
        return None;
    }
    match c.function {
        op::CTDA_GET_IS_BIRTHSIGN => Some(is_birthsign(g, arg_form(&c.params, 0))),
        op::CTDA_GET_IS_CLASS => Some(is_class(g, arg_form(&c.params, 0))),
        op::CTDA_GET_PC_IS_CLASS_SPEC => Some(class_specialization(g)),
        op::CTDA_GET_PC_FAME => Some(f64::from(g.oblivion_scripts.fame)),
        op::CTDA_GET_PC_INFAMY => Some(f64::from(g.oblivion_scripts.infamy)),
        op::CTDA_IS_GUARD => Some(is_guard(g, on)),
        op::CTDA_GET_PC_FACTION_MURDER => Some(0.0),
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
        op::OP_GET_IS_BIRTHSIGN => Some(Ok(Value::Num(is_birthsign(g, arg_form(args, 0))))),
        op::OP_GET_IS_CLASS => Some(Ok(Value::Num(is_class(g, arg_form(args, 0))))),
        op::OP_GET_PC_IS_CLASS_SPEC => Some(Ok(Value::Num(class_specialization(g)))),
        op::OP_GET_PC_FAME => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.fame)))),
        op::OP_SET_PC_FAME => {
            g.oblivion_scripts.fame = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_GET_PC_INFAMY => Some(Ok(Value::Num(f64::from(g.oblivion_scripts.infamy)))),
        op::OP_SET_PC_INFAMY => {
            g.oblivion_scripts.infamy = arg_i32(args, 0).max(0);
            Some(Ok(Value::ZERO))
        }
        op::OP_IS_GUARD => Some(Ok(Value::Num(is_guard(g, ctx.on)))),
        // Empirically verified Oblivion-only opcodes cleanly stubbed for headless W1.4
        // (full gameplay behavior belongs to Wave 2).
        op::OP_CAST
        | op::OP_SET_PC_EXPELLED
        | op::OP_GET_PC_FACTION_MURDER
        | op::OP_SET_PC_FACTION_MURDER
        | op::OP_GET_PC_FACTION_ATTACK
        | op::OP_SET_PC_FACTION_ATTACK
        | op::OP_SET_DOOR_DEFAULT_OPEN
        | op::OP_PLAY_MAGIC_SHADER_VISUALS
        | op::OP_STOP_MAGIC_SHADER_VISUALS
        | op::OP_SET_NO_RUMORS
        | op::OP_REFRESH_TOPIC_LIST
        | op::OP_SET_SHOW_QUEST_ITEMS
        | op::OP_SET_ACTOR_REFRACTION
        | op::OP_SET_RIGID_BODY_MASS
        | op::OP_SHOW_DIALOG_SUBTITLES
        | op::OP_PUSH_ACTOR_AWAY => Some(Ok(Value::ZERO)),
        _ => None,
    }
}
