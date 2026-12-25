//! Offline save-format converters (`.fos` + `.nvse` and `.ess` -> native `.nvfsave` snapshots).

pub mod ess_convert;
pub mod fos_convert;

#[cfg(test)]
#[path = "../../fnv-game/tests/common/mod.rs"]
mod common;
