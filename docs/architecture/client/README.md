# Client architecture — plan and status

The goals and the current state of the client part of the **M.A.X. : Beyond
Rust Horizon** project (`game-client`). Details — via the documents of the
directory.

## Goals

1. **A playable Rust version of the game** with the original game mechanics
   preserved.
   1.1. Human versus AI (including several AIs).
   1.2. Human versus human on one computer (hot-seat) with AI participation.
2. **Network play in host mode** (a capability the original had).
   2.1. Connecting to someone else's network game.
3. **Absolute preservation of the original's visuals and game mechanics.**
   3.1. Fixing the original's known bugs.

## Status by goal

> **Project state: pre-alpha.** The modes and mechanics are implemented in
> code and covered by tests, but by the results of manual testing the game is
> still rough and far from an alpha version. The status "in progress" means:
> the functionality is present, however finishing the goal requires manual
> runs, defect fixing and refinements.
>
> **Goal-closing rule:** the status "done" is set only after the human's
> explicit confirmation that the found bugs are fixed and the goal can be
> closed (see `../../qa/README.md`). Automatic runs are a necessary but not a
> sufficient condition.

| Goal | Status | Documentation |
|---|---|---|
| 1. A playable Rust version | in progress | `plan-modes.md` |
| 1.1. Human versus AI (1–3 AIs) | in progress | `plan-modes.md` — M-SP |
| 1.2. Hot-seat (2–4 humans) + AI | in progress | `plan-modes.md` — M-HS |
| 2. Network play in host mode | implemented | `../../development/PLAN-host-mode.md` |
| 2.1. Connecting to someone else's network game | implemented | `../../development/PLAN-host-mode.md` |
| 3. Preservation of the visuals and mechanics 1:1 | in progress | `game-mechanics.md`, `analysis/visual-1to1-status.md` |
| 3.1. Fixing the original's known bugs | in progress | `analysis/visual-1to1-status.md` (deliberate divergences) |

## Current state of the network

Network play is implemented in the **native host mode** (the original's host
mode): one of the players runs the host — the session authority and relay —
while the others connect directly over ENet/UDP (a host-client star). The plan
and step-by-step spec — `../../development/PLAN-host-mode.md`; the UI path —
`../../analysis/network-screens-oracle.md` §5.1.

The host mode covers:

1. local host mode: one of the client's teams takes the role of the session
   authority (like the `ENet server role` of the first peer in the original);
2. connecting to someone else's game: the guest client enters the host's
   address and connects;
3. reconciliation with the existing lockstep stack (`barrier-flow.md`): host
   migration by `sequence number`, quorum and split-brain protection.

## Client documentation structure

| Document | Content |
|---|---|
| [plan-modes.md](plan-modes.md) | Game modes (single-player, hot-seat, network) and the start phases |
| [game-mechanics.md](game-mechanics.md) | Game mechanics — the contract for cross-checking against the original |
| [state-model.md](state-model.md) | The state model of a game session |
| [barrier-flow.md](barrier-flow.md) | Lockstep barriers and the relay |
| [protocol.md](protocol.md) | The session network protocol (ENet, native host mode) |
| [packets-quickref.md](packets-quickref.md) | One-page packet table: number, direction, purpose, codec entry point |
| [ai-crate-structure.md](ai-crate-structure.md) | AI crate layout: dependency directions, where builtin/driver/memory/learning live, the migration phases |
