//! Team, clan, difficulty, mode, planet, research and match-state enums.
//!
//! Split from `enums` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Teams
// ---------------------------------------------------------------------------

// `TeamKind` is declared in `team.rs` (the skeleton keeps the name); here only
// the C++ value conversions and the idiomatic alias `TeamType` are added.
impl_all!(TeamKind, [None, Player, Computer, Remote, Eliminated]);
impl_conversions!(TeamKind, u8, [None, Player, Computer, Remote, Eliminated]);
impl_conversions!(TeamKind, u16, [None, Player, Computer, Remote, Eliminated]);

/// Alias of the C++/save.md `TeamType` / `PlayerType`.
///
/// Values: `None=0`, `Player=1` (`TEAM_TYPE_PLAYER`), `Computer=2`,
/// `Remote=3`, `Eliminated=4`.
pub type TeamType = TeamKind;

enum_u8! {
    /// Team index — C++ `PlayerTeamType`, save.md `TeamIndex`.
    ///
    /// Within the crate the team identifier is the newtype [`TeamId`]; this enum is needed
    /// for exact parsing of saves and network packets.
    TeamIndex {
        Red = 0x00,
        Green = 0x01,
        Blue = 0x02,
        Gray = 0x03,
        Alien = 0x04,
    }
}

/// `PLAYER_TEAM_MAX` from `enums.hpp`: number of team indices (0..=4).
pub const PLAYER_TEAM_MAX: u8 = 5;

impl From<TeamIndex> for TeamId {
    #[inline]
    fn from(value: TeamIndex) -> Self {
        Self(value as u8)
    }
}

impl TryFrom<TeamId> for TeamIndex {
    type Error = InvalidEnumValue;

    #[inline]
    fn try_from(value: TeamId) -> Result<Self, Self::Error> {
        Self::try_from(value.0)
    }
}

impl TeamId {
    /// Red team (`PLAYER_TEAM_RED`).
    pub const RED: Self = Self(0);
    /// Green team (`PLAYER_TEAM_GREEN`).
    pub const GREEN: Self = Self(1);
    /// Blue team (`PLAYER_TEAM_BLUE`).
    pub const BLUE: Self = Self(2);
    /// Gray team (`PLAYER_TEAM_GRAY`).
    pub const GRAY: Self = Self(3);
    /// Pseudo-team of neutral units (`PLAYER_TEAM_ALIEN`).
    pub const ALIEN: Self = Self(4);
    /// The value of `PLAYER_TEAM_MAX` (not a team, but a counter).
    pub const MAX: Self = Self(PLAYER_TEAM_MAX);
}

enum_u8! {
    /// Team clan — C++ `TeamClanType`, save.md `TeamClan` (1–8, random is 0).
    TeamClan {
        Random = 0x00,
        TheChosen = 0x01,
        CrimsonPath = 0x02,
        VonGriffin = 0x03,
        AyersHand = 0x04,
        Musashi = 0x05,
        /// `TEAM_CLAN_SACRED_EIGHTS` (0x06); canon name is «Sacred Eight» (singular).
        SacredEight = 0x06,
        SevenKnights = 0x07,
        AxisInc = 0x08,
    }
}

/// Alias of the C++ name `TeamClanType`.
pub type TeamClanType = TeamClan;

enum_u8! {
    /// AI difficulty level — C++ `OpponentType`, save.md `OpponentType`.
    Opponent {
        Clueless = 0,
        Apprentice = 1,
        Average = 2,
        Expert = 3,
        Master = 4,
        God = 5,
    }
}

/// Alias of the C++/save.md `OpponentType`.
pub type OpponentType = Opponent;

enum_u8! {
    /// Game mode — C++ anonymous `PLAY_MODE_*`, save.md `PlayMode`.
    PlayMode {
        TurnBased = 0,
        SimultaneousMoves = 1,
        Unknown = 2,
    }
}

enum_u8! {
    /// Victory type — C++ anonymous `VICTORY_TYPE_*`, save.md `VictoryType`.
    VictoryType {
        Duration = 0,
        Score = 1,
    }
}

enum_u8! {
    /// Save file type — save.md `FileType` (match/lobby context).
    FileType {
        Custom = 0,
        Tutorial = 1,
        Campaign = 2,
        HotSeat = 3,
        Multiplayer = 4,
        Demo = 5,
        Debug = 6,
        Text = 7,
        Scenario = 8,
        MultiScenario = 9,
    }
}

enum_u8! {
    /// Planet — save.md `PlanetType`, C++ `PlanetType` (`planetselectmenu.hpp`).
    Planet {
        Snowcrab = 0,
        Frigia = 1,
        IceBerg = 2,
        TheCooler = 3,
        UltimaThule = 4,
        LongFloes = 5,
        IronCross = 6,
        Splatterscape = 7,
        PeakABoo = 8,
        ValentinesPlanet = 9,
        ThreeRings = 10,
        GreatDivide = 11,
        NewLuzon = 12,
        MiddleSea = 13,
        HighImpact = 14,
        Sanctuary = 15,
        Islandia = 16,
        Hammerhead = 17,
        Freckles = 18,
        Sandspit = 19,
        GreatCircle = 20,
        LongPassage = 21,
        FlashPoint = 22,
        Bottleneck = 23,
    }
}

/// Alias of the C++/save.md `PlanetType`.
pub type PlanetType = Planet;

enum_u8! {
    /// Research topic — C++ `ResearchTopicType`, save.md `ResearchTopic`.
    ///
    /// The order matches the `UnitValues` attributes (`ATTRIB_*`).
    ResearchTopic {
        Attack = 0,
        Shots = 1,
        Range = 2,
        Armor = 3,
        Hits = 4,
        Speed = 5,
        Scan = 6,
        Cost = 7,
    }
}

/// Alias of the C++ name `ResearchTopicType`.
pub type ResearchTopicType = ResearchTopic;

/// `RESEARCH_TOPIC_COUNT` from `enums.hpp`.
pub const RESEARCH_TOPIC_COUNT: usize = ResearchTopic::COUNT;

enum_u8! {
    /// Match state — C++ `GameStateType` (16 values).
    GameStateType {
        Unused0 = 0x0,
        Unused1 = 0x1,
        Unused2 = 0x2,
        MainMenu = 0x3,
        Unused4 = 0x4,
        Unused5 = 0x5,
        GameSetup = 0x6,
        SiteSelect = 0x7,
        InGame = 0x8,
        EndTurn = 0x9,
        LoadGame = 0xA,
        TurnActive = 0xB,
        DeployingUnits = 0xC,
        SiteSelected = 0xD,
        ExitSiteSelect = 0xE,
        FatalError = 0xF,
    }
}

enum_u8! {
    /// Team outcome — C++ `WinLossState`.
    WinLossState {
        Generic = 0,
        Pending = 1,
        Won = 2,
        Lost = 3,
    }
}

enum_u8! {
    /// AI strategy — C++ `AiStrategyType` (0..=9, `AI_STRATEGY_MAX` = 10).
    AiStrategy {
        Random = 0,
        Defensive = 1,
        Missiles = 2,
        Air = 3,
        Sea = 4,
        ScoutHorde = 5,
        TankHorde = 6,
        FastAttack = 7,
        CombinedArms = 8,
        Espionage = 9,
    }
}

/// `AI_STRATEGY_MAX` — strategy counter (not a variant).
pub const AI_STRATEGY_MAX: u8 = 10;

enum_u8! {
    /// AI caution level — C++ `CautionLevelType`.
    CautionLevel {
        None = 0,
        AvoidReactionFire = 1,
        AvoidNextTurnsFire = 2,
        AvoidAllDamage = 3,
    }
}
