use super::{
    patterns, supplier, Account, AwardValue, DirectKongLiability, Dragon, ExactRatio, Fact, Flower,
    Interpretation, MeldKind, PatternAward, PaymentReason, RobbedKongPayment, ScoringContext,
    SeatId, SelfDrawPaymentRule, SetGroup, SettlementRule, TileCounts, TileInventorySpec, TileKind,
    Transfer, WaitRole, WinSource,
};
use SelfDrawPaymentRule::{
    AllActiveAddBase, AllActiveAddFan, AllActiveDealerDouble, AllActiveEqual, DiscarderOnly,
    McrStandard,
};
use SettlementRule::{
    AnimalPairBonus, BaoPaiMultiplier, ChaHuaZhu, ChaJiao, ChongGuan, DazhongJj, DirectKongWin,
    FlowerBonus, JiPingHuCap, KongTariffs, LateDiscardLiability, MaMultiplier, OpeningHandBonus,
    RobbedAddedKong, ZhuaNiao, ZhuoJi,
};

fn integral(value: ExactRatio) -> Option<i128> {
    (value.den() == 1).then_some(value.num())
}
fn factor(fan: u32) -> Option<i128> {
    2i128.checked_pow(fan)
}
fn hits(t: TileKind, c: &ScoringContext, seat: SeatId) -> bool {
    let rank = match t {
        TileKind::Suited { rank, .. } => rank,
        TileKind::Wind(w) => w as u8 + 1,
        TileKind::Dragon(d) => d as u8 + 5,
        TileKind::Flower(f) => patterns::standard_flower_number(f).unwrap_or(0),
        TileKind::Animal(_) | TileKind::Joker(_) => 0,
    };
    rank > 0
        && (rank - 1) % c.starting_seat_count.as_u8()
            == seat.offset_from(c.dealer, c.starting_seat_count)
}
/// Shared by the hand quote and retained kong receipts.
pub fn horse_hits(c: &ScoringContext, count: u8) -> i128 {
    c.post_win_flips
        .iter()
        .take(count as usize)
        .filter(|&&v| hits(v, c, c.winner))
        .count() as i128
}
impl Interpretation<'_> {
    fn fu(&self, pinfu: bool) -> i128 {
        if self.seven() {
            return 25;
        }
        if pinfu && self.draw() {
            return 20;
        }
        let mut fu = 20;
        if self.draw() {
            fu += 2
        } else if self.closed {
            fu += 10
        }
        if self.value_pair() {
            fu += 2
        }
        if matches!(
            self.wait,
            WaitRole::SingleWait | WaitRole::ClosedWait | WaitRole::EdgeWait
        ) {
            fu += 2
        }
        for m in &self.input.hand.melds {
            let base = match m.kind {
                MeldKind::Pong => 2,
                MeldKind::AddedKong | MeldKind::OpenKong => 8,
                MeldKind::ConcealedKong => 16,
                MeldKind::Chi | MeldKind::SpecialSingleKong | MeldKind::BonusExpose => continue,
            };
            fu += base
                * if m.tiles[0].is_terminal_or_honor() {
                    2
                } else {
                    1
                };
        }
        for g in self.d.sets.iter().skip(self.locked) {
            if let SetGroup::Triplet(t) = g {
                let open = !self.draw()
                    && self.wait == WaitRole::PairWait
                    && *t == self.input.hand.winning_tile.base_kind();
                fu += if open { 2 } else { 4 } * if t.is_terminal_or_honor() { 2 } else { 1 };
            }
        }
        ((fu + 9) / 10 * 10).max(30)
    }
    fn riichi_base(&self, awards: &[PatternAward], han: u32) -> i128 {
        let limit = awards
            .iter()
            .filter(|a| a.qualifying && a.fan >= 13)
            .count();
        if limit > 0 {
            return limit as i128 * 8000;
        }
        match han {
            0..=4 => {
                let base =
                    self.fu(awards.iter().any(|a| a.pattern.as_str() == "pinfu")) << (han + 2);
                if base >= 1920 {
                    2000
                } else {
                    base
                }
            }
            5 => 2000,
            6..=7 => 3000,
            8..=10 => 4000,
            11..=12 => 6000,
            _ => 8000,
        }
    }

    // WRC §9.1.1. Concealed quads count as visible but cannot be fed.
    // An added kong retains the ID and supplier of its original pong. The
    // upgrade itself is self-supplied, so use completion order for four quads.
    fn pao_supplier(&self, award: &PatternAward) -> Option<SeatId> {
        use MeldKind::{AddedKong, ConcealedKong, OpenKong, Pong};
        if !award.qualifying || award.fan < 13 {
            return None;
        }
        let name = award.pattern.as_str();
        let melds = &self.input.hand.melds;
        let last = match name {
            "si_gang" => melds
                .iter()
                .filter(|m| matches!(m.kind, OpenKong | AddedKong | ConcealedKong))
                .nth(3)
                .filter(|m| m.kind == OpenKong)?,
            "daisangen" | "da_si_xi" => {
                let dragons = name == "daisangen";
                let visible = melds.iter().filter(|m| {
                    matches!(m.kind, Pong | OpenKong | AddedKong | ConcealedKong)
                        && matches!(
                            (dragons, m.tiles.first()),
                            (true, Some(TileKind::Dragon(_))) | (false, Some(TileKind::Wind(_)))
                        )
                });
                let required = if dragons { 3 } else { 4 };
                if visible.clone().count() != required {
                    return None;
                }
                visible
                    .max_by_key(|m| m.id)
                    .filter(|m| m.kind != ConcealedKong)?
            }
            _ => return None,
        };
        let c = &self.input.context;
        last.from
            .filter(|p| *p != c.winner && c.active_seats.contains(p))
    }

    fn riichi_payment(&self, seat: SeatId, base: i128, awards: &[PatternAward]) -> i128 {
        let c = &self.input.context;
        let from = supplier(self.input);
        let dealer_win = c.winner == c.dealer;
        let opponents = i128::from(c.starting_seat_count.as_u8() - 1);
        let ron = if dealer_win { 6 } else { 4 };
        let (units, counters) = match from {
            Some(p) if p == seat => (ron, opponents),
            Some(_) => (0, 0),
            None => (if dealer_win || seat == c.dealer { 2 } else { 1 }, 1),
        };
        let honba = i128::from(c.honba) * 100;
        let mut amount = (base * units + 99) / 100 * 100 + honba * counters;
        // WRC §11.2.1. Reassign just the fed yakuman. The discarder
        // keeps all counters on ron. Only a single-yakuman tsumo moves them.
        for liable in awards.iter().filter_map(|a| self.pao_supplier(a)) {
            let responsible = i128::from(seat == liable);
            if from.is_some() {
                amount += (responsible * ron - units) * 4000;
            } else {
                let total = if dealer_win {
                    2 * opponents
                } else {
                    opponents + 1
                };
                amount += (responsible * total - units) * 8000;
                if base == 8000 {
                    amount += (responsible * opponents - 1) * honba;
                }
            }
        }
        amount
    }

    fn base_price(&self, awards: &[PatternAward], fan: u32, points: i128) -> Option<i128> {
        let r = self.r;
        let has = |name: &str| awards.iter().any(|a| a.pattern.as_str() == name);
        let price = if has("di") {
            points
        } else if r
            .scoring
            .patterns
            .iter()
            .any(|s| s.pattern.as_str() == "xiao_hua_hu")
        {
            *[8, 16, 24, 32, 48, 64, 96, 128].get(fan.min(10).checked_sub(3)? as usize)?
        } else if r.setup.tile_inventory == TileInventorySpec::Malaysian3p84 {
            20 * i128::from(fan)
        } else if r
            .scoring
            .patterns
            .iter()
            .any(|s| s.pattern.as_str() == "basic")
        {
            let flips: i128 = self
                .input
                .context
                .post_win_flips
                .iter()
                .map(|v| {
                    self.physical
                        .iter()
                        .filter(|t| **t == v.base_kind())
                        .count() as i128
                })
                .sum();
            let rate = r
                .payments
                .settlement_rules
                .iter()
                .find_map(|rule| match rule {
                    DazhongJj(spec) => Some(spec.native_per_match.0),
                    ChaHuaZhu { .. }
                    | ChaJiao { .. }
                    | AnimalPairBonus { .. }
                    | FlowerBonus { .. }
                    | OpeningHandBonus { .. }
                    | KongTariffs { .. }
                    | DirectKongWin(_)
                    | RobbedAddedKong(_)
                    | LateDiscardLiability { .. }
                    | BaoPaiMultiplier { .. }
                    | ChongGuan { .. }
                    | MaMultiplier { .. }
                    | ZhuaNiao { .. }
                    | ZhuoJi { .. }
                    | JiPingHuCap { .. } => None,
                })
                .unwrap_or(1);
            i128::from(fan).checked_add(flips.checked_mul(rate)?)?
        } else if has("jiang_jiang_hu")
            || r.scoring
                .patterns
                .iter()
                .any(|s| s.pattern.as_str() == "jiang_jiang_hu")
                && points > 0
        {
            points
        } else {
            r.scoring
                .base_points
                .checked_mul(factor(fan)?)?
                .checked_add(points)?
        };
        Some(price)
    }

    fn fuzhou_bonus(&self) -> i128 {
        let flowers = &self.input.hand.flowers;
        let groups = Flower::STANDARD_EIGHT
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|group| {
                group
                    .iter()
                    .all(|&f| flowers.contains(&TileKind::Flower(f)))
            })
            .count();
        let honors = TileCounts::from_tiles(flowers.iter().copied())
            .iter()
            .filter(|(t, n)| t.is_honor() && *n == 4)
            .count();
        2 * (groups + honors) as i128
            + self
                .input
                .hand
                .melds
                .iter()
                .map(|m| match m.kind {
                    MeldKind::ConcealedKong => 2,
                    MeldKind::OpenKong | MeldKind::AddedKong => 1,
                    MeldKind::Chi
                    | MeldKind::Pong
                    | MeldKind::SpecialSingleKong
                    | MeldKind::BonusExpose => 0,
                })
                .sum::<i128>()
    }
    fn adjusted_fan(
        &self,
        awards: &[PatternAward],
        mut fan: u32,
        mut bonus: i128,
    ) -> Option<(u32, i128)> {
        let r = self.r;
        let has = |name: &str| awards.iter().any(|a| a.pattern.as_str() == name);
        let is_sichuan = self.sichuan();
        if is_sichuan {
            // The practice tariff caps shape and roots before circumstance doubles.
            let base = awards
                .iter()
                .filter(|a| a.qualifying)
                .map(|a| a.fan)
                .max()
                .unwrap_or(0);
            let extras: u32 = awards
                .iter()
                .filter(|a| matches!(a.pattern.as_str(), "gen" | "sha_gui" | "no_wildcard"))
                .map(|a| a.fan)
                .sum();
            let events = u32::from(has("hai_di"))
                + u32::from(has("qiang_gang_hu") || has("gang_shang_pao"))
                + 2 * u32::from(has("gang_shang_hua"));
            fan = base
                .checked_add(extras)?
                .min(r.scoring.max_fan.unwrap_or(u32::MAX))
                .checked_add(events)?;
        }
        if matches!(
            r.setup.tile_inventory,
            TileInventorySpec::Singapore148 | TileInventorySpec::Malaysian3p84
        ) {
            fan = fan.checked_add(u32::try_from(bonus).ok()?)?;
            bonus = 0;
        }
        if self.draw() {
            if let AllActiveAddFan(extra) = r.payments.self_draw {
                if is_sichuan || !has("zi_mo") {
                    fan = fan.checked_add(extra)?
                }
            }
        }
        if !is_sichuan {
            fan = fan.min(r.scoring.max_fan.unwrap_or(u32::MAX));
        }
        for rule in &r.payments.settlement_rules {
            match rule {
                JiPingHuCap { max_fan } if !awards.iter().any(|a| a.fan > *max_fan) => {
                    fan = fan.min(*max_fan)
                }
                FlowerBonus {
                    native_per_flower,
                    exclude_chicken_hand,
                } => {
                    // A robbed promoter covers hand shares only.
                    bonus = if matches!(self.input.source, WinSource::RobKong { .. })
                        || *exclude_chicken_hand && has("ji_hu")
                    {
                        0
                    } else {
                        self.input.hand.flowers.len() as i128 * native_per_flower.0
                    }
                }
                ChaHuaZhu { .. }
                | ChaJiao { .. }
                | AnimalPairBonus { .. }
                | OpeningHandBonus { .. }
                | KongTariffs { .. }
                | DirectKongWin(_)
                | RobbedAddedKong(_)
                | LateDiscardLiability { .. }
                | DazhongJj(_)
                | BaoPaiMultiplier { .. }
                | ChongGuan { .. }
                | MaMultiplier { .. }
                | ZhuaNiao { .. }
                | ZhuoJi { .. }
                | JiPingHuCap { .. } => {}
            }
        }
        Some((fan, bonus))
    }

    pub(super) fn share(&self, awards: &[PatternAward]) -> Option<i128> {
        let r = self.r;
        let has = |name: &str| awards.iter().any(|a| a.pattern.as_str() == name);
        let mut bonus = self.bonus().0;
        let mut fan = 0u32;
        let mut points = 0i128;
        let mut scale = ExactRatio::ONE;
        let mut after_cap = 0;
        for a in awards {
            fan = fan.checked_add(a.fan)?;
            let spec = r.scoring.patterns.iter().find(|s| s.pattern == a.pattern);
            match spec.map(|s| s.value) {
                Some(AwardValue::Multiplier(m)) => {
                    let repeats = if a.pattern.as_str() == "qi_dui_gen" {
                        self.count("qi_dui_gen")?
                    } else {
                        1
                    };
                    for _ in 0..repeats {
                        scale = scale.checked_mul(m).ok()?
                    }
                }
                _ if a.pattern.as_str() == "shu_kan" => after_cap += a.points,
                _ => points = points.checked_add(a.points)?,
            }
        }
        if self.mcr() {
            if has("hua_pai") {
                bonus = 0
            }
            return Some(
                (points + i128::from(fan) + bonus).min(r.scoring.max_native.unwrap_or(i128::MAX)),
            );
        }
        if self.riichi() {
            if !has("renho") {
                fan = fan.checked_add(u32::try_from(bonus).ok()?)?;
            }
            return Some(self.riichi_base(awards, fan));
        }
        let (fan, bonus) = self.adjusted_fan(awards, fan, bonus)?;
        let mut price = self.base_price(awards, fan, points)?.checked_add(bonus)?;
        if has("fuzhou_base") {
            price += self.fuzhou_bonus();
        }
        price = integral(ExactRatio::from_int(price).checked_mul(scale).ok()?)?;
        if self.draw() {
            price += match r.payments.self_draw {
                AllActiveAddBase(n)
                    if !r
                        .scoring
                        .patterns
                        .iter()
                        .any(|a| a.pattern.as_str() == "shi_san_lan") =>
                {
                    n.0
                }
                AllActiveEqual
                | AllActiveDealerDouble
                | AllActiveAddBase(_)
                | AllActiveAddFan(_)
                | DiscarderOnly
                | McrStandard { .. } => 0,
            }
        }
        price = price.min(r.scoring.max_native.unwrap_or(i128::MAX));
        if supplier(self.input).is_some()
            && r.scoring
                .patterns
                .iter()
                .any(|s| s.pattern.as_str() == "ka_wu_xing")
            && price < 2
        {
            return None;
        }
        Some(price + after_cap)
    }

    fn liability(&self, from: Option<SeatId>, rob: bool) -> Option<Option<(SeatId, u8, u8)>> {
        let c = &self.input.context;
        // A liability override changes the payers, never the winning source.
        let rules = &self.r.payments.settlement_rules;
        let all_shares = u8::try_from(c.active_seats.len()).ok()? - 1;
        let robbery = rules.iter().find_map(|rule| match rule {
            RobbedAddedKong(payment) if rob => Some(*payment),
            ChaHuaZhu { .. }
            | ChaJiao { .. }
            | AnimalPairBonus { .. }
            | FlowerBonus { .. }
            | OpeningHandBonus { .. }
            | KongTariffs { .. }
            | DirectKongWin(_)
            | RobbedAddedKong(_)
            | LateDiscardLiability { .. }
            | DazhongJj(_)
            | BaoPaiMultiplier { .. }
            | ChongGuan { .. }
            | MaMultiplier { .. }
            | ZhuaNiao { .. }
            | ZhuoJi { .. }
            | JiPingHuCap { .. } => None,
        });
        let liability = if self.kong_draw() {
            rules.iter().find_map(|rule| match rule {
                DirectKongWin(policy) => Some((
                    c.direct_kong_supplier?,
                    match policy {
                        DirectKongLiability::SupplierOneShare => 1,
                        DirectKongLiability::SupplierAllShares => all_shares,
                    },
                    0,
                )),
                ChaHuaZhu { .. }
                | ChaJiao { .. }
                | AnimalPairBonus { .. }
                | FlowerBonus { .. }
                | OpeningHandBonus { .. }
                | KongTariffs { .. }
                | RobbedAddedKong(_)
                | LateDiscardLiability { .. }
                | DazhongJj(_)
                | BaoPaiMultiplier { .. }
                | ChongGuan { .. }
                | MaMultiplier { .. }
                | ZhuaNiao { .. }
                | ZhuoJi { .. }
                | JiPingHuCap { .. } => None,
            })
        } else if let Some(RobbedKongPayment::PromoterAllShares) = robbery {
            Some((from?, all_shares, 0))
        } else if let Some(RobbedKongPayment::Split {
            promoter,
            each_other,
        }) = robbery
        {
            Some((from?, promoter, each_other))
        } else {
            rules.iter().find_map(|rule| match rule {
                LateDiscardLiability {
                    max_drawable_tiles,
                    supplier_shares,
                } if self.remaining_tiles()? <= *max_drawable_tiles => {
                    Some((from?, *supplier_shares, 0))
                }
                ChaHuaZhu { .. }
                | ChaJiao { .. }
                | AnimalPairBonus { .. }
                | FlowerBonus { .. }
                | OpeningHandBonus { .. }
                | KongTariffs { .. }
                | DirectKongWin(_)
                | RobbedAddedKong(_)
                | LateDiscardLiability { .. }
                | DazhongJj(_)
                | BaoPaiMultiplier { .. }
                | ChongGuan { .. }
                | MaMultiplier { .. }
                | ZhuaNiao { .. }
                | ZhuoJi { .. }
                | JiPingHuCap { .. } => None,
            })
        };
        Some(liability)
    }

    fn robbed_flower_share(&self, awards: &[PatternAward]) -> Option<i128> {
        let c = &self.input.context;
        let rules = &self.r.payments.settlement_rules;
        let mut flower_share = 0;
        for rule in rules {
            if let FlowerBonus {
                native_per_flower,
                exclude_chicken_hand,
            } = rule
            {
                if !exclude_chicken_hand || !awards.iter().any(|a| a.pattern.as_str() == "ji_hu") {
                    flower_share = native_per_flower
                        .0
                        .checked_mul(self.input.hand.flowers.len() as i128)?;
                }
            }
        }
        for rule in rules {
            if let MaMultiplier { count, .. } = rule {
                flower_share = flower_share.checked_mul(1 + horse_hits(c, *count))?;
            }
        }
        Some(flower_share)
    }

    fn adjust_payment(
        &self,
        seat: SeatId,
        mut amount: i128,
        from: Option<SeatId>,
        rob: bool,
    ) -> Option<i128> {
        let r = self.r;
        let c = &self.input.context;
        let dealer = seat == c.dealer || c.winner == c.dealer;
        let pays = from.is_none_or(|s| s == seat);
        for rule in &r.payments.settlement_rules {
            match rule {
                OpeningHandBonus {
                    native_per_opponent,
                    ..
                } if self.fact(&Fact::OpeningHandWin) => {
                    if !self.has_pattern("jiang_jiang_hu") {
                        amount = native_per_opponent.0;
                        continue;
                    }
                    let kinds = ["si_xi", "ban_ban_hu", "que_yi_se", "liu_liu_shun"]
                        .iter()
                        .filter(|id| self.count(id) == Some(1))
                        .count()
                        .max(1);
                    amount = kinds as i128 * (native_per_opponent.0 + i128::from(dealer));
                }
                ChongGuan {
                    basis: mahjong_types::ChongGuanBasis::WinShare,
                    threshold,
                    multiplier,
                } if amount >= *threshold => {
                    amount = integral(ExactRatio::from_int(amount).checked_mul(*multiplier).ok()?)?
                }
                MaMultiplier { count, .. } => {
                    amount = amount.checked_mul(1 + horse_hits(c, *count))?;
                }
                ZhuaNiao {
                    count,
                    native_per_bird,
                } if pays && !self.fact(&Fact::OpeningHandWin) => {
                    for &v in c.post_win_flips.iter().take(*count as usize) {
                        if self.has_pattern("jiang_jiang_hu") {
                            if hits(v, c, c.winner) || hits(v, c, seat) {
                                amount *= 2
                            }
                        } else if matches!(v.rank(), Some(1 | 5 | 9))
                            || v == TileKind::Dragon(Dragon::Red)
                        {
                            amount += native_per_bird.0
                                * if rob
                                    && r.setup.tile_inventory
                                        == TileInventorySpec::SichuanHongzhong112
                                {
                                    3
                                } else {
                                    1
                                };
                        }
                    }
                }
                ZhuoJi {
                    include_lower,
                    native_per_chicken,
                } if pays => {
                    if let Some(&TileKind::Suited { suit, rank, .. }) = c.post_win_flips.first() {
                        let up = TileKind::suited(suit, rank % 9 + 1);
                        let down = TileKind::suited(suit, (rank + 7) % 9 + 1);
                        amount += self
                            .physical
                            .iter()
                            .filter(|&&v| v == up || *include_lower && v == down)
                            .count() as i128
                            * native_per_chicken.0
                    }
                }
                ChaHuaZhu { .. }
                | ChaJiao { .. }
                | AnimalPairBonus { .. }
                | FlowerBonus { .. }
                | OpeningHandBonus { .. }
                | KongTariffs { .. }
                | DirectKongWin(_)
                | RobbedAddedKong(_)
                | LateDiscardLiability { .. }
                | DazhongJj(_)
                | BaoPaiMultiplier { .. }
                | ChongGuan { .. }
                | ZhuaNiao { .. }
                | ZhuoJi { .. }
                | JiPingHuCap { .. } => {}
            }
        }
        Some(amount)
    }

    fn seat_payment(
        &self,
        seat: SeatId,
        share: i128,
        awards: &[PatternAward],
        from: Option<SeatId>,
        shares: Option<u8>,
    ) -> Option<i128> {
        let c = &self.input.context;
        let r = self.r;
        let dealer = seat == c.dealer || c.winner == c.dealer;
        let pays = from.is_none_or(|s| s == seat);
        let amount = if shares.is_some() {
            share
        } else if let McrStandard { base_per_seat } = r.payments.self_draw {
            base_per_seat.0 + if pays { share } else { 0 }
        } else if self.riichi() {
            self.riichi_payment(seat, share, awards)
        } else if matches!(
            r.setup.tile_inventory,
            TileInventorySpec::Malaysian3p84 | TileInventorySpec::Vietnamese160
        ) || self.has_pattern("shi_san_lan")
        {
            share * if pays { 2 } else { 1 }
        } else if self.has_pattern("fuzhou_base") {
            share
        } else if !pays {
            0
        } else if self.has_pattern("xiao_hua_hu") {
            share * if from.is_some() { 2 } else { 1 }
        } else if self.has_pattern("di") && dealer {
            share + 10 + 20 * i128::from(c.dealer_streak)
        } else if self.has_pattern("jiang_jiang_hu") && dealer {
            share + 1
        } else if from.is_none()
            && r.payments.self_draw == AllActiveDealerDouble
            && seat == c.dealer
        {
            share * 2
        } else if from.is_none() && r.payments.self_draw == DiscarderOnly {
            return None;
        } else {
            share
        };
        Some(amount)
    }

    pub(super) fn price(&self, awards: &[PatternAward]) -> Option<Vec<Transfer>> {
        let r = self.r;
        let c = &self.input.context;
        let from = supplier(self.input);
        let rob = matches!(self.input.source, WinSource::RobKong { .. });
        let share = self.share(awards)?;
        let liability = self.liability(from, rob)?;
        let mut result = vec![];
        let flower_share = if rob {
            self.robbed_flower_share(awards)?
        } else {
            0
        };
        for &seat in &c.active_seats {
            if seat == c.winner {
                continue;
            }
            if flower_share > 0 {
                let native = ExactRatio::from_int(flower_share);
                result.push(Transfer {
                    kong_event_id: None,
                    from: Account::Seat(seat),
                    to: Account::Seat(c.winner),
                    reason: PaymentReason::FlowerBonus,
                    native,
                    beans: r.native_to_beans(native),
                });
            }
            let shares = liability.map(
                |(supplier, primary, others)| {
                    if seat == supplier {
                        primary
                    } else {
                        others
                    }
                },
            );
            if shares == Some(0) {
                continue;
            }
            let amount = self.seat_payment(seat, share, awards, from, shares)?;
            let amount = self.adjust_payment(seat, amount, from, rob)?;
            let amount = amount.checked_mul(i128::from(shares.unwrap_or(1)))?;
            if amount < 0 {
                return None;
            }
            if amount > 0 {
                let native = ExactRatio::from_int(amount);
                result.push(Transfer {
                    kong_event_id: None,
                    from: Account::Seat(seat),
                    to: Account::Seat(c.winner),
                    reason: if from.is_none() {
                        PaymentReason::SelfDrawWin
                    } else {
                        PaymentReason::DiscardWin
                    },
                    native,
                    beans: r.native_to_beans(native),
                });
            }
        }
        Some(result)
    }
}
