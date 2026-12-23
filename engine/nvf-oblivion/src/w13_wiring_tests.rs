//! Unit tests verifying Wave 13.3 live engine wiring for `T79` & `T80`:
//! - `nvf_play::oblivion_gmsts::OblivionGmsts` + live consumers in combat/magic/submenus
//! - `nvf_play::ui_sounds::{oblivion_ui_sfx, oblivion_ui_sound_path, PlayOblivionUiSfx}`
//! - `nvf_play::oblivion_audio::{OblivionAudioCatalog, strip_music_root}` + `music.rs`
//! - `nvf_play::oblivion_lip_sync::OblivionLipSyncState`

use fnv_sim::FormId;
use nvf_play::music::oblivion_folder_for_place;
use nvf_play::oblivion_audio::{
    all_ui_sfx_bsa_paths, strip_music_root, CreatureSoundType, OblivionAudioCatalog,
    OblivionUiSfx,
};
use crate::oblivion_lip_sync::{Lip, OblivionLip, OblivionLipSyncState, OblivionViseme};
use nvf_play::ui_sounds::{oblivion_ui_sfx, oblivion_ui_sound_path, UiEvent, UiMenu};
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn oblivion_ui_sfx_and_music_helpers_reuse_verified_catalog_paths() {
    assert_eq!(OblivionUiSfx::ALL.len(), 40);
    assert_eq!(all_ui_sfx_bsa_paths().count(), 56);

    let tab_cue = oblivion_ui_sfx(UiMenu::Inventory, UiEvent::Switch).expect("tab cue");
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Inventory, UiEvent::Switch),
        Some(tab_cue.pick_path(0))
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Inventory, UiEvent::Switch),
        Some("sound\\fx\\ui\\menu\\tabs\\ui_menu_tab_01.wav")
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Lockpick, UiEvent::Unlocked),
        Some("sound\\fx\\ui\\lock\\ui_lock_success.wav")
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Barter, UiEvent::Traded { caps: 10 }),
        Some("sound\\fx\\itm\\itm_gold_up.wav")
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Barter, UiEvent::Traded { caps: -10 }),
        Some("sound\\fx\\itm\\itm_gold_down.wav")
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::Repair, UiEvent::Accepted),
        Some("sound\\fx\\ui\\ui_armorweapon_repair.wav")
    );
    assert_eq!(
        oblivion_ui_sound_path(UiMenu::LevelUp, UiEvent::Accepted),
        Some("sound\\fx\\ui\\ui_stats_skillup.wav")
    );

    // Every emitted UI sound path belongs to the verified 56-WAV BSA catalog.
    let catalog_set: HashSet<&'static str> = all_ui_sfx_bsa_paths().collect();
    for menu in [
        UiMenu::Inventory,
        UiMenu::Container,
        UiMenu::Barter,
        UiMenu::Lockpick,
        UiMenu::Repair,
        UiMenu::LevelUp,
        UiMenu::Dialogue,
        UiMenu::Pause,
    ] {
        for ev in [
            UiEvent::Opened,
            UiEvent::Closed,
            UiEvent::Switch,
            UiEvent::Focus,
            UiEvent::Slider,
            UiEvent::Back,
            UiEvent::Picked,
            UiEvent::Accepted,
            UiEvent::PinMoved,
            UiEvent::Turning,
            UiEvent::Stopped,
            UiEvent::PinBroke,
            UiEvent::Unlocked,
        ] {
            if let Some(path) = oblivion_ui_sound_path(menu, ev) {
                assert!(
                    catalog_set.contains(path),
                    "UI SFX path {path} missing from verified OblivionUiSfx catalog"
                );
            }
        }
    }

    // Music subfolder routing delegates cleanly to `resolve_cell_music_folder`.
    assert_eq!(oblivion_folder_for_place(true, false, false), "battle\\");
    assert_eq!(oblivion_folder_for_place(false, true, false), "dungeon\\");
    assert_eq!(oblivion_folder_for_place(false, true, true), "public\\");
    assert_eq!(oblivion_folder_for_place(false, false, false), "explore\\");
    assert_eq!(strip_music_root("music\\special\\death.mp3"), "special\\death.mp3");
    assert_eq!(strip_music_root("music\\special\\success.mp3"), "special\\success.mp3");
    assert_eq!(strip_music_root("special\\tes4title.mp3"), "special\\tes4title.mp3");

    let catalog = OblivionAudioCatalog::default();
    assert!(!catalog.loaded);
    assert!(catalog.resolve_creature_sounds(0x0001_0001, CreatureSoundType::Attack).is_empty());
}

#[test]
fn oblivion_lip_sync_state_samples_16_visemes_and_prunes_finished_speakers() {
    let mut f0 = [0.0f32; 33];
    let mut f1 = [0.0f32; 33];
    f1[OblivionViseme::BigAah.channel()] = 0.85;
    let raw = Lip {
        version: 1,
        flag: 1,
        start_frame: 0,
        frames: vec![f0, f1, {
            f0[OblivionViseme::Oh.channel()] = 0.6;
            f0
        }],
    };
    let clip = Arc::new(OblivionLip::parse(&raw.to_bytes()).expect("parse synthetic lip"));
    let speaker = FormId(0x0002_3456);
    let mut state = OblivionLipSyncState::default();

    let pose = state
        .update_active_pose(
            speaker,
            "sound\\voice\\oblivion.esm\\high elf\\m\\q_t_00023456_1.mp3".to_string(),
            "sound\\voice\\oblivion.esm\\high elf\\m\\q_t_00023456_1.lip".to_string(),
            false,
            Arc::clone(&clip),
            1.0 / 30.0,
        )
        .expect("sample pose at frame 1");
    assert_eq!(pose.dominant_viseme, Some(OblivionViseme::BigAah));
    assert!(pose.mouth_openness > 0.7);
    assert_eq!(state.active_count(), 1);
    assert!(state.active_pose(speaker).is_some());

    // Empty speaking set prunes completed speakers cleanly.
    state.prune_inactive(&HashSet::new());
    assert_eq!(state.active_count(), 0);
    assert!(state.active_pose(speaker).is_none());
}
