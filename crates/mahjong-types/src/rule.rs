//! Declarative rule vocabulary: actions, hooks, facts, visibility, patterns, predicates, and effects.

use serde::{Deserialize, Serialize};

use crate::adjudication::{BlockReason, ViolationPlan};
use crate::ids::{NativeAmount, PatternId, RuleId, SeatCount};
use crate::ratio::ExactRatio;
use crate::tile::{BonusRole, SeatTileId, Suit, TileKind};
use crate::wall::{IndicatorSpec, WallProcedure};

/// Every gameplay action kind governed by rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ActionKind {
    Exchange,
    ChooseMissingSuit,
    Draw,
    ExposeFlower,
    ExtractBonus,
    Discard,
    Chi,
    Pong,
    Kong,
    SpecialKong,
    ChooseKongReplacement,
    WinKongCandidate,
    Win,
    FlowerWin,
    OpeningWin,
    Pass,
    Riichi,
    Declare,
    Arrange,
    EndTurn,
}

/// Named readiness or table declarations across regional rulesets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DeclarationKind {
    Riichi,
    DoubleRiichi,
    /// 湖北卡五星 亮倒 (exposes ready hand).
    LiangDao,
    /// 上海敲麻 敲.
    Qiao,
    /// 哈尔滨 吃听.
    ChiTing,
    /// 哈尔滨 碰听.
    PongTing,
    /// General 报听.
    BaoTing,
}

/// Argument for `Action::Declare`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Declaration {
    pub kind: DeclarationKind,
    pub discard: Option<SeatTileId>,
    pub exposed_tiles: Vec<SeatTileId>,
}

/// Lifecycle hook at which a [`Clause`] is evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Hook {
    Setup,
    Opening,
    OpeningWin,
    Attempt(ActionKind),
    Restrict(ActionKind),
    CheckShape,
    CheckWin,
    ScoreWin,
    WinsResolved,
    AfterRetirement,
    ObligationExpired,
    Settlement,
    PostWinFlip,
    DrawCheck,
}

/// Visibility domain of a [`Fact`].
///
/// The ruleset validator rejects `SettlementOnly` and `HiddenWall` facts inside
/// action/restriction/mask hooks so rules can never leak hidden information.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FactVisibility {
    Public,
    OwnSeat,
    OfferContext,
    SettlementOnly,
    HiddenWall,
}

/// Typed fact tested by [`Predicate::Fact`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Fact {
    // Phase / public table facts
    OwnDrawTurn,
    OwnDiscardTurn,
    DiscardResponse,
    RobKongResponse,
    OpeningPhase,
    AfterClaim,
    IsDealer,
    ActiveSeatsLte(u8),
    ActiveSeatsEq(u8),
    WallRemainingEq(u16),
    WallRemainingLte(u16),

    // Own-seat facts
    ClosedHand,
    OpenHand,
    HoldsMissingSuit,
    TileIsMissingSuit,
    WinningHandHasMissingSuit,
    HasConcealedKong,
    HasAddedKong,
    HasSpecialKong,
    HasFlower,
    CanSelfDrawWin,
    IsReady,
    Declared(DeclarationKind),
    NotDeclared(DeclarationKind),
    InFuriten,
    InMissedWinPass,
    PostChiSameTile,
    FlowerCountGte(u8),
    WildcardCountEq(u8),
    WildcardCountGte(u8),

    // Offer-context facts (only valid during claim / win-on-offer hooks)
    HasPairForOffered,
    HasTripletForOffered,
    HasSequenceForOffered,
    MayClaim,
    CanWinOnOffered,

    // Win-circumstance facts
    SelfDraw,
    DiscardWin,
    RobAddedKongWin,
    RobConcealedKongWin,
    DrawCauseKongReplacement,
    DrawCauseFlowerReplacement,
    FirstDiscardAfterKong,
    ChainedKong,
    LastWallTile,
    LastDiscard,
    OpeningHandWin,

    // Settlement-only facts (rejected in action/mask hooks!)
    SeatHasMissingSuit,
    SeatIsReady,
    SeatIsWinner,
    ThirdWinnerTriggered,
    WallExhausted,

    // Hidden-wall fact (rejected in action/mask hooks!)
    HiddenWallTileMatches(TileKind),

    /// Named extension fact with explicit visibility classification.
    Custom {
        name: String,
        visibility: FactVisibility,
    },
}

impl Fact {
    /// Visibility domain of this fact for static leak validation.
    pub fn visibility(&self) -> FactVisibility {
        match self {
            Fact::OwnDrawTurn
            | Fact::OwnDiscardTurn
            | Fact::DiscardResponse
            | Fact::RobKongResponse
            | Fact::OpeningPhase
            | Fact::AfterClaim
            | Fact::IsDealer
            | Fact::ActiveSeatsLte(_)
            | Fact::ActiveSeatsEq(_)
            | Fact::WallRemainingEq(_)
            | Fact::WallRemainingLte(_)
            | Fact::SelfDraw
            | Fact::DiscardWin
            | Fact::RobAddedKongWin
            | Fact::RobConcealedKongWin
            | Fact::DrawCauseKongReplacement
            | Fact::DrawCauseFlowerReplacement
            | Fact::FirstDiscardAfterKong
            | Fact::ChainedKong
            | Fact::LastWallTile
            | Fact::LastDiscard
            | Fact::OpeningHandWin => FactVisibility::Public,

            Fact::ClosedHand
            | Fact::OpenHand
            | Fact::HoldsMissingSuit
            | Fact::TileIsMissingSuit
            | Fact::WinningHandHasMissingSuit
            | Fact::HasConcealedKong
            | Fact::HasAddedKong
            | Fact::HasSpecialKong
            | Fact::HasFlower
            | Fact::CanSelfDrawWin
            | Fact::IsReady
            | Fact::Declared(_)
            | Fact::NotDeclared(_)
            | Fact::InFuriten
            | Fact::InMissedWinPass
            | Fact::PostChiSameTile
            | Fact::FlowerCountGte(_)
            | Fact::WildcardCountEq(_)
            | Fact::WildcardCountGte(_) => FactVisibility::OwnSeat,

            Fact::HasPairForOffered
            | Fact::HasTripletForOffered
            | Fact::HasSequenceForOffered
            | Fact::MayClaim
            | Fact::CanWinOnOffered => FactVisibility::OfferContext,

            Fact::SeatHasMissingSuit
            | Fact::SeatIsReady
            | Fact::SeatIsWinner
            | Fact::ThirdWinnerTriggered
            | Fact::WallExhausted => FactVisibility::SettlementOnly,

            Fact::HiddenWallTileMatches(_) => FactVisibility::HiddenWall,

            Fact::Custom { visibility, .. } => *visibility,
        }
    }
}

/// Composable declarative hand shape pattern.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HandPattern {
    /// Standard `sets` groups (sequences/triplets/kongs) plus one pair.
    /// Supports 4-set (13/14-tile), 5-set (台湾十六张 16/17-tile), 碰碰胡 (`forbid_sequences`),
    /// 平胡 (`require_sequences`), and 长沙 2/5/8 pair (`pair_ranks: Some(vec![2, 5, 8])`).
    SetsAndPair {
        sets: u8,
        require_sequences: bool,
        forbid_sequences: bool,
        pair_ranks: Option<Vec<u8>>,
    },
    /// Seven pairs (`allow_duplicates = true` permits 龙七对 / four-of-a-kind as two pairs).
    SevenPairs {
        allow_duplicates: bool,
    },
    /// 国士无双 / 十三幺.
    ThirteenOrphans,
    /// 字一色 / all honors.
    AllHonors,
    /// 花糊 (e.g. Hong Kong 7 or 8 flowers).
    FlowerHand {
        min_flowers: u8,
    },
    AllOf(Vec<HandPattern>),
    AnyOf(Vec<HandPattern>),
    Not(Box<HandPattern>),
    Custom(PatternId),
}

/// Boolean guard expression for a [`Clause`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Predicate {
    Always,
    Otherwise,
    Fact(Fact),
    Matches(HandPattern),
    Not(Box<Predicate>),
    All(Vec<Predicate>),
    Any(Vec<Predicate>),
}

/// Value awarded by a scoring pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AwardValue {
    Fan(u32),
    Points(i128),
    Multiplier(ExactRatio),
    FixedBeans(ExactRatio),
}

/// Pattern award configuration for `Effect::Award`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PatternAwardSpec {
    pub pattern: PatternId,
    pub value: AwardValue,
    /// Whether this pattern counts toward minimum qualifying score / yaku requirement.
    pub qualifying: bool,
    /// Lower-tier patterns excluded when this pattern is awarded (e.g. MCR exclusion table).
    pub excludes: Vec<PatternId>,
}

/// Kong payment adjustment rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KongPaymentRule {
    PayImmediate,
    /// 呼叫转移: transfer kong proceeds to the winner(s) of 杠上炮.
    TransferToWinners,
    /// Cancel kong payment on 杠上炮 (e.g. Sichuan SBR).
    CancelOnGangShangPao,
    /// 退杠: refund kong payments if player is unready at wall exhaustion.
    RefundIfUnready,
}

/// Declarative tile inventory covering all surveyed regional rulesets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TileInventorySpec {
    /// 108 suited tiles (四川血战到底, 四川血流成河, 湖南转转).
    Standard108,
    /// 136 tiles: 108 suited + 28 honors (广东鸡平胡/推倒胡, 日本立直 WRC without red 5s, Botzone MCR).
    Standard136,
    /// 144 tiles: 136 + 8 standard flowers (国标 MCR, 香港, 惠州, 福州).
    Standard144,
    /// 112 tiles: 108 suited + 4 红中 wildcards (四川红中 / 湖南红中).
    SichuanHongzhong112,
    /// 100 tiles: 筒 + 条 + 28 honors (广东100张).
    Guangdong100,
    /// 84 tiles: 筒 + 条 + 中发白 (湖北卡五星).
    Kaxing84,
    /// 136 tiles with one red five per suit (日本立直 with 赤ドラ).
    RiichiRedFives136,
    /// 108 tiles: 1m/9m + 筒 + 条 + 28 honors (日本三人麻雀).
    Sanma108,
    /// 148 tiles: 144 + 4 animals (Singapore Mahjong).
    Singapore148,
    /// 84 tiles: 筒 + honors + flowers + Fly jokers (Malaysian 3-player Mahjong).
    Malaysian3p84,
    /// 160 tiles: 136 + 16 flowers + 8 constrained jokers (Vietnamese Mahjong).
    Vietnamese160,
    /// Explicit `(TileKind, count)` inventory for any custom variant.
    Custom(Vec<(TileKind, u8)>),
}

/// Direction of 换三张 tile exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ExchangeDirection {
    Clockwise,
    CounterClockwise,
    Across,
    DiceDetermined,
}

/// Bonus tile configuration (flowers, 福州 honors-as-bonus, Singapore animals, 三麻 北抜きドラ).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BonusConfig {
    pub bonus_tiles: Vec<TileKind>,
    pub role: BonusRole,
    pub auto_replace: bool,
    pub allow_discard: bool,
    pub flower_win_min: Option<u8>,
    pub score_per_bonus: i128,
    pub counts_toward_minimum: bool,
}

/// Substitution constraint on a wildcard or joker tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WildcardConstraint {
    AnyPlayable,
    SuitedOnly,
    HonorOnly,
    RestrictedSuit(Suit),
    SetsOnly,
    ExcludeBonus,
}

/// Wildcard / joker configuration (红中赖子, 武汉七皮四赖, 上海百搭, 杭州财神, 宁波三/七百搭, Vietnamese jokers).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WildcardConfig {
    pub wildcards: Vec<TileKind>,
    pub constraint: WildcardConstraint,
    pub dynamic_indicator: Option<IndicatorSpec>,
    pub max_per_hand: Option<u8>,
    pub no_wildcard_bonus_fan: Option<u32>,
}

/// Declaration mechanic configuration (立直, 亮倒, 敲麻, 吃听/碰听, 报听).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent serializable rule flags must retain their public JSON fields."
)]
pub struct DeclarationConfig {
    pub kind: DeclarationKind,
    pub deposit_native: NativeAmount,
    pub requires_closed: bool,
    pub requires_ready: bool,
    pub exposes_hand: bool,
    pub locks_hand: bool,
    pub refund_deposit_on_ron: bool,
    /// Amount the first declarer pays each opponent on an exhaustive draw.
    #[serde(default)]
    pub first_declarer_draw_fee: NativeAmount,
}

/// How simultaneous discard wins (一炮多响) are resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MultiWinPolicy {
    /// Head bump (头跳): only the closest winner counter-clockwise from discarder wins.
    SingleClosest,
    /// Up to two simultaneous winners; triple ron aborts or falls back per ruleset.
    DoubleOnly,
    /// All eligible claiming winners win simultaneously (一炮多响).
    MultiRonAllowed,
}

/// Claim priority, robbing, and restriction configuration.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent serializable rule flags must retain their public JSON fields."
)]
pub struct ClaimPriorityConfig {
    #[serde(default)]
    pub concealed_kong_visible: bool,
    /// After a ready kong the actor may opt to expose two tail candidates.
    #[serde(default)]
    pub allow_two_tile_kong_replacement: bool,
    pub win_over_kong_pong: bool,
    pub kong_pong_over_chi: bool,
    pub multi_win: MultiWinPolicy,
    pub forbid_ordinary_discard_win: bool,
    pub allow_rob_added_kong: bool,
    pub allow_rob_concealed_kong: bool,
    pub allow_rob_second_kong: bool,
    pub chained_kong_counts_as_gang_shang_pao: bool,
    /// 大众麻将: forbidding immediate discard of the same tile just claimed via 吃.
    pub post_chi_same_tile_forbidden: bool,
    /// 漏胡: passing a discard win blocks claiming a discard win until next turn.
    pub missed_win_pass_blocks_until_next_turn: bool,
    /// 振听: Riichi furiten blocks discard wins while keeping self-draw wins legal.
    pub furiten_blocks_discard_win: bool,
}

impl Default for ClaimPriorityConfig {
    fn default() -> Self {
        Self {
            concealed_kong_visible: false,
            allow_two_tile_kong_replacement: false,
            win_over_kong_pong: true,
            kong_pong_over_chi: true,
            multi_win: MultiWinPolicy::MultiRonAllowed,
            forbid_ordinary_discard_win: false,
            allow_rob_added_kong: true,
            allow_rob_concealed_kong: false,
            allow_rob_second_kong: false,
            chained_kong_counts_as_gang_shang_pao: false,
            post_chi_same_tile_forbidden: false,
            missed_win_pass_blocks_until_next_turn: false,
            furiten_blocks_discard_win: false,
        }
    }
}

/// Claim window timing configuration.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClaimTimingConfig {
    pub hold_next_draw_for_claims: bool,
    pub allow_late_ron_until_next_discard: bool,
    pub default_human_ms: u32,
    pub default_bot_ms: u32,
}

impl Default for ClaimTimingConfig {
    fn default() -> Self {
        Self {
            hold_next_draw_for_claims: true,
            allow_late_ron_until_next_discard: false,
            default_human_ms: 3000,
            default_bot_ms: 100,
        }
    }
}

/// How self-draw (自摸) payments are calculated across opponents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SelfDrawPaymentRule {
    AllActiveEqual,
    AllActiveDealerDouble,
    /// 四川 自摸加底.
    AllActiveAddBase(NativeAmount),
    /// 四川 自摸加番.
    AllActiveAddFan(u32),
    DiscarderOnly,
    /// 国标 MCR: every opponent pays `base_per_seat + hand_points`.
    McrStandard {
        base_per_seat: NativeAmount,
    },
}

/// Reference win specification anchoring the `100 金豆` normalization rate.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReferenceWinSpec {
    pub description: String,
    pub reference_native_gain: NativeAmount,
    pub target_beans: ExactRatio,
}

impl ReferenceWinSpec {
    pub fn bean_rate(&self) -> Result<ExactRatio, crate::RuleError> {
        if self.reference_native_gain.0 <= 0 || !self.target_beans.is_positive() {
            return Err(crate::RuleError::InvalidReferenceWin);
        }
        self.target_beans
            .checked_div(self.reference_native_gain.into())
            .map_err(|_ratio_error| crate::RuleError::InvalidReferenceWin)
    }

    pub fn standard(description: impl Into<String>, reference_native_gain: NativeAmount) -> Self {
        Self {
            description: description.into(),
            reference_native_gain,
            target_beans: ExactRatio::from_int(100),
        }
    }
}

/// What happens after a confirmed win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ContinuationMode {
    EndOnFirstWin,
    /// 四川血战到底: winners retire; stop when `stop_at_winners` seats have won (typically 3) or wall ends.
    XueZhanDaoDi {
        stop_at_winners: u8,
    },
    /// 四川血流成河: winners stay active and may win again until wall exhaustion.
    XueLiuChengHe {
        keep_win_area: bool,
    },
}

/// Distinguishes a multiplier on a win from separately settled retained 精.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum ChongGuanBasis {
    #[default]
    WinShare,
    RetainedJing,
}

/// Liability for an immediate replacement win following a direct open kong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DirectKongLiability {
    SupplierOneShare,
    SupplierAllShares,
}

/// Number of hand shares charged when an added kong is robbed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RobbedKongPayment {
    AsDiscard,
    PromoterAllShares,
    Split { promoter: u8, each_other: u8 },
}

/// Per-action fee and flip credit. The supplier pays for chi, pong and open
/// kong. Each opponent pays for added or concealed kong and 报听.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CallPayment {
    pub native: NativeAmount,
    pub flip_credits: u8,
}

/// JJ 中牌. A sole winner adds accumulated credits to the base flip count,
/// bounded by the cap and drawable tail, then scores each physical match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DazhongJjSpec {
    pub chi: CallPayment,
    pub pong: CallPayment,
    pub open_kong: CallPayment,
    pub added_kong: CallPayment,
    pub concealed_kong: CallPayment,
    pub bao_ting: CallPayment,
    pub reverse_same_face_chi: bool,
    pub base_flips: u8,
    pub max_flips: u8,
    pub native_per_match: NativeAmount,
}

/// Declarative settlement rules covering all regional end-of-hand mechanics.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SettlementRule {
    ChaHuaZhu {
        trigger_on_third_winner: bool,
        trigger_on_wall_exhausted: bool,
        penalty_native: NativeAmount,
        pay_to_non_huazhu_only: bool,
    },
    ChaJiao {
        use_max_eligible_hand: bool,
        exclude_circumstance_bonuses: bool,
        pay_retired_winners: bool,
    },
    AnimalPairBonus {
        native_per_pair: NativeAmount,
    },
    FlowerBonus {
        native_per_flower: NativeAmount,
        exclude_chicken_hand: bool,
    },
    OpeningHandBonus {
        native_per_opponent: NativeAmount,
        #[serde(default)]
        ends_hand: bool,
        #[serde(default)]
        apply_birds: bool,
    },
    /// Immediate kong fees. Tables without an override use 2/1/2.
    KongTariffs {
        #[serde(default = "two_native")]
        open_supplier: NativeAmount,
        #[serde(default = "one_native")]
        added_each: NativeAmount,
        #[serde(default = "two_native")]
        concealed_each: NativeAmount,
    },
    DirectKongWin(DirectKongLiability),
    RobbedAddedKong(RobbedKongPayment),
    LateDiscardLiability {
        max_drawable_tiles: u16,
        supplier_shares: u8,
    },
    DazhongJj(DazhongJjSpec),
    BaoPaiMultiplier {
        multiplier: ExactRatio,
    },
    ChongGuan {
        #[serde(default)]
        basis: ChongGuanBasis,
        threshold: i128,
        multiplier: ExactRatio,
    },
    MaMultiplier {
        #[serde(default)]
        multiply_kongs: bool,
        count: u8,
        from_tail: bool,
    },
    ZhuaNiao {
        count: u8,
        native_per_bird: NativeAmount,
    },
    ZhuoJi {
        include_lower: bool,
        native_per_chicken: NativeAmount,
    },
    JiPingHuCap {
        max_fan: u32,
    },
}

/// Effect produced when a [`Clause`]'s predicate matches.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Effect {
    Legal,
    Impossible(BlockReason),
    Punish(ViolationPlan),
    Award(PatternAwardSpec),
    AdjustKong(KongPaymentRule),
    SetSeatCount(SeatCount),
    SetStartingHandSize(u8),
    SetTileInventory(TileInventorySpec),
    SetWallProcedure(WallProcedure),
    RequireExchange {
        count: u8,
        same_suit: bool,
        direction_rule: ExchangeDirection,
    },
    RequireMissingSuit,
    AcceptShape(HandPattern),
    DenyWin(PatternId),
    RetireWinners,
    KeepWinnersActive,
    EndHand,
    SetMinScore {
        points: i128,
        excludes_bonus: bool,
    },
    SetCap {
        max_fan: Option<u32>,
        max_native: Option<i128>,
    },
    ConfigureBonus(BonusConfig),
    ConfigureWildcard(WildcardConfig),
    ConfigureDeclaration(DeclarationConfig),
    ConfigureSettlement(SettlementRule),
    ConfigureClaimTiming(ClaimTimingConfig),
    ConfigurePriority(ClaimPriorityConfig),
    ConfigureSelfDrawPayment(SelfDrawPaymentRule),
    ConfigureReferenceWin(ReferenceWinSpec),
    ConfigureContinuation(ContinuationMode),
}

/// One guarded rule clause.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Clause {
    pub hook: Hook,
    pub when: Predicate,
    pub effect: Effect,
}

/// A reusable named mechanic consisting of one or more [`Clause`]s.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rule {
    pub id: RuleId,
    pub clauses: Vec<Clause>,
}

fn one_native() -> NativeAmount {
    NativeAmount(1)
}
fn two_native() -> NativeAmount {
    NativeAmount(2)
}
