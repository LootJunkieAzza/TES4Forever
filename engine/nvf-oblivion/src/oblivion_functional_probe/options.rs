//! Drive normal title hit testing and sample the live options command consumer.
use super::*;
use crate::oblivion_options::*;
use nvf_play::{
    main_menu::{Entry, EntryNode, MainMenu},
    pause::Page,
    ui_pointer::PointerState,
};

fn title(r: &ProbeRunner) -> Option<Entry> {
    if r.stage != StepStage::Drive || r.request.phase != "story" {
        return None;
    }
    match r.request.steps.get(r.cursor)?.id.as_str() {
        "title_load" => Some(Entry::Load),
        "title_options" => Some(Entry::Settings),
        "title_new" => Some(Entry::New),
        "title_quit" => Some(Entry::Quit),
        _ => None,
    }
}

pub(super) fn pointer(
    r: Option<Res<ProbeRunner>>,
    menu: Option<Res<MainMenu>>,
    nodes: Query<(
        &EntryNode,
        &UiGlobalTransform,
        &ComputedNode,
        &InheritedVisibility,
    )>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
) {
    let Some(r) = r else { return };
    let Some(entry) = title(&r) else { return };
    if r.ticks == 2 {
        buttons.release(MouseButton::Left);
        return;
    }
    if r.ticks > 1 || !menu.is_some_and(|m| m.open && entry.enabled(m.saves, m.coop)) {
        return;
    }
    let Some((_, t, _, _)) = nodes.iter().find(|(e, _, node, visible)| {
        Entry::ALL.get(e.0) == Some(&entry) && visible.get() && node.size().min_element() > 0.
    }) else {
        return;
    };
    if let Ok(mut w) = windows.single_mut() {
        w.set_physical_cursor_position(Some(t.translation.into()));
        // Quit immediately exits in this version. Never consume the run.
        if r.ticks == 1 && entry != Entry::Quit {
            buttons.press(MouseButton::Left);
        }
    }
}

pub(super) fn picked(
    r: Option<ResMut<ProbeRunner>>,
    nodes: Query<(&EntryNode, &PointerState), Changed<PointerState>>,
) {
    let Some(mut r) = r else { return };
    let Some(entry) = title(&r) else { return };
    for (node, state) in &nodes {
        if Entry::ALL.get(node.0) != Some(&entry) {
            continue;
        }
        let key = match state {
            PointerState::Hovered => "hover",
            PointerState::Pressed => "click",
            PointerState::None => continue,
        };
        let label = crate::oblivion_title::title_entry_label(entry).to_ascii_lowercase();
        r.step_fields.insert(key.into(), json!(label));
    }
}

pub(super) fn view(world: &World, id: &str, out: &mut Map<String, Value>) {
    if !id.starts_with("title_") {
        return;
    }
    let value = if world
        .get_resource::<nvf_play::intro::Intro>()
        .is_some_and(|i| i.is_playing())
    {
        "intro"
    } else if world
        .get_resource::<OblivionOptionsState>()
        .is_some_and(|m| m.open)
    {
        "options"
    } else if matches!(world.get_resource::<Page>(), Some(Page::Load { .. })) {
        "saves"
    } else if world.get_resource::<MainMenu>().is_some_and(|m| m.open) {
        "main"
    } else {
        return;
    };
    out.insert("view".into(), json!(value));
}

// The three platform-specific controller axes and rumble have no corresponding
// controls. Never substitute the mouse sliders for them.
fn control(id: &str) -> Option<(OptionsPage, OptionId, &'static str)> {
    let key = id.strip_prefix("opt_")?;
    let rows:[(OptionsPage,&[OptionId],&str);4]=[
        (OptionsPage::Video,&VIDEO_OPTIONS,"video_resolution video_gamma video_texsize video_tree_lod video_actor_lod video_item_lod video_object_lod video_grass video_viewdist video_LOD video_distbuild video_disttrees video_intshad video_extshad video_self_shadows video_grass_shadows video_canopy video_shadow_filter video_speclight video_hdr video_bloom video_water_detail video_water_reflections video_water_displacement video_window_reflections video_blood video_antialias"),
        (OptionsPage::Audio,&AUDIO_OPTIONS,"audio_master audio_voice audio_effect audio_foot audio_music"),
        (OptionsPage::Controls,&CONTROLS_OPTIONS,"controls_sensitivity controls_invert_y controls_left_stick"),
        (OptionsPage::Gameplay,&GAMEPLAY_OPTIONS,"gameplay_difficulty gameplay_general_subtitles gameplay_dialogue_subtitles gameplay_crosshair gameplay_rest_save gameplay_wait_save gameplay_travel_save")
    ];
    for (page, ids, names) in rows {
        if let Some((name, option)) = names
            .split_whitespace()
            .zip(ids)
            .find(|(name, _)| *name == key)
        {
            return Some((page, *option, name));
        }
    }
    None
}

fn same(a: &OptionSnapshot, b: &OptionSnapshot) -> bool {
    a.id == b.id
        && a.value_text == b.value_text
        && a.bool_val == b.bool_val
        && (a.slider_frac - b.slider_frac).abs() < 0.00001
}
#[derive(Default)]
pub(super) struct Trial {
    before: Option<OptionSnapshot>,
    changed: Option<OptionSnapshot>,
    direction: i32,
    phase: u8,
}
impl Trial {
    pub(super) fn drive(
        &mut self,
        world: &mut World,
        id: &str,
        tick: u16,
        out: &mut Map<String, Value>,
    ) -> bool {
        let Some((page, key, name)) = control(id) else {
            return true;
        };
        if !world
            .get_resource::<OblivionOptionsState>()
            .is_some_and(|s| s.open)
        {
            if tick == 1 {
                if let Some(mut req) = world.get_resource_mut::<nvf_play::pause::PageRequest>() {
                    req.0 = Some(Page::Settings { selected: None });
                }
            }
            return tick >= 12;
        }
        let value = snapshot_option(world, key);
        let mut state = world.resource_mut::<OblivionOptionsState>();
        match self.phase {
            0 => {
                state.set_page(page);
                self.phase = 1;
            }
            1 => {
                if !state.snapshot(key).is_some_and(|v| same(v, &value)) {
                    return tick >= 12;
                }
                out.insert("control".into(), json!(name));
                self.direction = if value.slider_frac > 0.5 { -1 } else { 1 };
                state.pending.push(OptionCommand::Step(key, self.direction));
                self.before = Some(value);
                self.phase = 2;
            }
            2 => {
                let changed = !same(&value, self.before.as_ref().unwrap());
                out.insert("changed".into(), json!(changed));
                out.insert(
                    "applied".into(),
                    json!(
                        changed
                            && state.pending.is_empty()
                            && state.snapshot(key).is_some_and(|v| same(v, &value))
                    ),
                );
                if !changed {
                    return true;
                }
                self.changed = Some(value);
                state.set_page(OptionsPage::Hub);
                self.phase = 3;
            }
            3 => {
                state.set_page(page);
                self.phase = 4;
            }
            4 => {
                let before = self.before.as_ref().unwrap();
                out.insert(
                    "reopened".into(),
                    json!(
                        state.page == page
                            && state
                                .snapshot(key)
                                .is_some_and(|v| same(v, self.changed.as_ref().unwrap()))
                    ),
                );
                if !same(&value, before) {
                    state.pending.push(match key.widget() {
                        ControlWidget::Slider => OptionCommand::SetSlider(key, before.slider_frac),
                        ControlWidget::Toggle => OptionCommand::Toggle(key),
                        ControlWidget::Choice => OptionCommand::Step(key, -self.direction),
                    });
                }
                self.phase = 5;
            }
            _ => {
                out.insert(
                    "restored".into(),
                    json!(same(&value, self.before.as_ref().unwrap())),
                );
                return true;
            }
        }
        false
    }
}

#[test]
fn distinct_input_devices_and_video_rows() {
    assert_eq!(control("opt_video_LOD").unwrap().1, OptionId::DistantLand);
    assert_eq!(control("opt_audio_voice").unwrap().1, OptionId::VoiceVolume);
    assert!(control("opt_xcontrols_invert_y").is_none());
}
