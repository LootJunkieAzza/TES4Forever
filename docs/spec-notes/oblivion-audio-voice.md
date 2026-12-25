# Oblivion: voice MP3 decoding, spatial voice playback and telemetry

Game: *The Elder Scrolls IV: Oblivion*. Covers Oblivion MP3 voice decoding and 48 kHz
resampling, spatial voice mixing, and opt-in read-only telemetry in
`engine/nvf-play/src/{sfx,voice}.rs`, `engine/nvf-oblivion/src/oblivion_telemetry.rs`,
and `engine/nvforever/src/main.rs`.

No session has captured the running original Oblivion executable: the choices below are
`[design]` or `[hypothesis]`, not claims of parity with the original game. New Vegas
voice playback and non-voice SFX decoding are unchanged.

## 1. Voice MP3 decoding and 48 kHz resampling (`engine/nvf-play/src/sfx.rs`, `voice.rs`)

- `PcmSound::from_encoded_with_hint` decodes an encoded audio buffer with a format
  extension hint (e.g. `"mp3"`), seekability, and gapless encoder-delay/padding trimming
  without altering sample amplitudes or edges (`from_encoded` for non-voice SFX stays
  unchanged) [design].
- `PcmSound::from_encoded_voice_with_hint` decodes voice buffers and runs edge/peak
  conditioning (`condition_voice_edges`): sample peaks above `0.99` are scaled to `0.99`,
  and abrupt non-zero leading/trailing edges (`|sample| > 0.01`) ramp over nominally
  `2` ms (`rate / 500`, clamped to `[1, frames / 2]` and at most `96` frames) [design].
- `PcmSound::resampled` resamples interleaved PCM to `48_000` Hz using a 256-phase
  8-tap Lanczos-4 polyphase sinc table, scaling output if the resampled sample peak
  exceeds `0.99` [design].
- If Oblivion MP3 PCM decoding fails, `voice.rs` logs a warning naming the file path and
  error and falls back to `main`'s streaming `AudioSource` path [design].

## 2. Oblivion voice loudness, spatial panning, occlusion and reverb (`engine/nvf-play/src/voice.rs`)

- **Base gain**: `OBLIVION_VOICE_BASE_GAIN = 0.776` (`10^(-2.2 / 20) ≈ 0.776`, `-2.2 dB`
  linear trim) applied to Oblivion's peak-normalized (`0.99`) 48 kHz voice bus so
  dialogue balances cleanly against ambient, SFX, and music headroom without bus clipping
  when multiple voices overlap [design].
- **Spatial distance falloff**: `OBLIVION_DIALOG_MIN_DISTANCE = 250.0` units `[design]`;
  beyond it, gain follows `sqrt(min / distance) × (1 − (distance − min) / (max − min))`
  out to `DIALOG_MAX_DISTANCE = 2000.0` [hypothesis].
- **Stereo center blend**: 3D Oblivion voice pan gains blend `OBLIVION_VOICE_STEREO_CENTER_BLEND = 0.50`
  toward the L/R channel mean [design; hypothesis pending capture].
- **Conversation and 2D lines**: both active conversation lines and `Say` `is2D` (`two_d`)
  lines stay centered at `[1.0, 1.0]` across frames (`playback_pan`) and bypass 3D
  occlusion muffling (`should_track_voice_occlusion`) [design]. Held TES4 lines mute to
  `[0.0, 0.0]` while paused and resume through the pan ramp [design].
- **Reverb**: Oblivion voices respect `VoiceSettings::reverb` (not overridden off).

## 3. Opt-in read-only telemetry (`engine/nvf-oblivion/src/oblivion_telemetry.rs`)

- Disabled by default (`is_enabled() == false`); enabled only when `--telemetry-jsonl`,
  `NVF_OBL_TELEMETRY_LOG`, or `NVF_TELEMETRY_JSONL` is set on Oblivion (plus optional
  `NVF_OBL_PCM_TAP_DIR` for 16-bit PCM WAV taps) [design].
- Every log path, tap directory, and WAV file path is checked with
  `fnv_install::guard_write` before any directory creation or file write so the game
  folder can never be written [design].
- Emits only measured runtime values: `screen_state` (`title_menu`, `racemenu`,
  `chargen_menu`, `pause`, `inventory_menu`, `gameplay`), `options_state` (live
  `OblivionUiSettings` / `OblivionExtraSettings` values on change), `location_changed`
  (`world_form_id`, `interior_cell_form_id`, `is_exterior`, `initial` — no inferred
  console-travel or auto-start cause), `racemenu_selection` (`selected_race_index`,
  `female`), `audio_idle_summary` (`spoken_lines_active`, `lip_sync_active_fraction`),
  `voice_pcm_tap`, `actor_trace_sample` (either caller-provided
  `NVF_OBL_TELEMETRY_WATCH_REFS` hex FormIDs or the player plus up to `8` nearest
  enabled actors in the current loaded space within `4096` u, reporting equipped
  `WEAP` only — zero hardcoded content FormIDs), `nearby_creature_summary`
  (`nearby_creature_count`, `mean_distance_units`, `species_distribution` in the
  current exterior worldspace), `spell_cast`, `block_event` (live measured damage
  reduction fraction, attacker recoil, and defender stagger from
  `OblivionCombatState::resolve_incoming_hit`), and `weapon_state_sample` [design].

## 4. To settle

- Measure Oblivion's original dialogue loudness, distance attenuation curve, and stereo
  panning width once an in-game audio capture harness exists.
