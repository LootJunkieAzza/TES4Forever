//! Oblivion Stats Journal tab: Character header, Vitals bars, 8 Attributes,
//! 21 Skills grouped into Combat (7) / Magic (7) / Stealth (7) with mastery tiers,
//! Fame / Infamy / Bounty ledger, and Active Effects summary.

use super::style::{
    self, body_text, spawn_badge, spawn_card, spawn_meter, spawn_rule, spawn_title,
    OblivionUiKit, CRIMSON, FATIGUE_GREEN, GOLD_ACCENT, HEALTH_RED, INK_BODY, INK_DARK,
    INK_MUTED, MAGICKA_BLUE, PAGE_FILL_INNER, PAGE_HIGHLIGHT, ROW_ALT,
};
use super::OblivionMenuCache;
use bevy::prelude::*;
use fnv_game::oblivion_rpg::{
    MasteryTier, OblivionAttribute, OblivionCharacterState, OblivionSkill,
    OblivionSpecialization, MAJOR_SKILL_UPS_PER_LEVEL,
};
use fnv_sim::FormId;

/// Player base actor FormID (`NPC_ 0x00000007`).
const PLAYER_BASE: FormId = FormId(0x0000_0007);

/// Pure display snapshot for the Oblivion Stats journal tab (unit-testable without Bevy).
#[derive(Clone, Debug)]
pub struct StatsSnapshot {
    pub name: String,
    pub race: String,
    pub class_name: String,
    pub birthsign: String,
    pub specialization: OblivionSpecialization,
    pub level: u32,
    pub major_skill_ups: u32,
    pub health: f32,
    pub max_health: f32,
    pub magicka: f32,
    pub max_magicka: f32,
    pub fatigue: f32,
    pub max_fatigue: f32,
    pub attributes: [u8; 8],
    pub favored_attributes: [OblivionAttribute; 2],
    pub skills: [u8; 21],
    pub major_skills: [OblivionSkill; 7],
    pub fame: i32,
    pub infamy: i32,
    pub bounty: i32,
    pub active_effects: Vec<String>,
    pub live_rpg_state: bool,
}

impl Default for StatsSnapshot {
    fn default() -> Self {
        let ch = OblivionCharacterState::default();
        Self::from_character_state(
            "Prisoner".to_string(),
            "Imperial".to_string(),
            "Adventurer".to_string(),
            "None".to_string(),
            &ch,
            0,
            0,
            0,
            Vec::new(),
            false,
        )
    }
}

impl StatsSnapshot {
    #[allow(clippy::too_many_arguments)]
    pub fn from_character_state(
        name: String,
        race: String,
        class_name: String,
        birthsign: String,
        ch: &OblivionCharacterState,
        fame: i32,
        infamy: i32,
        bounty: i32,
        active_effects: Vec<String>,
        live_rpg_state: bool,
    ) -> Self {
        Self {
            name,
            race,
            class_name,
            birthsign,
            specialization: ch.specialization,
            level: ch.level,
            major_skill_ups: ch.major_skill_ups_since_level,
            health: ch.health,
            max_health: ch.max_health.max(1.0),
            magicka: ch.magicka,
            max_magicka: ch.max_magicka().max(1.0),
            fatigue: ch.fatigue,
            max_fatigue: ch.max_fatigue().max(1.0),
            attributes: ch.attributes,
            favored_attributes: ch.favored_attributes,
            skills: ch.skills,
            major_skills: ch.major_skills,
            fame,
            infamy,
            bounty,
            active_effects,
            live_rpg_state,
        }
    }
}

/// Partition the 21 canonical Oblivion skills into Combat (7), Magic (7), Stealth (7).
pub fn grouped_skills() -> [(OblivionSpecialization, Vec<OblivionSkill>); 3] {
    OblivionSpecialization::ALL.map(|spec| {
        let list = OblivionSkill::ALL
            .into_iter()
            .filter(|s| s.specialization() == spec)
            .collect();
        (spec, list)
    })
}

/// Mastery tier label + badge fill color on aged parchment.
pub fn mastery_badge(tier: MasteryTier) -> (&'static str, Color) {
    match tier {
        MasteryTier::Novice => ("Novice", Color::srgb(0.49, 0.39, 0.27)),
        MasteryTier::Apprentice => ("Apprentice", Color::srgb(0.24, 0.44, 0.27)),
        MasteryTier::Journeyman => ("Journeyman", Color::srgb(0.16, 0.36, 0.56)),
        MasteryTier::Expert => ("Expert", Color::srgb(0.44, 0.22, 0.48)),
        MasteryTier::Master => ("Master", CRIMSON),
    }
}

/// Gather live Stats data from `ScriptState`, `SimState`, and lazy-cached `OblivionRpgData`.
pub fn read_snapshot(
    sim: Option<&crate::sim::SimState>,
    script: Option<&crate::script::ScriptState>,
    cache: &OblivionMenuCache,
) -> StatsSnapshot {
    let base_name = sim
        .and_then(|s| s.name(PLAYER_BASE))
        .map(std::borrow::Cow::into_owned)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Prisoner".to_string());

    let Some(rt) = script.and_then(|s| s.rt.as_ref()) else {
        return StatsSnapshot {
            name: base_name,
            ..StatsSnapshot::default()
        };
    };
    let g = &rt.game;
    let name = g
        .player
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(base_name);

    let race_id = g
        .player
        .race
        .or_else(|| g.data.actors.get(&PLAYER_BASE).and_then(|a| a.race));
    let race = race_id
        .and_then(|id| sim.and_then(|s| s.name(id)))
        .map(std::borrow::Cow::into_owned)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Unknown Race".to_string());

    let (ch, live_rpg) = match g.player.oblivion.as_ref() {
        Some(c) => (c.clone(), true),
        None => (OblivionCharacterState::default(), false),
    };

    let class_name = ch
        .class
        .and_then(|id| cache.rpg.classes.get(&id).map(|c| c.name.clone()))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("{} Class", ch.specialization.name()));

    let birthsign = ch
        .birthsign
        .and_then(|id| cache.rpg.birthsigns.get(&id).map(|b| b.name.clone()))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "None Selected".to_string());

    let mut active_effects = Vec::new();
    if let Some(magic) = g.player.oblivion_magic.as_ref() {
        for eff in &magic.active_effects {
            let eff_name = cache
                .magic
                .effect_by_sig(eff.effect_sig)
                .map(|m| m.name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| String::from_utf8_lossy(&eff.effect_sig).into_owned());
            let dur = if eff.permanent {
                "Perm".to_string()
            } else {
                format!("{:.0}s", eff.remaining_secs.max(0.0))
            };
            active_effects.push(format!("{eff_name} ({:.0} pt, {dur})", eff.magnitude));
        }
    }

    StatsSnapshot::from_character_state(
        name,
        race,
        class_name,
        birthsign,
        &ch,
        g.oblivion_scripts.fame,
        g.oblivion_scripts.infamy,
        g.oblivion_scripts.crime_gold,
        active_effects,
        live_rpg,
    )
}

/// Draw the full Stats parchment journal page.
pub fn draw(p: &mut ChildSpawnerCommands, kit: &OblivionUiKit, snap: &StatsSnapshot) {
    // 1. Character header strip: identity + level progress + HP/Magicka/Fatigue bars.
    spawn_card(p, Val::Percent(100.0), PAGE_HIGHLIGHT, |hdr| {
        hdr.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(14.0),
            ..default()
        })
        .with_children(|top| {
            top.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|id| {
                spawn_title(id, kit, &snap.name, 26.0, INK_DARK);
                id.spawn(body_text(
                    format!("{}  |  {}  |  Birthsign: {}", snap.race, snap.class_name, snap.birthsign),
                    14.5,
                    INK_MUTED,
                ));
            });

            top.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|lvl| {
                if !snap.live_rpg_state {
                    spawn_badge(lvl, "BASE STATS", Color::srgb(0.49, 0.39, 0.27), style::BADGE_TEXT);
                }
                spawn_badge(lvl, &format!("LEVEL {}", snap.level), CRIMSON, style::BADGE_TEXT);
                lvl.spawn(Node {
                    width: Val::Px(180.0),
                    ..default()
                })
                .with_children(|bar| {
                    let frac = snap.major_skill_ups as f32 / MAJOR_SKILL_UPS_PER_LEVEL as f32;
                    spawn_meter(
                        bar,
                        "Level Progress",
                        &format!("{} / {}", snap.major_skill_ups, MAJOR_SKILL_UPS_PER_LEVEL),
                        frac,
                        GOLD_ACCENT,
                        9.0,
                    );
                });
            });
        });

        spawn_rule(hdr);

        // Vitals bars side-by-side.
        hdr.spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(16.0),
            ..default()
        })
        .with_children(|vitals| {
            for (label, cur, max, color) in [
                ("Health", snap.health, snap.max_health, HEALTH_RED),
                ("Magicka", snap.magicka, snap.max_magicka, MAGICKA_BLUE),
                ("Fatigue", snap.fatigue, snap.max_fatigue, FATIGUE_GREEN),
            ] {
                vitals
                    .spawn(Node {
                        width: Val::Percent(33.3),
                        ..default()
                    })
                    .with_children(|slot| {
                        spawn_meter(
                            slot,
                            label,
                            &format!("{:.0} / {:.0}", cur, max),
                            cur / max.max(1.0),
                            color,
                            11.0,
                        );
                    });
            }
        });
    });

    // 2. Main two-column ledger: Left (8 Attributes + Fame/Infamy/Bounty + Active Effects), Right (21 Skills).
    p.spawn(Node {
        width: Val::Percent(100.0),
        flex_grow: 1.0,
        min_height: Val::Px(0.0),
        column_gap: Val::Px(12.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|cols| {
        // Left column: Attributes + Standing + Active Effects.
        cols.spawn(Node {
            width: Val::Percent(34.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|left| {
            spawn_card(left, Val::Percent(100.0), PAGE_FILL_INNER, |attrs| {
                spawn_title(attrs, kit, "Attributes", 20.0, INK_DARK);
                spawn_rule(attrs);
                for (i, attr) in OblivionAttribute::ALL.into_iter().enumerate() {
                    let favored = snap.favored_attributes.contains(&attr);
                    let row_bg = if i % 2 == 1 { ROW_ALT } else { Color::NONE };
                    attrs
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(row_bg),
                        ))
                        .with_children(|r| {
                            let label = if favored {
                                format!("* {}", attr.name())
                            } else {
                                attr.name().to_string()
                            };
                            r.spawn(body_text(label, 14.5, INK_BODY));
                            r.spawn(body_text(
                                snap.attributes[attr.index()].to_string(),
                                15.5,
                                if favored { CRIMSON } else { INK_DARK },
                            ));
                        });
                }
            });

            spawn_card(left, Val::Percent(100.0), PAGE_FILL_INNER, |standing| {
                spawn_title(standing, kit, "Reputation & Crime", 18.0, INK_DARK);
                spawn_rule(standing);
                standing
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn(body_text(format!("Fame: {}", snap.fame), 14.5, FATIGUE_GREEN));
                        r.spawn(body_text(format!("Infamy: {}", snap.infamy), 14.5, INK_MUTED));
                        r.spawn(body_text(
                            format!("Bounty: {}", snap.bounty),
                            14.5,
                            if snap.bounty > 0 { CRIMSON } else { INK_DARK },
                        ));
                    });
            });

            spawn_card(left, Val::Percent(100.0), PAGE_FILL_INNER, |fx| {
                spawn_title(fx, kit, "Active Effects", 18.0, INK_DARK);
                spawn_rule(fx);
                if snap.active_effects.is_empty() {
                    fx.spawn(body_text("No active magical effects.", 13.5, INK_MUTED));
                } else {
                    for line in snap.active_effects.iter().take(4) {
                        fx.spawn(body_text(line, 13.5, INK_BODY));
                    }
                    if snap.active_effects.len() > 4 {
                        fx.spawn(body_text(
                            format!("+{} more in Magic > Active Effects", snap.active_effects.len() - 4),
                            12.5,
                            INK_MUTED,
                        ));
                    }
                }
            });
        });

        // Right column: All 21 Skills grouped into Combat (7), Magic (7), Stealth (7).
        cols.spawn(Node {
            width: Val::Percent(66.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|right| {
            spawn_card(right, Val::Percent(100.0), PAGE_FILL_INNER, |skills_card| {
                skills_card
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        spawn_title(hdr, kit, "Skills (21)", 20.0, INK_DARK);
                        hdr.spawn(body_text(
                            format!("Specialization: {}  (* = Major Skill)", snap.specialization.name()),
                            13.0,
                            INK_MUTED,
                        ));
                    });
                spawn_rule(skills_card);

                skills_card
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        column_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|groups| {
                        for (spec, list) in grouped_skills() {
                            groups
                                .spawn(Node {
                                    width: Val::Percent(33.3),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(4.0),
                                    ..default()
                                })
                                .with_children(|col| {
                                    col.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                            border: UiRect::bottom(Val::Px(1.5)),
                                            ..default()
                                        },
                                        BorderColor::all(style::BORDER_BRONZE),
                                        BackgroundColor(PAGE_HIGHLIGHT),
                                    ))
                                    .with_children(|h| {
                                        h.spawn(body_text(
                                            format!("{} ({})", spec.name(), list.len()),
                                            14.0,
                                            if spec == snap.specialization { CRIMSON } else { INK_DARK },
                                        ));
                                    });

                                    for skill in list {
                                        let val = snap.skills[skill.index()];
                                        let tier = MasteryTier::from_skill_level(val);
                                        let (tier_label, tier_color) = mastery_badge(tier);
                                        let is_major = snap.major_skills.contains(&skill);
                                        col.spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                flex_direction: FlexDirection::Column,
                                                row_gap: Val::Px(2.0),
                                                padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                                                ..default()
                                            },
                                            BackgroundColor(if is_major {
                                                style::ROW_SELECTED.with_alpha(0.18)
                                            } else {
                                                Color::NONE
                                            }),
                                        ))
                                        .with_children(|entry| {
                                            entry
                                                .spawn(Node {
                                                    width: Val::Percent(100.0),
                                                    justify_content: JustifyContent::SpaceBetween,
                                                    align_items: AlignItems::Center,
                                                    ..default()
                                                })
                                                .with_children(|top| {
                                                    let name = if is_major {
                                                        format!("* {}", skill.name())
                                                    } else {
                                                        skill.name().to_string()
                                                    };
                                                    top.spawn(body_text(name, 13.0, INK_DARK));
                                                    top.spawn(body_text(val.to_string(), 13.5, INK_DARK));
                                                });
                                            entry
                                                .spawn(Node {
                                                    width: Val::Percent(100.0),
                                                    justify_content: JustifyContent::SpaceBetween,
                                                    align_items: AlignItems::Center,
                                                    column_gap: Val::Px(6.0),
                                                    ..default()
                                                })
                                                .with_children(|bot| {
                                                    bot.spawn(body_text(tier_label, 11.0, tier_color));
                                                    bot.spawn((
                                                        Node {
                                                            flex_grow: 1.0,
                                                            height: Val::Px(5.0),
                                                            border: UiRect::all(Val::Px(0.8)),
                                                            overflow: Overflow::clip(),
                                                            ..default()
                                                        },
                                                        BorderColor::all(style::BORDER_WOOD),
                                                        BackgroundColor(style::BAR_TRACK),
                                                    ))
                                                    .with_children(|t| {
                                                        t.spawn((
                                                            Node {
                                                                width: Val::Percent((val.min(100) as f32).clamp(0.0, 100.0)),
                                                                height: Val::Percent(100.0),
                                                                ..default()
                                                            },
                                                            BackgroundColor(tier_color),
                                                        ));
                                                    });
                                                });
                                        });
                                    }
                                });
                        }
                    });
            });
        });
    });
}
