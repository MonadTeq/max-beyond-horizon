//! Economy branches: mining allocation, production, upgrades, surveyors and scouts.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

mod scouting;

use self::scouting::{
    deposit_has_unsurveyed_edge, explore_destination, issue_explore_move,
    reconnaissance_scan_orders,
};

// ---------------------------------------------------------------------------
// Training baseline (cycles 1–2): the basic practices of `scripted-ai-training.md`
// ---------------------------------------------------------------------------

/// Planned mining capacity of one station (`UpdateMiningNeeds`, `build.rs:863-1016`).
pub const MINE_CAPACITY: u8 = 16;
/// Fuel the allocation reserves per own power generator (2 fuel per turn, §1.1).
pub const MINE_FUEL_PER_GENERATOR: u8 = 2;
/// Fuel headroom on top of the running generators: the generators only start on a
/// **positive** fuel balance (`power.rs`, `settle_producers`), so an allocation that
/// exactly matches their consumption leaves the base without power.
pub const MINE_FUEL_HEADROOM: u8 = 2;
/// Generators whose fuel the allocation covers at most.
pub const MINE_FUEL_GENERATOR_CAP: u8 = 3;
/// Gold share the allocation keeps for the treasury (`COMMTWR` credit, §1.1).
pub const MINE_GOLD_SHARE: u8 = 3;
/// Gold share the allocation keeps when the slot owns a **GoldRefinery** (`COMMTWR`).
///
/// The refinery spends `Cargo_GetGoldConsumptionRate` gold per turn and adds the same
/// amount to the team's credit balance (`game.rs:3301-3307`); a mine that feeds it must
/// therefore allocate that much gold ore, otherwise the complex runs a gold deficit and
/// the power optimizer switches the refinery off (cycle 5).
pub const MINE_GOLD_REFINERY_SHARE: u8 = 5;
/// Materials a factory must see in its complex before it starts a unit
/// (`raw > 10 && fuel > 10`, `build.rs:1101-1108`).
pub const FACTORY_MATERIAL_FLOOR: i16 = 10;

/// The extraction split the tree keeps on every own mine (§1.1/§1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningSplit {
    /// `total_mining`.
    pub total: u8,
    /// `raw_mining`.
    pub raw: u8,
    /// `fuel_mining`.
    pub fuel: u8,
    /// `gold_mining`.
    pub gold: u8,
}

/// The role of a unit the factory should queue (the practice "factory → units").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRole {
    /// A unit with a weapon — the army the reserve needs.
    Combat,
    /// A mobile builder — the economy the next mine needs.
    Economy,
    /// A unit of the strategy's **defense-reserve composition** — the type the profile
    /// weights highest among the `TaskDefenseReserve` rules the factory can build
    /// (`taskdefensereserve.cpp:184-264`, `build-strategy-oracle.md` §1 B5). The
    /// branch is gated by [`reserve_below_quota_leaf`]: the reserve is only
    /// produced while the home defense is thinner than `GoalPercent` of the threat
    /// the slot can see approaching its hub.
    DefenseReserve,
}

impl UnitRole {
    /// The type the factory should queue for this role, if it can build one.
    ///
    /// The pick walks the canonical `BUILDABLE` list of the factory and keeps the type
    /// that matches the role from the static tables (a unit with `attack > 0` for
    /// [`UnitRole::Combat`], a mobile builder for [`UnitRole::Economy`]) with the highest
    /// [`StrategyProfile::production_weight`]. Ties stay in `BUILDABLE` order, so a
    /// profile without multipliers behaves exactly like cycle 1 (the first matching
    /// type). No invented statistics and no built-in weight table — the same list the
    /// build menu shows.
    pub fn unit_for(self, factory: UnitType, profile: &StrategyProfile) -> Option<UnitType> {
        self.unit_for_with(factory, profile, |_| 0)
    }

    /// [`Self::unit_for`] with the slot's **own count** of each candidate type.
    ///
    /// Cycle 5: when two candidates share the highest production weight, the factory
    /// queues the type the slot owns **fewer** of, so a strategy whose top weights tie
    /// fields a portfolio instead of a monoculture — `Air` then builds both the Fighter
    /// and the Bomber (both §2.1 ×5), `CombinedArms` both the Tank and the Missile
    /// Crawler (both ×5). The count is the slot's own observation (no simulation data);
    /// a tie in the count falls back to the `BUILDABLE` order, so the first unit of each
    /// type is the one the cycle-1 tree picks.
    pub fn unit_for_with(
        self,
        factory: UnitType,
        profile: &StrategyProfile,
        owned: impl Fn(UnitType) -> usize,
    ) -> Option<UnitType> {
        let mut best: Option<(i32, usize, UnitType)> = None;

        for unit_type in max_core::buildable_units(factory).iter().copied() {
            let (fits, weight) = match self {
                Self::Combat => (
                    heuristics::damage(unit_type) > 0,
                    profile.production_weight(unit_type),
                ),
                Self::Economy => (
                    max_core::is_mobile_builder(unit_type),
                    profile.production_weight(unit_type),
                ),
                Self::DefenseReserve => (true, profile.reserve_weight(unit_type)),
            };

            if !fits || weight <= 0 {
                continue;
            }

            let count = owned(unit_type);
            let better = best.is_none_or(|(current_weight, current_count, _)| {
                weight > current_weight || (weight == current_weight && count < current_count)
            });

            if better {
                best = Some((weight, count, unit_type));
            }
        }

        best.map(|(_, _, unit_type)| unit_type)
    }
}

/// Own units of one type (the production portfolio tie-break of cycle 5).
fn own_type_count(blackboard: &AiBlackboard, unit_type: UnitType) -> usize {
    blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == unit_type)
        .count()
}

/// The extraction split the tree keeps on every own mine.
///
/// The policy follows the practice "fuel first (the generators), then raw materials,
/// then the treasury" of `UnitsManager_SetInitialMining` (`deploy.rs:311-332`), with
/// the generator demand counted from the own units instead of the built-in AI's needs.
///
/// Cycle 4: a mine whose 4×4 window shows **no visible deposit** still gets the default
/// split when `fallback` is on. Under `FogOfWar` a slot may not have surveyed its own
/// base yet, while the full-observation tree always saw the ore; without the fallback
/// such a mine stayed at `total_mining = 0` for the whole match and the M2 metric
/// collapsed. The fallback is the policy's default (generator fuel, the rest raw), not
/// knowledge: it mines nothing where the cell is empty.
pub(super) fn mine_allocations(
    blackboard: &AiBlackboard,
    fallback: bool,
) -> Vec<(ViewUnit, MiningSplit)> {
    let Some(view) = blackboard.view() else {
        return Vec::new();
    };

    let generators = blackboard
        .own_units()
        .iter()
        .filter(|unit| {
            matches!(
                unit.unit_type,
                max_core::UnitType::PowerGenerator | max_core::UnitType::PowerStation
            )
        })
        .count() as u8;
    // Cycle 5: a mine that feeds a gold refinery must allocate the refinery's demand;
    // otherwise the complex gold balance is negative and the refinery is switched off.
    let refineries = blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == max_core::UnitType::GoldRefinery)
        .count() as u8;
    let gold_share = if refineries > 0 {
        MINE_GOLD_REFINERY_SHARE.saturating_mul(refineries.max(1))
    } else {
        MINE_GOLD_SHARE
    };

    blackboard
        .own_mines()
        .into_iter()
        .map(|mine| {
            let fuel_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Fuel) > 0;
            let raw_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Raw) > 0;
            let gold_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Gold) > 0;

            if fallback && !fuel_available && !raw_available && !gold_available {
                let fuel = generators
                    .max(1)
                    .saturating_mul(MINE_FUEL_PER_GENERATOR)
                    .saturating_add(MINE_FUEL_HEADROOM)
                    .min(MINE_FUEL_GENERATOR_CAP * MINE_FUEL_PER_GENERATOR)
                    .min(MINE_CAPACITY);
                let raw = MINE_CAPACITY.saturating_sub(fuel);

                return (
                    mine.clone(),
                    MiningSplit {
                        total: fuel + raw,
                        raw,
                        fuel,
                        gold: 0,
                    },
                );
            }

            let fuel = if fuel_available {
                generators
                    .max(1)
                    .saturating_mul(MINE_FUEL_PER_GENERATOR)
                    .saturating_add(MINE_FUEL_HEADROOM)
                    .min(MINE_FUEL_GENERATOR_CAP * MINE_FUEL_PER_GENERATOR)
                    .min(MINE_CAPACITY)
            } else {
                0
            };
            let gold = if gold_available {
                gold_share.min(MINE_CAPACITY.saturating_sub(fuel))
            } else {
                0
            };
            let mut raw = if raw_available {
                MINE_CAPACITY.saturating_sub(fuel).saturating_sub(gold)
            } else {
                0
            };

            // Cycle 4: the split is a **policy**, not knowledge. An unsurveyed window
            // shows neither raw nor gold, and the full-observation tree read that as "no
            // raw here" — the fog slot then mined fuel only (`total_mining = 6` instead of
            // the policy's 16). With the fallback an unknown raw share is filled as if the
            // deposit were there; mining a cell that turns out to be empty costs nothing.
            if fallback && !raw_available && !gold_available {
                raw = MINE_CAPACITY.saturating_sub(fuel).saturating_sub(gold);
            }

            (
                mine.clone(),
                MiningSplit {
                    total: fuel + gold + raw,
                    raw,
                    fuel,
                    gold,
                },
            )
        })
        .collect()
}

/// Whether the tree's policy asks for a new allocation on `mine`.
///
/// The branch is conservative on purpose: re-issuing the whole split every turn would
/// fight the economy pass (which converts raw/gold mining into fuel for the running
/// generators, `power.rs:463-490`). The tree reacts only to an unallocated mine and to
/// a mine whose allocation lost the generator fuel.
pub(super) fn allocation_differs(mine: &ViewUnit, split: &MiningSplit) -> bool {
    (mine.total_mining == 0 && split.total > 0)
        || (split.fuel > 0 && mine.fuel_mining == 0)
        // Cycle 5: a gold refinery with no gold share on the mine would starve (the
        // refinery is then switched off by the power optimizer and never credits gold).
        || (split.gold > 0 && mine.gold_mining == 0)
}

/// [`produce_unit_leaf`]: `ORDER_BUILD` (`08/P4`) on every factory that can pay.
///
/// The queued type is the one the strategy's weights prefer among the factory's
/// `BUILDABLE` list (`UnitRole::unit_for`, §2.1) — the strategy as **data** reaches
/// production here, not as a code path.
pub fn produce_unit_leaf(role: UnitRole, profile: StrategyProfile) -> BoxedNode<AiBlackboard> {
    action_leaf("ProduceUnit", move |blackboard, outbox| {
        produce_unit(blackboard, outbox, role, &profile)
    })
}

/// `ORDER_BUILD` (`08/P4`) on every factory that can pay.
pub(super) fn produce_unit(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    role: UnitRole,
    profile: &StrategyProfile,
) -> Status {
    let factories = factories_needing_units(blackboard);
    let mut produced = 0;

    for factory in factories {
        let owned = |unit_type: UnitType| own_type_count(blackboard, unit_type);
        let queued = if profile.unit_variety {
            role.unit_for_with(factory.unit_type, profile, owned)
        } else {
            role.unit_for(factory.unit_type, profile)
        };
        let Some(unit_type) = queued else {
            continue;
        };

        if already_issued(blackboard, &factory, UnitOrder::Build, factory.grid) {
            continue;
        }

        // The factory pays from its complex; the head of the queue sets the timer.
        let mut source = OrderSource::from_view(&factory);
        source.build_list = vec![unit_type];
        source.build_time = heuristics::turns(unit_type).clamp(1, 255) as u8;
        source.build_rate = 1;
        source.repeat_build = false;
        source.move_to = factory.grid;

        let Some(command) = order_from_source(
            &source,
            UnitId(factory.id),
            UnitOrder::Build,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(UnitId(factory.id), UnitOrder::Build, factory.grid);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// Cycle 5: one affordable attribute upgrade of the strategy's list.
#[derive(Debug, Clone)]
struct UpgradePurchase {
    /// Unit type whose attributes the purchase changes.
    unit_type: UnitType,
    /// The type's current attributes with the purchased attribute advanced by one step
    /// (the `values` array of packet 10).
    values: UnitValues,
    /// Team gold after the purchase.
    gold_after: u32,
    /// `stats_gold_spent_on_upgrades` after the purchase.
    spent_after: u32,
}

/// Cycle 5: the cheapest affordable order of the strategy's upgrade list, or `None`.
///
/// This is `ChooseUpgrade` (`aiplayer.cpp:4194`) re-expressed over the observation: the
/// candidate list is the profile's §2.1 strategic orders, the price is the upgrade
/// screen's own quote ([`max_core::UpgradeQuote`], the displayed/human price — the
/// built-in AI's difficulty discount is not in the view), and the step is
/// `TeamUnits_UpgradeOffsetFactor` on the team **base** attribute. Ties keep the list
/// order. The purchase is refused when the attribute reached its ceiling
/// (`UpgradeQuote::can_increase`: the `UPGRADE_COST_LIMIT`, the gold and the
/// hits/speed overflow), exactly like the menu.
fn pick_upgrade(blackboard: &AiBlackboard, profile: &StrategyProfile) -> Option<UpgradePurchase> {
    let view = blackboard.view()?;
    let economy = &view.economy;
    let gold = economy.gold;
    let mut best: Option<(i32, UpgradePurchase)> = None;

    let recon_orders = reconnaissance_scan_orders(blackboard);

    for order in profile.upgrades.iter().copied().chain(recon_orders) {
        let index = order.unit_type as usize;
        let base_values = economy.base_values.get(index)?;
        let current_values = economy.current_values.get(index)?;
        let attribute = order.attribute;
        let base = base_values.get_attribute(attribute);
        let current = current_values.get_attribute(attribute);

        if base <= 0 {
            continue;
        }

        let base = u16::try_from(base).unwrap_or(u16::MAX);
        let current = u16::try_from(current.max(0)).unwrap_or(0);
        // `team_upgrade_cost`: the `ATTRIB_TURNS` topic has no research contribution.
        let factor = if attribute == max_core::ATTRIB_TURNS {
            0
        } else {
            let level = economy
                .research
                .get(attribute as usize)
                .map_or(0, |topic| topic.research_level);

            max_core::research_factor(i32::from(base), level)
        };
        let factor = u16::try_from(factor.max(0)).unwrap_or(u16::MAX);
        let mut quote = max_core::UpgradeQuote::new(attribute, base, current, factor);

        quote.actual = current;

        if !quote.can_increase(gold) {
            continue;
        }

        let cost = quote.cost();

        if cost <= 0 {
            continue;
        }

        let mut gold_after = gold;

        if !quote.increase(&mut gold_after) {
            continue;
        }

        let mut values = *current_values;
        values.set_attribute(attribute, i32::from(quote.actual));
        let spent_after = economy
            .stats_gold_spent_on_upgrades
            .saturating_add(cost as u32);

        if best
            .as_ref()
            .is_none_or(|(current_cost, _)| cost < *current_cost)
        {
            best = Some((
                cost,
                UpgradePurchase {
                    unit_type: order.unit_type,
                    values,
                    gold_after,
                    spent_after,
                },
            ));
        }
    }

    best.map(|(_, purchase)| purchase)
}

/// Buys the cheapest affordable attribute upgrade of the strategy's list.
pub fn buy_upgrade_leaf(profile: StrategyProfile) -> BoxedNode<AiBlackboard> {
    action_leaf("BuyUpgrade", move |blackboard, outbox| {
        buy_upgrade(blackboard, outbox, &profile)
    })
}

/// [`buy_upgrade_leaf`]: commit one attribute upgrade — packet 10 (the type's 13 new
/// attribute values) and packet 09 (the new gold and upgrade spending).
///
/// The two packets are exactly the upgrade screen's commit (`UpgradeMenu::Commit` +
/// `Remote_SendNetPacket_09`); the tree cannot write `TeamUnits` (it only reads the
/// `PlayerView`), so the purchase travels the command channel like a human click. The
/// team-state packet repeats the view's research array unchanged, so
/// `apply_packet_09` skips the research-centre loop and applies only the economy fields.
/// The team **name** is a UI preference the view does not carry; the packet sends an
/// empty name and `max_core` ignores it (the application owns the team name), so the
/// upgrade never overwrites another slot's name.
pub(super) fn buy_upgrade(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    profile: &StrategyProfile,
) -> Status {
    let Some(purchase) = pick_upgrade(blackboard, profile) else {
        return Status::Failure;
    };
    let Some(view) = blackboard.view() else {
        return Status::Failure;
    };

    let Ok(research) =
        <[max_core::ResearchTopicInfo; max_core::enums::RESEARCH_TOPIC_COUNT]>::try_from(
            view.economy.research.clone(),
        )
    else {
        return Status::Failure;
    };

    let team = blackboard.slot();

    outbox.push(Command::UpgradeUnitType(Packet10UpgradeUnitType {
        team,
        unit_type: purchase.unit_type,
        values: max_core::upgrade_packet_values(&purchase.values),
    }));
    outbox.push(Command::TeamState(Packet09TeamState {
        team,
        gold: purchase.gold_after,
        gold_spent_on_upgrades: purchase.spent_after,
        research,
        name: String::new(),
    }));
    blackboard.mark_upgrade_issued();

    Status::Success
}

/// Sets the extraction split of every own mine.
pub fn allocate_mining_leaf(fallback: bool) -> BoxedNode<AiBlackboard> {
    action_leaf("AllocateMining", move |blackboard, outbox| {
        allocate_mining(blackboard, outbox, fallback)
    })
}

/// `ORDER_NEW_ALLOCATE` (`08/P5`) for every own mine.
pub(super) fn allocate_mining(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    fallback: bool,
) -> Status {
    let allocations = mine_allocations(blackboard, fallback);
    let mut produced = 0;

    for (mine, split) in allocations {
        if !allocation_differs(&mine, &split) {
            continue;
        }

        if already_issued(blackboard, &mine, UnitOrder::NewAllocate, mine.grid) {
            continue;
        }

        let mut source = OrderSource::from_view(&mine);
        source.total_mining = split.total;
        source.raw_mining = split.raw;
        source.fuel_mining = split.fuel;
        source.gold_mining = split.gold;
        source.move_to = mine.grid;

        let Some(command) = order_from_source(
            &source,
            UnitId(mine.id),
            UnitOrder::NewAllocate,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(UnitId(mine.id), UnitOrder::NewAllocate, mine.grid);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// Sends the lowest-id idle surveyor to a deposit edge or the frontier.
pub fn survey_resource_leaf(explore: bool) -> BoxedNode<AiBlackboard> {
    action_leaf("SurveyResource", move |blackboard, outbox| {
        survey_resource(blackboard, outbox, explore)
    })
}

/// The lowest-id idle surveyor finishes the unsurveyed edge of a known deposit, or
/// explores the unscouted frontier.
///
/// The tie among equally near cells is the driver's own die (the reason the seeded
/// generator of the driver exists, §4.6.6) — the same rule the reference demo scout
/// uses.
///
/// `TaskSurvey::Execute` (`tasksurvey.cpp:78-113`) drives the surveyor onto a
/// surveyed deposit cell whose 3×3 window still has an unsurveyed cell; with no
/// such deposit it falls back to `FindDestination`, which explores the nearest
/// unscouted ring around the team hub (`TaskExplore`/`TaskSearchDestination`).
/// The driver keeps the survey edge and scan memories in [`AiBlackboard`]. Under
/// `FogOfWar` a base that has not surveyed yet sees an empty resource list; the
/// frontier walk is the honest replacement for the fixed map-centre march.
pub(super) fn survey_resource(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    explore: bool,
) -> Status {
    let known = unmined_resources(blackboard);

    let unit = blackboard
        .own_surveyors()
        .into_iter()
        .filter(|unit| heuristics::can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return Status::Failure;
    };

    let edge: Vec<Point> = if let Some(view) = blackboard.view() {
        known
            .iter()
            .copied()
            .filter(|cell| deposit_has_unsurveyed_edge(blackboard, view, *cell))
            .collect()
    } else {
        Vec::new()
    };

    let resources = if !edge.is_empty() {
        edge
    } else if explore {
        // `TaskSurvey::Execute` falls back to `FindDestination(unit, 1)` when no
        // known deposit has an unsurveyed neighbour: the surveyor spirals out
        // (`tasksurvey.cpp:106-113`).
        if let Some(destination) = explore_destination(blackboard, &unit) {
            return issue_explore_move(blackboard, outbox, &unit, destination);
        }

        if known.is_empty() {
            return Status::Failure;
        }

        known
    } else {
        known
    };

    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (blackboard::chebyshev(unit.grid, *cell), *cell))
        .collect();

    best.sort_by_key(|(distance, cell)| (*distance, cell.x, cell.y));

    let Some(first) = best.first().copied() else {
        return Status::Failure;
    };

    let ring: Vec<Point> = best
        .iter()
        .filter(|(distance, _)| *distance == first.0)
        .map(|(_, cell)| *cell)
        .collect();

    let index = blackboard.rng_mut().choose_index(ring.len()).unwrap_or(0);
    let destination = ring[index];

    if destination == unit.grid {
        return Status::Failure;
    }

    if already_issued(blackboard, &unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, &unit)
    {
        return Status::Failure;
    }

    let source = OrderSource::from_view(&unit);

    match move_order_from_source(&source, UnitId(unit.id), destination) {
        Some(command) => {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

            Status::Success
        }
        None => Status::Failure,
    }
}

/// Sends every idle scout to the resources no mine covers yet.
pub fn scout_resources_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ScoutResources", scout_resources)
}

/// Idle scouts walk to the resources no mine covers yet, or explore the unscouted
/// frontier when the resource list is empty.
///
/// The horde's reconnaissance (`TaskExplore`/`TaskSurvey`, §1.3). Each scout takes the
/// nearest resource cell no mine covers, and the cells are handed out one per scout in
/// Chebyshev order, so a group spreads instead of stacking on one deposit. With no
/// known deposit the scout explores the nearest unscouted ring (`TaskExplore` →
/// `TaskSearchDestination`) instead of returning `Failure`. A withdrawal or an
/// engagement ordered earlier in the same turn has already taken the unit, and
/// `can_be_ordered` keeps the tree from resetting a route. No RNG is used: the walk is
/// reproducible, and two scouts at equal distance resolve by their id order.
pub(super) fn scout_resources(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let resources = unmined_resources(blackboard);

    let scouts: Vec<ViewUnit> = blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == UnitType::Scout && heuristics::can_be_ordered(unit))
        .cloned()
        .collect();

    // Cycle 4/`TaskExplore`: with no known deposit the scout explores the map
    // (`IsVisited` of `TaskExplore` is the explored memory, not the resource list).
    if resources.is_empty() {
        let mut produced = 0;

        for scout in scouts {
            if let Some(destination) = explore_destination(blackboard, &scout) {
                if issue_explore_move(blackboard, outbox, &scout, destination) == Status::Success {
                    produced += 1;
                }
            }
        }

        return if produced > 0 {
            Status::Success
        } else {
            Status::Failure
        };
    }

    let mut taken: Vec<Point> = Vec::new();
    let mut produced = 0;

    for scout in scouts {
        let mut best: Vec<(i16, i16, i16, Point)> = resources
            .iter()
            .filter(|cell| !taken.contains(*cell))
            .map(|cell| {
                (
                    blackboard::chebyshev(scout.grid, *cell),
                    cell.x,
                    cell.y,
                    *cell,
                )
            })
            .collect();

        best.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));

        let Some((_, _, _, destination)) = best.first().copied() else {
            break;
        };

        if destination == scout.grid {
            taken.push(destination);
            continue;
        }

        if already_issued(blackboard, &scout, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &scout)
        {
            taken.push(destination);
            continue;
        }

        let source = OrderSource::from_view(&scout);

        if let Some(command) = move_order_from_source(&source, UnitId(scout.id), destination) {
            outbox.push(command);
            blackboard.mark_issued(UnitId(scout.id), UnitOrder::Move, destination);
            taken.push(destination);
            produced += 1;
        }
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}
