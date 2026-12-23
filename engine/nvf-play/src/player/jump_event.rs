use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use fnv_phys::character::CharacterStep;
use fnv_sim::FormId;

use crate::script::{with_world, ScriptState};
use crate::sim::SimState;

#[derive(Message)]
pub(super) struct JumpStarted(FormId);

#[derive(SystemParam)]
pub(super) struct JumpEvents<'w> {
    script: Option<Res<'w, ScriptState>>,
    out: MessageWriter<'w, JumpStarted>,
}

impl JumpEvents<'_> {
    pub(super) fn record(&mut self, actor: FormId, step: &CharacterStep) {
        if !step.jump_started {
            return;
        }
        let game = self.script.as_deref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
        if game.is_some_and(|g| g.has_itr_jump_start_handlers() || (g.is_oblivion() && actor == FormId::PLAYER_REF)) {
            self.out.write(JumpStarted(actor));
        }
    }
}

pub(super) fn dispatch(mut jumps: MessageReader<JumpStarted>, mut script: Option<ResMut<ScriptState>>, mut sim: Option<ResMut<SimState>>) {
    for &JumpStarted(actor) in jumps.read() {
        if let (Some(rt), Some(sim)) = (script.as_deref_mut().and_then(|s| s.rt.as_mut()), sim.as_deref_mut()) {
            if rt.game.is_oblivion() && actor == FormId::PLAYER_REF {
                if let Some(state) = rt.game.player.oblivion.as_mut() {
                    use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionSkill};
                    let world = &mut sim.world;
                    // [design] Avoid an inventory walk if `fFatigueJumpMult` is absent or zero
                    // (a non-zero positive or negative multiplier scales cost with carry load).
                    // [documented: UESP CS FActorStrengthEncumbranceMult; UESP Oblivion:Encumbrance]
                    // Default encumbrance multiplier is 5.0 when omitted by the load order.
                    let ratio = if world.setting_f32("fFatigueJumpMult").is_some_and(|v| v.is_finite() && v != 0.) {
                        let strength = f32::from(state.attribute(OblivionAttribute::Strength));
                        let capacity = strength * world
                            .setting_f32("fActorStrengthEncumbranceMult")
                            .filter(|v| v.is_finite())
                            .unwrap_or(fnv_combat::oblivion::F_ACTOR_STRENGTH_ENCUMBRANCE_MULT);
                        if capacity > 0. {
                            world.carried_weight(actor).unwrap_or_default() as f32 / capacity
                        } else {
                            0.
                        }
                    } else {
                        0.
                    };
                    let cost = fnv_combat::oblivion::jump_fatigue_cost(
                        state.skill(OblivionSkill::Acrobatics), ratio, |key| world.setting_f32(key),
                    );
                    if cost > 0. {
                        state.fatigue = (state.fatigue - cost).max(0.);
                    }
                }
            }
            if !rt.game.is_oblivion() || rt.game.has_itr_jump_start_handlers() {
                with_world(rt, sim, |rt| rt.game.itr_jump_start(actor));
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[test]
fn jump_dispatch_debits_only_tes4_player_once() {
    fn impulse(mut events: JumpEvents) {
        let mut step = CharacterStep {
            feet: [0.; 3], grounded: false, sliding: false, landed_speed: None,
            jump_started: true, gap: 0., swimming: false, touched: Vec::new(),
        };
        events.record(FormId(9134), &step);
        events.record(FormId::PLAYER_REF, &step);
        step.jump_started = false;
        events.record(FormId::PLAYER_REF, &step);
    }
    for tes4 in [false, true] {
        let layers = [("Terre.esm", 6100, 8.), ("Brume.esp", 6100, 13.)];
        let (mut script, sim) = crate::falls::movement_fixture(if tes4 { &layers } else { &[] });
        script.rt.as_mut().unwrap().game.player.oblivion.get_or_insert_default().fatigue = 60.;
        let mut app = App::new();
        app.insert_resource(script).insert_resource(sim).add_message::<JumpStarted>().add_systems(Startup, impulse).add_systems(Update, dispatch);
        app.update();
        app.update();
        let rt = app.world().resource::<ScriptState>().rt.as_ref().unwrap();
        assert_eq!(rt.game.player.oblivion.as_ref().unwrap().fatigue, if tes4 { 47. } else { 60. });
    }
}

#[test]
fn jump_dispatch_uses_documented_defaults_when_expert_setting_absent() {
    fn impulse(mut events: JumpEvents) {
        let step = CharacterStep {
            feet: [0.; 3], grounded: false, sliding: false, landed_speed: None,
            jump_started: true, gap: 0., swimming: false, touched: Vec::new(),
        };
        events.record(FormId::PLAYER_REF, &step);
    }
    let layers = [("Terre.esm", 6200, 10.)];
    let (mut script, sim) = crate::falls::movement_fixture(&layers);
    let obl = script.rt.as_mut().unwrap().game.player.oblivion.get_or_insert_default();
    obl.fatigue = 50.;
    obl.skills[fnv_game::oblivion_rpg::OblivionSkill::Acrobatics.index()] = 80;
    let mut app = App::new();
    app.insert_resource(script)
        .insert_resource(sim)
        .add_message::<JumpStarted>()
        .add_systems(Startup, impulse)
        .add_systems(Update, dispatch);
    app.update();
    let rt = app.world().resource::<ScriptState>().rt.as_ref().unwrap();
    // Without fPerkJumpFatigueExpertMult in the load order, Expert Acrobatics (75+)
    // applies the documented CS Wiki 0.5 multiplier (10.0 * 0.5 = 5.0, no double debit).
    assert_eq!(rt.game.player.oblivion.as_ref().unwrap().fatigue, 45.);
}
