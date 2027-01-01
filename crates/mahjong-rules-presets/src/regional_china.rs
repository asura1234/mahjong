//! Version 1 practice profiles for regional Chinese play.
//! Ruleset has no edition_note field. Keep edition-specific details that lack a
//! typed effect with the reference description so they survive resolution/replay.

use mahjong_types::{
    ActionKind, AmountFormula, AwardValue, BlockReason, BonusConfig, BonusRole, CallPayment,
    ChangePolicy, ClaimPriorityConfig, Clause, ContinuationMode, DazhongJjSpec, DeclarationConfig,
    DeclarationKind, Dragon, Effect, ExactRatio, Fact, FactVisibility, Flower, HandPattern, Hook,
    IndicatorSpec, NativeAmount, OpeningFlowerPolicy, PatternAwardSpec, PatternId, Payer,
    PaymentTiming, Penalty, PostWinFlipRule, PostWinFlipSpec, Predicate, Recipients, Recovery,
    ReferenceWinSpec, RobbedKongPayment, Rule, Ruleset, SeatCount, SelfDrawPaymentRule,
    SettlementRule, TileInventorySpec, TileKind, ViolationPlan, WallProcedure, WildcardConfig,
    WildcardConstraint, Wind,
};

pub fn regional_china_presets() -> Vec<Ruleset> {
    vec![
        dazhong_jj(),
        jilin(),
        shanghai_qiaoma(),
        shanghai_baida(),
        shanghai_qinghunpeng(),
        guiyang_shangji(),
        guiyang_shangxiaji(),
        hangzhou_white(),
        hangzhou_flip(),
        shenyang(),
        nanjing(),
        nanchang(),
        fuzhou(),
        ningbo_three(),
        ningbo_seven(),
        ningbo_xueliu_seven(),
        harbin(),
    ]
}

// The Asian profiles share the same practice rulings, wall defaults and shape vocabulary.
pub(super) struct Practice {
    ruleset: Ruleset,
    inventory: TileInventorySpec,
    seats: SeatCount,
    pub(super) wall: WallProcedure,
    pub(super) seven_pairs: bool,
    pub(super) minimum: i128,
    hand_size: u8,
    chi: bool,
    priority: ClaimPriorityConfig,
    continuation: ContinuationMode,
    self_draw: SelfDrawPaymentRule,
}

pub(super) fn clause(hook: Hook, when: Predicate, effect: Effect) -> Clause {
    Clause { hook, when, effect }
}

fn fact(f: Fact) -> Predicate {
    Predicate::Fact(f)
}

fn own(name: &str) -> Predicate {
    fact(Fact::Custom {
        name: name.into(),
        visibility: FactVisibility::OwnSeat,
    })
}

fn shape(name: &str) -> Predicate {
    Predicate::Matches(HandPattern::Custom(name.into()))
}

fn sets_and_pair(sets: u8, forbid_sequences: bool) -> HandPattern {
    HandPattern::SetsAndPair {
        sets,
        require_sequences: false,
        forbid_sequences,
        pair_ranks: None,
    }
}

const SEVEN_PAIRS: HandPattern = HandPattern::SevenPairs {
    allow_duplicates: true,
};

// Each supported practice inventory specifies its wall layout.
pub(super) enum PracticeInventory {
    Standard108,
    SichuanHongzhong112,
    Standard136,
    Standard144,
    Singapore148,
    Malaysian3p84,
    Vietnamese160,
}
impl PracticeInventory {
    fn layout(self) -> (TileInventorySpec, Vec<u8>) {
        match self {
            Self::Standard108 => (TileInventorySpec::Standard108, vec![14, 13, 14, 13]),
            Self::SichuanHongzhong112 => (TileInventorySpec::SichuanHongzhong112, vec![14; 4]),
            Self::Standard136 => (TileInventorySpec::Standard136, vec![17; 4]),
            Self::Standard144 => (TileInventorySpec::Standard144, vec![18; 4]),
            Self::Singapore148 => (TileInventorySpec::Singapore148, vec![19, 18, 19, 18]),
            Self::Malaysian3p84 => (TileInventorySpec::Malaysian3p84, vec![14; 3]),
            Self::Vietnamese160 => (TileInventorySpec::Vietnamese160, vec![20; 4]),
        }
    }
}
impl Practice {
    pub(super) fn new(
        id: &str,
        name: &str,
        inventory: PracticeInventory,
        reference: &str,
        gain: i128,
        edition_note: &str,
    ) -> Self {
        let mut wall = WallProcedure::standard_136();
        let (inventory, stacks) = inventory.layout();
        wall.seat_stacks = stacks;
        let seats = if inventory == TileInventorySpec::Malaysian3p84 {
            SeatCount::Three
        } else {
            SeatCount::Four
        };
        let mut p = Self {
            ruleset: Ruleset {
                edition_status: mahjong_types::EditionStatus::Provisional,
                id: id.into(),
                name: name.into(),
                version: "1".into(),
                allowed_changes: ChangePolicy::Locked,
                rules: vec![],
            },
            inventory,
            seats,
            wall,
            seven_pairs: false,
            minimum: 0,
            hand_size: 13,
            chi: true,
            priority: ClaimPriorityConfig::default(),
            continuation: ContinuationMode::EndOnFirstWin,
            self_draw: SelfDrawPaymentRule::AllActiveEqual,
        };
        p.effect(
            "reference",
            Hook::Setup,
            Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
                format!("{reference}. Provisional practice v1. {edition_note}"),
                NativeAmount(gain),
            )),
        );
        p
    }

    pub(super) fn rule(&mut self, id: &str, clauses: Vec<Clause>) {
        self.ruleset.rules.push(Rule {
            id: id.into(),
            clauses,
        });
    }

    pub(super) fn effect(&mut self, id: &str, hook: Hook, effect: Effect) {
        self.rule(id, vec![clause(hook, Predicate::Always, effect)]);
    }

    pub(super) fn award(
        &mut self,
        id: &str,
        when: Predicate,
        value: AwardValue,
        excludes: &[&str],
    ) {
        let spec = PatternAwardSpec {
            pattern: id.into(),
            value,
            qualifying: true,
            excludes: excludes.iter().copied().map(PatternId::from).collect(),
        };
        self.rule(id, vec![clause(Hook::ScoreWin, when, Effect::Award(spec))]);
    }

    fn require(&mut self, id: &str, condition: Predicate) {
        self.rule(
            id,
            vec![clause(
                Hook::CheckWin,
                Predicate::Not(Box::new(condition)),
                Effect::DenyWin(id.into()),
            )],
        );
    }

    fn self_draw_only(&mut self) {
        self.priority.forbid_ordinary_discard_win = true;
        self.priority.allow_rob_added_kong = false;
        self.require("self_draw_only", fact(Fact::SelfDraw));
    }

    fn declarations(&mut self, kinds: &[DeclarationKind]) {
        let mut clauses = vec![];
        let mut guards = vec![fact(Fact::IsReady)];
        let mut phases = vec![fact(Fact::OwnDiscardTurn)];
        if kinds.contains(&DeclarationKind::ChiTing) || kinds.contains(&DeclarationKind::PongTing) {
            phases.push(fact(Fact::DiscardResponse));
        }
        guards.push(Predicate::Any(phases));
        for &kind in kinds {
            guards.push(fact(Fact::NotDeclared(kind)));
            clauses.push(clause(
                Hook::Setup,
                Predicate::Always,
                Effect::ConfigureDeclaration(DeclarationConfig {
                    kind,
                    deposit_native: NativeAmount::ZERO,
                    requires_closed: false,
                    requires_ready: true,
                    exposes_hand: false,
                    locks_hand: true,
                    refund_deposit_on_ron: false,
                    first_declarer_draw_fee: Default::default(),
                }),
            ));
        }
        clauses.push(clause(
            Hook::Attempt(ActionKind::Declare),
            Predicate::All(guards),
            Effect::Legal,
        ));
        self.rule("ready_declarations", clauses);
    }

    pub(super) fn bonus(
        &mut self,
        id: &str,
        role: BonusRole,
        bonus_tiles: Vec<TileKind>,
        score: i128,
        qualifying: bool,
    ) {
        self.effect(
            id,
            Hook::Setup,
            Effect::ConfigureBonus(BonusConfig {
                bonus_tiles,
                role,
                auto_replace: true,
                allow_discard: false,
                flower_win_min: None,
                score_per_bonus: score,
                counts_toward_minimum: qualifying,
            }),
        );
    }

    // F20 replaces dragons. F36 replaces winds too. List each kind just once.
    fn honor_flowers(&mut self, winds: bool, score: i128) {
        self.wall.opening_flower_policy = OpeningFlowerPolicy::DealerAllThenNext;
        self.bonus("flowers", BonusRole::Flower, flowers(), score, false);
        let mut honors: Vec<_> = Dragon::ALL.map(TileKind::Dragon).into();
        if winds {
            honors.extend(Wind::ALL.map(TileKind::Wind));
        }
        self.bonus(
            "honor_flowers",
            BonusRole::HonorAsBonus,
            honors,
            score,
            false,
        );
    }

    // The frozen vocabulary has only a successor marker. The reference notes
    // distinguish face-only (3 copies), successor (4) and combined (7) reveals.
    fn marker(
        &mut self,
        copies: u8,
        constraint: WildcardConstraint,
        flower_fallback: Option<TileKind>,
    ) {
        let indicator = IndicatorSpec::WildcardNextRank { flower_fallback };
        self.wall.dead_wall.reserved_tiles = 1;
        self.wall.dead_wall.reveal_first_indicator = true;
        self.wall.indicators.push(indicator.clone());
        self.effect(
            "indicator_wild",
            Hook::Setup,
            Effect::ConfigureWildcard(WildcardConfig {
                wildcards: vec![],
                constraint,
                dynamic_indicator: Some(indicator),
                max_per_hand: Some(copies),
                no_wildcard_bonus_fan: None,
            }),
        );
    }

    fn fine(&self, rule: &str, code: &str, recovery: Recovery) -> Effect {
        let each = match self.seats {
            SeatCount::Three => 300,
            SeatCount::Four => 200,
        };
        Effect::Punish(ViolationPlan {
            rule: rule.into(),
            code: code.into(),
            recovery,
            penalty: Penalty {
                payer: Payer::Actor,
                recipients: Recipients::OtherStartingSeats,
                amount: AmountFormula::EachBeans(ExactRatio::from_int(each)),
                timing: match recovery {
                    Recovery::ForfeitClaim => PaymentTiming::AtResolution,
                    Recovery::RetrySameObligation | Recovery::EndHand => PaymentTiming::Now,
                },
            },
        })
    }

    fn actions(&mut self) {
        use ActionKind::{
            Arrange, Chi, ChooseKongReplacement, ChooseMissingSuit, Declare, Discard, Draw,
            EndTurn, Exchange, ExposeFlower, ExtractBonus, FlowerWin, Kong, OpeningWin, Pass, Pong,
            Riichi, SpecialKong, Win, WinKongCandidate,
        };
        use Predicate::{All, Any, Not};
        use Recovery::{ForfeitClaim, RetrySameObligation};
        if self.wall.opening_flower_policy != OpeningFlowerPolicy::None {
            self.rule(
                "expose_flower",
                vec![clause(
                    Hook::Attempt(ExposeFlower),
                    fact(Fact::HasFlower),
                    Effect::Legal,
                )],
            );
        }
        for (id, action, guard) in [
            ("draw", Draw, fact(Fact::OwnDrawTurn)),
            ("discard", Discard, fact(Fact::OwnDiscardTurn)),
            (
                "pass",
                Pass,
                Any(vec![
                    fact(Fact::DiscardResponse),
                    fact(Fact::RobKongResponse),
                ]),
            ),
        ] {
            self.rule(
                id,
                vec![clause(Hook::Attempt(action), guard, Effect::Legal)],
            );
        }
        let missed = self.fine("discard_due", "missed_discard", RetrySameObligation);
        self.rule(
            "discard_due",
            vec![
                clause(
                    Hook::Attempt(EndTurn),
                    fact(Fact::OwnDiscardTurn),
                    missed.clone(),
                ),
                clause(Hook::ObligationExpired, fact(Fact::OwnDiscardTurn), missed),
            ],
        );
        for (id, action, code, offer) in [
            ("chi", Chi, "wrong_chi", Fact::HasSequenceForOffered),
            ("pong", Pong, "wrong_pong", Fact::HasPairForOffered),
            ("kong", Kong, "wrong_kong", Fact::HasTripletForOffered),
            ("win", Win, "false_win", Fact::CanWinOnOffered),
        ] {
            if action == Chi && !self.chi {
                continue;
            }
            let hook = Hook::Attempt(action);
            let mut clauses = vec![];
            if action != Win || !self.priority.forbid_ordinary_discard_win {
                let response = if action == Win && self.priority.allow_rob_added_kong {
                    Any(vec![
                        fact(Fact::DiscardResponse),
                        fact(Fact::RobKongResponse),
                    ])
                } else {
                    fact(Fact::DiscardResponse)
                };
                let valid = All(vec![fact(offer), fact(Fact::MayClaim)]);
                clauses.push(clause(
                    hook,
                    All(vec![response.clone(), valid.clone()]),
                    Effect::Legal,
                ));
                clauses.push(clause(
                    hook,
                    All(vec![response, Not(Box::new(valid))]),
                    self.fine(id, code, ForfeitClaim),
                ));
            }
            let turn = fact(Fact::OwnDiscardTurn);
            let invalid = match action {
                Kong | Win => {
                    let valid = if action == Kong {
                        Any(vec![fact(Fact::HasConcealedKong), fact(Fact::HasAddedKong)])
                    } else {
                        fact(Fact::CanSelfDrawWin)
                    };
                    clauses.push(clause(
                        hook,
                        All(vec![turn.clone(), valid.clone()]),
                        Effect::Legal,
                    ));
                    All(vec![turn, Not(Box::new(valid))])
                }
                Exchange
                | ChooseMissingSuit
                | Draw
                | ExposeFlower
                | ExtractBonus
                | Discard
                | Chi
                | Pong
                | SpecialKong
                | ChooseKongReplacement
                | WinKongCandidate
                | FlowerWin
                | OpeningWin
                | Pass
                | Riichi
                | Declare
                | Arrange
                | EndTurn => turn,
            };
            clauses.push(clause(
                hook,
                invalid,
                self.fine(id, code, RetrySameObligation),
            ));
            self.rule(id, clauses);
        }
    }

    pub(super) fn finish(mut self) -> Ruleset {
        self.actions();
        self.effect(
            "standard_hand",
            Hook::CheckShape,
            Effect::AcceptShape(sets_and_pair((self.hand_size - 1) / 3, false)),
        );
        if self.seven_pairs {
            self.rule(
                "seven_pairs",
                vec![clause(
                    Hook::CheckShape,
                    fact(Fact::ClosedHand),
                    Effect::AcceptShape(SEVEN_PAIRS),
                )],
            );
        }
        self.effect(
            "minimum",
            Hook::CheckWin,
            Effect::SetMinScore {
                points: self.minimum,
                excludes_bonus: false,
            },
        );
        let setup = [
            Effect::SetSeatCount(self.seats),
            Effect::SetStartingHandSize(self.hand_size),
            Effect::SetTileInventory(self.inventory),
            Effect::SetWallProcedure(self.wall),
            Effect::ConfigurePriority(self.priority),
            Effect::ConfigureSelfDrawPayment(self.self_draw),
            Effect::ConfigureContinuation(self.continuation),
        ];
        self.ruleset.rules.push(Rule {
            id: "table".into(),
            clauses: setup
                .into_iter()
                .map(|effect| clause(Hook::Setup, Predicate::Always, effect))
                .collect(),
        });
        self.ruleset
    }
}

pub(super) fn flowers() -> Vec<TileKind> {
    Flower::STANDARD_EIGHT.map(TileKind::Flower).into()
}

const DOUBLE: AwardValue = AwardValue::Multiplier(ExactRatio::from_int(2));

pub fn dazhong_jj() -> Ruleset {
    let mut p = Practice::new("dazhong-jj", "大众麻将 JJ", PracticeInventory::Standard108, "Basic ron", 6,
        "吃/碰/直杠 charge the supplier 1/2/3. 加杠/暗杠/报听 charge each opponent 1/2/1. Flip credits +2/4/6/2/6/2 respectively. Immediately discarding the 吃 face is legal and refunds 1 and two flip credits. Sole winner flips min(20, 5 + credits, remaining) from the tail, +1 per matching physical copy including melds. Multiple winners skip flips.");
    p.seven_pairs = true;
    p.minimum = 6;
    p.declarations(&[DeclarationKind::BaoTing]);
    let charge = |native, flip_credits| CallPayment {
        native: NativeAmount(native),
        flip_credits,
    };
    p.effect(
        "zhong_pai",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::DazhongJj(DazhongJjSpec {
            chi: charge(1, 2),
            pong: charge(2, 4),
            open_kong: charge(3, 6),
            added_kong: charge(1, 2),
            concealed_kong: charge(2, 6),
            bao_ting: charge(1, 2),
            reverse_same_face_chi: true,
            base_flips: 5,
            max_flips: 20,
            native_per_match: NativeAmount(1),
        })),
    );
    p.award("basic", Predicate::Always, AwardValue::Fan(6), &[]);
    p.award(
        "peng_peng_hu",
        Predicate::Matches(sets_and_pair(4, true)),
        AwardValue::Fan(8),
        &["basic"],
    );
    p.award(
        "qing_yi_se",
        shape("qing_yi_se"),
        AwardValue::Fan(12),
        &["basic", "peng_peng_hu"],
    );
    p.award(
        "qi_dui",
        Predicate::Matches(SEVEN_PAIRS),
        AwardValue::Fan(12),
        &["basic", "peng_peng_hu", "qing_yi_se"],
    );
    p.finish()
}

pub fn jilin() -> Ruleset {
    let mut p = Practice::new("jilin", "吉林麻将", PracticeInventory::Standard136, "Two-sided ron", 1,
        "One or three suits, a terminal or honor and 平安 (triplet, kong or honor pair). Score the best winning-tile role once.");
    p.require(
        "jilin_eligibility",
        Predicate::All(vec![
            Predicate::Any(vec![shape("three_suits"), shape("one_suit")]),
            shape("yao_jiu"),
            shape("triplet_kong_or_honor_pair"),
        ]),
    );
    p.award(
        "jia_hu",
        shape("jia_hu"),
        AwardValue::Points(2),
        &["bian_hu"],
    );
    p.award("bian_hu", shape("bian_hu"), AwardValue::Points(1), &[]);
    p.finish()
}

fn shanghai(id: &str, name: &str, reference: &str, gain: i128, note: &str) -> Practice {
    let mut p = Practice::new(
        id,
        name,
        PracticeInventory::Standard144,
        reference,
        gain,
        note,
    );
    p.honor_flowers(false, 1);
    p.effect(
        "flower_cap",
        Hook::ScoreWin,
        Effect::SetCap {
            max_fan: None,
            max_native: Some(20),
        },
    );
    p
}

pub fn shanghai_qiaoma() -> Ruleset {
    let mut p = shanghai(
        "shanghai-qiaoma",
        "上海敲麻",
        "敲 ron",
        1,
        "Prior accepted 敲 required even for self-draw.",
    );
    p.declarations(&[DeclarationKind::Qiao]);
    p.require("prior_qiao", fact(Fact::Declared(DeclarationKind::Qiao)));
    p.finish()
}

pub fn shanghai_baida() -> Ruleset {
    let mut p = shanghai(
        "shanghai-baida",
        "上海百搭",
        "Self-draw 3×1",
        3,
        "Reveal before replacing flowers. A dragon or flower makes 东 wild.",
    );
    p.self_draw_only();
    p.marker(
        4,
        WildcardConstraint::AnyPlayable,
        Some(TileKind::Wind(Wind::East)),
    );
    p.finish()
}

fn flush_or_triplets() -> Predicate {
    Predicate::Any(vec![
        shape("qing_yi_se"),
        shape("hun_yi_se"),
        Predicate::Matches(sets_and_pair(4, true)),
    ])
}

pub fn shanghai_qinghunpeng() -> Ruleset {
    let mut p = shanghai(
        "shanghai-qinghunpeng",
        "上海清混碰",
        "All-triplets ron",
        1,
        "At least one of 清一色, 混一色 or 碰碰胡.",
    );
    p.require("qing_hun_peng", flush_or_triplets());
    p.finish()
}

fn guiyang(id: &str, name: &str, flip: PostWinFlipRule) -> Ruleset {
    let mut p = Practice::new(
        id,
        name,
        PracticeInventory::Standard108,
        "Ron",
        1,
        "Flip once after all wins. Count each matching copy per payer, wrapping 9 to 1.",
    );
    p.chi = false;
    p.seven_pairs = true;
    p.wall.post_win_flips.push(PostWinFlipSpec {
        label: "捉鸡".into(),
        count: 1,
        from_tail: false,
        rule: flip,
    });
    p.effect(
        "zhuo_ji",
        Hook::PostWinFlip,
        Effect::ConfigureSettlement(SettlementRule::ZhuoJi {
            include_lower: flip == PostWinFlipRule::ShangXiaJi,
            native_per_chicken: NativeAmount(1),
        }),
    );
    p.finish()
}

pub fn guiyang_shangji() -> Ruleset {
    guiyang("guiyang-shangji", "贵阳捉鸡 上鸡", PostWinFlipRule::ShangJi)
}

pub fn guiyang_shangxiaji() -> Ruleset {
    guiyang(
        "guiyang-shangxiaji",
        "贵阳捉鸡 上下鸡",
        PostWinFlipRule::ShangXiaJi,
    )
}

fn hangzhou(id: &str, name: &str, note: &str) -> Practice {
    let mut p = Practice::new(
        id,
        name,
        PracticeInventory::Standard136,
        "Nondealer self-draw 2+1+1",
        4,
        note,
    );
    p.seven_pairs = true;
    p.self_draw_only();
    p.self_draw = SelfDrawPaymentRule::AllActiveDealerDouble;
    p.award("bao_tou", shape("bao_tou"), DOUBLE, &[]);
    p.award("qi_dui", Predicate::Matches(SEVEN_PAIRS), DOUBLE, &[]);
    p.award(
        "gang_shang_hua",
        fact(Fact::DrawCauseKongReplacement),
        DOUBLE,
        &[],
    );
    p
}

pub fn hangzhou_white() -> Ruleset {
    let mut p = hangzhou(
        "hangzhou-white",
        "杭州麻将 固定财神",
        "All four 白 are live 财神. Winner deals next, dealer stays on draw.",
    );
    p.effect(
        "white_dragon",
        Hook::Setup,
        Effect::ConfigureWildcard(WildcardConfig {
            wildcards: vec![TileKind::Dragon(Dragon::White)],
            constraint: WildcardConstraint::AnyPlayable,
            dynamic_indicator: None,
            max_per_hand: Some(4),
            no_wildcard_bonus_fan: None,
        }),
    );
    p.finish()
}

pub fn hangzhou_flip() -> Ruleset {
    let mut p = hangzhou("hangzhou-flip", "杭州麻将 翻财神",
        "After dealing roll a separate 1d6. Protect the upper tile of that stack counting from the tail. Only the three other copies of its face are 财神. Winner deals next, dealer stays on draw.");
    p.marker(3, WildcardConstraint::AnyPlayable, None);
    p.finish()
}

pub fn shenyang() -> Ruleset {
    let mut p = Practice::new("shenyang", "沈阳麻将", PracticeInventory::Standard136, "Open ron", 1,
        "开门 requires exposed 吃, 碰 or 明杠. After 听 allow only wait-preserving 杠. Last four draws are self-draw only.");
    p.declarations(&[DeclarationKind::BaoTing]);
    p.require(
        "shenyang_eligibility",
        Predicate::All(vec![
            fact(Fact::OpenHand),
            shape("three_suits"),
            shape("yao_jiu"),
            shape("triplet_kong_or_dragon_pair"),
        ]),
    );
    p.rule(
        "last_four",
        vec![clause(
            Hook::Restrict(ActionKind::Discard),
            fact(Fact::WallRemainingLte(3)),
            Effect::Impossible(BlockReason::RestrictedBy("last_four".into())),
        )],
    );
    p.award(
        "piao_hu",
        Predicate::Matches(sets_and_pair(4, true)),
        DOUBLE,
        &[],
    );
    p.finish()
}

pub fn nanjing() -> Ruleset {
    let mut p = Practice::new("nanjing", "南京麻将", PracticeInventory::Standard144, "Open ron with four hard flowers", 18,
        "花杠 pays 6 immediately from each opponent once per season, plant or identical dragon quartet without replacement. Pay 10 + 2 × (hard + soft), plus 20 closed or 40 instead for 大胡. Soft counts wind triplets, gap, edge or sole pair wait and open/concealed 杠 at 1/2, plus 1 for a wind 杠.");
    p.chi = false;
    p.seven_pairs = true;
    p.honor_flowers(false, 2);
    let big = Predicate::Any(vec![
        Predicate::Matches(SEVEN_PAIRS),
        flush_or_triplets(),
        shape("all_winds"),
    ]);
    p.require(
        "open_small_hand",
        Predicate::Any(vec![
            fact(Fact::ClosedHand),
            fact(Fact::FlowerCountGte(4)),
            big.clone(),
        ]),
    );
    // ScoringRules starts each share at one point.
    p.award("pao_shi", Predicate::Always, AwardValue::Points(9), &[]);
    p.award(
        "soft_flower",
        shape("soft_flower"),
        AwardValue::Points(2),
        &[],
    );
    p.award(
        "men_qing",
        fact(Fact::ClosedHand),
        AwardValue::Points(20),
        &[],
    );
    p.award("da_hu", big, AwardValue::Points(40), &["men_qing"]);
    p.finish()
}

pub fn nanchang() -> Ruleset {
    let mut p = Practice::new("nanchang", "南昌麻将", PracticeInventory::Standard136, "Ron 2+1+1", 4,
        "Reveal tailmost top tile within 34. Face 正精 = 2, successor 副精 = 1. At j ≥ 5 pay j × (j − 3) per opponent. A crossing supplier covers all incremental bonuses. 字顺 accepts three distinct winds or three dragons. Closed 十三烂 requires 14 distinct tiles spaced ≥3 within suit. Self 2 each, robbery 4+1+1.");
    p.seven_pairs = true;
    p.wall.dice.rolls_per_hand = 2;
    p.marker(7, WildcardConstraint::AnyPlayable, None);
    p.wall.dead_wall.reserved_tiles = 34;
    p.effect(
        "zi_shun",
        Hook::CheckShape,
        Effect::AcceptShape(HandPattern::Custom("zi_shun".into())),
    );
    p.rule(
        "closed_shi_san_lan",
        vec![clause(
            Hook::CheckShape,
            fact(Fact::ClosedHand),
            Effect::AcceptShape(HandPattern::Custom("shi_san_lan".into())),
        )],
    );
    p.award("shi_san_lan", shape("shi_san_lan"), DOUBLE, &[]);
    p.self_draw = SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(1));
    p.effect(
        "robbery_liability",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::RobbedAddedKong(RobbedKongPayment::Split {
            promoter: 4,
            each_other: 1,
        })),
    );
    p.effect(
        "chong_guan",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::ChongGuan {
            basis: mahjong_types::ChongGuanBasis::RetainedJing,
            threshold: 5,
            multiplier: ExactRatio::from_int(2),
        }),
    );
    p.finish()
}

pub fn fuzhou() -> Ruleset {
    let mut p = Practice::new("fuzhou", "福州麻将", PracticeInventory::Standard144, "Ron 3×3", 9,
        "After replacements give bonus flips to East until suited. Three other copies of that face are 金. Nearest nondealer may 抢金 before East discards. Three held 金 win immediately. Base 3, +1 per 金 and bonus, 6 per complete bonus group instead of 4, +1/2 per open/concealed 杠. All opponents pay even on ron. Apply only the largest multiplier.");
    p.hand_size = 16;
    p.honor_flowers(true, 1);
    p.marker(3, WildcardConstraint::SuitedOnly, None);
    p.rule(
        "keep_jin",
        vec![clause(
            Hook::Restrict(ActionKind::Discard),
            own("tile_is_jin"),
            Effect::Impossible(BlockReason::RestrictedBy("keep_jin".into())),
        )],
    );
    let three = fact(Fact::WildcardCountEq(3));
    p.rule(
        "opening_jin",
        vec![clause(
            Hook::Attempt(ActionKind::OpeningWin),
            Predicate::All(vec![
                fact(Fact::OpeningPhase),
                Predicate::Any(vec![
                    three.clone(),
                    Predicate::All(vec![
                        Predicate::Not(Box::new(fact(Fact::IsDealer))),
                        own("can_qiang_jin"),
                    ]),
                ]),
            ]),
            Effect::Legal,
        )],
    );
    p.rule(
        "three_jin_win",
        vec![clause(
            Hook::CheckShape,
            three.clone(),
            Effect::AcceptShape(HandPattern::Custom("san_jin_dao".into())),
        )],
    );
    p.award("fuzhou_base", Predicate::Always, AwardValue::Points(2), &[]);
    p.award(
        "jin",
        fact(Fact::WildcardCountGte(1)),
        AwardValue::Points(1),
        &[],
    );
    p.award("zi_mo", fact(Fact::SelfDraw), DOUBLE, &[]);
    p.award(
        "san_jin_dao",
        three,
        AwardValue::Multiplier(ExactRatio::from_int(3)),
        &["zi_mo"],
    );
    p.award(
        "jin_que",
        shape("jin_que"),
        AwardValue::Multiplier(ExactRatio::from_int(4)),
        &["zi_mo", "san_jin_dao"],
    );
    p.award(
        "qiang_jin",
        Predicate::All(vec![fact(Fact::OpeningHandWin), shape("can_qiang_jin")]),
        AwardValue::Multiplier(ExactRatio::from_int(5)),
        &["zi_mo", "san_jin_dao", "jin_que"],
    );
    p.finish()
}

fn ningbo(id: &str, name: &str, copies: u8, continuation: ContinuationMode) -> Ruleset {
    let mut p = Practice::new(id, name, PracticeInventory::Standard144, "Ron", 1,
        "Flip before replacement passes. Give flower flips to East until playable. Three wilds use the indicator face only. Seven also include the four successors.");
    p.seven_pairs = true;
    p.continuation = continuation;
    p.wall.opening_flower_policy = OpeningFlowerPolicy::RoundRobinFromDealer;
    p.bonus("flowers", BonusRole::Flower, flowers(), 1, false);
    p.marker(copies, WildcardConstraint::AnyPlayable, None);
    p.finish()
}

pub fn ningbo_three() -> Ruleset {
    ningbo(
        "ningbo-three",
        "宁波三百搭",
        3,
        ContinuationMode::EndOnFirstWin,
    )
}

pub fn ningbo_seven() -> Ruleset {
    ningbo(
        "ningbo-seven",
        "宁波七百搭",
        7,
        ContinuationMode::EndOnFirstWin,
    )
}

pub fn ningbo_xueliu_seven() -> Ruleset {
    ningbo(
        "ningbo-xueliu-seven",
        "宁波血流七百搭",
        7,
        ContinuationMode::XueLiuChengHe {
            keep_win_area: true,
        },
    )
}

pub fn harbin() -> Ruleset {
    let mut p = Practice::new("harbin", "哈尔滨麻将", PracticeInventory::SichuanHongzhong112, "Declared ron", 1,
        "中 plays normally. Reserve one secret tail 宝. Reveal privately only after accepting 听. 吃听/碰听 from any opponent include the ready discard and rank after wins before ordinary calls. Never leave one concealed tile. Drawing 宝 after 听 wins ×2 outside the wait or ×4 on a natural win. Discarded 宝 is ordinary.");
    // A private slot has no public indicator or wildcard role.
    p.wall.dead_wall.reserved_tiles = 1;
    p.wall.indicators.push(IndicatorSpec::None);
    let kinds = [
        DeclarationKind::ChiTing,
        DeclarationKind::PongTing,
        DeclarationKind::BaoTing,
    ];
    p.declarations(&kinds);
    // A simultaneous 吃听 or 碰听 supplies the opening meld itself.
    p.rule(
        "open_before_ting",
        vec![clause(
            Hook::Restrict(ActionKind::Declare),
            Predicate::All(vec![fact(Fact::OwnDiscardTurn), fact(Fact::ClosedHand)]),
            Effect::Impossible(BlockReason::RestrictedBy("open_before_ting".into())),
        )],
    );
    let declarations = kinds
        .into_iter()
        .map(|kind| fact(Fact::Declared(kind)))
        .collect();
    p.require(
        "declared_open",
        Predicate::All(vec![fact(Fact::OpenHand), Predicate::Any(declarations)]),
    );
    // 宝 is a private winning circumstance, never a public wildcard. The
    // natural interpretation earns an extra double only if it also qualifies.
    p.rule(
        "treasure_draw",
        vec![clause(
            Hook::CheckShape,
            fact(Fact::SelfDraw),
            Effect::AcceptShape(HandPattern::Custom("mo_bao".into())),
        )],
    );
    let treasure = Predicate::All(vec![fact(Fact::SelfDraw), shape("mo_bao")]);
    let natural = Predicate::All(vec![
        Predicate::Matches(sets_and_pair(4, false)),
        shape("has_sequence"),
        shape("triplet_kong_or_dragon_pair"),
        shape("yao_jiu"),
        shape("at_least_two_suits"),
    ]);
    p.require(
        "harbin_eligibility",
        Predicate::Any(vec![treasure.clone(), natural.clone()]),
    );
    p.award("mo_bao", treasure.clone(), DOUBLE, &[]);
    p.award(
        "natural_mo_bao",
        Predicate::All(vec![treasure, natural]),
        DOUBLE,
        &[],
    );
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_rules_core::{classify_attempt, expand_inventory, RulesetExt};
    use mahjong_types::{ReplacementOrigin, Ruling};
    use std::collections::BTreeSet;

    #[test]
    fn regional_catalog_resolves_with_exact_rates() {
        let presets = regional_china_presets();
        assert_eq!(presets.len(), 17);
        let mut ids = BTreeSet::new();
        for (p, (id, gain, bonus_count)) in presets.iter().zip([
            ("dazhong-jj", 6, 0),
            ("jilin", 1, 0),
            ("shanghai-qiaoma", 1, 20),
            ("shanghai-baida", 3, 20),
            ("shanghai-qinghunpeng", 1, 20),
            ("guiyang-shangji", 1, 0),
            ("guiyang-shangxiaji", 1, 0),
            ("hangzhou-white", 4, 0),
            ("hangzhou-flip", 4, 0),
            ("shenyang", 1, 0),
            ("nanjing", 18, 20),
            ("nanchang", 4, 0),
            ("fuzhou", 9, 36),
            ("ningbo-three", 1, 8),
            ("ningbo-seven", 1, 8),
            ("ningbo-xueliu-seven", 1, 8),
            ("harbin", 1, 0),
        ]) {
            assert!(ids.insert(&p.id));
            assert_eq!(p.id.as_str(), id);
            let r = p.resolve(&[]).unwrap();
            assert_eq!(r.seat_count(), SeatCount::Four);
            let wall = &r.setup.wall_procedure;
            let tiles = expand_inventory(&r.setup.tile_inventory);
            assert_eq!(
                wall.seat_stacks
                    .iter()
                    .map(|&n| 2 * n as usize)
                    .sum::<usize>(),
                tiles.len(),
                "{id}"
            );
            assert_eq!(wall.dice.num_dice, 2);
            assert_eq!(
                wall.dice.rolls_per_hand,
                if id == "nanchang" { 2 } else { 1 }
            );
            assert_eq!(wall.replacement_origin, ReplacementOrigin::WallTail);
            assert_eq!(
                tiles
                    .iter()
                    .filter(|(_, kind)| r
                        .setup
                        .bonuses
                        .iter()
                        .any(|b| b.bonus_tiles.contains(kind)))
                    .count(),
                bonus_count,
                "{id}"
            );
            let size = if id == "fuzhou" { 16 } else { 13 };
            assert_eq!(r.setup.starting_hand_size, size);
            assert!(r
                .winning
                .accepted_shapes
                .contains(&sets_and_pair((size - 1) / 3, false)));
            assert_eq!(r.reference_rate, ExactRatio::new(100, gain).unwrap());
            assert_eq!(
                r.payments.reference_win.reference_native_gain,
                NativeAmount(gain)
            );
            assert_eq!(
                r.features().allows_chi,
                !matches!(id, "guiyang-shangji" | "guiyang-shangxiaji" | "nanjing")
            );
            let self_only = matches!(id, "shanghai-baida" | "hangzhou-white" | "hangzhou-flip");
            assert_eq!(r.actions.priority.forbid_ordinary_discard_win, self_only);
            assert_eq!(r.actions.priority.allow_rob_added_kong, !self_only);
            assert!(
                matches!(classify_attempt(&r, ActionKind::Pong, |f| *f == Fact::OwnDiscardTurn),
                Ruling::Punishable(plan) if plan.penalty.amount == AmountFormula::EachBeans(ExactRatio::from_int(200))
                    && plan.recovery == Recovery::RetrySameObligation)
            );
        }
    }

    #[test]
    fn ningbo_changes_marker_scope_and_continuation_independently() {
        for (p, count, mode) in [
            (ningbo_three(), 3, ContinuationMode::EndOnFirstWin),
            (ningbo_seven(), 7, ContinuationMode::EndOnFirstWin),
            (
                ningbo_xueliu_seven(),
                7,
                ContinuationMode::XueLiuChengHe {
                    keep_win_area: true,
                },
            ),
        ] {
            let r = p.resolve(&[]).unwrap();
            assert_eq!(r.setup.wildcards[0].max_per_hand, Some(count));
            assert_eq!(
                r.setup.wall_procedure.opening_flower_policy,
                OpeningFlowerPolicy::RoundRobinFromDealer
            );
            assert_eq!(r.continuation.continuation, mode);
        }
    }

    #[test]
    fn guiyang_head_flip_matches_settlement() {
        for (p, rule, lower) in [
            (guiyang_shangji(), PostWinFlipRule::ShangJi, false),
            (guiyang_shangxiaji(), PostWinFlipRule::ShangXiaJi, true),
        ] {
            let r = p.resolve(&[]).unwrap();
            let flips = &r.setup.wall_procedure.post_win_flips;
            assert_eq!(flips.len(), 1);
            assert_eq!(
                (flips[0].rule, flips[0].count, flips[0].from_tail),
                (rule, 1, false)
            );
            assert_eq!(
                r.payments.settlement_rules,
                vec![SettlementRule::ZhuoJi {
                    include_lower: lower,
                    native_per_chicken: NativeAmount(1),
                }]
            );
        }
    }

    #[test]
    fn declarations_require_ready_and_harbin_permits_claims() {
        let harbin = harbin().resolve(&[]).unwrap();
        let qiaoma = shanghai_qiaoma().resolve(&[]).unwrap();
        let response = |f: &Fact| {
            matches!(
                f,
                Fact::DiscardResponse | Fact::IsReady | Fact::NotDeclared(_)
            )
        };
        assert_eq!(
            classify_attempt(&harbin, ActionKind::Declare, response),
            Ruling::Legal
        );
        assert!(matches!(
            classify_attempt(&qiaoma, ActionKind::Declare, response),
            Ruling::Impossible(_)
        ));
        assert!(matches!(
            classify_attempt(&qiaoma, ActionKind::Declare, |f| matches!(
                f,
                Fact::OwnDiscardTurn | Fact::NotDeclared(_)
            )),
            Ruling::Impossible(_)
        ));
        assert_eq!(
            classify_attempt(&qiaoma, ActionKind::ExposeFlower, |f| *f == Fact::HasFlower),
            Ruling::Legal
        );
    }

    #[test]
    fn harbin_has_a_secret_slot_and_no_wild_dragon() {
        let r = harbin().resolve(&[]).unwrap();
        let wall = &r.setup.wall_procedure;
        assert_eq!(wall.seat_stacks, [14; 4]);
        assert_eq!(wall.dead_wall.reserved_tiles, 1);
        assert!(!wall.dead_wall.reveal_first_indicator);
        assert!(r.setup.wildcards.is_empty());
        assert_eq!(r.actions.declarations.len(), 3);
        assert_eq!(
            expand_inventory(&r.setup.tile_inventory)
                .iter()
                .filter(|(_, k)| *k == TileKind::Dragon(Dragon::Red))
                .count(),
            4
        );
    }
}
