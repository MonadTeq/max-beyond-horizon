//! `reproduce`: re-derive the whole field bank into a scratch directory and
//! compare every file with the committed bank.
//!
//! This is the insurance against encoder/dependency drift: the committed bank
//! is compared with a fresh `generate` run, not with its own manifest. The
//! scratch directory is outside the bank (default
//! `<root>/target/sdfgen-reproduce`); pointing `--out` at the bank is refused.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::check::compare_banks;
use crate::generate;
use crate::Layout;

/// Outcome of a `reproduce` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproduceSummary {
    /// Whether every reproduced file is byte-identical.
    pub ok: bool,
    /// Number of fields of the committed bank.
    pub files: usize,
    /// Number of `.ktx2` files compared.
    pub compared: usize,
    /// Scratch directory the bank was re-derived into.
    pub scratch: PathBuf,
    /// First differences, empty when `ok`.
    pub issues: Vec<String>,
}

impl ReproduceSummary {
    /// The markdown report.
    pub fn report(&self) -> String {
        let result = if self.ok { "PASS" } else { "FAIL" };
        let detail = if self.ok {
            format!(
                "{} fields and sdf-manifest.json are byte-identical",
                self.compared
            )
        } else {
            self.issues.join("; ")
        };
        format!(
            "## sdfgen reproduce\n\n| gate | result | detail |\n|---|---|---|\n| byte-identical | {result} | {} |\n\nfields: {}, scratch: {}\n",
            detail.replace('|', "\\|"),
            self.files,
            self.scratch.display()
        )
    }
}

/// Refuses a scratch directory that is the bank itself.
fn ensure_scratch_is_not_the_bank(bank: &Path, scratch: &Path) -> Result<()> {
    let same = if bank.exists() && scratch.exists() {
        std::fs::canonicalize(bank).ok() == std::fs::canonicalize(scratch).ok()
    } else {
        bank == scratch
    };
    if same {
        bail!(
            "refusing to reproduce into the bank itself: {}",
            scratch.display()
        );
    }

    Ok(())
}

/// Re-derives the bank into `scratch` (default `--out`) and compares it.
pub fn run(layout: &Layout, out: Option<&Path>) -> Result<ReproduceSummary> {
    let scratch = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.reproduce_scratch());
    ensure_scratch_is_not_the_bank(&layout.bank(), &scratch)?;

    let generated = generate::run(&layout.sources(), &scratch, false)
        .context("cannot re-derive the field bank into the scratch directory")?;
    let issues = compare_banks(&layout.bank(), &scratch)?;

    Ok(ReproduceSummary {
        ok: issues.is_empty(),
        files: generated.files,
        compared: generated.files,
        scratch,
        issues,
    })
}
