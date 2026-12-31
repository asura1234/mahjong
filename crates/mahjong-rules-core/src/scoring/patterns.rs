use super::*;
use TileKind::{Dragon as D, Wind as W};
use WaitRole::*;

pub(super) fn chicken(name: &str) -> bool {
    name == "wu_fan_hu"
}
fn frequency(tiles: &[TileKind], t: TileKind) -> u32 {
    tiles
        .iter()
        .filter(|&&v| v.base_kind() == t.base_kind())
        .count() as u32
}
fn same_suit_line(groups: &[TileKind], len: u8, step: u8) -> bool {
    groups.iter().any(|t| match *t {
        TileKind::Suited { suit, rank, .. } => {
            (1..len).all(|i| groups.contains(&TileKind::suited(suit, rank + i * step)))
        }
        _ => false,
    })
}
fn mixed_line(groups: &[TileKind], step: u8) -> bool {
    groups.iter().any(|t| match *t {
        TileKind::Suited { suit, rank, .. } => {
            Suit::ALL.into_iter().filter(|&s| s != suit).any(|s| {
                let third = Suit::ALL
                    .into_iter()
                    .find(|&v| v != s && v != suit)
                    .unwrap();
                groups.contains(&TileKind::suited(s, rank + step))
                    && groups.contains(&TileKind::suited(third, rank + 2 * step))
            })
        }
        _ => false,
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
pub(super) fn flower_number(t: TileKind) -> Option<u8> {
    use Flower::*;
    match t {
        TileKind::Flower(Spring | Plum) => Some(1),
        TileKind::Flower(Summer | Orchid) => Some(2),
        TileKind::Flower(Autumn | Chrysanthemum) => Some(3),
        TileKind::Flower(Winter | Bamboo) => Some(4),
        _ => None,
    }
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
            .map(|t| frequency(self.all, t))
            .sum()
    }
    fn unique_wait(&self) -> bool {
        let h = &self.input.hand;
        winning_tiles(
            self.r,
            &h.concealed,
            &h.melds,
            &h.flowers,
            self.input.context.missing_suit,
            None,
        )
        .into_iter()
        .map(TileKind::base_kind)
        .collect::<BTreeSet<_>>()
        .len()
            == 1
    }
    /// None identifies user-defined awards with no built-in matcher.
    pub(super) fn count(&self, name: &str) -> Option<u32> {
        let c = &self.input.context;
        let h = &self.input.hand;
        let t = self.all;
        let pair = self.d.pair;
        let p = &self.pungs;
        let r = &self.runs;
        let won = h.winning_tile.base_kind();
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
        let suits = || {
            Suit::ALL
                .into_iter()
                .filter(|&s| t.iter().any(|v| v.suit() == Some(s)))
                .count()
        };
        let pure = || is_flush_clean(t, &[]);
        let mixed = || is_flush_mixed(t, &[]);
        let roots = || count_roots(self.physical, &[]) as u32;
        let all_258 = || t.iter().all(|v| matches!(v.rank(), Some(2 | 5 | 8)));
        let outer = || {
            pair.is_some_and(TileKind::is_terminal_or_honor)
                && p.iter().all(|v| v.is_terminal_or_honor())
                && r.iter().all(|v| matches!(v.rank(), Some(1 | 7)))
        };
        let series = |start| {
            Flower::STANDARD_EIGHT[start..start + 4]
                .iter()
                .all(|&f| h.flowers.contains(&TileKind::Flower(f)))
        };
        let aligned = |a: TileKind, b: TileKind| {
            a.is_suited() && a.suit() != b.suit() && a.rank() == b.rank()
        };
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
                self.locked == 0
                    && t.len() == 14
                    && pure()
                    && (1..=9).all(|k| {
                        t.iter().filter(|v| v.rank() == Some(k)).count()
                            >= if k == 1 || k == 9 { 3 } else { 1 }
                    })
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
                t.iter().all(|v| v.is_terminal_or_honor())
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
                pair.and_then(TileKind::rank) == Some(5)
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
                suits() == 3
                    && t.iter().any(|v| matches!(v, W(_)))
                    && t.iter().any(|v| matches!(v, D(_)))
            }
            "quan_qiu_ren" => {
                !self.draw()
                    && self.locked == self.d.sets.len()
                    && dark == 0
                    && self.wait == SingleWait
            }
            "shuang_jian_ke" => dragons == 2,
            "quan_dai_yao" | "dai_yao_jiu" => outer(),
            "bu_qiu_ren" | "menzen_tsumo" => self.closed && self.draw(),
            "shuang_ming_gang" => light == 2,
            // Only the winner's declared copies are visible in this input.
            "hu_jue_zhang" => {
                h.melds
                    .iter()
                    .filter(|m| ordinary(m))
                    .flat_map(|m| &m.tiles)
                    .filter(|v| v.base_kind() == won)
                    .count()
                    == 3
            }
            "jian_ke" | "dragon_triplet" => return Some(dragons as u32),
            "quan_feng_ke" | "round_wind" | "round_wind_triplet" => p.contains(&W(c.round_wind)),
            "men_feng_ke" | "seat_wind" | "seat_wind_triplet" => p.contains(&W(c.seat_wind)),
            "men_qing" => self.closed,
            "ping_hu" => {
                self.all_runs()
                    && (!self.mcr() || pair.is_some_and(TileKind::is_suited))
                    && (self.r.setup.starting_hand_size != 16
                        || !self.draw()
                            && self.wait == OpenWait
                            && h.flowers.is_empty()
                            && t.iter().all(|v| v.is_suited()))
            }
            "si_gui_yi" => return Some(roots().saturating_sub((light + dark) as u32)),
            "shuang_tong_ke" => return Some(pair_count(p, &aligned)),
            "shuang_an_ke" => concealed == 2,
            "an_gang" => return Some(dark as u32),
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
                return Some(
                    p.iter()
                        .filter(|&&v| {
                            v.is_terminal() || matches!(v,W(w) if w!=c.round_wind && w!=c.seat_wind)
                        })
                        .count() as u32,
                )
            }
            "ming_gang" => return Some(light as u32),
            "que_yi_men" => suits() == 2,
            "wu_zi" => t.iter().all(|v| !v.is_honor()),
            "bian_hu" => self.wait == EdgeWait && (!self.mcr() || self.unique_wait()),
            "jia_hu" | "kan_zhang" => {
                self.wait == ClosedWait && (!self.mcr() || self.unique_wait())
            }
            "dan_diao_jiang" => self.wait == SingleWait && self.unique_wait(),
            "du_ting" => self.unique_wait(),
            "zi_mo" => self.draw(),
            "hua_pai" => return Some(h.flowers.len() as u32),
            "riichi" => self.declared(DeclarationKind::Riichi),
            "ippatsu" => false, // turn and call history are absent from ScoringContext
            "pinfu" => {
                self.closed && self.all_runs() && !self.value_pair() && self.wait == OpenWait
            }
            "iipeikou" => self.closed && r.iter().any(|&v| frequency(r, v) > 1),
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
            "chanta" => outer() && !r.is_empty() && t.iter().any(|v| v.is_honor()),
            "junchan" => outer() && !r.is_empty() && t.iter().all(|v| v.is_suited()),
            "dora" => return Some(self.dora(&c.dora_indicators)),
            "ura_dora" => {
                return Some(if self.declared(DeclarationKind::Riichi) {
                    self.dora(&c.ura_dora_indicators)
                } else {
                    0
                })
            }
            "aka_dora" => {
                return Some(
                    h.concealed
                        .iter()
                        .chain([&h.winning_tile])
                        .chain(h.melds.iter().flat_map(|m| &m.tiles))
                        .filter(|v| v.is_red())
                        .count() as u32,
                )
            }
            "held_north_bonus" => return Some(frequency(t, W(Wind::North))),
            "long_qi_dui" => self.seven() && roots() > 0,
            "jin_gou_diao" => self.locked == 4 && self.all_pungs(),
            "qing_dui" | "qing_peng" => pure() && self.all_pungs(),
            "hun_peng" => mixed() && self.all_pungs(),
            "qing_qi_dui" => pure() && self.seven() && roots() == 0,
            "qing_long_qi_dui" => pure() && self.seven() && roots() > 0,
            "jiang_dui" => all_258() && self.all_pungs(),
            "jiang_jiang_hu" => all_258(),
            "gen" => return Some(roots()),
            "qi_dui_gen" => return Some(if self.seven() { roots() } else { 0 }),
            "hai_di" => c.is_last_wall_tile || c.is_last_discard,
            "tian_hu" | "di_hu" => {
                self.fact(&Fact::OpeningHandWin) && (c.winner == c.dealer) == (name == "tian_hu")
            }
            "ren_hu" => false,
            "ka_wu_xing" => won.rank() == Some(5) && self.wait == ClosedWait,
            "shu_kan" => return Some((concealed + light) as u32),
            "hong_zhong_gang" | "fa_cai_gang" | "lai_zi_gang" | "pi_gang" => {
                return Some(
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
                        .count() as u32,
                )
            }
            "si_xi" => roots() > 0,
            "ban_ban_hu" => !t.iter().any(|v| matches!(v.rank(), Some(2 | 5 | 8))),
            "que_yi_se" => suits() < 3,
            "liu_liu_shun" => {
                TileCounts::from_tiles(t.iter().copied())
                    .iter()
                    .filter(|(_, n)| *n >= 3)
                    .count()
                    >= 2
            }
            "three_suits" => suits() == 3,
            "one_suit" => suits() == 1,
            "at_least_two_suits" => suits() >= 2,
            "yao_jiu" => has_yaojiu(t, &[]),
            "triplet_kong_or_honor_pair" => !p.is_empty() || pair.is_some_and(TileKind::is_honor),
            "triplet_kong_or_dragon_pair" => !p.is_empty() || matches!(pair, Some(D(_))),
            "has_sequence" => !r.is_empty(),
            "all_winds" => t.iter().all(|v| matches!(v, W(_))),
            "bao_tou" => {
                self.draw()
                    && pair == Some(won)
                    && self.d.wildcards_used > 0
                    && frequency(self.physical, won) == 1
            }
            "soft_flower" => {
                return Some(
                    (winds
                        + light
                        + 2 * dark
                        + usize::from(matches!(self.wait, ClosedWait | EdgeWait | SingleWait)))
                        as u32,
                )
            }
            "can_qiang_jin" => self.d.pair.is_some() && c.wildcards.contains(&won),
            "jin" => return Some(self.d.wildcards_used as u32),
            "jin_que" => {
                self.d.wildcards_used >= 2 && pair.is_some_and(|v| !self.physical.contains(&v))
            }
            "seat_flower" | "zheng_hua" | "fourth_flower" => {
                let number = if name == "fourth_flower" {
                    4
                } else {
                    c.seat_wind as u8 + 1
                };
                return Some(
                    h.flowers
                        .iter()
                        .filter(|&&v| flower_number(v) == Some(number))
                        .count() as u32,
                );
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
                return Some(
                    [Wind::East, Wind::North]
                        .iter()
                        .filter(|&&w| w != c.seat_wind && p.contains(&W(w)))
                        .count() as u32,
                )
            }
            "all_runs_dots_pair" => {
                self.all_runs() && pair.and_then(TileKind::suit) == Some(Suit::Tong)
            }
            _ => return None,
        };
        Some(u32::from(ok))
    }
}
