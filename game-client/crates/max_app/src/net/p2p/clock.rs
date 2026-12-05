//! P2P session clock, guest view and deterministic elimination timing.
//!
//! Split from `p2p` under HR-2.2; behaviour-neutral.

use super::*;

/// Host session clock: numbered heartbeat ticks, liveness and eliminations.
///
/// Both the host (which decides) and the unit tests (which compare two clients
/// with different drift) use this clock. The authority increments `tick` once
/// per published heartbeat; a team is eliminated when
/// `tick - last_seen[team] >= ticks` **and** `reachable + 1 >= quorum`.
#[derive(Debug, Clone)]
pub(crate) struct SessionClock {
    /// Authority epoch.
    pub epoch: u32,
    /// Current heartbeat number (`0` before the first publish).
    pub tick: u32,
    /// Session policy.
    pub policy: SessionPolicy,
    /// `host_timeout` advertised to guests.
    pub host_timeout: Duration,
    /// Heartbeat period (to convert the timeout into ticks).
    pub heartbeat: Duration,
    /// Quorum of the roster.
    pub quorum: usize,
    /// Own team (never eliminated).
    pub local_team: TeamId,
    /// Whether the team slot is registered (from the roster).
    pub occupied: [bool; PLAYER_TEAM_COUNT],
    /// Whether the team slot is eliminated.
    pub eliminated: [bool; PLAYER_TEAM_COUNT],
    /// Elimination tick per team slot (`0` — not eliminated).
    pub eliminated_tick: [u32; PLAYER_TEAM_COUNT],
    /// The last session tick at which each team was heard (`1` at match start).
    pub last_seen: [u32; PLAYER_TEAM_COUNT],
}

impl SessionClock {
    /// A fresh host clock: every remote player is assumed reachable at tick 1.
    pub fn new(
        roster: &P2pRoster,
        local_team: TeamId,
        policy: SessionPolicy,
        host_timeout: Duration,
        heartbeat: Duration,
    ) -> Self {
        let mut occupied = [false; PLAYER_TEAM_COUNT];
        for (team, slot) in occupied.iter_mut().enumerate() {
            *slot = roster.occupied(team);
        }
        Self {
            epoch: 1,
            tick: 0,
            policy,
            host_timeout,
            heartbeat: heartbeat.max(Duration::from_millis(1)),
            quorum: roster.quorum(),
            local_team,
            occupied,
            eliminated: [false; PLAYER_TEAM_COUNT],
            eliminated_tick: [0; PLAYER_TEAM_COUNT],
            last_seen: fresh_last_seen(&occupied),
        }
    }

    /// Restarts the clock for a new authority epoch (takeover).
    pub fn reset_for_epoch(&mut self, epoch: u32) {
        self.epoch = epoch;
        self.tick = 0;
        self.eliminated = [false; PLAYER_TEAM_COUNT];
        self.eliminated_tick = [0; PLAYER_TEAM_COUNT];
        self.last_seen = fresh_last_seen(&self.occupied);
    }

    /// Marks the team as heard at the current tick.
    pub fn heard(&mut self, team: usize) {
        if team < PLAYER_TEAM_COUNT {
            self.last_seen[team] = self.tick.max(1);
        }
    }

    /// Number of `host_timeout` heartbeat ticks.
    fn timeout_ticks(&self) -> u32 {
        let period = self.heartbeat.as_millis().max(1);
        let ticks = self.host_timeout.as_millis().div_ceil(period);
        ticks.min(u128::from(u32::MAX)) as u32
    }

    /// Silence threshold that marks a team unreachable.
    fn reachable_threshold(&self) -> u32 {
        match self.policy {
            SessionPolicy::EliminateAfter { ticks } => ticks.max(1),
            SessionPolicy::Pause => self.timeout_ticks(),
        }
    }

    /// Mask of reachable players, indexed by **team slot** (`bit team`),
    /// excluding eliminated teams and the host's own team.
    pub fn reachable_mask(&self) -> u32 {
        let threshold = self.reachable_threshold();
        let mut mask = 0u32;
        for team in 0..PLAYER_TEAM_COUNT {
            if !self.occupied[team] || team == self.local_team.0 as usize {
                continue;
            }
            if self.eliminated[team] {
                continue;
            }
            let silence = self.tick.saturating_sub(self.last_seen[team]);
            if silence < threshold {
                mask |= 1 << team;
            }
        }
        mask
    }

    /// Number of remote teams currently reachable.
    pub fn reachable_peers(&self) -> usize {
        self.reachable_mask().count_ones() as usize
    }

    /// `reachable_peers + 1 >= quorum` (`PLAN-host-mode.md` §4).
    pub fn quorum_allows(&self) -> bool {
        self.reachable_peers() + 1 >= self.quorum
    }

    /// Advances the numbered session tick and returns the teams that must be
    /// eliminated at this tick.
    ///
    /// The quorum is checked against the reachable set **before** the
    /// elimination, so a two-player session (`quorum = 2`) never eliminates
    /// its only peer: `reachable = 0 ⇒ 0 + 1 < 2`. The decision itself is the
    /// shared pure rule [`deterministic_eliminations`], so the authority and
    /// its guests cannot disagree.
    pub fn advance(&mut self) -> Vec<TeamEliminated> {
        self.tick = self.tick.wrapping_add(1);
        let rule = HostHeartbeat {
            host_epoch: self.epoch,
            session_tick: self.tick,
            turn_counter: 0,
            phase: 0,
            reachable: self.reachable_mask(),
            last_seen: self.last_seen,
            policy: policy_to_wire(self.policy),
            host_timeout_ms: 0,
            quorum: self.quorum.min(u8::MAX as usize) as u8,
            eliminated: 0,
            eliminated_tick: [0; PLAYER_TEAM_COUNT],
        };
        let eliminations = deterministic_eliminations(&rule, self.policy, self.local_team);
        let mut fresh = Vec::with_capacity(eliminations.len());
        for elimination in eliminations {
            let slot = elimination.team.0 as usize;
            if self.eliminated[slot] {
                continue;
            }
            self.eliminated[slot] = true;
            self.eliminated_tick[slot] = elimination.tick;
            fresh.push(elimination);
        }
        fresh
    }

    /// Forced (authority) elimination: the departed host cannot come back, so
    /// the new epoch removes its team at tick 1 — independent of the policy and
    /// only after the takeover reached quorum.
    pub fn force_eliminate(&mut self, team: TeamId) -> Option<TeamEliminated> {
        let slot = team.0 as usize;
        if slot >= PLAYER_TEAM_COUNT || !self.occupied[slot] || self.eliminated[slot] {
            return None;
        }
        self.eliminated[slot] = true;
        self.eliminated_tick[slot] = 1;
        Some(TeamEliminated { team, tick: 1 })
    }

    /// Bitmask of eliminated team slots.
    pub fn eliminated_mask(&self) -> u32 {
        let mut mask = 0u32;
        for (team, eliminated) in self.eliminated.iter().enumerate() {
            if *eliminated {
                mask |= 1 << team;
            }
        }
        mask
    }

    /// Builds the heartbeat for the current tick and lockstep position.
    pub fn heartbeat(&self, position: LockstepPosition) -> HostHeartbeat {
        HostHeartbeat {
            host_epoch: self.epoch,
            session_tick: self.tick,
            turn_counter: position.turn_counter,
            phase: position.phase,
            reachable: self.reachable_mask(),
            last_seen: self.last_seen,
            policy: policy_to_wire(self.policy),
            host_timeout_ms: self.host_timeout.as_millis().min(u128::from(u32::MAX)) as u32,
            quorum: self.quorum.min(u8::MAX as usize) as u8,
            eliminated: self.eliminated_mask(),
            eliminated_tick: self.eliminated_tick,
        }
    }
}

/// Client view of the session authority: applies heartbeat decisions once.
///
/// The view trusts the host's `eliminated`/`eliminated_tick` fields but rejects
/// a syntactically impossible quorum; [`deterministic_eliminations`] is the
/// pure tick rule the determinism gate uses to show that drift cannot move the
/// elimination tick.
#[derive(Debug, Clone)]
pub(crate) struct GuestSessionView {
    /// Known authority epoch.
    pub epoch: u32,
    /// Effective policy advertised by the host.
    pub policy: SessionPolicy,
    /// Effective host timeout advertised by the host.
    pub host_timeout: Duration,
    /// Eliminated teams already reported to the simulation.
    applied: [bool; PLAYER_TEAM_COUNT],
}

impl Default for GuestSessionView {
    fn default() -> Self {
        Self {
            epoch: 1,
            policy: SessionPolicy::Pause,
            host_timeout: DEFAULT_HOST_TIMEOUT,
            applied: [false; PLAYER_TEAM_COUNT],
        }
    }
}

impl GuestSessionView {
    /// Applies one heartbeat and returns the eliminations that must reach the
    /// simulation exactly once.
    pub fn apply(&mut self, heartbeat: &HostHeartbeat) -> Vec<TeamEliminated> {
        // A stale authority (a minority-side host after a merge) is ignored:
        // the higher epoch wins (`PLAN-host-mode.md` §4).
        if heartbeat.host_epoch < self.epoch {
            return Vec::new();
        }
        self.epoch = heartbeat.host_epoch;
        self.policy = policy_from_wire(heartbeat.policy);
        let timeout = Duration::from_millis(u64::from(heartbeat.host_timeout_ms));
        if validate_host_timeout(timeout).is_ok() {
            self.host_timeout = timeout;
        }

        let mut eliminations = Vec::new();
        // The authority may only eliminate with a valid quorum; a malformed
        // claim is ignored instead of desyncing the clients.
        if heartbeat.quorum == 0 || usize::from(heartbeat.quorum) > self.quorum_bound() {
            return eliminations;
        }
        for team in 0..PLAYER_TEAM_COUNT {
            if self.applied[team] || heartbeat.eliminated & (1 << team) == 0 {
                continue;
            }
            let tick = heartbeat.eliminated_tick[team];
            if tick == 0 {
                continue;
            }
            self.applied[team] = true;
            eliminations.push(TeamEliminated {
                team: TeamId(team as u8),
                tick,
            });
        }
        eliminations
    }

    /// Upper bound of a plausible quorum (`PLAYER_TEAM_COUNT`).
    const fn quorum_bound(&self) -> usize {
        PLAYER_TEAM_COUNT
    }
}

/// Pure deterministic elimination rule (`ticks_without_heartbeat`).
///
/// Given the same heartbeat, two clients compute exactly the same
/// `(team, tick)` pairs regardless of when the heartbeat arrived: the tick is
/// `last_seen[team] + ticks`, not the local clock.
pub(crate) fn deterministic_eliminations(
    heartbeat: &HostHeartbeat,
    policy: SessionPolicy,
    local_team: TeamId,
) -> Vec<TeamEliminated> {
    let SessionPolicy::EliminateAfter { ticks } = policy else {
        return Vec::new();
    };
    let ticks = ticks.max(1);
    if heartbeat.quorum == 0 || (heartbeat.reachable.count_ones() + 1) < u32::from(heartbeat.quorum)
    {
        return Vec::new();
    }

    let mut eliminations = Vec::new();
    for team in 0..PLAYER_TEAM_COUNT {
        if team == local_team.0 as usize {
            continue;
        }
        let last_seen = heartbeat.last_seen[team];
        if last_seen == 0 {
            continue; // an unused slot never has a team to eliminate
        }
        let eliminated_at = last_seen.saturating_add(ticks);
        if heartbeat.session_tick >= eliminated_at {
            eliminations.push(TeamEliminated {
                team: TeamId(team as u8),
                tick: eliminated_at,
            });
        }
    }
    eliminations
}

/// Initial per-team `last_seen`: `1` for occupied slots, `0` for empty ones
/// (the elimination rule treats `0` as "no team").
pub(crate) fn fresh_last_seen(occupied: &[bool; PLAYER_TEAM_COUNT]) -> [u32; PLAYER_TEAM_COUNT] {
    std::array::from_fn(|team| u32::from(occupied[team]))
}
