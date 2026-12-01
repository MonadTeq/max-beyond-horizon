//! The command log: a match recorded with an LLM plays back **without** the LLM (N2).
//!
//! `ai-plugin-design.md` §3.1/§3.2: the LLM's output is not state — it is input. Once the
//! accepted commands are recorded, replaying them into the same match reproduces the
//! same simulation, because the engine sees exactly the bytes a human's menu would have
//! produced. `PlayerDriver`'s state never enters the snapshot, so nothing else has to be
//! replayed.
//!
//! Two things the replay header needs (N10) are here too: the **model of every slot**
//! (the owner requires that different teams may play different models, N11) and the
//! **driver version** the log was written by.
//!
//! The log is in memory on purpose: `max_types::input::Command` has no canonical serde
//! form (its wire shape is `max_net::wire::command`, and the port does not mint a second
//! one). A file format is a separate concern; the determinism gate only needs the
//! in-process log.

use std::collections::BTreeMap;

use max_core::input::Command;
use max_core::team::TeamId;
use max_core::universe::{Dispatcher, GameUniverse};

use crate::driver::LLM_DRIVER_VERSION;

/// One recorded batch, with the tick (number of `tick()` calls of the match) it was
/// submitted at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedStep {
    /// Tick index the commands were submitted before (the match's own tick count).
    pub tick: u64,
    /// The slot whose driver produced them.
    pub slot: TeamId,
    /// The commands, in the driver's production order (§4.6.5).
    pub commands: Vec<Command>,
}

/// The commands of a whole match, plus the replay-header facts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandLog {
    steps: Vec<RecordedStep>,
    models: BTreeMap<u8, String>,
    driver_version: String,
}

impl CommandLog {
    /// An empty log tagged with the adapter version that writes it.
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            models: BTreeMap::new(),
            driver_version: LLM_DRIVER_VERSION.to_string(),
        }
    }

    /// Records one batch (an empty batch is not recorded: an empty step would only make
    /// the replay harder to compare).
    pub fn record(&mut self, tick: u64, slot: TeamId, commands: Vec<Command>) {
        if commands.is_empty() {
            return;
        }

        self.steps.push(RecordedStep {
            tick,
            slot,
            commands,
        });
    }

    /// Records the model of `slot` (N10/N11: the replay header names the opponent).
    pub fn set_model(&mut self, slot: TeamId, model: impl Into<String>) {
        self.models.insert(slot.0, model.into());
    }

    /// The model of `slot`, if recorded.
    pub fn model(&self, slot: TeamId) -> Option<&str> {
        self.models.get(&slot.0).map(String::as_str)
    }

    /// All recorded models.
    pub const fn models(&self) -> &BTreeMap<u8, String> {
        &self.models
    }

    /// The adapter version that wrote the log.
    pub fn driver_version(&self) -> &str {
        &self.driver_version
    }

    /// The recorded batches, in the order they were submitted.
    pub fn steps(&self) -> &[RecordedStep] {
        &self.steps
    }

    /// Whether the log has any command.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// How many commands the log holds.
    pub fn command_count(&self) -> usize {
        self.steps.iter().map(|step| step.commands.len()).sum()
    }

    /// Submits every recorded command, in order (a log without tick boundaries is
    /// replayed in one go; the tick-accurate form uses [`Self::steps`]).
    ///
    /// Returns how many commands were submitted. The caller owns the `tick()` loop, as
    /// in the real match.
    pub fn replay<D: Dispatcher>(&self, universe: &mut GameUniverse<D>) -> usize {
        let mut submitted = 0;

        for step in &self.steps {
            for command in &step.commands {
                universe.submit(command.clone());
                submitted += 1;
            }
        }

        submitted
    }

    /// A deterministic digest of the log — the "replay equals the match" comparison.
    pub fn digest(&self) -> u64 {
        let mut hash = FNV_OFFSET;

        for step in &self.steps {
            hash = fnv(hash, &step.tick.to_le_bytes());
            hash = fnv(hash, &[step.slot.0]);

            for command in &step.commands {
                hash = fnv(hash, format!("{command:?}").as_bytes());
            }
        }

        for (slot, model) in &self.models {
            hash = fnv(hash, &[*slot]);
            hash = fnv(hash, model.as_bytes());
        }

        hash
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }

    hash
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
