use super::{
    has_yaojiu, is_flush_clean, is_flush_mixed, ordinary, winning_tiles_with_wildcards, BTreeSet,
    BonusRole, DeclarationKind, Dragon, Flower, HandPattern, Interpretation, MeldKind,
    SettlementRule, Suit, TileCounts, TileInventorySpec, TileKind, WaitRole, WinSource, Wind,
};
use TileKind::{Dragon as D, Wind as W};
use WaitRole::{ClosedWait, EdgeWait, OpenWait, PairWait, SingleWait};

pub(super) fn chicken(name: &str) -> bool {
    name == "wu_fan_hu"
}

fn hand_count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn frequency(tiles: &[TileKind], t: TileKind) -> u32 {
    hand_count(
        tiles
            .iter()
            .filter(|&&v| v.base_kind() == t.base_kind())
            .count(),
    )
}
fn same_suit_line(groups: &[TileKind], len: u8, step: u8) -> bool {
    groups.iter().any(|t| match *t {
        TileKind::Suited { suit, rank, .. } => {
            (1..len).all(|i| groups.contains(&TileKind::suited(suit, rank + i * step)))
        }
        TileKind::Wind(_)
        | TileKind::Dragon(_)
        | TileKind::Flower(_)
        | TileKind::Animal(_)
        | TileKind::Joker(_) => false,
    })
}
fn mixed_line(groups: &[TileKind], step: u8) -> bool {
    groups.iter().any(|t| match *t {
        TileKind::Suited { suit, rank, .. } => {
            Suit::ALL.into_iter().filter(|&s| s != suit).any(|s| {
                let Some(third) = Suit::ALL.into_iter().find(|&v| v != s && v != suit) else {
                    return false;
                };
                groups.contains(&TileKind::suited(s, rank + step))
                    && groups.contains(&TileKind::suited(third, rank + 2 * step))
            })
        }
        TileKind::Wind(_)
        | TileKind::Dragon(_)
        | TileKind::Flower(_)
        | TileKind::Animal(_)
        | TileKind::Joker(_) => false,
    })
}
fn pair_count(groups: &[TileKind], test: &dyn Fn(TileKind, TileKind) -> bool) -> u32 {
    // A group may contribute only once to a particular repeated combination.
    let mut best = 0;
    for (i, &a) in groups.iter().enumerate() {
        for (j, &b) in groups.iter().enumerate().skip(i + 1) {
            if test(a, b) {
                let rest: Vec<_> = groups
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(k, t)| (k != i && k != j).then_some(t))
                    .collect();
                best = best.max(1 + pair_count(&rest, test));
            }
        }
    }
    best
}
pub(super) fn standard_flower_number(flower: Flower) -> Option<u8> {
    Flower::STANDARD_EIGHT
        .iter()
        .position(|&v| v == flower)
        .and_then(|i| u8::try_from(i % 4 + 1).ok())
}

impl Interpretation<'_> {
    pub(super) fn value_pair(&self) -> bool {
        let c = &self.input.context;
        self.d
            .pair
            .is_some_and(|t| matches!(t, D(_)) || t == W(c.round_wind) || t == W(c.seat_wind))
    }
    pub(super) fn concealed_triplets(&self) -> usize {
        self.pungs.len().saturating_sub(
            self.input
                .hand
                .melds
                .iter()
                .filter(|m| {
                    matches!(
                        m.kind,
                        MeldKind::Pong | MeldKind::OpenKong | MeldKind::AddedKong
                    )
                })
                .count()
                + usize::from(!self.draw() && self.wait == PairWait),
        )
    }
    fn flower_number(&self, tile: TileKind, hk_order: bool) -> Option<u8> {
        let TileKind::Flower(flower) = tile else {
            return None;
        };
        match flower {
            Flower::Chrysanthemum if hk_order => Some(3),
            Flower::Bamboo if hk_order => Some(4),
            Flower::Extra(i @ 0..=7)
                if self.r.setup.tile_inventory == TileInventorySpec::Vietnamese160 =>
            {
                Some(i % 4 + 1)
            }
            Flower::Spring
            | Flower::Summer
            | Flower::Autumn
            | Flower::Winter
            | Flower::Plum
            | Flower::Orchid
            | Flower::Bamboo
            | Flower::Chrysanthemum
            | Flower::Extra(_) => standard_flower_number(flower),
        }
    }

    fn wild(&self, t: TileKind) -> bool {
        self.input.context.wildcards.contains(&t.base_kind())
            || self.r.setup.wildcards.iter().any(|config| {
                config
                    .wildcards
                    .iter()
                    .any(|w| w.base_kind() == t.base_kind())
            })
    }

    fn bao_tou(&self, won: TileKind) -> bool {
        if !self.draw() || self.d.wildcards_used == 0 {
            return false;
        }
        // Hangzhou wildcards are interchangeable. A represented face in
        // excess of its natural copies has a slot filled by a wild. Locked
        // copies occur in both counts, so they cannot supply that slot.
        let drawn_wild = self.wild(won);
        let can_pair = |face| {
            let natural = if self.wild(face) {
                0
            } else {
                frequency(self.physical, face)
            };
            (drawn_wild || face == won)
                && frequency(self.all, face) >= natural + 1 + u32::from(drawn_wild)
        };
        if self.seven() {
            self.all.iter().copied().any(can_pair)
        } else {
            self.d.pair.is_some_and(can_pair)
        }
    }
    fn dora(&self, indicators: &[TileKind]) -> u32 {
        indicators
            .iter()
            .filter_map(|t| {
                if self.r.setup.tile_inventory == TileInventorySpec::Sanma108
                    && t.suit() == Some(Suit::Wan)
                {
                    Some(TileKind::suited(
                        Suit::Wan,
                        if t.rank() == Some(1) { 9 } else { 1 },
                    ))
                } else {
                    t.next_in_cycle()
                }
            })
            .map(|t| {
                let extracted = if t == W(Wind::North)
                    && self
                        .r
                        .setup
                        .bonuses
                        .iter()
                        .any(|b| b.role == BonusRole::NukiDora)
                {
                    frequency(&self.input.hand.flowers, t)
                } else {
                    0
                };
                frequency(self.physical, t) + extracted
            })
            .sum()
    }
    fn unique_wait(&self) -> bool {
        let h = &self.input.hand;
        if self.input.context.wait_count != 0 {
            return self.input.context.wait_count == 1;
        }
        winning_tiles_with_wildcards(
            self.r,
            &h.concealed,
            &h.melds,
            &h.flowers,
            self.input.context.missing_suit,
            None,
            &self.input.context.wildcards,
        )
        .into_iter()
        .map(TileKind::base_kind)
        .collect::<BTreeSet<_>>()
        .len()
            == 1
    }
    fn roots(&self) -> u32 {
        hand_count(
            TileCounts::from_tiles(self.physical.iter().copied())
                .iter()
                .filter(|&(tile, n)| n == 4 && !self.wild(tile))
                .count(),
        )
    }

    fn suit_count(&self) -> usize {
        Suit::ALL
            .into_iter()
            .filter(|&s| self.all.iter().any(|v| v.suit() == Some(s)))
            .count()
    }
    fn outside_hand(&self) -> bool {
        let standard = matches!(self.d.pattern, HandPattern::SetsAndPair { .. });
        standard
            && self.d.pair.is_some_and(TileKind::is_terminal_or_honor)
            && self.pungs.iter().all(|v| v.is_terminal_or_honor())
            && self.runs.iter().all(|v| matches!(v.rank(), Some(1 | 7)))
    }
    /// None identifies user-defined awards with no built-in matcher.
    pub(super) fn count(&self, name: &str) -> Option<u32> {
        let h = &self.input.hand;
        let p = &self.pungs;
        let dragons = p.iter().filter(|v| matches!(v, D(_))).count();
        let winds = p.iter().filter(|v| matches!(v, W(_))).count();
        let concealed = self.concealed_triplets();
        let dark = h
            .melds
            .iter()
            .filter(|m| m.kind == MeldKind::ConcealedKong)
            .count();
        let light = h
            .melds
            .iter()
            .filter(|m| matches!(m.kind, MeldKind::OpenKong | MeldKind::AddedKong))
            .count();

        let counts = GroupCounts {
            dragons,
            winds,
            concealed,
            dark,
            light,
        };
        self.shape_count(name, &counts)
            .or_else(|| self.meld_and_wait_count(name, &counts))
            .or_else(|| self.riichi_count(name))
            .or_else(|| self.regional_count(name, &counts))
            .or_else(|| self.flower_count(name))
    }

    fn shape_count(&self, name: &str, counts: &GroupCounts) -> Option<u32> {
        let GroupCounts {
            dragons,
            winds,
            concealed,
            dark,
            light,
        } = *counts;
        let c = &self.input.context;
        let h = &self.input.hand;
        let t = self.all;
        let pair = self.d.pair;
        let p = &self.pungs;
        let r = &self.runs;
        let pure = || is_flush_clean(t, &[]);
        let standard = matches!(self.d.pattern, HandPattern::SetsAndPair { .. });
        let ranges = |lo, hi| {
            t.iter()
                .all(|v| v.rank().is_some_and(|k| (lo..=hi).contains(&k)))
        };
        let ok = match name {
            "da_si_xi" => winds == 4,
            "da_san_yuan" | "daisangen" => dragons == 3,
            "lv_yi_se" => t.iter().all(|v| {
                matches!(
                    v,
                    TileKind::Suited {
                        suit: Suit::Tiao,
                        rank: 2 | 3 | 4 | 6 | 8,
                        ..
                    } | D(Dragon::Green)
                )
            }),
            "jiu_lian_bao_deng" | "churen" => {
                let true_wait_required =
                    self.mcr() || (!self.draw() && self.has_pattern("xiao_hua_hu"));
                self.locked == 0
                    && t.len() == 14
                    && pure()
                    && (1..=9).all(|k| {
                        t.iter().filter(|v| v.rank() == Some(k)).count()
                            >= if k == 1 || k == 9 { 3 } else { 1 }
                    })
                    && (!true_wait_required
                        || c.nine_gates_true_wait
                        || (c.wait_count == 0
                            && (1..=9).all(|k| {
                                h.concealed.iter().filter(|v| v.rank() == Some(k)).count()
                                    == if k == 1 || k == 9 { 3 } else { 1 }
                            })))
            }
            "si_gang" | "shi_ba_luo_han" => dark + light == 4,
            "lian_qi_dui" => self.seven() && pure() && same_suit_line(t, 7, 1),
            "shi_san_yao" | "kokushi" => matches!(self.d.pattern, HandPattern::ThirteenOrphans),
            "qing_yao_jiu" => t.iter().all(|v| v.is_terminal()),
            "xiao_si_xi" => winds == 3 && matches!(pair, Some(W(_))),
            "xiao_san_yuan" | "shousangen" => dragons == 2 && matches!(pair, Some(D(_))),
            "zi_yi_se" => t.iter().all(|v| v.is_honor()),
            "si_an_ke" | "suuankou" => concealed == 4,
            "wu_an_ke" => concealed == 5,
            "yi_se_shuang_long_hui" | "san_se_shuang_long_hui" => {
                let suit = pair.and_then(TileKind::suit);
                pair.and_then(TileKind::rank) == Some(5)
                    && r.len() == 4
                    && Suit::ALL.into_iter().all(|s| {
                        let n = if name == "yi_se_shuang_long_hui" {
                            2 * u32::from(Some(s) == suit)
                        } else {
                            u32::from(Some(s) != suit)
                        };
                        [1, 7]
                            .into_iter()
                            .all(|k| frequency(r, TileKind::suited(s, k)) == n)
                    })
            }
            "yi_se_si_tong_shun" => r.iter().any(|&v| frequency(r, v) == 4),
            "yi_se_si_jie_gao" => same_suit_line(p, 4, 1),
            "yi_se_si_bu_gao" => same_suit_line(r, 4, 1) || same_suit_line(r, 4, 2),
            "san_gang" => light + dark == 3,
            "hun_yao_jiu" => {
                !matches!(self.d.pattern, HandPattern::ThirteenOrphans)
                    && t.iter().all(|v| v.is_terminal_or_honor())
                    && t.iter().any(|v| v.is_honor())
                    && t.iter().any(|v| v.is_terminal())
            }
            "qi_dui" | "chiitoitsu" => self.seven(),
            "qi_xing_bu_kao" | "quan_bu_kao" | "shi_san_lan" => {
                matches!(&self.d.pattern,HandPattern::Custom(id) if id.as_str()==name)
            }
            "quan_shuang_ke" => {
                self.all_pungs() && t.iter().all(|v| matches!(v.rank(), Some(2 | 4 | 6 | 8)))
            }
            "qing_yi_se" | "chinitsu" => pure(),
            "yi_se_san_tong_shun" => r.iter().any(|&v| frequency(r, v) == 3),
            "yi_se_san_jie_gao" => same_suit_line(p, 3, 1),
            "quan_da" => ranges(7, 9),
            "quan_zhong" => ranges(4, 6),
            "quan_xiao" => ranges(1, 3),
            "qing_long" | "ittsu" => same_suit_line(r, 3, 3),
            "yi_se_san_bu_gao" => same_suit_line(r, 3, 1) || same_suit_line(r, 3, 2),
            "quan_dai_wu" => {
                standard
                    && pair.and_then(TileKind::rank) == Some(5)
                    && r.iter().all(|v| matches!(v.rank(), Some(3..=5)))
                    && p.iter().all(|v| v.rank() == Some(5))
            }
            "san_tong_ke" => mixed_line(p, 0),
            "san_an_ke" | "sanankou" => concealed == 3,
            "zu_he_long" => {
                matches!(&self.d.pattern,HandPattern::Custom(id) if id.as_str()==name || id.as_str()=="quan_bu_kao" && t.iter().filter(|v|v.is_suited()).count()==9)
            }
            "da_yu_wu" => ranges(6, 9),
            "xiao_yu_wu" => ranges(1, 4),
            "san_feng_ke" => winds == 3,
            "hua_long" => mixed_line(r, 3),
            "tui_bu_dao" => t.iter().all(|v| {
                matches!(
                    v,
                    TileKind::Suited {
                        suit: Suit::Tong,
                        rank: 1..=5 | 8 | 9,
                        ..
                    } | TileKind::Suited {
                        suit: Suit::Tiao,
                        rank: 2 | 4 | 5 | 6 | 8 | 9,
                        ..
                    } | D(Dragon::White)
                )
            }),
            "san_se_san_tong_shun" | "sanshoku_doujun" => mixed_line(r, 0),
            "san_se_san_jie_gao" => mixed_line(p, 1),
            _ => return None,
        };
        Some(u32::from(ok))
    }

    fn meld_and_wait_count(&self, name: &str, counts: &GroupCounts) -> Option<u32> {
        let GroupCounts {
            dragons,
            concealed,
            dark,
            light,
            ..
        } = *counts;
        let c = &self.input.context;
        let h = &self.input.hand;
        let t = self.all;
        let pair = self.d.pair;
        let p = &self.pungs;
        let r = &self.runs;
        let won = h.winning_tile.base_kind();
        let mixed = || is_flush_mixed(t, &[]);
        let standard = matches!(self.d.pattern, HandPattern::SetsAndPair { .. });
        let aligned = |a: TileKind, b: TileKind| {
            a.is_suited() && a.suit() != b.suit() && a.rank() == b.rank()
        };
        let ok = match name {
            "wu_fan_hu" | "ji_hu" => true,
            "miao_shou_hui_chun" => self.draw() && c.is_last_wall_tile,
            "hai_di_lao_yue" if self.mcr() => {
                c.is_last_discard && matches!(self.input.source, WinSource::Discard { .. })
            }
            "hai_di_lao_yue" | "haitei" => self.draw() && c.is_last_wall_tile && !self.kong_draw(),
            "hai_di_lao_yu" | "houtei" => {
                c.is_last_discard && matches!(self.input.source, WinSource::Discard { .. })
            }
            "gang_shang_hua" | "rinshan" => self.kong_draw(),
            "qiang_gang_hu" | "chankan" => matches!(self.input.source, WinSource::RobKong { .. }),
            "shuang_an_gang" => dark == 2,
            "peng_peng_hu" | "dui_dui_hu" | "toitoi" => self.all_pungs(),
            "hun_yi_se" | "honitsu" => mixed(),
            "san_se_san_bu_gao" => mixed_line(r, 1),
            "wu_men_qi" => {
                self.suit_count() == 3
                    && t.iter().any(|v| matches!(v, W(_)))
                    && t.iter().any(|v| matches!(v, D(_)))
            }
            "quan_qiu_ren" => {
                standard
                    && self.locked > 0
                    && !self.draw()
                    && self.locked == self.d.sets.len()
                    && dark == 0
                    && self.wait == SingleWait
            }
            "shuang_jian_ke" => dragons == 2,
            "quan_dai_yao" | "dai_yao_jiu" => self.outside_hand(),
            "bu_qiu_ren" | "menzen_tsumo" => self.closed && self.draw(),
            // MCR #57 plus #67 gives six for one melded and one concealed kong.
            "shuang_ming_gang" => light == 2 || (self.mcr() && light == 1 && dark == 1),
            "hu_jue_zhang" => {
                c.visible_copies_of_winning_tile == 3
                    || h.melds
                        .iter()
                        .filter(|m| ordinary(m) && !m.concealed)
                        .flat_map(|m| &m.tiles)
                        .filter(|v| v.base_kind() == won)
                        .count()
                        == 3
            }
            "jian_ke" | "dragon_triplet" => return Some(hand_count(dragons)),
            "quan_feng_ke" | "round_wind" | "round_wind_triplet" => p.contains(&W(c.round_wind)),
            "men_feng_ke" | "seat_wind" | "seat_wind_triplet" => p.contains(&W(c.seat_wind)),
            "men_qing" => self.closed,
            // Sichuan 平胡 is the ordinary shape, including mixed sets.
            "ping_hu" if self.sichuan() => standard,
            "ping_hu" => {
                let knitted_chow = self.mcr()
                    && matches!(&self.d.pattern, HandPattern::Custom(id) if id.as_str()=="zu_he_long")
                    && r.len() == 1;
                (self.all_runs() || knitted_chow)
                    && (!self.mcr() || pair.is_some_and(TileKind::is_suited))
                    && (self.r.setup.starting_hand_size != 16
                        || !self.draw()
                            && self.wait == OpenWait
                            && h.flowers.is_empty()
                            && t.iter().all(|v| v.is_suited()))
            }
            "si_gui_yi" => return Some(self.roots().saturating_sub(hand_count(light + dark))),
            "shuang_tong_ke" => return Some(pair_count(p, &aligned)),
            "shuang_an_ke" => concealed == 2,
            "an_gang" => return Some(hand_count(dark)),
            "duan_yao" | "tanyao" => t.iter().all(|v| v.is_simple()),
            "yi_ban_gao" => return Some(pair_count(r, &|a, b| a == b)),
            "xi_xiang_feng" => return Some(pair_count(r, &aligned)),
            "lian_liu" => {
                return Some(pair_count(r, &|a, b| {
                    a.suit() == b.suit()
                        && a.rank().unwrap_or(0).abs_diff(b.rank().unwrap_or(0)) == 3
                }))
            }
            "lao_shao_fu" => {
                return Some(pair_count(r, &|a, b| {
                    a.suit() == b.suit()
                        && a.rank().unwrap_or(0).abs_diff(b.rank().unwrap_or(0)) == 6
                }))
            }
            "yao_jiu_ke" => {
                return Some(hand_count(
                    p.iter()
                        .filter(|&&v| {
                            v.is_terminal() || matches!(v,W(w) if w!=c.round_wind && w!=c.seat_wind)
                        })
                        .count(),
                ))
            }
            "ming_gang" => return Some(hand_count(light)),
            "que_yi_men" => self.suit_count() == 2,
            "wu_zi" => t.iter().all(|v| !v.is_honor()),
            "bian_hu" => self.wait == EdgeWait && (!self.mcr() || self.unique_wait()),
            "jia_hu" | "kan_zhang" => {
                self.wait == ClosedWait && (!self.mcr() || self.unique_wait())
            }
            "dan_diao_jiang" => self.wait == SingleWait && self.unique_wait(),
            "du_ting" => self.unique_wait(),
            "zi_mo" => self.draw(),
            "hua_pai" => return Some(hand_count(h.flowers.len())),
            _ => return None,
        };
        Some(u32::from(ok))
    }

    fn riichi_count(&self, name: &str) -> Option<u32> {
        let c = &self.input.context;
        let h = &self.input.hand;
        let t = self.all;
        let p = &self.pungs;
        let r = &self.runs;
        let ok = match name {
            "riichi" => {
                self.declared(DeclarationKind::Riichi)
                    && !(self.declared(DeclarationKind::DoubleRiichi)
                        && self.has_pattern("double_riichi"))
            }
            "double_riichi" => self.declared(DeclarationKind::DoubleRiichi),
            "ippatsu" => c.ippatsu_eligible && self.declared(DeclarationKind::Riichi),
            "pinfu" => {
                self.closed && self.all_runs() && !self.value_pair() && self.wait == OpenWait
            }
            "iipeikou" | "ryanpeikou" => {
                let twins = pair_count(r, &|a, b| a == b);
                self.closed
                    && if name == "ryanpeikou" {
                        twins == 2
                    } else {
                        twins == 1 || twins == 2 && !self.has_pattern("ryanpeikou")
                    }
            }
            "yakuhai_east" | "yakuhai_south" | "yakuhai_west" | "yakuhai_north" => {
                let wind = match name {
                    "yakuhai_east" => Wind::East,
                    "yakuhai_south" => Wind::South,
                    "yakuhai_west" => Wind::West,
                    _ => Wind::North,
                };
                return Some(
                    u32::from(p.contains(&W(wind)))
                        * (u32::from(wind == c.seat_wind) + u32::from(wind == c.round_wind)),
                );
            }
            "yakuhai_white" | "bai_ban" => p.contains(&D(Dragon::White)),
            "yakuhai_green" | "fa_cai" => p.contains(&D(Dragon::Green)),
            "yakuhai_red" | "hong_zhong" => p.contains(&D(Dragon::Red)),
            "chanta" => self.outside_hand() && !r.is_empty() && t.iter().any(|v| v.is_honor()),
            "junchan" => self.outside_hand() && !r.is_empty() && t.iter().all(|v| v.is_suited()),
            "dora" => return Some(self.dora(&c.dora_indicators)),
            "ura_dora" => {
                return Some(if self.declared(DeclarationKind::Riichi) {
                    self.dora(&c.ura_dora_indicators)
                } else {
                    0
                })
            }
            "aka_dora" => {
                return Some(hand_count(
                    h.concealed
                        .iter()
                        .chain([&h.winning_tile])
                        .chain(h.melds.iter().flat_map(|m| &m.tiles))
                        .filter(|v| v.is_red())
                        .count(),
                ))
            }
            "held_north_bonus" => return Some(frequency(t, W(Wind::North))),
            _ => return None,
        };
        Some(u32::from(ok))
    }

    fn regional_count(&self, name: &str, counts: &GroupCounts) -> Option<u32> {
        let GroupCounts {
            winds,
            light,
            dark,
            concealed,
            ..
        } = *counts;
        let c = &self.input.context;
        let h = &self.input.hand;
        let t = self.all;
        let pair = self.d.pair;
        let p = &self.pungs;
        let r = &self.runs;
        let won = h.winning_tile.base_kind();
        let pure = || is_flush_clean(t, &[]);
        let mixed = || is_flush_mixed(t, &[]);
        let first_draw = || self.draw() && c.first_uninterrupted_draw && c.winner != c.dealer;
        let first_discard = || {
            c.dealer_opening_hand
                && matches!(self.input.source, WinSource::Discard {from, ..} if from == c.dealer)
        };
        let all_258 = || t.iter().all(|v| matches!(v.rank(), Some(2 | 5 | 8)));
        let ok = match name {
            "long_qi_dui" => self.seven() && self.roots() > 0,
            "jin_gou_diao" => self.locked == 4 && self.all_pungs(),
            "qing_dui" | "qing_peng" => pure() && self.all_pungs(),
            "hun_peng" => mixed() && self.all_pungs(),
            "qing_qi_dui" => pure() && self.seven() && self.roots() == 0,
            "qing_long_qi_dui" => pure() && self.seven() && self.roots() > 0,
            "jiang_dui" => all_258() && self.all_pungs(),
            "jiang_jiang_hu" => all_258(),
            "gen" => return Some(self.roots()),
            "qi_dui_gen" => return Some(if self.seven() { self.roots() } else { 0 }),
            "hai_di" => {
                if self
                    .r
                    .payments
                    .settlement_rules
                    .iter()
                    .any(|rule| matches!(rule, SettlementRule::JiPingHuCap { .. }))
                {
                    self.draw() && c.is_last_wall_tile
                } else {
                    c.is_last_wall_tile || c.is_last_discard
                }
            }
            "tian_hu" => c.winner == c.dealer && self.draw() && c.dealer_opening_hand,
            // Hong Kong separates East's first discard and first self-pick.
            // Taiwan awards either as Earthly Hand, Sichuan only the draw.
            "di_hu" if self.has_pattern("ren_hu") => first_discard(),
            "di_hu" => first_draw() || (self.r.setup.starting_hand_size == 16 && first_discard()),
            "ren_hu" => first_draw(),
            "renho" => {
                !self.draw()
                    && matches!(self.input.source, WinSource::Discard { .. })
                    && c.winner != c.dealer
                    && self.closed
                    && (c.first_uninterrupted_draw || first_discard())
            }
            "ka_wu_xing" => won.rank() == Some(5) && self.wait == ClosedWait,
            "shu_kan" => return Some(hand_count(concealed + light)),
            "hong_zhong_gang" | "fa_cai_gang" | "lai_zi_gang" | "pi_gang" => {
                return Some(hand_count(
                    h.melds
                        .iter()
                        .filter(|m| {
                            m.kind == MeldKind::SpecialSingleKong
                                && m.tiles.first().is_some_and(|v| match name {
                                    "hong_zhong_gang" => *v == D(Dragon::Red),
                                    "fa_cai_gang" => *v == D(Dragon::Green),
                                    "lai_zi_gang" => c.wildcards.contains(v),
                                    _ => *v != D(Dragon::Red) && !c.wildcards.contains(v),
                                })
                        })
                        .count(),
                ))
            }
            "si_xi" => self.roots() > 0,
            "ban_ban_hu" => !t.iter().any(|v| matches!(v.rank(), Some(2 | 5 | 8))),
            "que_yi_se" => self.suit_count() < 3,
            "liu_liu_shun" => {
                TileCounts::from_tiles(t.iter().copied())
                    .iter()
                    .filter(|(_, n)| *n >= 3)
                    .count()
                    >= 2
            }
            "three_suits" => self.suit_count() == 3,
            "one_suit" => self.suit_count() == 1,
            "at_least_two_suits" => self.suit_count() >= 2,
            "yao_jiu" => has_yaojiu(t, &[]),
            "triplet_kong_or_honor_pair" => !p.is_empty() || pair.is_some_and(TileKind::is_honor),
            "triplet_kong_or_dragon_pair" => !p.is_empty() || matches!(pair, Some(D(_))),
            "mo_bao" => self.draw() && self.marker == Some(h.winning_tile),
            "has_sequence" => !r.is_empty(),
            "all_winds" => t.iter().all(|v| matches!(v, W(_))),
            "bao_tou" => self.bao_tou(won),
            "soft_flower" => {
                return Some(hand_count(
                    winds
                        + light
                        + 2 * dark
                        + usize::from(
                            matches!(self.wait, ClosedWait | EdgeWait)
                                || self.wait == SingleWait && self.unique_wait(),
                        ),
                ))
            }
            "can_qiang_jin" => self.d.pair.is_some() && c.wildcards.contains(&won),
            "jin" => return Some(u32::from(self.d.wildcards_used)),
            "jin_que" => {
                self.d.wildcards_used >= 2 && pair.is_some_and(|v| !self.physical.contains(&v))
            }
            _ => return None,
        };
        Some(u32::from(ok))
    }

    fn flower_count(&self, name: &str) -> Option<u32> {
        let c = &self.input.context;
        let h = &self.input.hand;
        let pair = self.d.pair;
        let p = &self.pungs;
        let series = |start| {
            Flower::STANDARD_EIGHT[start..start + 4]
                .iter()
                .all(|&f| h.flowers.contains(&TileKind::Flower(f)))
        };
        let ok = match name {
            "seat_flower" | "zheng_hua" | "fourth_flower" => {
                let number = if name == "fourth_flower" {
                    4
                } else {
                    c.seat_wind as u8 + 1
                };
                return Some(hand_count(
                    h.flowers
                        .iter()
                        .filter(|&&v| self.flower_number(v, name == "zheng_hua") == Some(number))
                        .count(),
                ));
            }
            "four_seasons" => series(0),
            "four_plants" => series(4),
            "bonus_series" => {
                return Some(
                    u32::from(series(0))
                        + u32::from(series(4))
                        + u32::from(h.animals.len() == 4)
                        + u32::from(
                            (0..4).all(|i| h.flowers.contains(&TileKind::Flower(Flower::Extra(i)))),
                        ),
                )
            }
            "east_or_north_nonseat_triplet" => {
                return Some(hand_count(
                    [Wind::East, Wind::North]
                        .iter()
                        .filter(|&&w| w != c.seat_wind && p.contains(&W(w)))
                        .count(),
                ))
            }
            "all_runs_dots_pair" => {
                self.all_runs() && pair.and_then(TileKind::suit) == Some(Suit::Tong)
            }
            _ => return None,
        };
        Some(u32::from(ok))
    }
}
struct GroupCounts {
    dragons: usize,
    winds: usize,
    concealed: usize,
    dark: usize,
    light: usize,
}
