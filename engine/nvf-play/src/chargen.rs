//! The character-creation menus the opening's scripts open (docs/spec-notes/chargen.md),
//! drawn as the original's: the name menu (1051, [`name`]), the Vigor Tester's
//! S.P.E.C.I.A.L. menu (1074, [`vigor`]), the tag-skill menu (1048) and the trait menu
//! (1084, both [`lists`]). The rules (points, limits, what Done writes) are
//! `fnv_game::chargen`'s; this module draws the menus and turns keys and clicks into
//! changes of their sheets.
//!
//! - A menu opens when the runtime's open menu (`Game::menu`) becomes its code, and
//!   reads the player as the game holds them then.
//! - Done writes the sheet into the game ([`finish`]) and answers the menu
//!   (`ScriptState::answer`), which closes it after the frame's scripts ran, as the
//!   placeholder's Done did; the scripts then go on (the next stage's timer).
//! - Keys of the tag-skill and trait menus: Up/Down (or W/S, the wheel) choose a row,
//!   Page Up/Down a page, Enter or Space tags or takes the chosen row, R resets, A is
//!   Done [observed: the hints "Reset R)" and "Done A)"; hypothesis: the others]. The
//!   pointer chooses the row it is on, a click tags or takes it; Reset, Done and the
//!   scroll arrows are clickable. On the attributes page (AddSPECIALPoints, 1048) Right
//!   / Left (held, they repeat [documented: the row's `repeathorizontal`]) and Enter
//!   raise and lower the chosen attribute, a click on "+" or "−" raises or lowers its
//!   row, a click on a row only chooses it [hypothesis]. Name menu: typing adds to the name, Backspace rubs
//!   out, Enter or a click on Ok is Ok.
//! - Unattended runs: `NVF_PLAY_TEST_SCRIPT_MENUS` still closes a menu left open, keeping
//!   what the game holds (as before); `NVF_PLAY_TEST_CHARGEN=<seconds>:<op>[,...]` plays
//!   the player: `type:<text>`, `clear` (rub the name out), `pick:<row name>` (choose a
//!   row and tag or take it), `raise:<row name>` / `lower:<row name>` (the attributes
//!   page), `reset`, `done`.
//! - The race menu (1036) is the character creator's (`crate::creator`), NVForever's own
//!   design (docs/spec-notes/character-creator.md).
//! - With `[UI] TileMenus=TraitMenu` the trait menu is drawn from its file
//!   (`crate::tiles::trait_menu`) when that is ready: [`draw_menus`] leaves a sheet in place of
//!   its own drawing, and the tiles' clicks come here as [`TileAct`]s. The sheet, the keys,
//!   the sounds and Done stay as above.

pub mod draw;
pub mod lists;
pub mod name;
pub mod vigor;

use crate::pause::AidTime;
use crate::script::ScriptState;
use crate::sim::SimState;
use crate::ui_sounds::{UiEvent, UiMenu, UiSound};
use crate::PlaySet;
use bevy::image::CompressedImageFormatSupport;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use crate::ui_pointer::PointerState;
use fnv_game::chargen as rules;
use fnv_game::game::menus;
use fnv_game::Game;
use fnv_sim::FormId;
use lists::{ListButton, ListMenu, ListRow, ListView};
use name::{NameMenu, OkButton};
use nvf_assets::GameData;

/// Whether a script's menu is drawn by this module (else by `crate::script_hud`).
pub fn has_own_menu(code: u16) -> bool {
    matches!(code, menus::NAME | menus::LOVE_TESTER | menus::TAG_SKILLS | menus::TRAITS)
}

/// The script menu open now, if any.
pub fn open_code(script: &ScriptState) -> Option<u16> {
    script.rt.as_ref().and_then(|rt| rt.game.menu)
}

/// Done in a character-creation menu: `apply` writes the sheet into the game (with the
/// simulation's world in it), then the menu is answered with Done. Whether the menu was
/// open to be answered. When what `apply` wrote opened another menu (a perk taken in the
/// level-up menu whose stage calls AddSPECIALPoints), that menu took this one's place
/// (`Game::open_menu`) and is left open: this one is done.
pub fn finish(script: &mut ScriptState, sim: &mut SimState, code: u16, how: &str, apply: impl FnOnce(&mut Game)) -> bool {
    let Some(rt) = script.rt.as_mut() else { return false };
    if rt.game.menu != Some(code) {
        return false;
    }
    crate::script::with_world(rt, sim, |rt| apply(&mut rt.game));
    if let Some(next) = rt.game.menu.filter(|&m| m != code) {
        info!("script: menu {code} done; menu {next} opened in its place");
        return true;
    }
    script.answer(None, how)
}

/// Run `f` on the game with the simulation's world in it.
pub fn with_game<R>(script: &mut ScriptState, sim: &mut SimState, f: impl FnOnce(&mut Game) -> R) -> Option<R> {
    let rt = script.rt.as_mut()?;
    Some(crate::script::with_world(rt, sim, |rt| f(&mut rt.game)))
}

/// The open menu drawn here.
pub enum OpenMenu {
    Name(NameMenu),
    List(ListMenu),
    Oblivion(OblivionChargenMenu),
}

impl OpenMenu {
    fn code(&self) -> u16 {
        match self {
            OpenMenu::Name(_) => menus::NAME,
            OpenMenu::List(m) => m.code,
            OpenMenu::Oblivion(m) => m.menu_code(),
        }
    }
}

/// Canonical TES4 class entry populated from winning `CLAS` records (or the
/// 21 standard Oblivion classes when no plugin record is present).
/// [documented: UESP Oblivion:Classes]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OblivionClassEntry {
    pub form_id: Option<FormId>,
    pub name: String,
    pub specialization: fnv_game::oblivion_rpg::OblivionSpecialization,
    pub favored_attributes: [fnv_game::oblivion_rpg::OblivionAttribute; 2],
    pub major_skills: [fnv_game::oblivion_rpg::OblivionSkill; 7],
}

/// A race offered at character creation: a `RACE` record of the load order.
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionRaceEntry {
    pub form_id: FormId,
    pub name: String,
    /// Winning sex-specific `RACE.ATTR` base attributes `[male, female]` in
    /// `OblivionAttribute` order (`None` when the loaded `RACE` record omits `ATTR`).
    pub base_attributes: Option<[[u8; 8]; 2]>,
    /// Optional race Magicka bonus (`None` when owned by the typed `RACE.SPLO` origin path).
    pub magicka_bonus: Option<f32>,
}

impl OblivionRaceEntry {
    /// Winning `RACE.ATTR` base attributes for `female`, or `None` when absent.
    pub fn attributes_for_sex(&self, female: bool) -> Option<[u8; 8]> {
        self.base_attributes.map(|pair| pair[usize::from(female)])
    }
}

/// A birthsign offered at character creation: a `BSGN` record of the load order.
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionBirthsignEntry {
    pub form_id: FormId,
    pub name: String,
    pub magicka_bonus: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassDraft {
    pub page: usize,
    pub cursor: usize,
    pub specialization: usize,
    pub attributes: Vec<usize>,
    pub skills: Vec<usize>,
}

impl ClassDraft {
    pub fn options(&self) -> Vec<&'static str> {
        use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionSkill, OblivionSpecialization};
        match self.page {
            0 => OblivionSpecialization::ALL.map(|s| s.name()).to_vec(),
            1 => OblivionAttribute::ALL.map(|a| a.name()).to_vec(),
            _ => OblivionSkill::ALL.map(|s| s.name()).to_vec(),
        }
    }

    fn toggle(&mut self) {
        let (choices, limit) = match self.page {
            0 => { self.specialization = self.cursor; return; }
            1 => (&mut self.attributes, 2),
            _ => (&mut self.skills, 7),
        };
        if let Some(i) = choices.iter().position(|&x| x == self.cursor) {
            choices.remove(i);
        } else if choices.len() < limit {
            choices.push(self.cursor);
        }
    }

    fn selection(&self) -> Option<fnv_game::oblivion_chargen::ClassSelection> {
        use fnv_game::oblivion_rpg::{OblivionAttribute, OblivionSkill, OblivionSpecialization};
        Some(fnv_game::oblivion_chargen::ClassSelection {
            class: None,
            specialization: *OblivionSpecialization::ALL.get(self.specialization)?,
            favored_attributes: self.attributes.iter().filter_map(|&i| OblivionAttribute::ALL.get(i).copied()).collect::<Vec<_>>().try_into().ok()?,
            major_skills: self.skills.iter().filter_map(|&i| OblivionSkill::ALL.get(i).copied()).collect::<Vec<_>>().try_into().ok()?,
        })
    }
}

/// 12 natural/Tamrielic hair color swatches (`[R, G, B]`) for Oblivion CharGen.
pub const OBLIVION_HAIR_COLORS: [([u8; 3], &str); 12] = [
    ([38, 28, 22], "Raven Black"),
    ([82, 52, 34], "Dark Brown"),
    ([132, 86, 48], "Chestnut"),
    ([184, 146, 84], "Golden Blonde"),
    ([218, 194, 134], "Flaxen"),
    ([156, 62, 34], "Auburn"),
    ([192, 82, 38], "Copper Red"),
    ([144, 140, 134], "Ash Grey"),
    ([226, 224, 218], "Silver White"),
    ([64, 96, 58], "Moss Green"),
    ([76, 64, 118], "Dusk Violet"),
    ([54, 88, 118], "Deep Indigo"),
];

/// Snapshot of the player's pre-menu appearance restored on [`OblivionChargenMenu::cancel`].
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionRaceSnapshot {
    pub look: Option<fnv_game::chargen::Look>,
    pub race: Option<FormId>,
    pub female: Option<bool>,
    pub extra_race: Option<FormId>,
    pub name: Option<String>,
    pub actor_race: Option<FormId>,
    pub actor_female: bool,
}

/// Active Oblivion chargen state driven by the single typed
/// `fnv_game::oblivion_chargen` queue (`ShowClassMenu`, `ShowBirthsignMenu`,
/// and `RaceMenu`).
#[derive(Debug, Clone, PartialEq)]
pub struct OblivionChargenMenu {
    pub player_name: String,
    pub female: bool,
    pub kind: fnv_game::oblivion_chargen::OblivionMenuKind,
    pub races: Vec<OblivionRaceEntry>,
    pub classes: Vec<OblivionClassEntry>,
    pub birthsigns: Vec<OblivionBirthsignEntry>,
    pub selected_race: usize,
    pub selected_class: usize,
    pub selected_birthsign: usize,
    /// Active customization sub-tab inside `RaceMenu` (`0=Identity, 1=Hair & Eyes, 2=Face`).
    pub race_tab: u8,
    /// Whether keyboard text input is currently focused on the Name field in `RaceMenu`.
    pub editing_name: bool,
    /// Selected hair style index in `hair_options`.
    pub hair_idx: usize,
    /// Selected hair color swatch index in [`OBLIVION_HAIR_COLORS`].
    pub hair_color_idx: usize,
    /// Selected eye style index in `eye_options`.
    pub eye_idx: usize,
    /// 6 interactive FaceGen slider deltas in `-1.0..=1.0`, bound by index to actual
    /// loaded `Creator::sliders[sex]` controls via `bound_sliders` (`None` = disabled).
    pub face_sliders: [f32; 6],
    /// Actual loaded `(slider_index, label)` bound to each of the 6 Face tab slots
    /// (`None` when fewer than 6 valid controls exist in `CreatorData`).
    pub bound_sliders: Box<[Option<(usize, String)>; 6]>,
    /// Available `(FormId, name)` hair styles for the active race & sex.
    pub hair_options: Vec<(FormId, String)>,
    /// Available `(FormId, name)` eye colors for the active race & sex.
    pub eye_options: Vec<(FormId, String)>,
    /// True once the user actively modified race, sex, hair, eyes, or a supported slider.
    pub appearance_edited: bool,
    /// True once the user explicitly chose or stepped to a race row in this menu session.
    pub race_selected: bool,
    /// Current baseline look for `(selected_race, female)` so unchanged acceptance and
    /// slider tweaks preserve authored/preset `fggs`/`fgga`/`fgts` and `head_parts`.
    pub base_look: Option<Box<fnv_game::chargen::Look>>,
    /// Whether the user toggled Custom Class validation mode.
    pub draft: Option<ClassDraft>,
    pub custom_class: Option<fnv_game::oblivion_chargen::ClassSelection>,
    /// Last validation/commit error displayed without closing the menu.
    pub last_error: Option<String>,
    /// Pre-menu look & identity snapshot restored on [`Self::cancel`].
    pub initial_snapshot: Option<Box<OblivionRaceSnapshot>>,
}

impl OblivionChargenMenu {
    const CODE_RACE: u16 = 0xE001;
    const CODE_CLASS: u16 = 0xE002;
    const CODE_BIRTHSIGN: u16 = 0xE003;

    pub fn menu_code(&self) -> u16 {
        use fnv_game::oblivion_chargen::OblivionMenuKind;
        match self.kind {
            OblivionMenuKind::RaceMenu => Self::CODE_RACE,
            OblivionMenuKind::ClassMenu => Self::CODE_CLASS,
            OblivionMenuKind::BirthsignMenu => Self::CODE_BIRTHSIGN,
            _ => Self::CODE_RACE,
        }
    }

    pub fn open(kind: fnv_game::oblivion_chargen::OblivionMenuKind, game: &Game<'_>) -> Self {
        let races = canonical_oblivion_races();
        let mut classes = canonical_oblivion_classes();
        // Resolve real built-in `CLAS` FormIDs from loaded game data so `GetPCIsClass`
        // and reopening the class menu match authentic records without hardcoding IDs.
        for cls in &mut classes {
            if cls.form_id.is_none() {
                cls.form_id = game.data.class_by_name(&cls.name);
            }
        }
        let birthsigns = canonical_oblivion_birthsigns();
        let current_race = game
            .actor_race(FormId::PLAYER_REF)
            .or_else(|| game.extra.get(&FormId::PLAYER_REF).and_then(|e| e.race));
        let selected_race = current_race
            .and_then(|fid| races.iter().position(|r| r.form_id == fid))
            .unwrap_or(0);
        let selected_class = game
            .player
            .oblivion
            .as_ref()
            .and_then(|s| s.class)
            .and_then(|fid| classes.iter().position(|c| c.form_id == Some(fid)))
            .unwrap_or(0);
        let selected_birthsign = game
            .player
            .oblivion
            .as_ref()
            .and_then(|s| s.birthsign)
            .and_then(|fid| birthsigns.iter().position(|b| b.form_id == fid))
            .unwrap_or(0);
        Self {
            player_name: game.player.name.clone().unwrap_or_else(|| "Prisoner".into()),
            female: game.actor_female(FormId::PLAYER_REF),
            kind,
            races,
            classes,
            birthsigns,
            selected_race,
            selected_class,
            selected_birthsign,
            race_tab: 0,
            editing_name: false,
            hair_idx: 0,
            hair_color_idx: 1,
            eye_idx: 0,
            face_sliders: [0.0; 6],
            bound_sliders: Box::new(std::array::from_fn(|_| None)),
            hair_options: Vec::new(),
            eye_options: Vec::new(),
            appearance_edited: false,
            race_selected: false,
            base_look: game.player.look.clone().map(Box::new),
            draft: None,
            custom_class: None,
            last_error: None,
            initial_snapshot: Some(Box::new(OblivionRaceSnapshot {
                look: game.player.look.clone(),
                race: game.player.race,
                female: game.player.female,
                extra_race: game.extra.get(&FormId::PLAYER_REF).and_then(|e| e.race),
                name: game.player.name.clone(),
                actor_race: current_race,
                actor_female: game.actor_female(FormId::PLAYER_REF),
            })),
        }
    }

    /// Returns the loaded slider label for `slot`, or `None` when unsupported/disabled.
    pub fn slider_label(&self, slot: usize) -> Option<&str> {
        self.bound_sliders
            .get(slot)
            .and_then(|entry| entry.as_ref().map(|(_, label)| label.as_str()))
    }

    /// Returns `true` when `slot` is bound to an actual loaded FaceGen slider control.
    pub fn slider_supported(&self, slot: usize) -> bool {
        self.bound_sliders.get(slot).is_some_and(Option::is_some)
    }

    /// Returns `true` when the player's pre-menu effective race is set but absent from
    /// the loaded playable catalogue and no explicit race row has been chosen yet.
    pub fn has_unresolved_race(&self) -> bool {
        if self.race_selected {
            return false;
        }
        let Some(initial_race) = self.initial_snapshot.as_ref().and_then(|s| s.actor_race) else {
            return false;
        };
        !self.races.iter().any(|r| r.form_id == initial_race)
    }

    /// Populates winning playable races (when empty), `hair_options`, `eye_options`,
    /// and actual loaded `bound_sliders` from `CreatorData` for the selected race & sex.
    pub fn sync_catalogue(&mut self, creator: Option<&crate::creator::CreatorData>) {
        if self.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu
            && self.races.is_empty()
        {
            if let Some(c) = creator {
                if !c.0.catalogue.races.is_empty() {
                    self.races = c
                        .0
                        .catalogue
                        .races
                        .iter()
                        .map(|rc| OblivionRaceEntry {
                            form_id: rc.id,
                            name: rc.name.clone(),
                            base_attributes: rc.base_attributes,
                            magicka_bonus: None,
                        })
                        .collect();
                    let current_race = self
                        .initial_snapshot
                        .as_ref()
                        .and_then(|s| s.actor_race);
                    self.selected_race = current_race
                        .and_then(|fid| self.races.iter().position(|r| r.form_id == fid))
                        .unwrap_or(0);
                }
            }
        }
        let sex = usize::from(self.female);
        // Bind actual loaded `si.ctl` controls directly by loaded control order (no English
        // group/label heuristics); slots past available valid controls stay `None` (disabled).
        *self.bound_sliders = std::array::from_fn(|_| None);
        if let Some(c) = creator {
            let mut slot = 0usize;
            for (idx, slider) in c.0.sliders[sex].iter().enumerate() {
                if slot >= self.bound_sliders.len() {
                    break;
                }
                let (lo, hi) = slider.range;
                if lo.is_finite() && hi.is_finite() && hi > lo {
                    let label = if slider.label.trim().is_empty() {
                        format!("Control {}", idx + 1)
                    } else {
                        slider.label.clone()
                    };
                    self.bound_sliders[slot] = Some((idx, label));
                    slot += 1;
                }
            }
        }
        let Some(race) = self.races.get(self.selected_race) else {
            return;
        };
        if let Some(rc) = creator.and_then(|c| c.0.catalogue.race(race.form_id)) {
            self.hair_options = rc.hairs[sex]
                .iter()
                .map(|h| (h.id, h.name.clone()))
                .collect();
            self.eye_options = rc.eyes[sex]
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect();
        } else {
            self.hair_options.clear();
            self.eye_options.clear();
        }
        if !self.appearance_edited {
            if let Some(base) = self
                .base_look
                .as_ref()
                .filter(|l| l.race == race.form_id && l.female == self.female)
            {
                if let Some(hid) = base.hair {
                    if let Some(pos) = self.hair_options.iter().position(|(id, _)| *id == hid) {
                        self.hair_idx = pos;
                    }
                }
                if let Some(eid) = base.eyes {
                    if let Some(pos) = self.eye_options.iter().position(|(id, _)| *id == eid) {
                        self.eye_idx = pos;
                    }
                }
            }
        }
        if !self.hair_options.is_empty() {
            self.hair_idx %= self.hair_options.len();
        } else {
            self.hair_idx = 0;
        }
        if !self.eye_options.is_empty() {
            self.eye_idx %= self.eye_options.len();
        } else {
            self.eye_idx = 0;
        }
    }

    /// Writes the active RaceMenu appearance (race, sex, hair, hair color, eyes, FaceGen
    /// sliders, and name) immediately into `game` so the live 3D character portrait
    /// rebuilds in real time. Preserves existing authored/preset looks and `head_parts`
    /// when the selected `(race, female)` matches `base_look`.
    pub fn apply_live_appearance(
        &mut self,
        game: &mut Game<'_>,
        creator: Option<&crate::creator::CreatorData>,
    ) {
        if self.kind != fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu {
            return;
        }
        self.sync_catalogue(creator);
        if self.has_unresolved_race() {
            return;
        }
        let Some(race) = self.races.get(self.selected_race).cloned() else {
            return;
        };
        let sex = usize::from(self.female);
        let matching_base = self
            .base_look
            .as_deref()
            .filter(|l| l.race == race.form_id && l.female == self.female)
            .cloned();

        // Untouched acceptance / preview over an existing matching authored look: preserve
        // it verbatim (including `head_parts` and authored FaceGen arrays).
        if !self.appearance_edited {
            if let Some(existing) = matching_base {
                fnv_game::chargen::apply_look(game, existing);
                game.player.race = Some(race.form_id);
                game.player.female = Some(self.female);
                game.extra.entry(FormId::PLAYER_REF).or_default().race = Some(race.form_id);
                let trimmed = self.player_name.trim();
                if !trimmed.is_empty() {
                    game.player.name = Some(trimmed.to_string());
                }
                game.other.jip14.update_player_3d = true;
                return;
            }
        }

        let pad_f64 = |src: &[f32], len: usize| -> Vec<f64> {
            let mut out = vec![0.0; len];
            for (dst, &v) in out.iter_mut().zip(src.iter()) {
                if v.is_finite() {
                    *dst = f64::from(v);
                }
            }
            out
        };

        let (mut own, preserved_head_parts, default_hair, default_hair_color, default_eyes) =
            if let Some(base) = matching_base {
                let fg = fnv_actor::records::FaceGen {
                    fggs: pad_f64(&base.fggs, fnv_actor::oblivion_facegen::OBLIVION_FGGS_COUNT),
                    fgga: pad_f64(&base.fgga, fnv_actor::oblivion_facegen::OBLIVION_FGGA_COUNT),
                    fgts: pad_f64(&base.fgts, fnv_actor::oblivion_facegen::OBLIVION_FGTS_COUNT),
                };
                (fg, base.head_parts, base.hair, base.hair_color, base.eyes)
            } else {
                // Compute the immutable per-(race, sex) own-delta baseline from loaded data
                // (exact cohort median or compatible paired `si.ctl` gender contrast; neutral
                // zero when no evidence exists). NEVER copy `RACE.facegen` into `look` —
                // `fnv_actor::resolve` adds `RACE.facegen` once at draw time.
                let fresh = creator
                    .map(|c| {
                        fnv_actor::oblivion_facegen::default_oblivion_face_delta(
                            &c.0.catalogue,
                            race.form_id,
                            self.female,
                            c.0.gender.as_ref(),
                        )
                    })
                    .unwrap_or_else(|| fnv_actor::records::FaceGen {
                        fggs: vec![0.0; fnv_actor::oblivion_facegen::OBLIVION_FGGS_COUNT],
                        fgga: vec![0.0; fnv_actor::oblivion_facegen::OBLIVION_FGGA_COUNT],
                        fgts: vec![0.0; fnv_actor::oblivion_facegen::OBLIVION_FGTS_COUNT],
                    });
                self.base_look = Some(Box::new(fnv_game::chargen::Look {
                    race: race.form_id,
                    female: self.female,
                    hair: None,
                    hair_color: None,
                    eyes: None,
                    head_parts: Vec::new(),
                    fggs: fresh.fggs.iter().map(|&v| v as f32).collect(),
                    fgga: fresh.fgga.iter().map(|&v| v as f32).collect(),
                    fgts: fresh.fgts.iter().map(|&v| v as f32).collect(),
                }));
                (fresh, Vec::new(), None, None, None)
            };

        let hair = self
            .hair_options
            .get(self.hair_idx)
            .map(|(id, _)| *id)
            .or(default_hair)
            .or_else(|| {
                creator
                    .and_then(|c| c.0.catalogue.race(race.form_id))
                    .and_then(|rc| rc.default_hair[sex])
            });
        let eyes = self
            .eye_options
            .get(self.eye_idx)
            .map(|(id, _)| *id)
            .or(default_eyes);
        let hair_color = default_hair_color.or_else(|| {
            Some(OBLIVION_HAIR_COLORS[self.hair_color_idx % OBLIVION_HAIR_COLORS.len()].0)
        });

        // Apply non-zero interactive sliders strictly through the actual loaded controls
        // bound in `self.bound_sliders` (never matching English group names; unsupported
        // `None` slots stay disabled).
        if let Some(c) = creator {
            let race_fg = c
                .0
                .catalogue
                .race(race.form_id)
                .and_then(|rc| rc.facegen[sex].as_ref());
            let sliders = &c.0.sliders[sex];
            for (slot, &delta) in self.face_sliders.iter().enumerate() {
                if !delta.is_finite() || delta.abs() <= 1e-6 {
                    continue;
                }
                let Some((slider_idx, _)) = self.bound_sliders[slot].as_ref() else {
                    continue;
                };
                let Some(slider) = sliders.get(*slider_idx) else {
                    continue;
                };
                let (lo, hi) = slider.range;
                if hi > lo && lo.is_finite() && hi.is_finite() {
                    let cur = slider.value(&own, race_fg);
                    let target = (cur + f64::from(delta) * 0.5 * (hi - lo)).clamp(lo, hi);
                    slider.set(&mut own, race_fg, target);
                }
            }
        }
        let fggs: Vec<f32> = own.fggs.iter().map(|&v| v as f32).collect();
        let fgga: Vec<f32> = own.fgga.iter().map(|&v| v as f32).collect();
        let fgts: Vec<f32> = own.fgts.iter().map(|&v| v as f32).collect();

        let look = fnv_game::chargen::Look {
            race: race.form_id,
            female: self.female,
            hair,
            hair_color,
            eyes,
            head_parts: preserved_head_parts,
            fggs,
            fgga,
            fgts,
        };
        fnv_game::chargen::apply_look(game, look);
        game.player.race = Some(race.form_id);
        game.player.female = Some(self.female);
        game.extra.entry(FormId::PLAYER_REF).or_default().race = Some(race.form_id);
        let trimmed = self.player_name.trim();
        if !trimmed.is_empty() {
            game.player.name = Some(trimmed.to_string());
        }
        game.other.jip14.update_player_3d = true;
    }

    pub fn step(&mut self, delta: i32) {
        use fnv_game::oblivion_chargen::OblivionMenuKind;
        let wrap = |cur: usize, len: usize, d: i32| -> usize {
            if len == 0 {
                0
            } else {
                (cur as i64 + i64::from(d)).rem_euclid(len as i64) as usize
            }
        };
        match self.kind {
            OblivionMenuKind::RaceMenu => {
                self.selected_race = wrap(self.selected_race, self.races.len(), delta);
            }
            OblivionMenuKind::ClassMenu => {
                self.selected_class = wrap(self.selected_class, self.classes.len(), delta);
            }
            OblivionMenuKind::BirthsignMenu => {
                self.selected_birthsign = wrap(self.selected_birthsign, self.birthsigns.len(), delta);
            }
            _ => {}
        }
    }

    /// Sets a custom class selection for the active Oblivion class menu.
    pub fn set_custom_class(&mut self, sel: fnv_game::oblivion_chargen::ClassSelection) {
        self.custom_class = Some(sel);
    }

    /// Commits the active Oblivion chargen choice into `game`.
    /// Returns `Ok(true)` when the menu should close, or `Err(msg)` on validation failure.
    pub fn commit(&mut self, game: &mut Game<'_>) -> Result<bool, String> {
        use fnv_game::oblivion_chargen::{
            apply_birthsign_menu, apply_class_menu, apply_race_menu, ClassSelection, RaceSelection,
        };
        let res = match self.kind {
            fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu => {
                let Some(race) = self.races.get(self.selected_race) else {
                    return Err("no race selected".into());
                };
                let (initial_race, initial_female) = self.initial_snapshot.as_ref().map_or_else(
                    || (game.actor_race(FormId::PLAYER_REF), game.actor_female(FormId::PLAYER_REF)),
                    |s| (s.actor_race, s.actor_female),
                );
                let unresolved = self.has_unresolved_race();
                let race_changed = !unresolved && initial_race != Some(race.form_id);
                let sex_changed = initial_female != self.female;
                let missing_race_base = game.player.oblivion.is_some()
                    && game.oblivion_scripts.race_base_attributes.is_none();
                if !unresolved && (race_changed || sex_changed || missing_race_base) {
                    if let Some(base_attributes) = race.attributes_for_sex(self.female) {
                        let magicka_bonus = match race.magicka_bonus {
                            Some(bonus) => bonus,
                            // Preserve existing race Magicka bonus on a sex-only change; clear
                            // it on a race switch so the old race's bonus never leaks while the
                            // typed `RACE.SPLO` origin path owns the new race's abilities.
                            None if !race_changed => game.oblivion_scripts.race_magicka_bonus(),
                            None => 0.0,
                        };
                        apply_race_menu(
                            game,
                            RaceSelection {
                                race: race.form_id,
                                base_attributes,
                                magicka_bonus,
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    } else {
                        // `RACE.ATTR` is absent: never invent placeholder attributes or overwrite
                        // existing `race_base_attributes`. Update identity and any bonus delta only.
                        if race_changed {
                            if game.actor_race(FormId::PLAYER_REF) != Some(race.form_id) {
                                if let Some(look) = game.player.look.as_mut() {
                                    look.race = race.form_id;
                                } else {
                                    game.player.race = Some(race.form_id);
                                }
                                game.appearance_changes.push(
                                    fnv_game::appearance::AppearanceChange {
                                        actor: FormId::PLAYER_REF,
                                        reset: false,
                                    },
                                );
                            }
                            game.extra.entry(FormId::PLAYER_REF).or_default().race =
                                Some(race.form_id);
                            game.oblivion_scripts
                                .set_race_magicka_bonus(race.magicka_bonus.unwrap_or(0.0));
                            if game.player.oblivion.is_some() {
                                fnv_game::oblivion_chargen::recompute_oblivion_chargen_profile(
                                    game,
                                )
                                .map_err(|e| e.to_string())?;
                            }
                        } else if let Some(bonus) = race.magicka_bonus {
                            game.oblivion_scripts.set_race_magicka_bonus(bonus);
                            if game.player.oblivion.is_some() {
                                fnv_game::oblivion_chargen::recompute_oblivion_chargen_profile(
                                    game,
                                )
                                .map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    if self.female != game.actor_female(FormId::PLAYER_REF) {
                        game.sex_change(FormId::PLAYER_REF, Some(self.female), false);
                    }
                }
                let trimmed = self.player_name.trim();
                if !trimmed.is_empty() {
                    game.player.name = Some(trimmed.to_string());
                }
                game.other.jip14.update_player_3d = true;
                Ok(true)
            }
            fnv_game::oblivion_chargen::OblivionMenuKind::ClassMenu => {
                let sel = if let Some(custom) = self.custom_class {
                    custom
                } else {
                    let Some(cls) = self.classes.get(self.selected_class) else {
                        return Err("no class selected".into());
                    };
                    if cls.form_id.is_none() {
                        return Err(format!(
                            "class '{}' could not be matched to a loaded CLAS record",
                            cls.name
                        ));
                    }
                    ClassSelection {
                        class: cls.form_id,
                        specialization: cls.specialization,
                        favored_attributes: cls.favored_attributes,
                        major_skills: cls.major_skills,
                    }
                };
                apply_class_menu(game, sel).map_err(|e| e.to_string())?;
                Ok(true)
            }
            fnv_game::oblivion_chargen::OblivionMenuKind::BirthsignMenu => {
                let Some(sign) = self.birthsigns.get(self.selected_birthsign) else {
                    return Err("no birthsign selected".into());
                };
                apply_birthsign_menu(game, sign.form_id, sign.magicka_bonus)
                    .map_err(|e| e.to_string())?;
                Ok(true)
            }
            _ => Ok(true),
        };
        self.last_error = res.as_ref().err().cloned();
        res
    }

    /// Cancels the active Oblivion chargen menu, restoring the pre-menu look and identity.
    pub fn cancel(&mut self, game: &mut Game<'_>) {
        if self.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu {
            if let Some(snap) = &self.initial_snapshot {
                game.player.look = snap.look.clone();
                game.player.race = snap.race;
                game.player.female = snap.female;
                game.player.name = snap.name.clone();
                if let Some(race) = snap.extra_race {
                    game.extra.entry(FormId::PLAYER_REF).or_default().race = Some(race);
                } else if let Some(extra) = game.extra.get_mut(&FormId::PLAYER_REF) {
                    extra.race = None;
                }
                game.other.jip14.update_player_3d = true;
            }
        }
        self.last_error = None;
    }
}

// The three lists below were tables of the game's own records written into the code (the
// races' names and attributes, the birthsigns' names and bonuses, the 21 classes). They
// are empty until they are built from the load order's `RACE`, `BSGN` and `CLAS` records
// (#28, #15): until then Oblivion's character creation offers nothing to choose.

/// The races a new character may be. Empty: see the note above.
pub fn canonical_oblivion_races() -> Vec<OblivionRaceEntry> {
    Vec::new()
}

/// The birthsigns a new character may have. Empty: see the note above.
pub fn canonical_oblivion_birthsigns() -> Vec<OblivionBirthsignEntry> {
    Vec::new()
}

/// The classes a new character may take. Empty: see the note above.
pub fn canonical_oblivion_classes() -> Vec<OblivionClassEntry> {
    Vec::new()
}

#[derive(Resource, Default)]
pub struct ChargenMenus {
    pub open: Option<OpenMenu>,
    /// Redraw on the next frame.
    pub dirty: bool,
    /// Done was pressed; the runtime closes the menu after this frame's scripts.
    pub answered: bool,
    /// Counted up each time a menu opens, so nothing a drawing queued for one acts on the next.
    generation: u64,
    /// Counted up each time the keys or the test aid move the chosen row: a tile list brings
    /// that row into view, and leaves it where it is for the pointer's choice
    /// (`crate::tiles::trait_menu`). Not part of [`ListMenu`], so the hand-built drawing is
    /// not spawned again for it.
    navigated: u32,
    /// [`draw_menus`] last left the menu to its tiles.
    tiles_draw: bool,
    /// How many lines the trait description reached past its box when last drawn: how far
    /// [`Op::ScrollText`] may go (`lists::spawn`).
    text_most: usize,
    kit: crate::interface::Kept<draw::Kit>,
}
impl ChargenMenus {
    /// The name (or a script's text input) field is open and not yet answered.
    pub fn name_open(&self) -> bool { matches!(self.open, Some(OpenMenu::Name(_))) && !self.answered }
    #[cfg(test)]
    pub(crate) fn open_name_for_test(&mut self) {
        self.open = Some(OpenMenu::Name(NameMenu { text: String::new(), hover_ok: false, prompt: String::new(),
            ok: String::new(), script: None, limit: 30 }));
        self.answered = false;
    }
    #[cfg(test)]
    pub(crate) fn answer_for_test(&mut self) { self.answered = true; }
}

/// [design] The open trait or tag-skill list, as the tile drawing reads it. The sheet
/// stays [`ListMenu`]'s: the drawing never makes one of its own, as the sheets' constructors
/// use up what the scripts asked for.
pub struct TraitsOpen<'a> {
    pub menu: &'a ListMenu,
    pub generation: u64,
    pub navigated: u32,
    /// Done was pressed: the menu closes after the frame's scripts, and takes nothing more.
    pub answered: bool,
}

impl ChargenMenus {
    /// [design, #2403 / file refs] Edited text or allocation sheet and list position;
    /// excludes hover, redraw flags and attempted-navigation counters.
    pub fn progress(&self) -> Option<(u16, impl std::fmt::Debug + '_)> {
        self.open.as_ref().map(|o| {
            (
                o.code(),
                (
                    self.answered,
                    match o {
                        OpenMenu::Name(m) => (Some(m.text.as_str()), None, None),
                        OpenMenu::List(m) => (None, Some((&m.sheet, m.selected, m.scroll)), None),
                        OpenMenu::Oblivion(m) => (None, None, Some((m.selected_race, m.selected_class, m.selected_birthsign))),
                    },
                ),
            )
        })
    }
    /// [design] The requested selection page, from the sheet already opened by sync.
    /// SpecialSheet uses menu 1048 too and deliberately stays with its hand-built drawing.
    pub fn list_open(&self, code: u16) -> Option<TraitsOpen<'_>> {
        match &self.open {
            Some(OpenMenu::List(m)) if m.code == code && (code == menus::TRAITS || (code == menus::TAG_SKILLS && matches!(m.sheet, lists::Sheet::Tags { .. }))) =>
                Some(TraitsOpen { menu: m, generation: self.generation, navigated: self.navigated, answered: self.answered }),
            _ => None,
        }
    }
    pub fn traits_open(&self) -> Option<TraitsOpen<'_>> { self.list_open(menus::TRAITS) }
    pub fn tags_open(&self) -> Option<TraitsOpen<'_>> { self.list_open(menus::TAG_SKILLS) }
}

/// What a click or the pointer on a selection menu's tiles asks of the menu, for [`input`] to
/// turn into the same changes as the hand-built parts ([`tile_ops`]). A row is named by its
/// trait or skill, not its place, so an act queued before anything changed acts on that row or on
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileAct {
    /// The pointer came onto a row: it is chosen.
    Hover(FormId),
    /// A click on a row: it is chosen, then taken or given back.
    Click(FormId),
    /// [design] A skill actor-value code, kept apart from trait FormIDs.
    SkillHover(u16),
    SkillClick(u16),
    Reset,
    Done,
    /// The pointer came onto Reset or Done, for its sound (text_box.xml's).
    ButtonFocus,
}

/// The changes a tile's act makes, as the hand-built row's and buttons' (`input`). A row the
/// sheet no longer has makes none.
fn tile_ops(m: &ListMenu, act: TileAct) -> Vec<(Op, &'static str)> {
    match act {
        TileAct::Hover(key) => m.trait_row(key).map_or_else(Vec::new, |i| vec![(Op::Select(i), "pointer")]),
        TileAct::Click(key) => m.trait_row(key).map_or_else(Vec::new, |i| vec![(Op::Select(i), "pointer"), (Op::Click, "click")]),
        TileAct::SkillHover(key) => m.tag_row(key).map_or_else(Vec::new, |i| vec![(Op::Select(i), "pointer")]),
        TileAct::SkillClick(key) => m.tag_row(key).map_or_else(Vec::new, |i| vec![(Op::Select(i), "pointer"), (Op::Click, "click")]),
        TileAct::Reset => vec![(Op::Reset, "click")],
        TileAct::Done => vec![(Op::Done, "click")],
        TileAct::ButtonFocus => Vec::new(),
    }
}

#[derive(Component)]
pub struct ChargenRoot;

#[derive(Component, Clone, Copy)]
pub enum CardAction {
    Accept,
    Back,
    Custom,
    Gender,
    Race(i32),
    Choose(usize),
    RaceTab(u8),
    ToggleNameEdit,
    Hair(i32),
    HairColor(usize),
    Eyes(i32),
    FaceSlider(usize, i8),
    Randomize,
}

fn click_card(
    click: On<PointerClick>,
    actions: Query<&CardAction>,
    mut menus: ResMut<ChargenMenus>,
    script: Option<ResMut<ScriptState>>,
    sim: Option<ResMut<SimState>>,
    creator: Option<Res<crate::creator::CreatorData>>,
) {
    if !nvf_assets::data::oblivion_game() || menus.answered { return; }
    let (Ok(&action), Some(mut script), Some(mut sim)) = (actions.get(click.entity), script, sim) else { return };
    dispatch_oblivion_card_action(action, &mut menus, &mut script, &mut sim, creator.as_deref());
}

/// Dispatches an Oblivion chargen card action against the active menu and live game state.
pub fn dispatch_oblivion_card_action(
    action: CardAction,
    menus: &mut ChargenMenus,
    script: &mut ScriptState,
    sim: &mut SimState,
    creator_ref: Option<&crate::creator::CreatorData>,
) {
    if menus.answered {
        return;
    }
    let Some(OpenMenu::Oblivion(menu)) = menus.open.as_mut() else { return };
    let op = match action {
        CardAction::Accept => Op::Done,
        CardAction::Back => Op::Reset,
        CardAction::Custom => Op::Click,
        CardAction::Gender => {
            menu.editing_name = false;
            Op::Toggle
        }
        CardAction::Race(delta) => {
            menu.editing_name = false;
            Op::Step(delta)
        }
        CardAction::RaceTab(tab) => {
            menu.race_tab = tab.min(2);
            menu.editing_name = false;
            menu.sync_catalogue(creator_ref);
            menus.dirty = true;
            return;
        }
        CardAction::ToggleNameEdit => {
            menu.editing_name = !menu.editing_name;
            menus.dirty = true;
            return;
        }
        CardAction::Hair(delta) => {
            menu.editing_name = false;
            menu.sync_catalogue(creator_ref);
            if !menu.hair_options.is_empty() {
                let len = menu.hair_options.len() as i32;
                menu.hair_idx = (menu.hair_idx as i32 + delta).rem_euclid(len) as usize;
                menu.appearance_edited = true;
            }
            with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
            menus.dirty = true;
            return;
        }
        CardAction::HairColor(idx) => {
            menu.editing_name = false;
            menu.hair_color_idx = idx % OBLIVION_HAIR_COLORS.len();
            if let Some(base) = menu.base_look.as_mut() {
                base.hair_color = Some(OBLIVION_HAIR_COLORS[menu.hair_color_idx].0);
            }
            menu.appearance_edited = true;
            with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
            menus.dirty = true;
            return;
        }
        CardAction::Eyes(delta) => {
            menu.editing_name = false;
            menu.sync_catalogue(creator_ref);
            if !menu.eye_options.is_empty() {
                let len = menu.eye_options.len() as i32;
                menu.eye_idx = (menu.eye_idx as i32 + delta).rem_euclid(len) as usize;
                menu.appearance_edited = true;
            }
            with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
            menus.dirty = true;
            return;
        }
        CardAction::FaceSlider(idx, delta) => {
            menu.editing_name = false;
            menu.sync_catalogue(creator_ref);
            if !menu.slider_supported(idx) {
                return;
            }
            if let Some(slot) = menu.face_sliders.get_mut(idx) {
                *slot = (*slot + f32::from(delta) * 0.2).clamp(-1.0, 1.0);
                menu.appearance_edited = true;
            }
            with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
            menus.dirty = true;
            return;
        }
        CardAction::Randomize => {
            menu.editing_name = false;
            let seed = menu.selected_race
                .wrapping_mul(31)
                .wrapping_add(menu.hair_idx * 7)
                .wrapping_add(menu.hair_color_idx * 13)
                .wrapping_add(menu.eye_idx * 17)
                .wrapping_add(usize::from(menu.female) * 29)
                .wrapping_add(11);
            menu.sync_catalogue(creator_ref);
            if !menu.hair_options.is_empty() {
                menu.hair_idx = (seed * 3 + 1) % menu.hair_options.len();
            }
            menu.hair_color_idx = (seed * 5 + 3) % OBLIVION_HAIR_COLORS.len();
            if let Some(base) = menu.base_look.as_mut() {
                base.hair_color = Some(OBLIVION_HAIR_COLORS[menu.hair_color_idx].0);
            }
            if !menu.eye_options.is_empty() {
                menu.eye_idx = (seed * 7 + 2) % menu.eye_options.len();
            }
            for i in 0..menu.face_sliders.len() {
                if menu.slider_supported(i) {
                    let h = ((seed.wrapping_add(i * 19) * 1103515245 + 12345) >> 16) % 11;
                    menu.face_sliders[i] = ((h as f32) / 5.0 - 1.0).clamp(-1.0, 1.0);
                } else {
                    menu.face_sliders[i] = 0.0;
                }
            }
            menu.appearance_edited = true;
            with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
            menus.dirty = true;
            return;
        }
        CardAction::Choose(i) => {
            use fnv_game::oblivion_chargen::OblivionMenuKind;
            if let Some(draft) = menu.draft.as_mut() {
                draft.cursor = i;
                Op::Toggle
            } else {
                match menu.kind {
                    OblivionMenuKind::RaceMenu => {
                        let next_race = i.min(menu.races.len().saturating_sub(1));
                        let was_unresolved = menu.has_unresolved_race();
                        if next_race != menu.selected_race || was_unresolved {
                            menu.selected_race = next_race;
                            menu.race_selected = true;
                            menu.face_sliders = [0.0; 6];
                            menu.appearance_edited = true;
                            menu.sync_catalogue(creator_ref);
                            let sex = usize::from(menu.female);
                            let def_hair = menu
                                .races
                                .get(next_race)
                                .and_then(|r| creator_ref.and_then(|c| c.0.catalogue.race(r.form_id)))
                                .and_then(|rc| rc.default_hair[sex]);
                            menu.hair_idx = def_hair
                                .and_then(|dh| menu.hair_options.iter().position(|(id, _)| *id == dh))
                                .unwrap_or(0);
                            menu.eye_idx = 0;
                        }
                        menu.editing_name = false;
                        with_game(script, sim, |g| menu.apply_live_appearance(g, creator_ref));
                        menus.dirty = true;
                        return;
                    }
                    OblivionMenuKind::ClassMenu => menu.selected_class = i,
                    OblivionMenuKind::BirthsignMenu => menu.selected_birthsign = i,
                    _ => return,
                }
                menus.dirty = true;
                return;
            }
        }
    };
    let _ = apply(menus, script, sim, creator_ref, op, "pointer");
}

/// A change asked for by keys, the pointer or the test aid.
#[derive(Debug, Clone, PartialEq)]
enum Op {
    Type(String),
    Backspace,
    Clear,
    Step(i32),
    Select(usize),
    Toggle,
    /// A click on a row: tags or takes it; on the attributes page nothing more.
    Click,
    /// Raise or lower an attribute (the chosen one when `None`).
    Adjust(Option<usize>, bool),
    Pick(String),
    Scroll(i32),
    /// Scroll the trait description by lines (its arrows, the wheel over it).
    ScrollText(i32),
    Reset,
    Done,
}

/// `NVF_PLAY_TEST_CHARGEN`: the steps still to take, by seconds on the aids' clock
/// (`crate::pause::AidTime`, as the level-up menu's).
#[derive(Resource, Default)]
struct ChargenAid(Vec<(f32, Op)>);

/// Read `NVF_PLAY_TEST_CHARGEN` (`<seconds>:<op>[,...]`).
fn parse_aid(s: &str) -> Result<Vec<(f32, Op)>, String> {
    let mut out = Vec::new();
    for item in s.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        let (t, rest) = item.split_once(':').ok_or_else(|| format!("{item:?}: expected <seconds>:<op>"))?;
        let t: f32 = t.trim().parse().map_err(|_| format!("{item:?}: bad seconds"))?;
        let op = match rest.split_once(':') {
            Some(("type", text)) => Op::Type(text.to_string()),
            Some(("pick", row)) => Op::Pick(row.to_string()),
            Some(("raise", row)) => Op::Pick(format!("+{row}")),
            Some(("lower", row)) => Op::Pick(format!("-{row}")),
            None if rest == "clear" => Op::Clear,
            None if rest == "reset" => Op::Reset,
            None if rest == "done" => Op::Done,
            _ => return Err(format!("{item:?}: unknown step")),
        };
        out.push((t, op));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(out)
}

pub struct ChargenPlugin;

impl Plugin for ChargenPlugin {
    fn build(&self, app: &mut App) {
        let aid = match std::env::var("NVF_PLAY_TEST_CHARGEN") {
            Ok(v) => parse_aid(&v).unwrap_or_else(|e| {
                warn!("NVF_PLAY_TEST_CHARGEN: {e}");
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        app.init_resource::<ChargenMenus>()
            .add_observer(click_card)
            .insert_resource(ChargenAid(aid))
            .add_plugins(vigor::VigorPlugin)
            .add_systems(
                Update,
                (
                    sync,
                    input,
                    draw_menus.run_if(|| !nvf_assets::data::oblivion_game()),
                )
                    .chain()
                    .in_set(ChargenSet)
                    .in_set(PlaySet::Ui),
            );
    }
}

/// Open the menu the scripts opened, close the one they closed.
/// The character menus' systems. The level-up menu's run after them, so a menu its Done
/// opens in its place (Intense Training's attributes page) opens on the next frame,
/// after the scripts have run the perk's stage (left unordered, the order changed when
/// other plugins were added: the `levelup-menu` smoke test, 2026-10-16).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChargenSet;

/// Drains queued Oblivion `RaceMenu`/`ClassMenu`/`BirthsignMenu` requests from
/// `Game::oblivion_scripts.menu_requests`, populating winning loaded races and controls
/// from `CreatorData` and seeding an initial RaceMenu preview when no look exists yet.
pub fn sync_oblivion_menu_requests(
    st: &mut ChargenMenus,
    script: &mut ScriptState,
    sim: &mut SimState,
    creator: Option<&crate::creator::CreatorData>,
) -> bool {
    let obl_open = matches!(st.open, Some(OpenMenu::Oblivion(_)));
    if obl_open && st.answered {
        st.open = None;
        st.answered = false;
        st.dirty = true;
        st.generation = st.generation.wrapping_add(1);
    }
    if st.open.is_none() {
        let queued = with_game(script, sim, |g| {
            let idx = g.oblivion_scripts.menu_requests.iter().position(|s| {
                matches!(
                    fnv_game::oblivion_chargen::OblivionMenuKind::from_request_name(s),
                    Some(
                        fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu
                            | fnv_game::oblivion_chargen::OblivionMenuKind::ClassMenu
                            | fnv_game::oblivion_chargen::OblivionMenuKind::BirthsignMenu
                    )
                )
            })?;
            let raw = g.oblivion_scripts.menu_requests.remove(idx);
            let kind = fnv_game::oblivion_chargen::OblivionMenuKind::from_request_name(&raw)?;
            let mut menu = OblivionChargenMenu::open(kind, g);
            menu.sync_catalogue(creator);
            if kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu
                && g.player.look.is_none()
                && !menu.races.is_empty()
                && !menu.has_unresolved_race()
            {
                menu.apply_live_appearance(g, creator);
            }
            Some(menu)
        })
        .flatten();
        if let Some(menu) = queued {
            info!("oblivion chargen: opened {:?}", menu.kind);
            st.open = Some(OpenMenu::Oblivion(menu));
            st.answered = false;
            st.dirty = true;
            st.generation = st.generation.wrapping_add(1);
            return true;
        }
    }
    matches!(st.open, Some(OpenMenu::Oblivion(_)))
}

fn sync(
    mut st: ResMut<ChargenMenus>,
    script: Option<ResMut<ScriptState>>,
    sim: Option<ResMut<SimState>>,
    vigor: Option<Res<vigor::VigorMenu>>,
    creator: Option<Res<crate::creator::CreatorData>>,
    main_menu: Option<Res<crate::main_menu::MainMenu>>,
) {
    let (Some(mut script), Some(mut sim)) = (script, sim) else { return };
    // Native Oblivion typed menu queue (`fnv_game::oblivion_chargen`): RaceMenu,
    // ClassMenu and BirthsignMenu consume straight from
    // `Game::oblivion_scripts.menu_requests` (SpellMaking/Enchantment are forwarded in `nvf_oblivion`).
    if nvf_assets::data::oblivion_game() {
        if main_menu.is_some_and(|m| m.open) {
            return;
        }
        if sync_oblivion_menu_requests(&mut st, &mut script, &mut sim, creator.as_deref()) {
            return;
        }
    }
    // SetTextInputString on a script's text input menu (`fnv_game::nvse_jip12`).
    if matches!(&st.open, Some(OpenMenu::Name(n)) if n.script.is_some()) {
        if let Some(t) = with_game(&mut script, &mut sim, |g| g.take_text_input_string()).flatten() {
            if let Some(OpenMenu::Name(m)) = st.open.as_mut() {
                m.set_text(&t);
            }
            st.dirty = true;
        }
        // SetTextInputExtendedProps on a later frame reaches the open box (#2018).
        if let Some(OpenMenu::Name(m)) = st.open.as_mut() {
            let changed = with_game(&mut script, &mut sim, |g| g.text_input().is_some_and(|t| m.update_rules(t))).unwrap_or(false);
            if changed {
                info!("script: text input menu rules changed");
                st.dirty = true;
            }
        }
    }
    // The Vigor Tester's menu is the machine's (`vigor`), unless its model could not be
    // drawn: then its attributes page is drawn here in its place, so the opening's script
    // is answered and goes on (#6085).
    let vigor_fell_back = vigor.as_deref().is_some_and(vigor::VigorMenu::fell_back);
    let code = open_code(&script).filter(|&c| has_own_menu(c) && (c != menus::LOVE_TESTER || vigor_fell_back));
    if st.open.as_ref().map(OpenMenu::code) == code {
        return;
    }
    if st.open.is_some() {
        info!("chargen: menu closed");
    }
    st.open = None;
    st.answered = false;
    st.dirty = true;
    st.generation = st.generation.wrapping_add(1);
    let Some(code) = code else { return };
    st.open = with_game(&mut script, &mut sim, |g| {
        if let Some(t) = g.text_input().filter(|_| code == menus::NAME) {
            let m = NameMenu::script(t, Some(g));
            info!("script: text input menu open, \"{}\" ({} to {} characters)", m.prompt, t.min, t.max);
            OpenMenu::Name(m)
        } else if code == menus::NAME {
            let m = NameMenu::open(rules::name_offered(g), Some(g));
            info!("chargen: name menu open, offering \"{}\"", m.text);
            OpenMenu::Name(m)
        } else {
            let m = ListMenu::open(code, g);
            if code == menus::LOVE_TESTER {
                warn!("chargen: the Vigor Tester's machine could not be drawn; its S.P.E.C.I.A.L. page opens as a list in its place");
            }
            let what = if m.attributes() {
                "attributes menu open, points"
            } else if code == menus::TAG_SKILLS {
                "tag-skill menu open, tagged"
            } else {
                "trait menu open, taken"
            };
            let chosen = match &m.sheet {
                lists::Sheet::Special { now, .. } => now.remaining().to_string(),
                _ => list_or_none(&m.chosen_names(g)),
            };
            info!("chargen: {what}: {chosen} ({} rows)", m.rows());
            OpenMenu::List(m)
        }
    });
}

/// Mouse wheel operations on the character-creation list menu: when `levelup_wheel` is
/// enabled on the S.P.E.C.I.A.L. attributes menu, wheel up raises and wheel down lowers
/// the hovered arrow's attribute (or the selected one); otherwise scrolls as usual
/// [design; Stewie's Tweaks 9.65/9.70 public changelogs].
fn chargen_wheel_ops(wheel: f32, levelup_wheel: bool, attributes: bool, hover: Option<ListButton>) -> Vec<Op> {
    if wheel.abs() < 1.0 {
        return Vec::new();
    }
    // Over the trait description (or its arrows) the wheel scrolls the text [design: #6552].
    if matches!(hover, Some(ListButton::Text | ListButton::TextUp | ListButton::TextDown)) {
        return vec![Op::ScrollText(-wheel.round() as i32)];
    }
    if levelup_wheel && attributes {
        let target = match hover {
            Some(ListButton::Plus(r) | ListButton::Minus(r)) => Some(r),
            _ => None,
        };
        vec![Op::Adjust(target, wheel > 0.0); wheel.abs().round() as usize]
    } else {
        vec![Op::Scroll(-wheel.round() as i32)]
    }
}

/// What a click on a list menu's part does (`None`: the description box, which only takes
/// the wheel).
fn button_op(b: ListButton) -> Option<Op> {
    Some(match b {
        ListButton::Reset => Op::Reset,
        ListButton::Done => Op::Done,
        ListButton::ScrollUp => Op::Scroll(-1),
        ListButton::ScrollDown => Op::Scroll(1),
        ListButton::Text => return None,
        ListButton::TextUp => Op::ScrollText(-1),
        ListButton::TextDown => Op::ScrollText(1),
        ListButton::Plus(r) => Op::Adjust(Some(r), true),
        ListButton::Minus(r) => Op::Adjust(Some(r), false),
    })
}

/// The ops that only move about a list menu (the choice, the list's scroll, the
/// description's scroll); `text_most` is how far the description may scroll.
fn move_in(m: &mut ListMenu, op: &Op, text_most: usize) {
    match *op {
        Op::Step(by) => m.step(by),
        Op::Select(i) => m.select(i),
        Op::Scroll(by) => m.scroll_by(by),
        Op::ScrollText(by) => m.scroll_text(by, text_most),
        _ => {}
    }
}

fn list_or_none(names: &[String]) -> String {
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    mut st: ResMut<ChargenMenus>,
    mut aid: ResMut<ChargenAid>,
    time: AidTime,
    keys: crate::pad::ActionButtons<KeyCode>,
    (mut typed, switching): (MessageReader<KeyboardInput>, Option<Res<crate::pad::SwitchingInput>>),
    mut wheel: MessageReader<MouseWheel>,
    rows: Query<(&PointerState, &ListRow), Changed<PointerState>>,
    buttons: Query<(&PointerState, &ListButton), Changed<PointerState>>,
    ok: Query<&PointerState, (Changed<PointerState>, With<OkButton>)>,
    script: Option<ResMut<ScriptState>>,
    sim: Option<ResMut<SimState>>,
    creator: Option<Res<crate::creator::CreatorData>>,
    mut sounds: MessageWriter<UiSound>,
    mut traits: Option<ResMut<crate::tiles::trait_menu::TraitTiles>>,
    mut tags: Option<ResMut<crate::tiles::tag_menu::TagTiles>>,
    tweaks: Option<Res<crate::tweaks::TweakSettings>>,
) {
    let keys = keys.snapshot();
    use KeyCode::*;
    let typed: Vec<KeyboardInput> = typed.read().filter(|e| switching.as_ref().is_none_or(|s| s.allows(e))).cloned().collect();
    let wheel: f32 = wheel.read().map(|w| if w.unit == MouseScrollUnit::Line { w.y } else { w.y / 40.0 }).sum();
    let (Some(mut script), Some(mut sim)) = (script, sim) else { return };
    if st.open.is_none() || st.answered {
        // Nothing the tiles queued acts on a menu closing.
        if let Some(t) = traits.as_mut().filter(|t| t.menu.is_some()) {
            t.drop_acts();
        }
        if let Some(t) = tags.as_mut() { t.drop_acts(); }
        return;
    }
    let mut ops: Vec<(Op, &str)> = Vec::new();
    // A world aid (`crate::pause::WorldAidClock`).
    let now = time.world_secs();
    while aid.0.first().is_some_and(|(t, _)| now.is_some_and(|now| *t <= now)) {
        let (_, op) = aid.0.remove(0);
        info!("test aid: chargen {op:?}");
        ops.push((op, "test aid NVF_PLAY_TEST_CHARGEN"));
    }
    let mut hover_ok = None;
    let mut hover_button = Vec::new();
    match st.open.as_ref() {
        Some(OpenMenu::Name(m)) => {
            // A script's menu takes Enter as Done only when it says so [documented:
            // SetTextInputExtendedProps switch 2; decision: a new line is not typed].
            let enter_done = m.script.as_ref().is_none_or(|s| s.enter_closes);
            for k in typed.iter().filter(|k| k.state.is_pressed()) {
                match &k.logical_key {
                    Key::Backspace => ops.push((Op::Backspace, "key")),
                    Key::Enter if enter_done => ops.push((Op::Done, "Enter")),
                    Key::Enter => {}
                    _ => {
                        if let Some(t) = k.text.as_deref().filter(|t| !t.is_empty() && t.chars().all(|c| !c.is_control()) && fnv_util::text::encodable(t)) {
                            ops.push((Op::Type(t.to_string()), "key"));
                        }
                    }
                }
            }
            for i in &ok {
                hover_ok = Some(*i != PointerState::None);
                if *i == PointerState::Pressed {
                    ops.push((Op::Done, "click"));
                }
            }
        }
        Some(OpenMenu::List(m)) => {
            // Drawn from its tiles the rows' place and the scroll are the drawing's; while it
            // takes nothing (the pause menu over it) neither do these.
            let tiles: Option<&mut dyn crate::tiles::selection_menu::SelectionInput> = if m.code == menus::TRAITS {
                traits.as_deref_mut().filter(|t| t.menu.is_some() && t.is_for(st.generation)).map(|t| t as &mut dyn crate::tiles::selection_menu::SelectionInput)
            } else if m.code == menus::TAG_SKILLS && !m.attributes() {
                tags.as_deref_mut().filter(|t| t.menu.is_some() && t.is_for(st.generation)).map(|t| t as &mut dyn crate::tiles::selection_menu::SelectionInput)
            } else { None };
            let tiled = tiles.is_some();
            let page = tiles.as_ref().map_or(m.visible() as i32, |t| t.page_rows());
            let keys_on = tiles.as_ref().is_none_or(|t| t.takes().is_some());
            if let Some(t) = tiles.filter(|t| t.takes().is_some()) {
                if wheel.abs() >= 1.0 {
                    t.wheel(-f64::from(wheel.round()));
                }
                // NVForever's addition [design]: the keyboard and controller route to the end
                // of a long description. They move nothing in the original trait menu [observed: its job
                // `trait`, chargen.md §4.1].
                for (k, by) in [(ArrowLeft, -1.0), (ArrowRight, 1.0)] {
                    if keys.just_pressed(k) {
                        t.scroll_text(by);
                    }
                }
                for act in t.take_acts(st.generation) {
                    if act == TileAct::ButtonFocus {
                        sounds.write(UiSound { menu: list_menu(m.code), event: UiEvent::Focus });
                    }
                    ops.extend(tile_ops(m, act));
                }
            }
            if m.attributes() {
                // The keyboard's Left and Right and the controller's D-pad (issue #1910) and
                // left stick (issue #2313, `pad::menu_stick`).
                for right in crate::pad::sideways(&typed, &keys) {
                    ops.push((Op::Adjust(None, right), "key"));
                }
            }
            for (k, op) in [
                ([ArrowUp, KeyW], Op::Step(-1)),
                ([ArrowDown, KeyS], Op::Step(1)),
                ([PageUp, PageUp], Op::Step(-page)),
                ([PageDown, PageDown], Op::Step(page)),
                ([Enter, Space], Op::Toggle),
                ([NumpadEnter, NumpadEnter], Op::Toggle),
                ([KeyR, KeyR], Op::Reset),
                ([KeyA, KeyA], Op::Done),
            ] {
                if keys_on && keys.any_just_pressed(k) {
                    ops.push((op, "key"));
                }
            }
            if !tiled {
                let wheel_sets = tweaks.as_ref().is_some_and(|t| t.levelup_wheel);
                for op in chargen_wheel_ops(wheel, wheel_sets, m.attributes(), m.hover) {
                    ops.push((op, "wheel"));
                }
            }
            for (i, r) in &rows {
                match i {
                    PointerState::Hovered => ops.push((Op::Select(r.0), "pointer")),
                    PointerState::Pressed => {
                        ops.push((Op::Select(r.0), "pointer"));
                        ops.push((Op::Click, "click"));
                    }
                    PointerState::None => {}
                }
            }
            for (i, b) in &buttons {
                hover_button.push((*b, *i != PointerState::None));
                if let Some(op) = (*i == PointerState::Pressed).then(|| button_op(*b)).flatten() {
                    ops.push((op, "click"));
                }
            }
        }
        Some(OpenMenu::Oblivion(m)) => {
            if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu && m.editing_name {
                for k in typed.iter().filter(|k| k.state.is_pressed()) {
                    match &k.logical_key {
                        Key::Backspace => ops.push((Op::Backspace, "key")),
                        Key::Enter | Key::Escape => ops.push((Op::Click, "finish_name")),
                        _ => {
                            if let Some(t) = k.text.as_deref().filter(|t| {
                                !t.is_empty()
                                    && t.chars().all(|c| !c.is_control())
                                    && fnv_util::text::encodable(t)
                            }) {
                                ops.push((Op::Type(t.to_string()), "key"));
                            }
                        }
                    }
                }
            } else {
                if keys.just_pressed(KeyC) && m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::ClassMenu && m.draft.is_none() {
                    ops.push((Op::Click, "key"));
                }
                if keys.just_pressed(Space) || keys.any_just_pressed([ArrowLeft, ArrowRight]) {
                    ops.push((Op::Toggle, "key"));
                }
                if keys.any_just_pressed([ArrowUp, KeyW]) {
                    ops.push((Op::Step(-1), "key"));
                }
                if keys.any_just_pressed([ArrowDown, KeyS]) {
                    ops.push((Op::Step(1), "key"));
                }
                if keys.any_just_pressed([Enter, NumpadEnter, KeyA]) {
                    ops.push((Op::Done, "key"));
                }
                if keys.any_just_pressed([Escape]) {
                    ops.push((Op::Reset, "cancel"));
                }
            }
        }
        None => {}
    }
    // The pointer over a button draws its box.
    let st: &mut ChargenMenus = &mut st;
    match st.open.as_mut() {
        Some(OpenMenu::Name(m)) => {
            if let Some(over) = hover_ok.filter(|&o| o != m.hover_ok) {
                m.hover_ok = over;
                st.dirty = true;
            }
        }
        Some(OpenMenu::List(m)) => {
            for (b, over) in hover_button {
                let next = if over { Some(b) } else if m.hover == Some(b) { None } else { m.hover };
                if next != m.hover {
                    // The pointer coming onto Reset or Done (text_box.xml's sound).
                    if next.is_some_and(|b| matches!(b, ListButton::Reset | ListButton::Done)) {
                        sounds.write(UiSound { menu: list_menu(m.code), event: UiEvent::Focus });
                    }
                    m.hover = next;
                    st.dirty = true;
                }
            }
        }
        Some(OpenMenu::Oblivion(_)) => {}
        None => {}
    }
    for (op, how) in ops {
        if let Some(event) = apply(st, &mut script, &mut sim, creator.as_deref(), op, how) {
            if let Some(OpenMenu::List(m)) = st.open.as_ref() {
                sounds.write(UiSound { menu: list_menu(m.code), event });
            }
        }
        if st.answered {
            break;
        }
    }
}

/// The tag-skill or the trait menu, for its sounds.
fn list_menu(code: u16) -> UiMenu {
    if code == menus::TAG_SKILLS || code == menus::LOVE_TESTER {
        UiMenu::TagSkills
    } else {
        UiMenu::Traits
    }
}

/// Apply one change to the open menu; what a list menu's sound is for it (list 5 items
/// 41, 42): the chosen row moved, a row taken or given back (or refused), Reset, Done.
fn apply(st: &mut ChargenMenus, script: &mut ScriptState, sim: &mut SimState, creator: Option<&crate::creator::CreatorData>, op: Op, how: &str) -> Option<UiEvent> {
    let text_most = st.text_most;
    let open = st.open.as_mut()?;
    let code = open.code();
    match open {
        OpenMenu::Name(m) if m.script.is_some() => {
            let changed = match op {
                Op::Type(t) => m.type_text(&t),
                Op::Backspace => m.backspace(),
                Op::Clear => !std::mem::take(&mut m.text).is_empty(),
                Op::Done if m.can_finish() => {
                    let text = m.text.clone();
                    if with_game(script, sim, |g| g.finish_text_input(text.clone())).is_some() {
                        info!("script: text input menu done ({how}): \"{text}\"");
                        st.answered = true;
                    }
                    false
                }
                _ => false,
            };
            if changed {
                let live = m.text.clone();
                with_game(script, sim, |g| g.set_text_input_live_text(&live));
            }
            st.dirty |= changed;
            None
        }
        OpenMenu::Name(m) => {
            let changed = match op {
                Op::Type(t) => m.type_text(&t),
                Op::Backspace => m.backspace(),
                Op::Clear => !std::mem::take(&mut m.text).is_empty(),
                Op::Done if m.can_finish() => {
                    let name = m.text.trim().to_string();
                    if finish(script, sim, code, how, |g| rules::apply_name(g, &name)) {
                        info!("chargen: done, name \"{name}\"");
                        st.answered = true;
                    }
                    false
                }
                Op::Done => {
                    info!("chargen: Ok refused: no name");
                    false
                }
                _ => false,
            };
            st.dirty |= changed;
            None
        }
        OpenMenu::Oblivion(m) => {
            match op {
                Op::Type(t) if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu && m.editing_name => {
                    if m.player_name.chars().count() < 26 {
                        m.player_name.push_str(&t);
                        st.dirty = true;
                    }
                    None
                }
                Op::Backspace if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu && m.editing_name => {
                    if m.player_name.pop().is_some() {
                        st.dirty = true;
                    }
                    None
                }
                Op::Click if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu && m.editing_name => {
                    m.editing_name = false;
                    with_game(script, sim, |g| m.apply_live_appearance(g, creator));
                    st.dirty = true;
                    Some(UiEvent::Focus)
                }
                Op::Click if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::ClassMenu => {
                    m.draft = Some(ClassDraft::default());
                    st.dirty = true;
                    Some(UiEvent::Focus)
                }
                Op::Toggle if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu => {
                    m.female = !m.female;
                    m.face_sliders = [0.0; 6];
                    m.appearance_edited = true;
                    with_game(script, sim, |g| m.apply_live_appearance(g, creator));
                    st.dirty = true;
                    Some(UiEvent::Focus)
                }
                Op::Toggle | Op::Step(_) | Op::Reset | Op::Done if m.draft.is_some() => {
                    let draft = m.draft.as_mut()?;
                    match op {
                        Op::Step(delta) => draft.cursor = (draft.cursor as i32 + delta).rem_euclid(draft.options().len() as i32) as usize,
                        Op::Toggle => draft.toggle(),
                        Op::Reset if draft.page == 0 => m.draft = None,
                        Op::Reset => {
                            draft.page -= 1;
                            draft.cursor = if draft.page == 0 { draft.specialization } else { 0 };
                        }
                        Op::Done if draft.page == 0 || (draft.page == 1 && draft.attributes.len() == 2) => {
                            if draft.page == 0 { draft.specialization = draft.cursor; }
                            draft.page += 1;
                            draft.cursor = 0;
                        }
                        Op::Done if draft.page == 2 => {
                            let selection = draft.selection()?;
                            m.set_custom_class(selection);
                            m.draft = None;
                            return apply(st, script, sim, creator, Op::Done, how);
                        }
                        _ => return Some(UiEvent::Refused),
                    }
                    st.dirty = true;
                    Some(UiEvent::Focus)
                }
                Op::Step(delta) => {
                    m.step(delta);
                    if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu {
                        m.race_selected = true;
                        m.face_sliders = [0.0; 6];
                        m.appearance_edited = true;
                        with_game(script, sim, |g| m.apply_live_appearance(g, creator));
                    }
                    st.dirty = true;
                    Some(UiEvent::Focus)
                }
                Op::Reset => {
                    with_game(script, sim, |g| m.cancel(g));
                    info!("oblivion chargen: cancelled {:?}", m.kind);
                    st.answered = true;
                    st.dirty = true;
                    Some(UiEvent::Refused)
                }
                Op::Done => {
                    if m.kind == fnv_game::oblivion_chargen::OblivionMenuKind::RaceMenu {
                        with_game(script, sim, |g| {
                            if (m.appearance_edited || g.player.look.is_none())
                                && !m.has_unresolved_race()
                            {
                                m.apply_live_appearance(g, creator);
                            }
                        });
                    }
                    let committed = with_game(script, sim, |g| m.commit(g)).unwrap_or(Err("no game".into()));
                    match committed {
                        Ok(close) => {
                            info!("oblivion chargen: committed {:?} ({how})", m.kind);
                            if close {
                                st.answered = true;
                            }
                            st.dirty = true;
                            Some(UiEvent::Accepted)
                        }
                        Err(err) => {
                            warn!("oblivion chargen: commit rejected for {:?}: {err}", m.kind);
                            st.dirty = true;
                            Some(UiEvent::Refused)
                        }
                    }
                }
                _ => None,
            }
        }
        OpenMenu::List(m) => {
            let before = m.clone();
            let mut event = None;
            if matches!(op, Op::Step(_) | Op::Pick(_)) {
                st.navigated = st.navigated.wrapping_add(1);
            }
            match op {
                Op::Step(_) | Op::Select(_) | Op::Scroll(_) | Op::ScrollText(_) => move_in(m, &op, text_most),
                Op::Reset => {
                    m.reset();
                    info!("chargen: reset");
                    event = Some(UiEvent::Reset);
                }
                Op::Click if m.attributes() => {}
                Op::Adjust(row, up) => {
                    let i = row.unwrap_or(m.selected);
                    if row.is_some() {
                        m.select(i);
                    }
                    let ok = m.adjust(i, up);
                    event = Some(if ok { UiEvent::Value { up } } else { UiEvent::Refused });
                    let name = with_game(script, sim, |g| m.row_name(g, i)).flatten().unwrap_or_default();
                    let left = match &m.sheet {
                        lists::Sheet::Special { now, .. } => now.remaining(),
                        _ => 0,
                    };
                    let what = match (up, ok) {
                        (true, true) => "raised",
                        (false, true) => "lowered",
                        (true, false) => "raise refused",
                        (false, false) => "lower refused",
                    };
                    info!("chargen: {name} {what}; {left} points left");
                }
                Op::Toggle if m.attributes() => {
                    return apply(st, script, sim, creator, Op::Adjust(None, true), how);
                }
                Op::Toggle | Op::Click | Op::Pick(_) => {
                    if let Op::Pick(name) = &op {
                        // `raise:` / `lower:` steps of the test aid: "+Row" / "-Row".
                        if let Some((up, row)) = name.strip_prefix('+').map(|r| (true, r)).or_else(|| name.strip_prefix('-').map(|r| (false, r))) {
                            let found = with_game(script, sim, |g| (0..m.rows()).find(|&i| m.row_name(g, i).is_some_and(|n| n.eq_ignore_ascii_case(row)))).flatten();
                            let Some(i) = found else {
                                warn!("test aid: chargen: no row {row:?}");
                                return None;
                            };
                            return apply(st, script, sim, creator, Op::Adjust(Some(i), up), how);
                        }
                        let found = with_game(script, sim, |g| (0..m.rows()).find(|&i| m.row_name(g, i).is_some_and(|n| n.eq_ignore_ascii_case(name)))).flatten();
                        match found {
                            Some(i) => m.select(i),
                            None => {
                                warn!("test aid: chargen: no row {name:?}");
                                return None;
                            }
                        }
                    }
                    let i = m.selected;
                    let ok = m.toggle();
                    event = Some(if ok { UiEvent::Picked } else { UiEvent::Refused });
                    with_game(script, sim, |g| {
                        let row = m.row_name(g, i).unwrap_or_default();
                        let chosen = m.chosen_names(g);
                        let what = if !ok {
                            "refused"
                        } else if chosen.contains(&row) {
                            "chosen"
                        } else {
                            "given back"
                        };
                        info!("chargen: {row} {what}; chosen: {}", list_or_none(&chosen));
                    });
                }
                Op::Done if m.can_finish() => {
                    let sheet = m.sheet.clone();
                    let names = with_game(script, sim, |g| m.chosen_names(g)).unwrap_or_default();
                    let done = finish(script, sim, code, how, |g| match &sheet {
                        lists::Sheet::Tags { now, .. } => now.apply(g),
                        lists::Sheet::Traits { now, .. } => now.apply(g),
                        lists::Sheet::Special { now, .. } => now.apply(g),
                    });
                    if done {
                        let what = if m.attributes() {
                            "attributes"
                        } else if code == menus::TAG_SKILLS {
                            "tag skills"
                        } else {
                            "traits"
                        };
                        info!("chargen: done, {what}: {}", list_or_none(&names));
                        st.answered = true;
                        event = Some(UiEvent::Accepted);
                    }
                }
                Op::Done => {
                    match &m.sheet {
                        lists::Sheet::Tags { now, .. } => info!("chargen: Done refused: {} of {} skills tagged", now.tagged.len(), now.count),
                        lists::Sheet::Special { now, .. } => info!("chargen: Done refused: {} points left", now.remaining()),
                        lists::Sheet::Traits { .. } => {}
                    }
                    event = Some(UiEvent::Refused);
                }
                _ => {}
            }
            // The chosen row moved (keys, wheel, pointer).
            if event.is_none() && m.selected != before.selected {
                event = Some(UiEvent::Focus);
            }
            st.dirty |= *m != before;
            event
        }
    }
}

enum View {
    Name(NameMenu),
    List(ListView),
}

/// What a menu drawn over the view is drawn for: the view's logical size, the safe insets,
/// the units' scale and the view's pixels (`crate::interface::view_px`); the level-up menu's
/// too.
pub(crate) type FrameKey = (Vec2, crate::touch_safe_area::SafeInsets, f32, (f32, f32));

#[allow(clippy::too_many_arguments)]
fn draw_menus(
    mut commands: Commands,
    mut st: ResMut<ChargenMenus>,
    roots: Query<Entity, With<ChargenRoot>>,
    script: Option<ResMut<ScriptState>>,
    sim: Option<ResMut<SimState>>,
    data: Option<Res<GameData>>,
    mut images: ResMut<Assets<Image>>,
    formats: Option<Res<CompressedImageFormatSupport>>,
    glyphs: Res<crate::pad::PadGlyphs>,
    traits: Option<Res<crate::tiles::trait_menu::TraitTiles>>,
    tags: Option<Res<crate::tiles::tag_menu::TagTiles>>,
    soft_keyboard: Option<Res<crate::soft_keyboard::SoftKeyboard>>,
    (windows, safe): (Query<&Window, With<PrimaryWindow>>, Option<Res<crate::touch_safe_area::SafeInsets>>),
    mut last_frame: Local<Option<FrameKey>>,
) {
    // The drawing's own decision, this frame's (`crate::tiles::trait_menu::drawn`): the menu
    // goes the frame its tiles draw, and comes back whole, its sheet as it stands, when they
    // cannot, and a menu the scripts put in its place is drawn at once. Off, this stays false.
    let game = script.as_ref().and_then(|s| s.rt.as_ref()).map(|rt| &rt.game);
    let tiled = traits.as_ref().is_some_and(|t| crate::tiles::trait_menu::drawn(t, st.traits_open(), game).is_some())
        || tags.as_ref().is_some_and(|t| crate::tiles::tag_menu::drawn(t, st.tags_open(), game).is_some());
    if tiled != st.tiles_draw {
        st.tiles_draw = tiled;
        st.dirty = true;
    }
    let view_px = windows.single().map_or(Vec2::new(1280.0, 720.0), |w| Vec2::new(w.width(), w.height()));
    let safe_insets = safe.as_deref().copied().unwrap_or_default();
    // The view's pixels too: the whole-pixel lines (`crate::interface::line`) and the Sharp
    // drawings are made for them, and a new resolution of the same logical size (another
    // monitor's scaling) keeps the rest.
    let frame_key = (view_px, safe_insets, crate::interface::unit_scale(), crate::interface::view_px());
    if st.open.is_some() && *last_frame != Some(frame_key) {
        st.dirty = true;
    }
    if !st.dirty {
        return;
    }
    st.dirty = false;
    *last_frame = Some(frame_key);
    for e in &roots {
        commands.entity(e).despawn();
    }
    if tiled {
        // No click goes past it [documented: trait_menu.xml, `stackingtype` `&no_click_past;`];
        // the tile pointer reads the cursor itself.
        let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
        commands.spawn((full, GlobalZIndex(crate::interface::TOP_MENU_Z), ChargenRoot)).with_children(|r| {
            r.spawn(crate::tiles::menus::modal_sheet());
        });
        return;
    }
    let (Some(mut script), Some(mut sim)) = (script, sim) else { return };
    let view = match st.open.as_ref() {
        None | Some(OpenMenu::Oblivion(_)) => return,
        Some(OpenMenu::Name(m)) => View::Name(m.clone()),
        Some(OpenMenu::List(m)) => match with_game(&mut script, &mut sim, |g| m.view(g)) {
            Some(v) => View::List(v),
            None => return,
        },
    };
    let bc = crate::interface::bc_supported(formats.as_deref());
    let st = st.into_inner();
    let kit = st.kit.get_or_make(|| draw::Kit::load(data.as_deref(), &mut images, bc));
    let mut c = draw::Ctx { kit, data: data.as_deref(), images: &mut images, bc, glyphs: &glyphs };
    let ime = soft_keyboard.is_some_and(|k| k.enabled);
    let fit = match &view {
        View::Name(m) => name::fit_layout(frame_key.2, view_px, safe_insets, m.size(), ime),
        // `lists::MAIN` is 1024 × 800, with list at x = -15, button hits to 1054, title at y = -10.
        View::List(_) => crate::interface::fit_centered_box(frame_key.2, view_px, safe_insets, 1088.0, 840.0),
    };
    let mut root = match &view {
        View::Name(_) => name::root_node(ime),
        View::List(_) => Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
    };
    if let Some((_, pad)) = fit {
        root.padding = pad;
    }
    let _units = fit.map(|(s, _)| crate::interface::units_at(s));
    let mut most = 0;
    commands.spawn((root, GlobalZIndex(crate::interface::TOP_MENU_Z), crate::interface::top_menu_backing(), ChargenRoot)).with_children(|r| match &view {
        View::Name(m) => name::spawn(r, m, &mut c),
        View::List(v) => most = lists::spawn(r, v, &mut c),
    });
    if let View::List(v) = &view {
        if most != st.text_most && most > 0 {
            info!("chargen: description of row {} runs {most} line(s) past its box; it scrolls (shown from line {})", v.selected, v.text_scroll.min(most));
        }
    }
    st.text_most = most;
}

/// [design, #2403] Synthetic logical/ineffective states for detector regressions.
#[cfg(feature = "report-test-support")]
#[doc(hidden)]
pub fn report_progress_fixture(step: usize) -> ChargenMenus {
    ChargenMenus {
        open: Some(OpenMenu::Name(NameMenu {
            text: if step >= 1 { "Synthetic name".into() } else { String::new() },
            hover_ok: step >= 2,
            prompt: String::new(),
            ok: String::new(),
            script: None,
            limit: 30,
        })),
        navigated: step as u32,
        ..Default::default()
    }
}

/// [design, #2403] Synthetic allocation sheet for each script character list.
#[cfg(feature = "report-test-support")]
#[doc(hidden)]
pub fn report_list_progress_fixture(code: u16, step: usize) -> ChargenMenus {
    let sheet = match code {
        menus::TRAITS => {
            let start = rules::TraitSheet { traits: vec![FormId(42), FormId(43)], chosen: Default::default(), max: 2, free: None };
            let mut now = start.clone();
            if step >= 3 {
                now.chosen.insert(FormId(42));
            }
            lists::Sheet::Traits { now, start, allowed: vec![true; 2] }
        }
        menus::TAG_SKILLS => {
            let start = rules::TagSheet { skills: vec![32, 33], tagged: Default::default(), count: 2, locked: Default::default() };
            let mut now = start.clone();
            if step >= 3 {
                now.tagged.insert(32);
            }
            lists::Sheet::Tags { now, start }
        }
        _ => {
            let start = rules::SpecialSheet::new([5; 7]);
            let mut now = start;
            if step >= 3 {
                now.values[0] += 1;
            }
            lists::Sheet::Special { now, start }
        }
    };
    ChargenMenus {
        open: Some(OpenMenu::List(ListMenu { code, sheet, selected: usize::from(step >= 1), scroll: usize::from(step >= 2), text_scroll: 0, hover: (step >= 4).then_some(ListButton::Done) })),
        navigated: step as u32,
        dirty: step >= 4,
        ..Default::default()
    }
}

/// [design, #2403] AddSPECIALPoints uses the tag-skill menu's attribute sheet.
#[cfg(feature = "report-test-support")]
#[doc(hidden)]
pub fn report_special_progress_fixture(step: usize) -> ChargenMenus {
    let mut c = report_list_progress_fixture(menus::LOVE_TESTER, step);
    if let Some(OpenMenu::List(m)) = &mut c.open {
        m.code = menus::TAG_SKILLS;
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_aid_reads() {
        let steps = parse_aid("5:pick:Four Eyes, 3:type:Six,4:clear,9:done,6:reset,7:raise:Luck").unwrap();
        assert!(steps.contains(&(7.0, Op::Pick("+Luck".into()))));
        assert_eq!(steps[0], (3.0, Op::Type("Six".into())));
        assert_eq!(steps[2], (5.0, Op::Pick("Four Eyes".into())));
        assert_eq!(steps.last().unwrap().1, Op::Done);
        assert!(parse_aid("1:jump").is_err());
    }

    #[test]
    fn a_tile_act_names_its_row_by_its_trait() {
        use fnv_game::chargen::TraitSheet;
        let sheet = TraitSheet { traits: vec![FormId(7), FormId(9)], chosen: Default::default(), max: 2, free: None };
        let m = ListMenu { code: menus::TRAITS, sheet: lists::Sheet::Traits { now: sheet.clone(), start: sheet, allowed: vec![true, true] }, selected: 0, scroll: 0, text_scroll: 0, hover: None };
        assert_eq!(tile_ops(&m, TileAct::Hover(FormId(9))), vec![(Op::Select(1), "pointer")]);
        assert_eq!(tile_ops(&m, TileAct::Click(FormId(9))), vec![(Op::Select(1), "pointer"), (Op::Click, "click")]);
        assert!(tile_ops(&m, TileAct::Click(FormId(5))).is_empty(), "a trait no longer on the sheet");
        assert_eq!(tile_ops(&m, TileAct::Done), vec![(Op::Done, "click")]);
        assert!(tile_ops(&m, TileAct::ButtonFocus).is_empty());
    }

    #[test]
    fn the_own_menus() {
        assert!(has_own_menu(menus::NAME) && has_own_menu(menus::TRAITS) && has_own_menu(menus::TAG_SKILLS) && has_own_menu(menus::LOVE_TESTER));
        assert!(!has_own_menu(menus::RACE) && !has_own_menu(menus::MESSAGE));
    }
    #[test]
    fn tag_tile_acts_resolve_skill_codes_and_special_stays_hand_built() {
        use fnv_game::chargen::{TagSheet, SpecialSheet};
        let tags = TagSheet { skills: vec![32, 35], tagged: Default::default(), locked: Default::default(), count: 4 };
        let menu = ListMenu { code: menus::TAG_SKILLS, sheet: lists::Sheet::Tags { now: tags.clone(), start: tags }, selected: 0, scroll: 0, text_scroll: 0, hover: None };
        assert_eq!(tile_ops(&menu, TileAct::SkillClick(35)), vec![(Op::Select(1), "pointer"), (Op::Click, "click")]);
        assert_eq!(tile_ops(&menu, TileAct::SkillHover(32)), vec![(Op::Select(0), "pointer")]);
        assert!(tile_ops(&menu, TileAct::Click(FormId(35))).is_empty());
        assert!(tile_ops(&menu, TileAct::SkillClick(99)).is_empty());
        let mut st = ChargenMenus { open: Some(OpenMenu::List(menu)), generation: 8, ..Default::default() };
        assert_eq!(st.tags_open().unwrap().generation, 8); assert!(st.traits_open().is_none());
        let special = SpecialSheet::new([5; 7]);
        st.open = Some(OpenMenu::List(ListMenu { code: menus::TAG_SKILLS, sheet: lists::Sheet::Special { now: special, start: special }, selected: 0, scroll: 0, text_scroll: 0, hover: None }));
        assert!(st.tags_open().is_none());
        let Some(OpenMenu::List(menu)) = st.open.as_ref() else { panic!("missing sheet") };
        assert!(tile_ops(menu, TileAct::SkillClick(32)).is_empty());
    }

    #[test]
    fn chargen_wheel_adjusts_special_attributes_when_enabled() {
        // Default off: scrolls as before.
        assert_eq!(chargen_wheel_ops(1.0, false, true, Some(ListButton::Plus(2))), vec![Op::Scroll(-1)]);
        // Enabled on SPECIAL attributes menu: raises/lowers hovered +/- attribute or selected row.
        assert_eq!(chargen_wheel_ops(1.0, true, true, Some(ListButton::Plus(2))), vec![Op::Adjust(Some(2), true)]);
        assert_eq!(chargen_wheel_ops(-2.0, true, true, Some(ListButton::Minus(5))), vec![Op::Adjust(Some(5), false), Op::Adjust(Some(5), false)]);
        assert_eq!(chargen_wheel_ops(1.0, true, true, None), vec![Op::Adjust(None, true)]);
        // Tag skills / traits still scroll.
        assert_eq!(chargen_wheel_ops(-1.0, true, false, None), vec![Op::Scroll(1)]);
    }

    #[test]
    fn the_trait_description_scrolls_by_its_arrows_and_the_wheel_over_it() {
        // #6552: the arrows beside the box scroll the text; the box itself takes no click.
        assert_eq!(button_op(ListButton::TextUp), Some(Op::ScrollText(-1)));
        assert_eq!(button_op(ListButton::TextDown), Some(Op::ScrollText(1)));
        assert_eq!(button_op(ListButton::Text), None);
        assert_eq!(button_op(ListButton::ScrollDown), Some(Op::Scroll(1)));
        // The wheel over the box (or its arrows) scrolls the text, whatever the tweak says.
        assert_eq!(chargen_wheel_ops(-1.0, false, false, Some(ListButton::Text)), vec![Op::ScrollText(1)]);
        assert_eq!(chargen_wheel_ops(2.0, true, false, Some(ListButton::TextUp)), vec![Op::ScrollText(-2)]);
        assert_eq!(chargen_wheel_ops(0.4, false, false, Some(ListButton::Text)), vec![]);
        // Anywhere else (the list, a button) it scrolls the list.
        assert_eq!(chargen_wheel_ops(-1.0, false, false, None), vec![Op::Scroll(1)]);
        assert_eq!(chargen_wheel_ops(1.0, false, false, Some(ListButton::Done)), vec![Op::Scroll(-1)]);
    }

    #[test]
    fn scrolling_the_trait_description_changes_only_the_text() {
        let traits: Vec<FormId> = (1..=16).map(FormId).collect();
        let sheet = rules::TraitSheet { traits, chosen: Default::default(), max: 2, free: None };
        let mut m = ListMenu { code: menus::TRAITS, sheet: lists::Sheet::Traits { now: sheet.clone(), start: sheet, allowed: vec![true; 16] }, selected: 0, scroll: 0, text_scroll: 0, hover: None };
        // The description reaches three lines past its box.
        let most = 3;
        for op in chargen_wheel_ops(-2.0, false, false, Some(ListButton::Text)) {
            move_in(&mut m, &op, most);
        }
        assert_eq!((m.text_scroll, m.scroll), (2, 0), "the wheel over the box scrolls the text, not the list");
        for _ in 0..2 {
            move_in(&mut m, &button_op(ListButton::TextDown).unwrap(), most);
        }
        assert_eq!((m.text_scroll, m.scroll), (3, 0), "no further than the text reaches");
        move_in(&mut m, &button_op(ListButton::TextUp).unwrap(), most);
        assert_eq!((m.text_scroll, m.scroll), (2, 0));
        for op in chargen_wheel_ops(-2.0, false, false, None) {
            move_in(&mut m, &op, most);
        }
        assert_eq!((m.text_scroll, m.scroll), (2, 2), "the wheel over the list scrolls the list");
        move_in(&mut m, &Op::Select(5), most);
        assert_eq!(m.text_scroll, 0, "another trait's text starts at its top");
    }

    #[test]
    fn custom_class_requires_distinct_choices() {
        let mut draft = ClassDraft { page: 1, ..default() };
        draft.toggle();
        draft.cursor = 1;
        draft.toggle();
        draft.page = 2;
        for i in 0..7 {
            draft.cursor = i;
            draft.toggle();
        }
        assert!(draft.selection().is_some());
        draft.toggle();
        assert!(draft.selection().is_none());
    }

}
