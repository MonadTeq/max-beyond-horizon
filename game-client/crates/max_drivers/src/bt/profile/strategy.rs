//! Profile construction, the cycle cuts and the settings resolution.
//!
//! Split from `profile` under HR-2.2; behaviour-neutral.

use super::*;

impl Default for StrategyProfile {
    /// The owner-decided default of the training tree: **CombinedArms**.
    fn default() -> Self {
        Self::for_strategy(AiStrategy::CombinedArms)
    }
}

impl StrategyProfile {
    /// The profile the oracle derives from a **team clan** when the strategy is
    /// `RANDOM` (`aiplayer.cpp:2249-2275`, the `need_init` block of
    /// `AiPlayer::BeginTurn`; the builtin port's table is
    /// `max_core/src/ai/strategy.rs:1466-1475`).
    ///
    /// The training tree has no `RANDOM` roll of its own: a slot that names no
    /// explicit strategy plays the clan it was given. `The Chosen` (an air clan)
    /// therefore gets the `Air` tables — `AIRPLT` and avionics weights — instead of
    /// the `CombinedArms` default and its tanks
    /// (`docs/analysis/glow-clan-landing.md` §2).
    ///
    /// The `clan` field is the **actual** clan of the slot, not the strategy's
    /// canonical clan: the tree reports it in its records and a clan-derived
    /// profile must not relabel the slot (e.g. `Musashi` keeps `CombinedArms` but
    /// stays `Musashi`).
    pub const fn for_clan(clan: TeamClan) -> Self {
        let strategy = match clan {
            TeamClan::TheChosen => AiStrategy::Air,
            TeamClan::CrimsonPath => AiStrategy::Sea,
            TeamClan::AyersHand => AiStrategy::Missiles,
            TeamClan::SacredEight => AiStrategy::FastAttack,
            TeamClan::SevenKnights => AiStrategy::Defensive,
            // Von Griffin, Musashi, Axis Inc. and an unresolved `Random` clan.
            _ => AiStrategy::CombinedArms,
        };

        let mut profile = Self::for_strategy(strategy);
        profile.clan = clan;

        profile
    }

    /// The strategy's **main plant** — the factory the first-factory branch raises when
    /// the base has no producer (`FactoryMissing`).
    ///
    /// The oracle's shared bootstrap is `LIGHTPLT` → `LANDPLT`
    /// (`taskmanagebuildings.cpp:1015-1021`, `docs/ai/build-strategy-oracle.md` §2 B3).
    /// A strategy with its own factory arm starts that factory instead of the light
    /// plant, so the slot can field its signature units: `AIRPLT` for `Air`,
    /// `SHIPYARD` for `Sea`, the missile/tank `LANDPLT` for `Missiles`/`TankHorde`, and
    /// `TRAINHAL` for `Espionage`. `CombinedArms` (the default profile the training
    /// gates pin) and the light-plant strategies keep the oracle's `LIGHTPLT` first
    /// (`docs/ai/strategies-oracle.md` §3.6, A1).
    const fn main_plant_of(strategy: AiStrategy) -> UnitType {
        match strategy {
            AiStrategy::Air => UnitType::AirUnitsPlant,
            AiStrategy::Sea => UnitType::Shipyard,
            AiStrategy::Missiles | AiStrategy::TankHorde => UnitType::HeavyVehiclePlant,
            AiStrategy::Espionage => UnitType::TrainingHall,
            AiStrategy::Random
            | AiStrategy::Defensive
            | AiStrategy::ScoutHorde
            | AiStrategy::FastAttack
            | AiStrategy::CombinedArms => UnitType::LightVehiclePlant,
        }
    }

    /// The profile of `strategy` (tree data of §2.1).
    pub const fn for_strategy(strategy: AiStrategy) -> Self {
        let (clan, weights, upgrades, plants, mines, aggression, defense) = match strategy {
            AiStrategy::Random => (
                // The strategy is resolved from the clan on the first turn; with no
                // multipliers the tables stay the generic ones (§2.1 `Random`).
                TeamClan::Random,
                NO_WEIGHTS,
                NO_UPGRADES,
                NO_PLANTS,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 8,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Defensive => (
                TeamClan::SevenKnights,
                DEFENSIVE_WEIGHTS,
                DEFENSIVE_UPGRADES,
                LIGHT_PLANT,
                3,
                Aggression {
                    threat_radius: 6,
                    retreat_steps: 3,
                    engagement_range: 7,
                    army_target: 5,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                DEFENSIVE_DEFENSE,
            ),
            AiStrategy::Missiles => (
                TeamClan::AyersHand,
                MISSILES_WEIGHTS,
                MISSILES_UPGRADES,
                // The oracle lands its missile army from the mission supply, which the
                // port does not implement (`ai-port-status.md:25`): the training fixture
                // starts the plant that produces the signature type instead.
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 10,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Air => (
                TeamClan::TheChosen,
                AIR_WEIGHTS,
                AIR_UPGRADES,
                AIR_PLANT,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 9,
                    // Cycle-2 fix 3: the air plant must keep producing, not hand the
                    // complex to an economy unit after a single fighter.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Sea => (
                TeamClan::CrimsonPath,
                SEA_WEIGHTS,
                SEA_UPGRADES,
                SEA_PLANT,
                1,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 9,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::ScoutHorde => (
                TeamClan::SacredEight,
                SCOUT_HORDE_WEIGHTS,
                SCOUT_HORDE_UPGRADES,
                LIGHT_PLANT,
                1,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 2,
                    engagement_range: 6,
                    // Cycle-2 fix 1: a horde must not stop at two armed units — the
                    // light plant kept switching to engineers after the first scout.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::TankHorde => (
                TeamClan::Musashi,
                TANK_HORDE_WEIGHTS,
                TANK_HORDE_UPGRADES,
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 3,
                    engagement_range: 7,
                    army_target: 4,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::FastAttack => (
                TeamClan::SacredEight,
                FAST_ATTACK_WEIGHTS,
                FAST_ATTACK_UPGRADES,
                FAST_ATTACK_PLANTS,
                2,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 2,
                    engagement_range: 9,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::CombinedArms => (
                // The oracle draws one of VonGriffin/AyersHand/Musashi; the profile pins
                // VonGriffin so a run is reproducible (`MatchStart` is not re-rolled).
                TeamClan::VonGriffin,
                COMBINED_ARMS_WEIGHTS,
                COMBINED_ARMS_UPGRADES,
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 8,
                    // Cycle-5 tournament fix: the three-unit army of cycles 1–4 was
                    // measured to lose a full 80-round match against the built-in AI
                    // (the factory switched to economy units while the opponent still
                    // fielded an army); six armed units make the combined-arms group.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Espionage => (
                TeamClan::CrimsonPath,
                ESPIONAGE_WEIGHTS,
                ESPIONAGE_UPGRADES,
                TRAINING_PLANT,
                1,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 8,
                    // Cycle-2 fix 2: the training hall produced one infiltrator and
                    // then the factory switched to economy units.
                    army_target: 5,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
        };

        // Cycle 4: only a **strike** strategy sweeps the map when the fog hides the enemy;
        // a defensive profile holds its base and lets the enemy come to it. The search
        // itself waits until the army reaches `army_target` armed units (the gather gate),
        // so a cheap horde does not sweep piecemeal — the measured seed-dependent loss
        // spike of the horde (`fog_search` alone was not enough: the sweep started with
        // the two units that existed).
        let aggression = Aggression {
            fog_search: !matches!(strategy, AiStrategy::Defensive),
            ..aggression
        };

        Self {
            strategy,
            clan,
            weights,
            upgrades,
            plants,
            main_plant: Self::main_plant_of(strategy),
            mines,
            aggression,
            defense,
            // Cycle-2 fix 1: the horde keeps its scouts on reconnaissance (§1.3).
            scout_screen: matches!(strategy, AiStrategy::ScoutHorde),
            // Cycle-3 fix 2: every producer exits onto the surface its unit travels.
            surface_exit: true,
            // Cycle 5: the strategy's own upgrade list is the purchase plan; a profile
            // without one (Random) has nothing to buy.
            upgrades_enabled: !upgrades.is_empty(),
            // Cycle 5: only a profile that declares defensive structures needs the
            // Engineer that builds them.
            defense_builder: !defense.is_empty(),
            // Cycle 5: the tied top weights become a portfolio (Fighter + Bomber).
            unit_variety: true,
            // Cycle 6: a stale attack order and a spent sighting are released; the
            // sweep then takes over (the long soak's late-game stall).
            release_stale_targets: true,
        }
    }

    /// The **before** cut of cycle 3 — the tree as cycles 1–2 left it.
    ///
    /// The cycle-3 fixes are measured against this value: no approach branch
    /// ([`Aggression::advance`] is off), the oracle's `hits × 5/4` engagement demand
    /// ([`Aggression::demand_quarters`] = 5) and a land-only exit picker
    /// ([`Self::surface_exit`] off, the cycle-2 behaviour where a hull left the shipyard
    /// ashore). [`Self::for_strategy`] is the tuned value the tree runs.
    pub const fn cycle3_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.aggression.advance = false;
        profile.aggression.demand_quarters = 5;
        profile.surface_exit = false;
        // Cycle 4: the earlier cut must not inherit the cycle-4 branches either — a
        // before/after table compares one tree change at a time.
        profile.aggression.finish_off = false;
        profile.aggression.fog_memory = false;
        profile.aggression.fog_survey = false;
        profile.aggression.fog_search = false;
        // Cycle 5: no attribute purchases and no defensive engineer either.
        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        // Cycle 5: the combined-arms army target of cycle 4 was three units.
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 4 — the tree exactly as cycle 3 left it.
    ///
    /// Only the cycle-4 features are reverted: the finish-off branch, the fog memory of
    /// the approach and the fog-safe economy. The cycle-3 tree (approach, oracle demand,
    /// surface exit) stays on, so the measured difference is the cycle-4 change alone.
    /// Cycle-5 fields are reverted too, so a cycle-4 table keeps its historical values.
    pub const fn cycle4_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.aggression.finish_off = false;
        profile.aggression.fog_memory = false;
        profile.aggression.fog_survey = false;
        profile.aggression.fog_search = false;
        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 5 — the tree as cycle 4 shipped it.
    ///
    /// The cycle-5 polish is reverted: no attribute purchases with earned gold and no
    /// defensive Engineer (the turrets of a `Defensive` profile were declared but never
    /// built). Everything cycles 1–4 added stays on, so the before/after rows of the
    /// cycle-5 report measure one polish item at a time.
    pub const fn cycle5_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        // The tournament before-run: the cycle-4 three-unit combined-arms army.
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 6 — the tree as cycle 5 shipped it.
    ///
    /// Only the cycle-6 stale-target release is reverted: a dead `MoveToAttack` keeps the
    /// unit parked and a reached sighting is never spent, so the group holds instead of
    /// resuming the waypoint sweep. Everything cycles 1–5 added stays on, so the
    /// cycle-6 before/after rows measure the release rules alone.
    pub const fn cycle6_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.release_stale_targets = false;

        profile
    }

    /// The first §2.1-faithful cut of cycle 2 — the **before** of the iteration report.
    ///
    /// [`Self::for_strategy`] is the tuned value the tree runs; the harness plays both
    /// so that the before/after numbers of the report are measured, not remembered. The
    /// cycle-2 fixes are: the horde's scouts stay on reconnaissance ([`Self::scout_screen`])
    /// and the army thresholds of the horde, the espionage and the air profiles no longer
    /// let the factory switch to economy units before the strategy's army had formed.
    /// The cycle-3 fields are reverted too, so the cut is the tree of cycle 2.
    pub const fn cycle2_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::cycle3_initial(strategy);

        profile.scout_screen = false;
        profile.aggression.army_target = match strategy {
            AiStrategy::ScoutHorde | AiStrategy::Espionage => 2,
            AiStrategy::Air => 3,
            _ => profile.aggression.army_target,
        };

        profile
    }

    /// Every profile, in `AiStrategy` declaration order (`AI_STRATEGY_MAX` = 10).
    pub fn all() -> impl Iterator<Item = Self> {
        AiStrategy::ALL.iter().copied().map(Self::for_strategy)
    }

    /// The oracle name of the strategy (`ScoutHorde`, `FastAttack`, …).
    pub const fn name(&self) -> &'static str {
        match self.strategy {
            AiStrategy::Random => "Random",
            AiStrategy::Defensive => "Defensive",
            AiStrategy::Missiles => "Missiles",
            AiStrategy::Air => "Air",
            AiStrategy::Sea => "Sea",
            AiStrategy::ScoutHorde => "ScoutHorde",
            AiStrategy::TankHorde => "TankHorde",
            AiStrategy::FastAttack => "FastAttack",
            AiStrategy::CombinedArms => "CombinedArms",
            AiStrategy::Espionage => "Espionage",
        }
    }

    /// The settings token of the strategy (`scout_horde`, `fast_attack`, …).
    pub const fn slug(&self) -> &'static str {
        match self.strategy {
            AiStrategy::Random => "random",
            AiStrategy::Defensive => "defensive",
            AiStrategy::Missiles => "missiles",
            AiStrategy::Air => "air",
            AiStrategy::Sea => "sea",
            AiStrategy::ScoutHorde => "scout_horde",
            AiStrategy::TankHorde => "tank_horde",
            AiStrategy::FastAttack => "fast_attack",
            AiStrategy::CombinedArms => "combined_arms",
            AiStrategy::Espionage => "espionage",
        }
    }

    /// The driver-settings text that selects this profile
    /// (`DriverConfig::settings`, `{"strategy":"…"}`).
    pub fn settings(&self) -> String {
        format!("{{\"strategy\":\"{}\"}}", self.slug())
    }

    /// The multiplier of `unit_type` (§2.1); `1` when the strategy does not touch it.
    pub fn multiplier(&self, unit_type: UnitType) -> u32 {
        self.weights
            .iter()
            .find(|weight| weight.unit_type == unit_type)
            .map_or(1, |weight| weight.multiplier.max(1))
    }

    /// Whether the strategy's upgrade list names `unit_type`.
    pub fn is_upgrade_target(&self, unit_type: UnitType) -> bool {
        self.upgrades
            .iter()
            .any(|order| order.unit_type == unit_type)
    }

    /// The production weight of `unit_type`: the §2.1 multiplier, doubled when the
    /// strategy plans to upgrade the type ([`UPGRADE_TARGET_BONUS`]).
    pub fn production_weight(&self, unit_type: UnitType) -> i32 {
        let multiplier = i32::try_from(self.multiplier(unit_type)).unwrap_or(i32::MAX);

        if self.is_upgrade_target(unit_type) {
            multiplier.saturating_mul(UPGRADE_TARGET_BONUS)
        } else {
            multiplier
        }
    }

    /// The **defense-reserve composition** of the strategy — the flattened
    /// `TaskDefenseReserve` `AddRule` table (`taskdefensereserve.cpp:184-264`), in
    /// `AddRule` order (`build-strategy-oracle.md` §1 B5).
    pub fn reserve(&self) -> Vec<ReserveRule> {
        reserve_rules_for(self.strategy)
    }

    /// The reserve weight of `unit_type`, summed over the managers that list it (the
    /// oracle adds a type to more than one manager: the `GunTurret` and the `Bomber`
    /// guard both the land and the sea pool).
    pub fn reserve_weight(&self, unit_type: UnitType) -> i32 {
        self.reserve()
            .iter()
            .filter(|rule| rule.unit_type == unit_type)
            .map(|rule| i32::from(rule.weight))
            .sum()
    }

    /// The share of the spotted threat's build value the reserve aims for
    /// (`TaskDefenseReserve::GoalPercent`).
    pub const fn reserve_goal_percent(&self) -> i32 {
        RESERVE_GOAL_PERCENT
    }

    /// The distinct unit types of the strategic upgrade list, in order.
    pub fn upgrade_types(&self) -> Vec<UnitType> {
        let mut types = Vec::new();

        for order in self.upgrades {
            if !types.contains(&order.unit_type) {
                types.push(order.unit_type);
            }
        }

        types
    }

    /// Resolves the profile from the driver settings text.
    ///
    /// The settings are opaque to the host (`DriverConfig::settings`): a driver parses
    /// what it needs. The accepted form is `{"strategy":"<token>"}`, where `<token>` is
    /// a [`Self::slug`], the oracle name (`TankHorde`) or any spelling that differs only
    /// in case/underscores. Anything else — absent, unknown, malformed — is
    /// [`AiStrategy::CombinedArms`] (the owner-decided default).
    pub fn from_settings(settings: &str) -> Self {
        Self::requested(settings).unwrap_or_default()
    }

    /// The profile the settings **name**, or `None` when they name none.
    ///
    /// A driver keeps its constructed profile when the settings do not carry a
    /// `strategy` key: [`crate::bt::driver::BtDriver::training_with`] is then the source
    /// of the cut (`cycle2_initial` for the before/after table) rather than the default.
    pub fn requested(settings: &str) -> Option<Self> {
        let value = setting_value(settings, "strategy")?;
        let wanted = normalize(value);

        for strategy in AiStrategy::ALL.iter().copied() {
            let profile = Self::for_strategy(strategy);

            if wanted == normalize(profile.slug()) || wanted == normalize(profile.name()) {
                return Some(profile);
            }
        }

        None
    }
}

/// ASCII-lowercase alphanumeric form of a settings token (`Scout_Horde` → `scouthorde`).
fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// The value of `"key"` in a flat JSON-ish settings text, if it is a string.
fn setting_value<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    let start = settings.find(&format!("\"{key}\""))?;
    let pair = &settings[start..];
    let colon = pair.find(':')?;
    let rest = pair[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;

    Some(&rest[..end])
}
