//! Native Oblivion (TES4) Bevy state, pure render/AI/world/combat/magic helpers,
//! standalone systems, and unit tests decoupled from monolithic `nvforever`.
//!
//! Keeping Oblivion Bevy state, helpers, and unit tests here avoids relinking the
//! ~450 MB `nvforever --lib` test binary during Oblivion iteration.

pub mod ai;
pub mod ai_save_plugin;
mod oblivion_flip_anim;
pub use oblivion_flip_anim::OblivionFlipAnimPlugin;
pub mod combat_render;
pub mod magic_render;
#[cfg(test)]
mod w13_wiring_tests;
pub mod world;
pub mod landscape;
