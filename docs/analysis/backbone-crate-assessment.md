# Backbone crate assessment: should the network protocol become its own crate?

Date: 2026-12-06. Author: Architect (DeepSeek v4 Pro). Question from the owner:
should the network protocol/packets (an engine part) be extracted into a
separate crate, e.g. `backbone`?

**Verdict: no — do not extract (option A).** The current split is already
layer-correct; extraction today is speculative generality with real
determinism risk and zero current consumer benefit. Revisit only when a
concrete trigger fires (§6). If it is ever done, the shape is option B
(definitions + codecs, never the apply semantics), not `backbone` by name.

---

## 1. Current distribution of the protocol

| Concern | Where it lives | Notes |
|---|---|---|
| Packet **definitions** (DTos) | `max_types::input` (`Command`, payloads, `Packet09TeamState`), `max_types::events` (packet-54 DTos), `max_types::universe` (`NetworkCommand`/`RemoteCommand`) | The lowest crate (Phase 5.2); only `serde`. Pure data, no simulation reads. |
| Wire **codecs** | `max_net::wire` (`Packet` envelope, `command`/`lobby`/`network`/`state`, `Reader`/`Writer`) | Byte-accurate to `docs/architecture/client/protocol.md` §8. Called only inside `max_net` (session transport `Packet::decode`/`encode`); `max_app` never calls the codecs directly. |
| Packet **application** | `max_core::events` (`apply_command`, `apply_packet_NN` in `packets_barriers/order/state.rs`, `apply_state_sync`) | Mutates `GameState`; runs deterministically at tick start via `CommandQueue`. |
| UI → packet **translation** | `max_app` (hud/orders, unitmenu, menus_*, buildsite; routing in `net/dispatcher.rs`) | Builds `Command` values (30+ files via `max_core::input::Command`), relays `max_net::Packet` for host mode/barriers. |

Dependency graph today: `max_types ← max_core ← max_net ← max_app`, plus one
deliberate, CI-locked exception — `max_net → max_core` as a **read-only
projection** of the simulation onto the wire (Phase 5.3, option 2): five
allowlisted functions (`UnitState::from_unit`, `state_sync_for`,
`state_sync_tail`, `crc_barrier_for`, `complex_summary_for`) and two data
imports (`UnitInfo`, `TeamUnits`), enforced by
`cicd/scripts/check_maxnet_boundary.sh`.

---

## 2. Options

### A — do not extract (keep the current split)

The definitions are already in the lowest crate; the codecs are already
encapsulated inside `max_net`; the apply semantics are already co-located with
the simulation they mutate; the UI translation is already in `max_app`. The
split is by layers, exactly as the rules require.

### B — new crate `backbone` = packet definitions + codecs (no apply)

Move `max_types::input/events/universe` plus `max_net::wire` into a new leaf
crate. Consequences:

* the packet-54 **state codec splits in half**: the DTOs and `decode` are pure
  and can move, but `from_unit`/`state_sync_for`/`state_sync_tail` read
  `GameState` (`wire/state.rs:423,639`), so they must stay in `max_net` —
  otherwise `backbone → max_core` re-creates the projection boundary in a new
  place;
* `max_types` itself splits into domain types vs protocol types, touching every
  importer;
* `max_app`'s `max_core::input::Command` paths (30+ files) churn unless
  re-export shims are kept;
* the CI boundary script must be rewritten in the same commit;
* gain: none today — there is no consumer of the wire protocol outside this
  workspace (§4).

### C — `backbone` = everything including the apply semantics

**Rejected outright.** `apply_packet_*` mutates `GameState`, so `backbone`
would depend on `max_core` while `max_core` depends on `backbone` for
`Command` — a cycle, or a trait inversion over the whole simulation interface.
It also moves the deterministic application step of the lockstep loop, directly
threatening the pinned CRCs (§3.2), and it puts Application behavior into an
Infrastructure crate (layer violation, architect rule 1).

### D — other

1. **D1 — thin facade crate** (`max_protocol`) that only re-exports
   `max_types` protocol modules + `max_net::wire`, zero moves, zero behavior
   risk. But an empty shell with no external consumer is also YAGNI.
2. **D2 — doc-first protocol contract** (cheap hardening instead of a move):
   pin **golden wire vectors** (hex frames per packet, byte-for-byte) in `qa/`
   next to the existing codec round-trip tests. This locks the protocol against
   silent drift without any crate surgery.

---

## 3. Selection criteria

### 3.1 Dependency direction and acyclicity

Layers are UI → Application → Infrastructure; upward dependencies are
violations. Today the graph is a clean DAG with one deliberate, locked
exception. Option C breaks this by creating a cycle; option B preserves the DAG
but fragments a cohesive codec module across crates.

### 3.2 Determinism safety (the decisive criterion)

The simulation's CRC pins live in `max_core/tests`:

* `phase4_crc.rs` — SAVE1/SAVE2 CRC16 `0xCF79`/`0xB439`, replay digests
  `0x5561`/`0x4BC7`;
* `phase4_save_write.rs` — rich-state save CRC `0x7E34`;
* `phase5_ai_determinism.rs` — six scenario CRC triples (strategy, production,
  factory, combat, research, recon);
* `p7.rs` — CRC16 + a C++ ⇄ Rust mini replay; `phase1_game.rs` — two identical
  hot-seat rounds must be bit-identical (snapshot, packet-45 CRC).

`apply_packet_*` is part of this surface: it runs at the deterministic point of
the tick and its output feeds the CRC. Any relocation that changes derives,
field order, or execution order shows up here. HR-3.2 allows a re-pin **only**
verified against the oracle — a move that requires re-pins is by definition
not behavior-neutral.

### 3.3 Consumers of the layouts

* `max_net` — codecs + transport (the only crate that encodes/decodes);
* `max_app` — builds `Command`, relays `Packet` (host mode, barriers,
  dispatcher); never touches `wire::*` codecs directly;
* `max_core` — applies commands and re-exports the packet-54 DTos
  (path-stable);
* `qa/tools` — `art-bank` and `max-resources-exporter` consume only
  `max_core::enums` (art data), not the wire;
* external — none: the host-mode server is `max_net::host` (same workspace);
  the Horizon server is external and speaks gRPC from its own proto contract.

### 3.4 Isolation value vs cost

Value of a separate protocol crate: independent versioning/semver, reuse by a
standalone server or third-party tool, compile-time isolation. Cost here:
definition/codec split across crates, 30+ import-path changes, CI script
rewrite, docs, and a permanent two-crate evolution tax (the protocol evolves
with the simulation — packet 09 economy fields, packet 54 layout — so every
protocol change would touch two crates in lockstep). With no external consumer,
the value column is empty today.

---

## 4. Recommendation

**Keep option A. Justification:**

1. **The extraction the owner wants is already done.** Phase 5.2 moved the
   packet definitions into `max_types`, the lowest crate, shared by
   `max_core`, `max_net` and `max_assets`. A `backbone` crate would be a rename
   of that accomplishment plus a partial move of `max_net::wire`.
2. **The codecs are already encapsulated.** `max_app` never calls
   `wire::*`; only `max_net`'s session transport does. There is no leak to
   fix, so there is nothing for the new crate to earn back.
3. **`backbone` does not remove the only architectural wart.** The
   `max_net → max_core` projection is deliberate, owner-approved and CI-locked.
   Option B relocates it and splits the state codec in half; it does not
   eliminate it.
4. **Zero consumers outside the workspace.** The host-mode server lives in
   `max_net::host`; QA tools consume enums; the external server uses gRPC.
   Extraction now is speculative generality (YAGNI) at real CRC risk and
   real churn cost.
5. **Naming.** `backbone` mislabels a leaf protocol crate. If it is ever
   extracted, the honest name is `max_protocol` (matching `max_types`/
   `max_net`).
6. **Layer purity stands.** The current split is exactly UI → Application →
   Infrastructure: translation (`max_app`), application (`max_core::events`),
   codecs + transport (`max_net`), definitions (`max_types`).

If the owner's underlying worry is protocol drift, do **D2** (golden wire
vectors in `qa/`) — it pins the wire bytes without touching a single module.

---

## 5. Revisit triggers (when A is re-decided)

1. A **standalone Rust server/tool** must speak the ENet APPL wire without the
   simulation (e.g. host mode grows into its own binary).
2. The **protocol becomes a published, versioned contract** (semver per
   protocol version, third-party embedding).
3. Compile-time isolation of the codecs becomes measurably valuable (CI time,
   fuzzing the wire without `max_core`).

---

## 6. If extracted — behavior-neutral plan (option B only), CRC zero-diff

0. **Baseline:** full green run — `ci.sh`, all CRC pins (§3.2), golden `.qa`.
   Record the pin values; anything red stops the change.
1. **Name** the crate `max_protocol`, a leaf over `max_types`.
2. **Verbatim relocation only** (`git mv` + module registration): derives,
   `#[repr]`, discriminants, field order and bit values unchanged (same rule
   as the Phase 5.2 move). Keep re-export shims (`max_core::input::Command`
   etc.) so `max_app` is untouched in the moving commit.
3. **Never move `apply_*`.** They stay in `max_core`. The five sim-reading
   projections stay in `max_net` as a projection layer over `max_protocol`
   types; `max_protocol` must not depend on `max_core`.
4. **Update `cicd/scripts/check_maxnet_boundary.sh` in the same commit** as
   the move so CI stays consistent with the new file layout.
5. **Zero-diff verification:** wire round-trip tests (wire/network/state),
   golden frames, and every pin from §3.2 unchanged. **Zero re-pins allowed**;
   a moved pin means the change is not behavior-neutral — stop and bisect
   (HR-3.2).
6. **Dependency check:** `cargo tree -p max_protocol` shows only `serde`;
   cross-build `x86_64-pc-windows-gnu` and the headless no-TLS build stay fine.
7. **Cleanup as a follow-up commit** (one commit — one task): drop shims,
   update `max_app` paths, docs (`protocol.md`, `game-universe-facade.md`,
   `game-universe-stage-b.md`, `test-organization.md`, workspace
   `Cargo.toml`).

**Risks:** accidental re-derive/field reorder → CRC drift (mitigated by §6.2
and §6.5); the cycle temptation of option C (forbidden); the packet-54 codec
fragmentation (DTOs vs sim-reading encoder across two crates); import churn in
`max_app`; the two-crate evolution tax on every protocol change; CI-script
drift.

---

## 7. Decision record

* 2026-12-06 — Architect assessment: **no extraction** (option A); option C
  rejected; option B reserved for a §5 trigger; optional hardening D2 (golden
  wire vectors in `qa/`) recommended if protocol drift is the owner's concern.
