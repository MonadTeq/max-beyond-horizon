//! `check`: the deterministic gate of the field bank.
//!
//! Hard gates (one line each in the markdown report):
//!
//! * **freeze** — the freeze list covers exactly the committed coverage PNGs
//!   and every SHA-256 matches (no missing, changed or unfrozen source);
//! * **derive** — every source re-derives to the manifest entry's SHA-256,
//!   width, height, spread and path;
//! * **transport** — every committed `.ktx2` exists, hashes to the manifest
//!   SHA-256 and decodes back to the re-derived R8 field;
//! * **inventory** — the manifest and the source directory list the same tags.
//!
//! No `MAX.RES` is needed: the coverage PNGs are committed. `check` exits
//! non-zero on any hard-gate failure (the CLI maps `!summary.ok` to exit 1).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};

use crate::encode::{decode_r8, sha256_hex};
use crate::field::SPREAD;
use crate::freeze::read_freeze;
use crate::manifest::{derive_field, source_files, SdfManifest};
use crate::{Layout, MANIFEST_FILE, SOURCES_PREFIX};

/// One gate verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// Gate name.
    pub name: String,
    /// Whether the hard gate passed.
    pub ok: bool,
    /// One-line detail (counts or the first failures).
    pub detail: String,
}

/// Outcome of a `check` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSummary {
    /// Source PNGs inspected.
    pub sources: usize,
    /// Source bytes inspected.
    pub source_bytes: u64,
    /// Field `.ktx2` bytes inspected.
    pub field_bytes: u64,
    /// Gate verdicts, in report order.
    pub gates: Vec<Gate>,
}

impl CheckSummary {
    /// Whether every hard gate passed.
    pub fn ok(&self) -> bool {
        self.gates.iter().all(|gate| gate.ok)
    }

    /// The markdown report (a table, one gate per line).
    pub fn report(&self) -> String {
        let mut report = String::new();
        report.push_str("## sdfgen check\n\n");
        report.push_str("| gate | result | detail |\n");
        report.push_str("|---|---|---|\n");
        for gate in &self.gates {
            let result = if gate.ok { "PASS" } else { "FAIL" };
            report.push_str(&format!(
                "| {} | {} | {} |\n",
                gate.name,
                result,
                gate.detail.replace('|', "\\|")
            ));
        }
        report.push_str(&format!(
            "\nsources: {}, source bytes: {}, field bytes: {}\n",
            self.sources, self.source_bytes, self.field_bytes
        ));
        report
    }
}

/// A bounded issue summary (`a; b; c (+N more)`).
fn summarize(issues: &[String]) -> String {
    const SHOWN: usize = 4;
    let shown = issues
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if issues.len() > SHOWN {
        format!("{shown} (+{} more)", issues.len() - SHOWN)
    } else {
        shown
    }
}

/// Runs every gate of the field bank.
pub fn check(layout: &Layout) -> Result<CheckSummary> {
    let sources = match source_files(&layout.sources()) {
        Ok(sources) => sources,
        Err(error) => {
            return Ok(CheckSummary {
                sources: 0,
                source_bytes: 0,
                field_bytes: 0,
                gates: vec![Gate {
                    name: "inventory".to_string(),
                    ok: false,
                    detail: error.to_string(),
                }],
            });
        }
    };
    let expected_sources: BTreeSet<String> = sources.iter().map(|(tag, _)| tag.clone()).collect();
    let mut source_bytes = 0_u64;
    let mut field_bytes = 0_u64;

    // Gate 1: the freeze list matches the PNGs on disk.
    let mut freeze_issues = Vec::new();
    let mut freeze_ok = false;
    match read_freeze(&layout.freeze_list()) {
        Ok(entries) => {
            let mut frozen = BTreeMap::new();
            for (relative, hash) in entries {
                if frozen.insert(relative.clone(), hash).is_some() {
                    freeze_issues.push(format!("duplicate freeze entry: {relative}"));
                }
            }
            let expected: BTreeSet<String> = expected_sources
                .iter()
                .map(|tag| format!("{SOURCES_PREFIX}/{tag}.png"))
                .collect();
            for (tag, path) in &sources {
                let bytes = match std::fs::read(path) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        freeze_issues.push(format!("{tag}: {error}"));
                        continue;
                    }
                };
                source_bytes += bytes.len() as u64;
                let relative = format!("{SOURCES_PREFIX}/{tag}.png");
                match frozen.get(&relative) {
                    None => freeze_issues.push(format!("unfrozen source: {relative}")),
                    Some(expected_hash) if *expected_hash != sha256_hex(&bytes) => {
                        freeze_issues.push(format!("changed source: {relative}"));
                    }
                    Some(_) => {}
                }
            }
            for relative in frozen.keys() {
                if !expected.contains(relative) {
                    freeze_issues.push(format!("missing source: {relative}"));
                }
            }
            freeze_ok = freeze_issues.is_empty();
        }
        Err(error) => freeze_issues.push(error.to_string()),
    }
    let freeze_detail = if freeze_ok {
        format!("{} PNGs match {}", sources.len(), crate::SOURCES_FILE)
    } else {
        summarize(&freeze_issues)
    };

    // Gate 2/3: re-derive every field and compare the manifest and the bank.
    let manifest = SdfManifest::load(&layout.manifest()).ok();
    let mut derive_issues = Vec::new();
    let mut transport_issues = Vec::new();
    let mut derived_count = 0_usize;

    if let Some(manifest) = &manifest {
        for (tag, path) in &sources {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    derive_issues.push(format!("{tag}: {error}"));
                    continue;
                }
            };
            let derived = match derive_field(tag, &bytes) {
                Ok(derived) => derived,
                Err(error) => {
                    derive_issues.push(format!("{tag}: {error}"));
                    continue;
                }
            };
            derived_count += 1;

            match manifest.assets.get(tag) {
                None => derive_issues.push(format!("missing manifest entry: {tag}")),
                Some(entry) => {
                    if entry.sha256 != derived.sha256 {
                        derive_issues.push(format!("sha256 mismatch: {tag}"));
                    }
                    if entry.width != derived.width || entry.height != derived.height {
                        derive_issues.push(format!("dimension mismatch: {tag}"));
                    }
                    if entry.spread != SPREAD {
                        derive_issues.push(format!("spread mismatch: {tag}"));
                    }
                    if entry.path != format!("{tag}.ktx2") {
                        derive_issues.push(format!("path mismatch: {tag}"));
                    }

                    let field_path = layout.bank().join(format!("{tag}.ktx2"));
                    match std::fs::read(&field_path) {
                        Ok(committed) => {
                            field_bytes += committed.len() as u64;
                            if sha256_hex(&committed) != entry.sha256 {
                                transport_issues.push(format!("file hash mismatch: {tag}"));
                            }
                            if committed != derived.ktx2 {
                                transport_issues.push(format!("re-derived bytes differ: {tag}"));
                            }
                            match decode_r8(&committed) {
                                Ok(decoded) => {
                                    if decoded.width != derived.width
                                        || decoded.height != derived.height
                                        || decoded.data != derived.field
                                    {
                                        transport_issues
                                            .push(format!("decoded field differs: {tag}"));
                                    }
                                }
                                Err(error) => {
                                    transport_issues.push(format!("decode failed: {tag}: {error}"));
                                }
                            }
                        }
                        Err(error) => {
                            transport_issues.push(format!("missing field file: {tag}: {error}"))
                        }
                    }
                }
            }
        }
    } else {
        derive_issues.push("manifest is unavailable".to_string());
        transport_issues.push("manifest is unavailable".to_string());
    }

    let derive_ok = manifest.is_some() && derive_issues.is_empty();
    let derive_detail = if derive_ok {
        format!("{derived_count} sources re-derive to their manifest entries")
    } else {
        summarize(&derive_issues)
    };

    let transport_ok = manifest.is_some() && transport_issues.is_empty();
    let transport_detail = if transport_ok {
        format!("{derived_count} fields match the manifest and decode to the re-derived R8 field")
    } else {
        summarize(&transport_issues)
    };

    // Gate 4: the manifest and the source directory list the same tags.
    let mut inventory_issues = Vec::new();
    if let Some(manifest) = &manifest {
        let manifest_tags: BTreeSet<String> = manifest.assets.keys().cloned().collect();
        for tag in expected_sources.difference(&manifest_tags) {
            inventory_issues.push(format!("source without manifest entry: {tag}"));
        }
        for tag in manifest_tags.difference(&expected_sources) {
            inventory_issues.push(format!("manifest tag without source: {tag}"));
        }
        if manifest.encoder.spread != SPREAD {
            inventory_issues.push(format!(
                "encoder spread {} is not {SPREAD}",
                manifest.encoder.spread
            ));
        }
        if manifest.encoder.channels != 1 || manifest.encoder.format != "r8_unorm" {
            inventory_issues.push("encoder is not monochrome r8_unorm".to_string());
        }
    } else {
        inventory_issues.push("manifest is unavailable".to_string());
    }
    let inventory_ok = manifest.is_some() && inventory_issues.is_empty();
    let inventory_detail = if inventory_ok {
        format!(
            "{} sources and {} manifest entries are the same tag set",
            expected_sources.len(),
            manifest
                .as_ref()
                .map_or(0, |manifest| manifest.assets.len())
        )
    } else {
        summarize(&inventory_issues)
    };

    Ok(CheckSummary {
        sources: sources.len(),
        source_bytes,
        field_bytes,
        gates: vec![
            Gate {
                name: "freeze".to_string(),
                ok: freeze_ok,
                detail: freeze_detail,
            },
            Gate {
                name: "derive".to_string(),
                ok: derive_ok,
                detail: derive_detail,
            },
            Gate {
                name: "transport".to_string(),
                ok: transport_ok,
                detail: transport_detail,
            },
            Gate {
                name: "inventory".to_string(),
                ok: inventory_ok,
                detail: inventory_detail,
            },
        ],
    })
}

/// `reproduce` support: compares two banks file by file.
pub fn compare_banks(expected: &std::path::Path, actual: &std::path::Path) -> Result<Vec<String>> {
    let expected_files = crate::manifest::bank_files(expected)?;
    let actual_files = crate::manifest::bank_files(actual)?;
    let expected_names: BTreeSet<String> = expected_files
        .iter()
        .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
        .map(str::to_string)
        .collect();
    let actual_names: BTreeSet<String> = actual_files
        .iter()
        .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
        .map(str::to_string)
        .collect();
    let mut issues = Vec::new();

    for name in expected_names.difference(&actual_names) {
        issues.push(format!("reproduced bank is missing {name}"));
    }
    for name in actual_names.difference(&expected_names) {
        issues.push(format!("reproduced bank has an extra {name}"));
    }
    for name in expected_names.intersection(&actual_names) {
        let expected_bytes = std::fs::read(expected.join(name))
            .with_context(|| format!("cannot read {}", expected.join(name).display()))?;
        let actual_bytes = std::fs::read(actual.join(name))
            .with_context(|| format!("cannot read {}", actual.join(name).display()))?;
        if expected_bytes != actual_bytes {
            issues.push(format!("byte difference: {name}"));
        }
    }

    let expected_manifest = std::fs::read(expected.join(MANIFEST_FILE)).ok();
    let actual_manifest = std::fs::read(actual.join(MANIFEST_FILE)).ok();
    if expected_manifest != actual_manifest {
        issues.push(format!("byte difference: {MANIFEST_FILE}"));
    }

    Ok(issues)
}
