//! Read-only parser foundation for classic TES4 Oblivion save files (`.ess`).
//!
//! Layout follows the public TES4 save specification
//! `[documented: UESPWiki Tes4Mod:Save_File_Format]`:
//!
//! ```text
//! file_header:
//!   magic             [u8; 12]    b"TES4SAVEGAME"
//!   major_version     u8
//!   minor_version     u8
//!   exe_time          SYSTEMTIME  16 bytes (8 x u16 LE)
//! save_header:
//!   header_version    u32 LE
//!   save_header_size  u32 LE      byte count starting at save_num through screenshot data
//!   save_num          u32 LE
//!   pc_name           bstring     u8 len + cp1252 bytes (typically NUL-terminated)
//!   pc_level          u16 LE
//!   pc_location       bstring     u8 len + cp1252 bytes (typically NUL-terminated)
//!   game_days         f32 LE
//!   game_ticks        u32 LE
//!   game_time         SYSTEMTIME  16 bytes
//!   screenshot_size   u32 LE      8 + 3 * width * height
//!   screenshot_width  u32 LE
//!   screenshot_height u32 LE
//!   screenshot_rgb    [u8; 3 * width * height]
//! plugins:
//!   plugins_count     u8
//!   plugins           plugins_count * (u8 len + cp1252 bytes)
//! body directory (immediately after plugins):
//!   form_ids_offset   u32 LE      absolute offset to form_ids table
//!   records_num       u32 LE      change record count
//!   next_object_id    u32 LE      next dynamic FormID
//!   world_id          u32 LE      current worldspace FormID
//!   world_x           i32 LE
//!   world_y           i32 LE
//!   pc_location_cell  u32 LE      current cell FormID
//!   pc_pos            [f32; 3]    player X, Y, Z position
//!   globals_num       u16 LE
//!   globals           globals_num * (iref: u32 LE, value: f32 LE)
//! ...
//! at form_ids_offset:
//!   form_ids_num      u32 LE
//!   form_ids          [u32 LE; form_ids_num]
//! at world_spaces_offset (= form_ids_offset + 4 + 4 * form_ids_num):
//!   world_spaces_num  u32 LE
//!   world_spaces      [u32 LE; world_spaces_num]
//! ```
//!
//! All parsing is strictly bounds-checked with checked integer arithmetic and explicit
//! allocation caps so arbitrary/malformed bytes return [`EssError`] without panicking.

use crate::{Place, PluginEntry, SaveGameKind, SaveHeader, SaveKind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// 12-byte magic signature at the start of every classic TES4 Oblivion `.ess` file.
pub const ESS_MAGIC: &[u8; 12] = b"TES4SAVEGAME";

/// File extension for classic TES4 Oblivion saves (without leading dot).
pub const ESS_EXTENSION: &str = "ess";

/// Size of a Windows `SYSTEMTIME` structure in bytes (`8 x u16 LE`).
pub const SYSTEMTIME_BYTES: usize = 16;

/// [design] Safety cap for reading an `.ess` file from disk (256 MiB).
pub const MAX_ESS_BYTES: u64 = 256 * 1024 * 1024;

/// [design] Safety cap for embedded raw RGB screenshot pixel bytes (16 MiB).
pub const MAX_SCREENSHOT_BYTES: usize = 16 * 1024 * 1024;

/// [design] Safety cap for embedded screenshot width or height in pixels.
pub const MAX_SCREENSHOT_DIM: u32 = 4096;

/// Errors returned while reading or parsing a TES4 `.ess` file.
#[derive(Debug, thiserror::Error)]
pub enum EssError {
    #[error("I/O error reading .ess file: {0}")]
    Io(#[from] std::io::Error),
    #[error("file exceeds {MAX_ESS_BYTES}-byte safety limit ({0} bytes)")]
    TooLarge(u64),
    #[error("bad .ess magic (expected \"TES4SAVEGAME\")")]
    BadMagic,
    #[error("unexpected end of .ess data at offset {offset} (needed {needed} bytes, {available} available)")]
    Truncated {
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("invalid screenshot header: {0}")]
    InvalidScreenshot(String),
    #[error("invalid save_header_size {save_header_size} (parsed {parsed} bytes, {available} available)")]
    InvalidHeaderSize {
        save_header_size: u32,
        parsed: usize,
        available: usize,
    },
    #[error("arithmetic overflow while parsing {0}")]
    Overflow(&'static str),
    #[error("invalid table offset for {table}: offset {offset} out of bounds for {file_len}-byte buffer")]
    InvalidOffset {
        table: &'static str,
        offset: usize,
        file_len: usize,
    },
    #[error("{table} entry count {count} exceeds remaining buffer ({remaining} bytes, {stride} bytes/entry)")]
    CountOutOfBounds {
        table: &'static str,
        count: u64,
        remaining: usize,
        stride: usize,
    },
}

/// Windows `SYSTEMTIME` stored in `.ess` headers (`16` bytes, 8 little-endian `u16` fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EssSystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

impl EssSystemTime {
    /// Decodes a 16-byte little-endian `SYSTEMTIME`.
    pub fn from_le_bytes(bytes: [u8; SYSTEMTIME_BYTES]) -> Self {
        let word = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        Self {
            year: word(0),
            month: word(2),
            day_of_week: word(4),
            day: word(6),
            hour: word(8),
            minute: word(10),
            second: word(12),
            milliseconds: word(14),
        }
    }

    /// Encodes this timestamp as a 16-byte little-endian `SYSTEMTIME`.
    pub fn to_le_bytes(self) -> [u8; SYSTEMTIME_BYTES] {
        let mut out = [0u8; SYSTEMTIME_BYTES];
        let words = [
            self.year,
            self.month,
            self.day_of_week,
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.milliseconds,
        ];
        for (i, w) in words.into_iter().enumerate() {
            out[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
        }
        out
    }
}

/// One global variable entry `(iref, value)` from the `.ess` body header.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EssGlobal {
    pub iref: u32,
    pub value: f32,
}

/// Parsed TES4 `.ess` header (file header, save header, thumbnail RGB, and plugin list).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EssHeader {
    pub major_version: u8,
    pub minor_version: u8,
    pub exe_time: EssSystemTime,
    pub header_version: u32,
    pub save_header_size: u32,
    pub save_num: u32,
    pub pc_name: String,
    pub pc_level: u16,
    pub pc_location: String,
    pub game_days: f32,
    pub game_ticks: u32,
    pub game_time: EssSystemTime,
    pub screenshot_size: u32,
    pub screenshot_width: u32,
    pub screenshot_height: u32,
    pub screenshot_rgb: Vec<u8>,
    pub plugins_count: u8,
    pub plugins: Vec<String>,
    /// Byte offset immediately following the plugin list (start of the body directory).
    pub body_offset: usize,
}

/// Summary of an Oblivion `.ess` file combining [`EssHeader`] with body directory offsets
/// and table counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EssSummary {
    pub header: EssHeader,
    pub form_ids_offset: u32,
    pub world_spaces_offset: Option<u32>,
    pub change_records_count: u32,
    pub next_object_id: u32,
    pub world_id: u32,
    pub world_x: i32,
    pub world_y: i32,
    pub pc_location_cell: u32,
    pub pc_pos: [f32; 3],
    pub global_count: u16,
    pub globals: Vec<EssGlobal>,
    pub form_ids_count: Option<u32>,
    pub world_spaces_count: Option<u32>,
}

impl EssSummary {
    /// Builds a skeleton [`SaveHeader`] tagged as [`SaveGameKind::Oblivion`] from this
    /// `.ess` summary (for the load list / Wave 2 importer bridge).
    pub fn to_save_header(&self) -> SaveHeader {
        let mut h = SaveHeader::new(SaveKind::Manual).with_game_kind(SaveGameKind::Oblivion);
        h.play_seconds = f64::from(self.header.game_ticks) / 1000.0;
        h.game_year = u32::from(self.header.game_time.year);
        h.game_month = u32::from(self.header.game_time.month);
        h.game_day = u32::from(self.header.game_time.day);
        h.game_hour = f32::from(self.header.game_time.hour)
            + f32::from(self.header.game_time.minute) / 60.0
            + f32::from(self.header.game_time.second) / 3600.0;
        h.game_days_passed = Some(self.header.game_days);
        h.player_name = self.header.pc_name.clone();
        h.level = u32::from(self.header.pc_level).max(1);
        h.location = self.header.pc_location.clone();
        h.place = Place {
            world: (self.world_id != 0).then_some(self.world_id),
            interior: (self.world_id == 0 && self.pc_location_cell != 0).then_some(self.pc_location_cell),
            feet: self.pc_pos,
            heading_deg: 0.0,
            pitch_deg: 0.0,
        };
        h.plugins = self
            .header
            .plugins
            .iter()
            .map(|name| PluginEntry { name: name.clone(), size: 0 })
            .collect();
        h
    }
}

/// Bounds-checked little-endian cursor over an immutable byte slice.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], pos: usize) -> Self {
        Self { bytes, pos }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], EssError> {
        let end = self.pos.checked_add(n).ok_or(EssError::Overflow("cursor position"))?;
        if end > self.bytes.len() {
            return Err(EssError::Truncated {
                offset: self.pos,
                needed: n,
                available: self.remaining(),
            });
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, EssError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, EssError> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn u32(&mut self) -> Result<u32, EssError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn i32(&mut self) -> Result<i32, EssError> {
        Ok(self.u32()? as i32)
    }

    fn f32(&mut self) -> Result<f32, EssError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn system_time(&mut self) -> Result<EssSystemTime, EssError> {
        let s = self.take(SYSTEMTIME_BYTES)?;
        let mut buf = [0u8; SYSTEMTIME_BYTES];
        buf.copy_from_slice(s);
        Ok(EssSystemTime::from_le_bytes(buf))
    }

    /// Reads a TES4 `.ess` `bstring`: `u8` length followed by that many Windows-1252 bytes.
    /// Any trailing NUL inside the byte slice is stripped via `cp1252::decode_z`.
    fn bstring(&mut self) -> Result<String, EssError> {
        let len = usize::from(self.u8()?);
        let raw = self.take(len)?;
        Ok(fnv_util::cp1252::decode_z(raw))
    }
}

/// Parses the header (file header, save header, thumbnail RGB, and plugin list) of a
/// classic TES4 Oblivion `.ess` file from bytes.
pub fn parse_ess_header(bytes: &[u8]) -> Result<EssHeader, EssError> {
    let mut cur = Cursor::new(bytes, 0);

    let magic = cur.take(ESS_MAGIC.len())?;
    if magic != ESS_MAGIC {
        return Err(EssError::BadMagic);
    }
    let major_version = cur.u8()?;
    let minor_version = cur.u8()?;
    let exe_time = cur.system_time()?;

    let header_version = cur.u32()?;
    let save_header_size = cur.u32()?;
    let save_header_start = cur.pos;
    let save_header_end = save_header_start
        .checked_add(usize::try_from(save_header_size).map_err(|_| EssError::Overflow("save_header_size"))?)
        .ok_or(EssError::Overflow("save_header_end"))?;
    if save_header_end > bytes.len() {
        return Err(EssError::InvalidHeaderSize {
            save_header_size,
            parsed: 0,
            available: bytes.len().saturating_sub(save_header_start),
        });
    }

    let save_num = cur.u32()?;
    let pc_name = cur.bstring()?;
    let pc_level = cur.u16()?;
    let pc_location = cur.bstring()?;
    let game_days = cur.f32()?;
    let game_ticks = cur.u32()?;
    let game_time = cur.system_time()?;

    let screenshot_size = cur.u32()?;
    let screenshot_width = cur.u32()?;
    let screenshot_height = cur.u32()?;

    if screenshot_width > MAX_SCREENSHOT_DIM || screenshot_height > MAX_SCREENSHOT_DIM {
        return Err(EssError::InvalidScreenshot(format!(
            "dimensions {screenshot_width}x{screenshot_height} exceed {MAX_SCREENSHOT_DIM}"
        )));
    }
    let pixel_count = usize::try_from(screenshot_width)
        .ok()
        .and_then(|w| usize::try_from(screenshot_height).ok().and_then(|h| w.checked_mul(h)))
        .ok_or(EssError::Overflow("screenshot pixel count"))?;
    let rgb_len = pixel_count
        .checked_mul(3)
        .ok_or(EssError::Overflow("screenshot RGB byte count"))?;
    if rgb_len > MAX_SCREENSHOT_BYTES {
        return Err(EssError::InvalidScreenshot(format!(
            "RGB payload {rgb_len} bytes exceeds {MAX_SCREENSHOT_BYTES}-byte limit"
        )));
    }
    let expected_ss_size = 8usize
        .checked_add(rgb_len)
        .ok_or(EssError::Overflow("screenshot_size"))?;
    if usize::try_from(screenshot_size).ok() != Some(expected_ss_size) {
        return Err(EssError::InvalidScreenshot(format!(
            "screenshot_size {screenshot_size} does not match 8 + 3*{screenshot_width}*{screenshot_height} = {expected_ss_size}"
        )));
    }
    let screenshot_rgb = cur.take(rgb_len)?.to_vec();

    let parsed_header_bytes = cur.pos.saturating_sub(save_header_start);
    if cur.pos > save_header_end {
        return Err(EssError::InvalidHeaderSize {
            save_header_size,
            parsed: parsed_header_bytes,
            available: bytes.len().saturating_sub(save_header_start),
        });
    }
    // Respect any trailing reserved bytes included in `save_header_size`.
    cur.pos = save_header_end;

    let plugins_count = cur.u8()?;
    let mut plugins = Vec::with_capacity(usize::from(plugins_count));
    for _ in 0..plugins_count {
        plugins.push(cur.bstring()?);
    }

    Ok(EssHeader {
        major_version,
        minor_version,
        exe_time,
        header_version,
        save_header_size,
        save_num,
        pc_name,
        pc_level,
        pc_location,
        game_days,
        game_ticks,
        game_time,
        screenshot_size,
        screenshot_width,
        screenshot_height,
        screenshot_rgb,
        plugins_count,
        plugins,
        body_offset: cur.pos,
    })
}

/// Parses the header plus the body directory offsets, globals, and table counts of a
/// classic TES4 Oblivion `.ess` file from bytes.
pub fn parse_ess_summary(bytes: &[u8]) -> Result<EssSummary, EssError> {
    let header = parse_ess_header(bytes)?;
    let mut cur = Cursor::new(bytes, header.body_offset);

    let form_ids_offset = cur.u32()?;
    let change_records_count = cur.u32()?;
    let next_object_id = cur.u32()?;
    let world_id = cur.u32()?;
    let world_x = cur.i32()?;
    let world_y = cur.i32()?;
    let pc_location_cell = cur.u32()?;
    let pc_pos = [cur.f32()?, cur.f32()?, cur.f32()?];

    let global_count = cur.u16()?;
    let globals_bytes = usize::from(global_count)
        .checked_mul(8)
        .ok_or(EssError::Overflow("globals table size"))?;
    if globals_bytes > cur.remaining() {
        return Err(EssError::CountOutOfBounds {
            table: "globals",
            count: u64::from(global_count),
            remaining: cur.remaining(),
            stride: 8,
        });
    }
    let mut globals = Vec::with_capacity(usize::from(global_count));
    for _ in 0..global_count {
        let iref = cur.u32()?;
        let value = cur.f32()?;
        globals.push(EssGlobal { iref, value });
    }

    let (form_ids_count, world_spaces_offset, world_spaces_count) = if form_ids_offset == 0 {
        (None, None, None)
    } else {
        let fi_off = usize::try_from(form_ids_offset).map_err(|_| EssError::Overflow("form_ids_offset"))?;
        if fi_off < cur.pos || fi_off >= bytes.len() {
            return Err(EssError::InvalidOffset {
                table: "form_ids",
                offset: fi_off,
                file_len: bytes.len(),
            });
        }
        let mut tcur = Cursor::new(bytes, fi_off);
        let fi_count = tcur.u32()?;
        let fi_bytes = usize::try_from(fi_count)
            .ok()
            .and_then(|n| n.checked_mul(4))
            .ok_or(EssError::Overflow("form_ids table size"))?;
        if fi_bytes > tcur.remaining() {
            return Err(EssError::CountOutOfBounds {
                table: "form_ids",
                count: u64::from(fi_count),
                remaining: tcur.remaining(),
                stride: 4,
            });
        }
        let _ = tcur.take(fi_bytes)?;

        let ws_off_usize = tcur.pos;
        let ws_off = u32::try_from(ws_off_usize).ok();
        let ws_count = tcur.u32()?;
        let ws_bytes = usize::try_from(ws_count)
            .ok()
            .and_then(|n| n.checked_mul(4))
            .ok_or(EssError::Overflow("world_spaces table size"))?;
        if ws_bytes > tcur.remaining() {
            return Err(EssError::CountOutOfBounds {
                table: "world_spaces",
                count: u64::from(ws_count),
                remaining: tcur.remaining(),
                stride: 4,
            });
        }
        (Some(fi_count), ws_off, Some(ws_count))
    };

    Ok(EssSummary {
        header,
        form_ids_offset,
        world_spaces_offset,
        change_records_count,
        next_object_id,
        world_id,
        world_x,
        world_y,
        pc_location_cell,
        pc_pos,
        global_count,
        globals,
        form_ids_count,
        world_spaces_count,
    })
}

fn read_ess_bytes(path: &Path) -> Result<Vec<u8>, EssError> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_ESS_BYTES {
        return Err(EssError::TooLarge(meta.len()));
    }
    Ok(fs::read(path)?)
}

/// Reads and parses only the header of an `.ess` file on disk (read-only).
pub fn read_ess_header(path: &Path) -> Result<EssHeader, EssError> {
    let bytes = read_ess_bytes(path)?;
    parse_ess_header(&bytes)
}

/// Reads and parses the header and body summary of an `.ess` file on disk (read-only).
pub fn read_ess_summary(path: &Path) -> Result<EssSummary, EssError> {
    let bytes = read_ess_bytes(path)?;
    parse_ess_summary(&bytes)
}
