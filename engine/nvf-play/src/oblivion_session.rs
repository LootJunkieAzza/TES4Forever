use crate::{PlayState, script::ScriptState, wait::RestEnded};
use bevy::prelude::*;

fn capture_flag(arg: &str) -> bool {
    matches!(
        arg.split('=').next(),
        Some(
            "--screenshot"
                | "--run-seconds"
                | "--pilot"
                | "--pilot-batch"
                | "--pilot-follow"
                | "--timelapse"
                | "--frame-json"
        )
    )
}

/// Unattended capture policy applies to every game, including scripted FNV runs.
pub fn capture() -> bool {
    static ACTIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ACTIVE.get_or_init(|| {
        std::env::var_os("NVF_PLAY_TEST_SCRIPT").is_some()
            || std::env::args_os().any(|a| a.to_str().is_some_and(capture_flag))
    })
}

/// Drop native motion before Bevy accumulates it for look, sway and free cameras.
pub fn install_capture_guard(app: &mut App) {
    if capture() {
        app.add_systems(PreUpdate, discard_motion.before(bevy::input::InputSystems));
    }
}

fn discard_motion(mut events: ResMut<Messages<bevy::input::mouse::MouseMotion>>) {
    events.clear();
}

fn eligible(rest: &RestEnded, player: &fnv_game::oblivion_rpg::OblivionCharacterState) -> bool {
    rest.sleep && rest.hours > 0 && player.can_level_up()
}

pub(crate) fn after_sleep(
    mut ended: MessageReader<RestEnded>,
    mut script: Option<ResMut<ScriptState>>,
    mut next: Option<ResMut<NextState<PlayState>>>,
) {
    let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else {
        ended.clear();
        return;
    };
    let mut open = false;
    for rest in ended.read() {
        open |= rt
            .game
            .player
            .oblivion
            .as_ref()
            .is_some_and(|p| eligible(rest, p));
    }
    if open {
        rt.game.open_menu(fnv_game::game::menus::LEVEL_UP);
        if let Some(state) = next.as_deref_mut() {
            state.set(PlayState::Menu);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bed_only_after_ten_major_gains() {
        let mut p = fnv_game::oblivion_rpg::OblivionCharacterState {
            major_skill_ups_since_level: 9,
            ..default()
        };
        let bed = RestEnded {
            sleep: true,
            hours: 1,
        };
        assert!(!eligible(&bed, &p));
        for gains in [10, 11] {
            p.major_skill_ups_since_level = gains;
            assert!(eligible(&bed, &p));
            assert!(!eligible(
                &RestEnded {
                    sleep: false,
                    hours: 1
                },
                &p
            ));
            assert!(!eligible(
                &RestEnded {
                    sleep: true,
                    hours: 0
                },
                &p
            ));
        }
    }

    #[test]
    fn native_motion_never_reaches_accumulation() {
        use bevy::input::mouse::{AccumulatedMouseMotion, MouseMotion};
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin)
            .add_systems(PreUpdate, discard_motion.before(bevy::input::InputSystems));
        app.world_mut()
            .write_message(MouseMotion { delta: Vec2::ONE });
        app.update();
        assert_eq!(
            app.world().resource::<AccumulatedMouseMotion>().delta,
            Vec2::ZERO
        );
    }

    #[test]
    fn unattended_flags_are_exact() {
        for flag in [
            "--pilot",
            "--screenshot=x",
            "--run-seconds",
            "--pilot-batch",
        ] {
            assert!(capture_flag(flag));
        }
        assert!(!capture_flag("--play"));
        assert!(!capture_flag("--pilot-speed"));
    }

    #[test]
    fn misc_archive_is_base_only_in_tes4() {
        assert!(fnv_vfs::is_game_archive_for("Oblivion - Misc.bsa", true));
        assert!(!fnv_vfs::is_game_archive_for("Oblivion - Misc.bsa", false));
        assert!(!fnv_vfs::is_game_archive_for("CustomHUD.bsa", true));
    }
}
