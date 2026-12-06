//! The `qa/saves/manifest.json` schema (v1): entries, validation and JSON IO.
//!
//! Every fixture is one [`SaveFixture`]; the file is written back by
//! `save_v70 --recipe` with only the recomputed `snapshot_digest` changed, so a
//! diff of the manifest is exactly the drift of the pinned states.
//!
//! The same rules are enforced independently by
//! `cicd/scripts/check_saves_manifest.py` (the CI lock): the Rust side rejects a
//! manifest the driver cannot use, the Python side also cross-checks the files
//! on disk and the bound tests.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use max_core::victory::MissionCategory;

use super::SCHEMA_VERSION;

/// Prefix of a `snapshot_digest` value.
pub const DIGEST_PREFIX: &str = "sha256:";

/// Length of the hex part of a `snapshot_digest` (SHA-256).
pub const DIGEST_HEX_LEN: usize = 64;

/// The whole `qa/saves/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavesManifest {
    /// Schema version of this file ([`SCHEMA_VERSION`]).
    pub schema: u32,
    /// One entry per fixture, in file-name order.
    pub saves: Vec<SaveFixture>,
}

/// One fixture: the file, how it is produced and what checks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveFixture {
    /// File name inside `qa/saves/` (`sp-turn3.dta`); no path components.
    pub file: String,
    /// Mission category of the save header (`custom`, `hot_seat`, `campaign`, …).
    pub category: String,
    /// The command and toolchain that produced the file (the `producer` line).
    pub producer: String,
    /// The state the recipe establishes before `save_v70 --recipe`.
    pub preconditions: String,
    /// `sha256:<64 hex>` of the state the file loads into.
    pub snapshot_digest: String,
    /// `"<repo-relative test path>::<test fn>"` entries bound to this fixture.
    pub bound_tests: Vec<String>,
}

impl SavesManifest {
    /// Reads and validates a manifest.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("манифест {}: {error}", path.display()))?;
        let manifest: Self = serde_json::from_str(&text)
            .map_err(|error| format!("манифест {}: {error}", path.display()))?;

        manifest.validate()?;

        Ok(manifest)
    }

    /// Validates the schema version, every entry and the file-name uniqueness.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_VERSION {
            return Err(format!(
                "манифест: схема {} вместо {SCHEMA_VERSION}",
                self.schema
            ));
        }

        let mut seen: HashSet<&str> = HashSet::new();

        for fixture in &self.saves {
            fixture.validate()?;

            if !seen.insert(fixture.file.as_str()) {
                return Err(format!("манифест: файл «{}» объявлен дважды", fixture.file));
            }
        }

        Ok(())
    }

    /// The entry of `file`, if the bank declares it.
    pub fn fixture(&self, file: &str) -> Option<&SaveFixture> {
        self.saves.iter().find(|fixture| fixture.file == file)
    }

    /// The mutable entry of `file`.
    pub fn fixture_mut(&mut self, file: &str) -> Option<&mut SaveFixture> {
        self.saves.iter_mut().find(|fixture| fixture.file == file)
    }

    /// File names of the bank, in manifest order.
    pub fn files(&self) -> Vec<&str> {
        self.saves
            .iter()
            .map(|fixture| fixture.file.as_str())
            .collect()
    }

    /// Pins a recomputed digest for `file`.
    pub fn set_digest(&mut self, file: &str, digest: &str) -> Result<(), String> {
        let fixture = self
            .fixture_mut(file)
            .ok_or_else(|| format!("манифест: нет записи для «{file}»"))?;
        fixture.snapshot_digest = digest.to_string();

        Ok(())
    }

    /// The pretty JSON the repository stores (trailing newline included).
    pub fn to_json(&self) -> Result<String, String> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("манифест: сериализация: {error}"))?;
        text.push('\n');

        Ok(text)
    }

    /// Writes the manifest back in the repository format.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_json()?;

        std::fs::write(path, text).map_err(|error| format!("манифест {}: {error}", path.display()))
    }
}

impl SaveFixture {
    /// Validates one entry against the schema (v1).
    pub fn validate(&self) -> Result<(), String> {
        if self.file.trim().is_empty() {
            return Err("манифест: пустое поле file".to_string());
        }
        if self.file.contains('/')
            || self.file.contains('\\')
            || self.file.contains("..")
            || self.file != self.file.trim()
        {
            return Err(format!(
                "манифест: file «{}» — только имя файла в qa/saves/, без пути",
                self.file
            ));
        }

        let declared = category_from_name(&self.category).ok_or_else(|| {
            format!(
                "манифест: {}: неизвестная категория «{}» ({})",
                self.file,
                self.category,
                CATEGORY_NAMES.join(", ")
            )
        })?;
        let by_extension = category_of(&self.file).ok_or_else(|| {
            format!(
                "манифест: {}: расширение не из V70-набора ({})",
                self.file,
                EXTENSIONS.join(", ")
            )
        })?;

        if declared != by_extension {
            return Err(format!(
                "манифест: {}: категория «{}» не совпадает с расширением «{}»",
                self.file,
                self.category,
                extension_of(by_extension)
            ));
        }

        if self.producer.trim().is_empty() {
            return Err(format!("манифест: {}: пустой producer", self.file));
        }
        if self.preconditions.trim().is_empty() {
            return Err(format!("манифест: {}: пустые preconditions", self.file));
        }

        validate_digest(&self.file, &self.snapshot_digest)?;

        if self.bound_tests.is_empty() {
            return Err(format!(
                "манифест: {}: bound_tests пуст — у фикстуры нет проверки",
                self.file
            ));
        }
        for test in &self.bound_tests {
            validate_bound_test(&self.file, test)?;
        }

        Ok(())
    }
}

/// Canonical category names used by `category`.
pub const CATEGORY_NAMES: [&str; 8] = [
    "custom",
    "training",
    "campaign",
    "hot_seat",
    "multiplayer",
    "demo",
    "scenario",
    "multi_player_scenario",
];

/// V70 save extensions (`saveload.cpp:1695-1739`).
pub const EXTENSIONS: [&str; 8] = ["dta", "tra", "cam", "hot", "mlt", "dmo", "sce", "mps"];

/// The canonical manifest name of a mission category.
pub fn category_name(category: MissionCategory) -> &'static str {
    match category {
        MissionCategory::Custom => "custom",
        MissionCategory::Training => "training",
        MissionCategory::Campaign => "campaign",
        MissionCategory::HotSeat => "hot_seat",
        MissionCategory::Multiplayer => "multiplayer",
        MissionCategory::Demo => "demo",
        MissionCategory::Scenario => "scenario",
        MissionCategory::MultiPlayerScenario => "multi_player_scenario",
    }
}

/// The mission category of a canonical name.
pub fn category_from_name(name: &str) -> Option<MissionCategory> {
    match name {
        "custom" => Some(MissionCategory::Custom),
        "training" => Some(MissionCategory::Training),
        "campaign" => Some(MissionCategory::Campaign),
        "hot_seat" => Some(MissionCategory::HotSeat),
        "multiplayer" => Some(MissionCategory::Multiplayer),
        "demo" => Some(MissionCategory::Demo),
        "scenario" => Some(MissionCategory::Scenario),
        "multi_player_scenario" => Some(MissionCategory::MultiPlayerScenario),
        _ => None,
    }
}

/// The mission category implied by a V70 file extension.
pub fn category_of(file: &str) -> Option<MissionCategory> {
    match file.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "dta" => Some(MissionCategory::Custom),
        "tra" => Some(MissionCategory::Training),
        "cam" => Some(MissionCategory::Campaign),
        "hot" => Some(MissionCategory::HotSeat),
        "mlt" => Some(MissionCategory::Multiplayer),
        "dmo" => Some(MissionCategory::Demo),
        "sce" => Some(MissionCategory::Scenario),
        "mps" => Some(MissionCategory::MultiPlayerScenario),
        _ => None,
    }
}

/// The extension of a mission category.
pub fn extension_of(category: MissionCategory) -> &'static str {
    crate::saveload::SaveLoadMenu::extension(category)
}

fn validate_digest(file: &str, digest: &str) -> Result<(), String> {
    let hex = digest.strip_prefix(DIGEST_PREFIX).ok_or_else(|| {
        format!("манифест: {file}: snapshot_digest должен начинаться с «{DIGEST_PREFIX}»")
    })?;

    if hex.len() != DIGEST_HEX_LEN || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "манифест: {file}: snapshot_digest — {DIGEST_HEX_LEN} hex-символа, получено «{digest}»"
        ));
    }
    if hex.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Err(format!(
            "манифест: {file}: snapshot_digest пишется строчными hex-символами"
        ));
    }

    Ok(())
}

fn validate_bound_test(file: &str, test: &str) -> Result<(), String> {
    let Some((path, name)) = test.split_once("::") else {
        return Err(format!(
            "манифест: {file}: bound_tests «{test}» — ожидалось «<путь>.rs::<тест>»"
        ));
    };

    if !path.ends_with(".rs") || path.contains("..") {
        return Err(format!(
            "манифест: {file}: bound_tests «{test}»: путь должен быть .rs-файлом в репозитории"
        ));
    }
    if name.trim().is_empty()
        || !name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(format!(
            "манифест: {file}: bound_tests «{test}»: имя теста — идентификатор Rust"
        ));
    }

    Ok(())
}

#[cfg(test)]
#[path = "saves_tests.rs"]
mod tests;
