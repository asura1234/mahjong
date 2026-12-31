use super::patterns::flower_number;
use super::*;
use SelfDrawPaymentRule::*;
use SettlementRule::*;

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
        _ => flower_number(t).unwrap_or(0),
    };
    rank > 0
        && (rank - 1) % c.starting_seat_count.as_u8()
            == seat.offset_from(c.dealer, c.starting_seat_count)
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
                _ => continue,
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

    fn share(&self, awards: &[PatternAward]) -> Option<i128> {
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
                Some(AwardValue::FixedBeans(beans)) => {
                    points =
                        points.checked_add(integral(beans.checked_div(r.reference_rate).ok()?)?)?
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
                (points + fan as i128 + bonus).min(r.scoring.max_native.unwrap_or(i128::MAX)),
            );
        }
        if self.riichi() {
            return Some(self.riichi_base(awards, fan + u32::try_from(bonus).ok()?));
        }
        let is_sichuan = r.setup.require_missing_suit
            && r.scoring
                .patterns
                .iter()
                .any(|a| a.pattern.as_str() == "gen");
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
            fan = (base + extras).min(3) + events;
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
                if !is_sichuan && !has("zi_mo") {
                    fan = fan.checked_add(extra)?
                }
            }
        }
        fan = fan.min(r.scoring.max_fan.unwrap_or(u32::MAX));
        for rule in &r.payments.settlement_rules {
            match rule {
                JiPingHuCap { max_fan } if !awards.iter().any(|a| a.fan > *max_fan) => {
                    fan = fan.min(*max_fan)
                }
                FlowerBonus {
                    native_per_flower,
                    exclude_chicken_hand,
                } => {
                    bonus = if *exclude_chicken_hand && has("ji_hu") {
                        0
                    } else {
                        self.input.hand.flowers.len() as i128 * native_per_flower.0
                    }
                }
                _ => {}
            }
        }
        let mut price = if has("di") {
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
                .map(|v| self.all.iter().filter(|t| **t == v.base_kind()).count() as i128)
                .sum();
            fan as i128 + flips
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
        price = price.checked_add(bonus)?;
        if has("fuzhou_base") {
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
            price += 2 * (groups + honors) as i128;
            price += self
                .input
                .hand
                .melds
                .iter()
                .map(|m| match m.kind {
                    MeldKind::ConcealedKong => 2,
                    MeldKind::OpenKong | MeldKind::AddedKong => 1,
                    _ => 0,
                })
                .sum::<i128>();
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
                AllActiveAddFan(n) if is_sichuan => i128::from(n),
                _ => 0,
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
    pub(super) fn price(&self, awards: &[PatternAward]) -> Option<Vec<Transfer>> {
        let r = self.r;
        let c = &self.input.context;
        let h = &self.input.hand;
        let from = supplier(self.input);
        let rob = matches!(self.input.source, WinSource::RobKong { .. });
        let share = self.share(awards)?;
        let profile = |name: &str| {
            r.scoring
                .patterns
                .iter()
                .any(|s| s.pattern.as_str() == name)
        };
        let mut result = vec![];
        for &seat in &c.active_seats {
            if seat == c.winner {
                continue;
            }
            let dealer = seat == c.dealer || c.winner == c.dealer;
            let pays = from.is_none_or(|s| s == seat);
            let mut amount = if let McrStandard { base_per_seat } = r.payments.self_draw {
                base_per_seat.0 + if pays { share } else { 0 }
            } else if self.riichi() {
                let units = if !pays {
                    0
                } else if from.is_some() {
                    if c.winner == c.dealer {
                        6
                    } else {
                        4
                    }
                } else if dealer {
                    2
                } else {
                    1
                };
                (share * units + 99) / 100 * 100
            } else if matches!(
                r.setup.tile_inventory,
                TileInventorySpec::Malaysian3p84 | TileInventorySpec::Vietnamese160
            ) || profile("shi_san_lan")
            {
                share
                    * if rob && pays {
                        4
                    } else if pays {
                        2
                    } else {
                        1
                    }
            } else if profile("fuzhou_base") {
                share
            } else if !pays {
                0
            } else if profile("xiao_hua_hu") {
                share
                    * if rob {
                        3
                    } else if from.is_some() {
                        2
                    } else {
                        1
                    }
            } else if profile("di") && dealer {
                share + 10
            } else if profile("jiang_jiang_hu") && dealer {
                share + 1
            } else if from.is_none() && r.payments.self_draw == AllActiveDealerDouble && dealer {
                share * 2
            } else if from.is_none() && r.payments.self_draw == DiscarderOnly {
                return None;
            } else {
                share
            };
            for rule in &r.payments.settlement_rules {
                match rule {
                    AnimalPairBonus { native_per_pair } => {
                        use Animal::*;
                        let pairs = [(Cat, Rat), (Rooster, Centipede)]
                            .into_iter()
                            .filter(|(a, b)| h.animals.contains(a) && h.animals.contains(b))
                            .count();
                        amount += pairs as i128 * native_per_pair.0;
                    }
                    OpeningHandBonus {
                        native_per_opponent,
                    } if self.fact(&Fact::OpeningHandWin) => {
                        if !profile("jiang_jiang_hu") {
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
                        threshold,
                        multiplier,
                    } if r.id.as_str() != "nanchang" && amount >= *threshold => {
                        amount =
                            integral(ExactRatio::from_int(amount).checked_mul(*multiplier).ok()?)?
                    }
                    MaMultiplier { count, .. } => {
                        amount *= 1 + c
                            .post_win_flips
                            .iter()
                            .take(*count as usize)
                            .filter(|&&v| hits(v, c, c.winner))
                            .count() as i128
                    }
                    ZhuaNiao {
                        count,
                        native_per_bird,
                    } if pays && !self.fact(&Fact::OpeningHandWin) => {
                        for &v in c.post_win_flips.iter().take(*count as usize) {
                            if profile("jiang_jiang_hu") {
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
                        if let Some(&TileKind::Suited { suit, rank, .. }) = c.post_win_flips.first()
                        {
                            let up = TileKind::suited(suit, rank % 9 + 1);
                            let down = TileKind::suited(suit, (rank + 7) % 9 + 1);
                            amount += self
                                .all
                                .iter()
                                .filter(|&&v| v == up || *include_lower && v == down)
                                .count() as i128
                                * native_per_chicken.0
                        }
                    }
                    _ => {}
                }
            }
            if amount < 0 {
                return None;
            }
            if amount > 0 {
                let native = ExactRatio::from_int(amount);
                result.push(Transfer {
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
