//! The local save format and its reader.
//!
//! Split from `local` under HR-2.2; behaviour-neutral.

use super::*;

/// Local match save container: settings + phase + state snapshot.
///
/// # Why not V70
///
/// V70 **is readable** (`max_core::save::SaveFile::parse` → `GameState::from_save`,
/// including in a local match — [`App::start_local_game_from_save`]), but
/// there is no `GameState → SaveFile` write in the port: V70 stores an object tree
/// (`SaveUnit` + `HeatMap` + `AiPlayerState` + hashes) that `GameState`
/// does not have in that form. The `MXLS` container stores `GameState::snapshot_bytes()`
/// (the canonical digest of the whole simulation) and the match metadata; it checks
/// the save integrity (snapshot CRC), but restoring the simulation from it
/// requires a state deserializer — an open item (`docs/plan-modes.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSave {
    /// Match settings.
    pub setup: LocalSetup,
    /// Phase.
    pub phase: LocalPhase,
    /// Active team.
    pub active_team: TeamId,
    /// Remaining timer in milliseconds.
    pub timer_left_ms: u32,
    /// Pause.
    pub paused: bool,
    /// Round cursor of the deterministic turn machine
    /// (`GameState::round_team`). Kept in the container byte layout for
    /// compatibility; the simulation value lives in `max_core`.
    pub round_team: u8,
    /// Ticks in the current AI turn.
    pub ai_ticks: u32,
    /// The match is over.
    pub finished: bool,
    /// Human victory.
    pub victory: bool,
    /// Turn number.
    pub turn_counter: i32,
    /// State snapshot (`GameState::snapshot_bytes`).
    pub snapshot: Vec<u8>,
    /// Snapshot CRC16 (`max_core::crc::crc16`).
    pub snapshot_crc: u16,
    /// Team names from Preferences (`LocalGame::team_names`).
    pub team_names: [Option<String>; LOCAL_TEAM_COUNT],
}

impl LocalSave {
    /// Assembles the container from the current application state.
    pub fn capture(app: &App) -> Option<Self> {
        let local = app.local()?;
        let snapshot = app.state_ref().snapshot_bytes();
        let snapshot_crc = max_core::crc::crc16(&snapshot);

        Some(Self {
            setup: local.setup.clone(),
            phase: local.phase,
            active_team: local.active_team,
            timer_left_ms: (local.timer_left.max(0.0) * 1000.0) as u32,
            paused: local.paused,
            round_team: app.state_ref().round_team().min(u8::MAX as usize) as u8,
            ai_ticks: local.ai_ticks,
            finished: local.finished(),
            victory: local.victory(),
            turn_counter: app.state_ref().turn_counter(),
            snapshot,
            snapshot_crc,
            team_names: local.team_names.clone(),
        })
    }

    /// Serializes the container into bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64 + self.snapshot.len());

        out.extend_from_slice(&LOCAL_SAVE_MAGIC);
        out.extend_from_slice(&LOCAL_SAVE_VERSION.to_le_bytes());

        // setup
        put_string(&mut out, &self.setup.player_name);
        out.extend_from_slice(&(self.setup.world as i32).to_le_bytes());
        out.push(self.setup.opponent);
        out.extend_from_slice(&self.setup.timer.to_le_bytes());
        out.extend_from_slice(&self.setup.endturn.to_le_bytes());
        out.push(self.setup.play_mode as u8);
        out.extend_from_slice(&self.setup.start_gold.to_le_bytes());
        out.extend_from_slice(&[
            self.setup.raw,
            self.setup.fuel,
            self.setup.gold,
            self.setup.derelicts,
        ]);
        out.push(self.setup.victory_type as u8);
        out.extend_from_slice(&self.setup.victory_limit.to_le_bytes());
        out.extend(self.setup.team_types.iter().map(|kind| *kind as u8));
        out.extend(self.setup.team_clans.iter().map(|clan| *clan as u8));
        out.push(u8::from(self.setup.hot_seat));
        out.extend_from_slice(&self.setup.seed.to_le_bytes());
        // v4: team names (`LocalGame::team_names`).
        for name in &self.team_names {
            match name {
                Some(name) => {
                    out.push(1);
                    put_string(&mut out, name);
                }
                None => out.push(0),
            }
        }

        // phase
        match self.phase {
            LocalPhase::PlayerTurn => out.push(0),
            LocalPhase::AiTurn(team) => {
                out.push(1);
                out.push(team.0);
            }
            LocalPhase::Advancing => out.push(2),
            LocalPhase::Finished => out.push(3),
        }
        out.push(self.active_team.0);
        out.extend_from_slice(&self.timer_left_ms.to_le_bytes());
        out.push(u8::from(self.paused));
        out.push(self.round_team);
        out.extend_from_slice(&self.ai_ticks.to_le_bytes());
        out.push(u8::from(self.finished));
        out.push(u8::from(self.victory));
        out.extend_from_slice(&self.turn_counter.to_le_bytes());

        out.extend_from_slice(&self.snapshot_crc.to_le_bytes());
        out.extend_from_slice(&(self.snapshot.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.snapshot);

        out
    }

    /// Parses the container and checks the snapshot CRC.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = SaveReader::new(bytes);

        let magic = reader.bytes(4)?;
        if magic != LOCAL_SAVE_MAGIC {
            return Err("not a local session save (bad magic)".to_string());
        }
        let version = reader.u16()?;
        if !(2..=LOCAL_SAVE_VERSION).contains(&version) {
            return Err(format!("unsupported local save version {version}"));
        }

        let player_name = reader.string()?;
        let world = i64::from(reader.i32()?);
        let opponent = reader.u8()?;
        let timer = reader.u32()?;
        let endturn = reader.u32()?;
        let play_mode_raw = reader.u8()?;
        let play_mode = max_core::enums::PlayMode::try_from(play_mode_raw)
            .unwrap_or(max_core::enums::PlayMode::TurnBased);
        let start_gold = reader.u32()?;
        let raw = reader.u8()?;
        let fuel = reader.u8()?;
        let gold = reader.u8()?;
        let derelicts = reader.u8()?;
        let victory_type_raw = reader.u8()?;
        let victory_type = max_core::enums::VictoryType::try_from(victory_type_raw)
            .unwrap_or(max_core::enums::VictoryType::Duration);
        let victory_limit = reader.i32()?;
        let mut team_types = [TeamKind::None; LOCAL_TEAM_COUNT];
        for slot in team_types.iter_mut() {
            *slot = match reader.u8()? {
                0 => TeamKind::None,
                1 => TeamKind::Player,
                2 => TeamKind::Computer,
                3 => TeamKind::Remote,
                _ => TeamKind::Eliminated,
            };
        }
        let mut team_clans = [max_core::enums::TeamClan::Random; LOCAL_TEAM_COUNT];
        if version >= 3 {
            for slot in team_clans.iter_mut() {
                *slot = max_core::enums::TeamClan::try_from(reader.u8()?)
                    .unwrap_or(max_core::enums::TeamClan::Random);
            }
        }
        let hot_seat = reader.u8()? != 0;
        let seed = reader.u32()?;
        let mut team_names: [Option<String>; LOCAL_TEAM_COUNT] = std::array::from_fn(|_| None);
        if version >= 4 {
            for slot in team_names.iter_mut() {
                if reader.u8()? != 0 {
                    *slot = Some(reader.string()?);
                }
            }
        }

        let phase = match reader.u8()? {
            0 => LocalPhase::PlayerTurn,
            1 => LocalPhase::AiTurn(TeamId(reader.u8()?)),
            2 => LocalPhase::Advancing,
            _ => LocalPhase::Finished,
        };
        let active_team = TeamId(reader.u8()?);
        let timer_left_ms = reader.u32()?;
        let paused = reader.u8()? != 0;
        let round_team = reader.u8()?;
        let ai_ticks = reader.u32()?;
        let finished = reader.u8()? != 0;
        let victory = reader.u8()? != 0;
        let turn_counter = reader.i32()?;

        let snapshot_crc = reader.u16()?;
        let snapshot_len = reader.u32()? as usize;
        let snapshot = reader.bytes(snapshot_len)?.to_vec();

        if max_core::crc::crc16(&snapshot) != snapshot_crc {
            return Err("local save is corrupt (snapshot CRC mismatch)".to_string());
        }

        Ok(Self {
            setup: LocalSetup {
                player_name,
                world,
                opponent,
                timer,
                endturn,
                play_mode,
                start_gold,
                raw,
                fuel,
                gold,
                derelicts,
                victory_type,
                victory_limit,
                team_types,
                team_clans,
                // Owner decision 2026-12-14: every `Computer` slot is led by
                // `plugin.bt-tree`; the loaded container carries no driver id, so the
                // policy assigns the fixed one here (`LocalSetup::assign_bt_tree_drivers`).
                team_drivers: std::array::from_fn(|index| {
                    (team_types[index] == TeamKind::Computer)
                        .then(|| max_drivers::DriverId::new(max_drivers::BT_DRIVER_ID))
                }),
                hot_seat,
                seed,
                start_positions: [None; LOCAL_TEAM_COUNT],
                team_loadouts: std::array::from_fn(|_| None),
                team_gold: [None; LOCAL_TEAM_COUNT],
                team_upgrades: std::array::from_fn(|_| None),
                team_gold_spent: [None; LOCAL_TEAM_COUNT],
                qa_all_ai: false,
            },
            phase,
            active_team,
            timer_left_ms,
            paused,
            round_team,
            ai_ticks,
            finished,
            victory,
            turn_counter,
            snapshot,
            snapshot_crc,
            team_names,
        })
    }

    /// Remaining timer in seconds.
    pub fn timer_left(&self) -> f32 {
        self.timer_left_ms as f32 / 1000.0
    }
}

pub(crate) fn put_string(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// Minimal little-endian container reader.
pub(crate) struct SaveReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SaveReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self.pos + count;
        if end > self.data.len() {
            return Err("local save is truncated".to_string());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    fn string(&mut self) -> Result<String, String> {
        let len = usize::from(self.u16()?);
        let bytes = self.bytes(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "local save has non-UTF-8 name".to_string())
    }
}

/// Save-header file type of a mission category — the inverse of
/// [`MissionCategory::from_file_type`] (`SaveLoad_TranslateSaveFileCategory`,
/// `saveload.cpp:1609-1664`).
///
/// `Debug`/`Text` have no mission category of their own (both load as `Custom`),
/// so the function is defined only on the categories that can appear in
/// `GameState`. `SaveLoad_Save` writes the category itself (`saveload.cpp:391-396`);
/// for V70 that byte is the file type of the original save.
pub(crate) fn file_type_for_mission(category: MissionCategory) -> max_core::enums::FileType {
    use max_core::enums::FileType;

    match category {
        MissionCategory::Custom => FileType::Custom,
        MissionCategory::Training => FileType::Tutorial,
        MissionCategory::Campaign => FileType::Campaign,
        MissionCategory::HotSeat => FileType::HotSeat,
        MissionCategory::Multiplayer => FileType::Multiplayer,
        MissionCategory::Demo => FileType::Demo,
        MissionCategory::Scenario => FileType::Scenario,
        MissionCategory::MultiPlayerScenario => FileType::MultiScenario,
    }
}
