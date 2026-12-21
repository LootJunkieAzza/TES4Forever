//! Correlate player casts and impacts using their spell IDs.
use super::*;
use crate::oblivion_combat::{OblivionArrowImpact, OblivionArrowSpawnRequest};
use crate::oblivion_magic::{
    OblivionMagicImpactEvent, OblivionMagicRuntime, OblivionSpellCastRequest,
};

pub(super) fn keys(
    r: Option<Res<ProbeRunner>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    runtime: Option<Res<OblivionMagicRuntime>>,
    menu: Option<ResMut<crate::oblivion_menu::OblivionMenuState>>,
    mut sent: Local<bool>,
) {
    if std::mem::take(&mut *sent) {
        keys.release(KeyCode::KeyC);
    }
    let Some(r) = r.filter(|r| r.stage == StepStage::Drive && r.ticks == 0) else {
        return;
    };
    let Some(school) = r.request.steps[r.cursor].id.strip_prefix("cast_") else {
        return;
    };
    let Some(data) = runtime.as_deref().and_then(|m| m.data.as_ref()) else {
        return;
    };
    let Some(mut menu) = menu else { return };
    if let Some(spell) = r
        .before
        .spells
        .iter()
        .filter_map(|k| data.spells.get(k))
        .filter(|s| {
            s.effects
                .first()
                .and_then(|e| data.effect_by_sig(e.effect_sig))
                .is_some_and(|m| format!("{:?}", m.school) == school)
        })
        .min_by_key(|s| s.cost)
    {
        menu.active_spell = Some(spell.form_id);
        keys.press(KeyCode::KeyC);
        *sent = true;
    }
}

pub(super) fn results(
    r: Option<ResMut<ProbeRunner>>,
    mut casts: MessageReader<OblivionSpellCastRequest>,
    mut impacts: MessageReader<OblivionMagicImpactEvent>,
    mut arrows: MessageReader<OblivionArrowSpawnRequest>,
    mut hits: MessageReader<OblivionArrowImpact>,
) {
    let Some(mut r) = r.filter(|r| r.stage == StepStage::Drive) else {
        casts.clear();
        impacts.clear();
        arrows.clear();
        hits.clear();
        return;
    };
    let id = &r.request.steps[r.cursor].id;
    if id.starts_with("cast_") {
        for e in casts.read().filter(|e| e.caster == FormId::PLAYER_REF) {
            r.step_fields
                .insert("school".into(), json!(format!("{:?}", e.school)));
            r.step_fields.insert("spell".into(), json!(e.spell_id.0));
        }
        for e in impacts.read() {
            if e.caster != FormId::PLAYER_REF
                || r.step_fields.get("spell") != Some(&json!(e.spell_id.0))
            {
                continue;
            }
            r.step_fields
                .insert("hp_delta".into(), json!(e.outcome.target_health_delta));
            r.step_fields.insert(
                "altered".into(),
                json!(e.outcome.effective_magnitude > 0. && e.outcome.kind.is_some()),
            );
        }
    } else if id == "release" {
        if arrows.read().count() > 0 {
            r.step_fields.insert("projectile".into(), json!(true));
        }
        for e in hits.read() {
            r.step_fields
                .insert("hit".into(), json!(e.target.is_some() && e.damage > 0.));
            r.step_fields
                .insert("impact_damage".into(), json!(e.damage));
        }
    }
}
