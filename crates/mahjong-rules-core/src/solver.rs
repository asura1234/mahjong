//! Structural hand analysis. The winning tile is separate except in matches_pattern.
use crate::expand_inventory;
use mahjong_types::*;
use std::collections::BTreeSet;
mod distance;
pub use distance::shanten;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SetGroup {
    Sequence(TileKind),
    Triplet(TileKind),
    Kong(TileKind),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WaitRole {
    SingleWait,
    EdgeWait,
    ClosedWait,
    PairWait,
    OpenWait,
    SelfDrawn,
    Other,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Decomposition {
    pub pattern: HandPattern,
    pub pair: Option<TileKind>,
    /// Declared groups first in meld order, then sorted concealed groups.
    pub sets: Vec<SetGroup>,
    pub wildcards_used: u8,
}
impl Decomposition {
    /// The represented faces of a standard hand, after joker substitution.
    pub(crate) fn represented(&self) -> Option<Vec<TileKind>> {
        if !matches!(self.pattern, HandPattern::SetsAndPair { .. }) {
            return None;
        }
        let mut out = vec![self.pair?; 2];
        for &g in &self.sets {
            match g {
                SetGroup::Sequence(t) => {
                    let (s, k) = (t.suit()?, t.rank()?);
                    out.extend((k..=k + 2).map(|rank| TileKind::suited(s, rank)));
                }
                SetGroup::Triplet(t) => out.extend([t; 3]),
                SetGroup::Kong(t) => out.extend([t; 4]),
            }
        }
        Some(out)
    }
}

pub fn is_valid_meld_chi(tiles: &[TileKind]) -> bool {
    let Ok(mut run) = <[TileKind; 3]>::try_from(tiles) else {
        return false;
    };
    run.sort();
    let TileKind::Suited {
        suit,
        rank: rank @ 1..=7,
        ..
    } = run[0]
    else {
        return false;
    };
    run[1].base_kind() == TileKind::suited(suit, rank + 1)
        && run[2].base_kind() == TileKind::suited(suit, rank + 2)
}
fn copies(tiles: &[TileKind], tile: TileKind) -> usize {
    tiles
        .iter()
        .filter(|t| t.base_kind() == tile.base_kind())
        .count()
}
pub fn can_pong(concealed: &[TileKind], offered: TileKind) -> bool {
    !offered.is_bonus() && copies(concealed, offered) >= 2
}
/// A kong on a discard requires three matching concealed tiles.
pub fn can_kong(concealed: &[TileKind], offered: TileKind) -> bool {
    !offered.is_bonus() && copies(concealed, offered) >= 3
}
pub fn is_closed_hand(melds: &[Meld]) -> bool {
    melds
        .iter()
        .all(|m| !ordinary(m) || m.kind == MeldKind::ConcealedKong)
}
pub(crate) fn ordinary(m: &Meld) -> bool {
    !matches!(m.kind, MeldKind::BonusExpose | MeldKind::SpecialSingleKong)
}
pub(crate) fn full(tiles: &[TileKind], melds: &[Meld]) -> Vec<TileKind> {
    tiles
        .iter()
        .chain(melds.iter().filter(|m| ordinary(m)).flat_map(|m| &m.tiles))
        .map(|t| t.base_kind())
        .collect()
}
pub fn hand_has_missing_suit(tiles: &[TileKind], melds: &[Meld], missing_suit: Suit) -> bool {
    tiles
        .iter()
        .chain(melds.iter().flat_map(|m| &m.tiles))
        .any(|t| t.suit() == Some(missing_suit))
}
fn flush(tiles: &[TileKind], melds: &[Meld], mixed: bool) -> bool {
    let mut suit = None;
    let mut honors = false;
    for t in tiles
        .iter()
        .chain(melds.iter().filter(|m| ordinary(m)).flat_map(|m| &m.tiles))
    {
        if t.is_honor() {
            honors = true
        } else if t.is_suited() && (suit.is_none() || suit == t.suit()) {
            suit = t.suit()
        } else {
            return false;
        }
    }
    suit.is_some() && honors == mixed
}
pub fn is_flush_clean(tiles: &[TileKind], melds: &[Meld]) -> bool {
    flush(tiles, melds, false)
}
pub fn is_flush_mixed(tiles: &[TileKind], melds: &[Meld]) -> bool {
    flush(tiles, melds, true)
}
pub fn count_roots(tiles: &[TileKind], melds: &[Meld]) -> u8 {
    TileCounts::from_tiles(full(tiles, melds))
        .iter()
        .filter(|(_, n)| *n == 4)
        .count() as u8
}
pub fn has_yaojiu(tiles: &[TileKind], melds: &[Meld]) -> bool {
    full(tiles, melds).iter().any(|t| t.is_terminal_or_honor())
}
pub(crate) fn roles(d: &Decomposition, tile: TileKind, locked: usize) -> Vec<WaitRole> {
    use WaitRole::*;
    let tile = tile.base_kind();
    let mut roles = vec![];
    for set in d.sets.iter().skip(locked) {
        match *set {
            SetGroup::Sequence(start) if start.suit() == tile.suit() && tile.is_suited() => {
                let s = start.rank().unwrap();
                match tile.rank().unwrap().checked_sub(s) {
                    Some(1) => roles.push(ClosedWait),
                    Some(2) if s == 1 => roles.push(EdgeWait),
                    Some(0) if s == 7 => roles.push(EdgeWait),
                    Some(0 | 2) => roles.push(OpenWait),
                    _ => {}
                }
            }
            SetGroup::Triplet(t) if t == tile => roles.push(PairWait),
            _ => {}
        }
    }
    if d.pair == Some(tile) || matches!(d.pattern, HandPattern::SevenPairs { .. }) {
        roles.push(SingleWait);
    }
    if roles.is_empty() {
        roles.push(Other)
    }
    roles.dedup();
    roles
}
pub fn detect_wait_role(d: &Decomposition, winning_tile: TileKind) -> WaitRole {
    roles(d, winning_tile, 0)[0]
}

fn index(t: TileKind) -> Option<usize> {
    match t {
        TileKind::Suited {
            suit,
            rank: rank @ 1..=9,
            ..
        } => Some(9 * suit as usize + rank as usize - 1),
        TileKind::Wind(w) => Some(27 + w as usize),
        TileKind::Dragon(d) => Some(31 + d as usize),
        _ => None,
    }
}
fn face(i: usize) -> TileKind {
    match i {
        0..27 => TileKind::suited(Suit::ALL[i / 9], (i % 9 + 1) as u8),
        27..31 => TileKind::Wind(Wind::ALL[i - 27]),
        _ => TileKind::Dragon(Dragon::ALL[i - 31]),
    }
}
type Counts = [u8; 34];
const ORPHANS: [usize; 13] = [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33];
const KNITTED: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wild {
    rule: WildcardConstraint,
    slot: Option<u8>,
}
impl Wild {
    fn permits(self, i: usize, pair: bool) -> bool {
        use WildcardConstraint::*;
        match self.rule {
            SetsOnly => !pair,
            AnyPlayable | ExcludeBonus => true,
            HonorOnly => match self.slot {
                Some(5) => i >= 31,
                Some(6) => (27..31).contains(&i),
                _ => i >= 27,
            },
            SuitedOnly => i < 27,
            RestrictedSuit(s) => i / 9 == s as usize,
        }
    }
}
#[derive(Clone)]
struct Bag {
    n: Counts,
    wild: Vec<Wild>,
}
fn wild_config(
    t: TileKind,
    configs: &[WildcardConfig],
    dynamic: &[TileKind],
) -> Option<(usize, Wild)> {
    configs
        .iter()
        .enumerate()
        .find(|(_, c)| {
            c.wildcards.iter().any(|w| w.base_kind() == t.base_kind())
                || (c.dynamic_indicator.is_some() && dynamic.contains(&t.base_kind()))
        })
        .map(|(i, c)| {
            (
                i,
                Wild {
                    rule: c.constraint,
                    slot: if let TileKind::Joker(JokerSlot::Specific(j)) = t {
                        Some(j)
                    } else {
                        None
                    },
                },
            )
        })
}
fn bag(tiles: &[TileKind], configs: &[WildcardConfig], dynamic: &[TileKind]) -> Option<Bag> {
    let mut bag = Bag {
        n: [0; 34],
        wild: vec![],
    };
    let mut used = vec![0; configs.len()];
    for &t in tiles {
        if let Some((i, w)) = wild_config(t, configs, dynamic) {
            used[i] += 1;
            if configs[i]
                .max_per_hand
                .is_some_and(|m| used[i] > m as usize)
            {
                return None;
            }
            bag.wild.push(w);
        } else if dynamic.contains(&t.base_kind()) {
            bag.wild.push(Wild {
                rule: WildcardConstraint::AnyPlayable,
                slot: None,
            });
        } else {
            let n = &mut bag.n[index(t)?];
            *n = n.checked_add(1)?;
        }
    }
    bag.wild.sort();
    Some(bag)
}
fn declared(melds: &[Meld]) -> Option<Vec<SetGroup>> {
    melds
        .iter()
        .filter(|m| ordinary(m))
        .map(|m| {
            let t = m.tiles.iter().min()?.base_kind();
            index(t)?;
            let n = copies(&m.tiles, t);
            match m.kind {
                MeldKind::Chi if is_valid_meld_chi(&m.tiles) => Some(SetGroup::Sequence(t)),
                MeldKind::Pong if n == 3 && m.tiles.len() == 3 => Some(SetGroup::Triplet(t)),
                MeldKind::OpenKong | MeldKind::AddedKong | MeldKind::ConcealedKong
                    if n == 4 && m.tiles.len() == 4 =>
                {
                    Some(SetGroup::Kong(t))
                }
                _ => None,
            }
        })
        .collect()
}

// Resolve a physical Fly in an already called set before searching the
// concealed part. The same two dots may belong to either adjacent run.
fn called_fly(m: &Meld) -> Vec<SetGroup> {
    let natural: Vec<_> = m
        .tiles
        .iter()
        .filter(|t| !t.is_joker())
        .map(|t| t.base_kind())
        .collect();
    if m.tiles.len() != 3 || natural.is_empty() {
        return vec![];
    }
    match m.kind {
        MeldKind::Pong if natural.iter().all(|t| *t == natural[0]) => {
            vec![SetGroup::Triplet(natural[0])]
        }
        MeldKind::Chi if natural.len() == 2 && natural[0] != natural[1] => (1..=7)
            .filter(|&start| {
                natural.iter().all(|t| {
                    t.suit() == Some(Suit::Tong)
                        && t.rank()
                            .is_some_and(|rank| (start..=start + 2).contains(&rank))
                })
            })
            .map(|start| SetGroup::Sequence(TileKind::suited(Suit::Tong, start)))
            .collect(),
        _ => vec![],
    }
}

fn with_fly_calls(
    r: &ResolvedRuleset,
    tiles: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    dynamic: &[TileKind],
    idx: usize,
) -> Vec<Decomposition> {
    let count = melds[idx].tiles.iter().filter(|v| v.is_joker()).count() as u8;
    let mut expanded = melds.to_owned();
    let mut out = vec![];
    for g in called_fly(&melds[idx]) {
        expanded[idx].tiles = match g {
            SetGroup::Triplet(t) => vec![t; 3],
            SetGroup::Sequence(t) => vec![
                t,
                t.next_in_cycle().unwrap(),
                t.next_in_cycle().unwrap().next_in_cycle().unwrap(),
            ],
            _ => continue,
        };
        for mut d in solve(r, tiles, &expanded, flowers, dynamic) {
            d.wildcards_used += count;
            if d.wildcards_used <= 4 {
                out.push(d)
            }
        }
    }
    out
}

// Enumerate both natural and substituted placements. Greedily spending a natural
// tile in a run can prevent a constrained joker from filling its only legal slot.
fn consume(b: &Bag, group: &[usize], pair: bool, anchor: Option<usize>, f: &mut dyn FnMut(&Bag)) {
    if group.is_empty() {
        if anchor.is_none() {
            f(b)
        }
        return;
    }
    let i = group[0];
    if b.n[i] > 0 {
        let mut next = b.clone();
        next.n[i] -= 1;
        consume(&next, &group[1..], pair, anchor.filter(|a| *a != i), f);
    }
    if anchor == Some(i)
        || (group.len() > 1 && i == group[1] && b.n[i] > 0 && b.wild.len() < group.len())
    {
        return;
    }
    for (j, w) in b.wild.iter().enumerate() {
        if j > 0 && b.wild[j - 1] == *w || !w.permits(i, pair) {
            continue;
        }
        let mut next = b.clone();
        next.wild.remove(j);
        consume(&next, &group[1..], pair, anchor, f);
    }
}

struct Search<'a> {
    pattern: &'a HandPattern,
    fixed: usize,
    fly: bool,
    output: BTreeSet<Decomposition>,
}
impl Search<'_> {
    fn walk(&mut self, b: &Bag, d: &mut Decomposition) {
        let HandPattern::SetsAndPair {
            sets,
            require_sequences,
            forbid_sequences,
            pair_ranks,
        } = self.pattern
        else {
            return;
        };
        let need = d.sets.len() < *sets as usize;
        if !need && d.pair.is_some() {
            let mut result = d.clone();
            result.sets[self.fixed..].sort();
            self.output.insert(result);
            return;
        }
        let anchor = b.n.iter().position(|&n| n != 0);
        for i in anchor.map_or(0..34, |i| i..i + 1) {
            let t = face(i);
            if d.pair.is_none()
                && pair_ranks
                    .as_ref()
                    .is_none_or(|r| t.rank().is_some_and(|v| r.contains(&v)))
            {
                consume(b, &[i, i], true, anchor, &mut |next| {
                    d.pair = Some(t);
                    self.walk(next, d);
                    d.pair = None;
                });
            }
            if !need {
                continue;
            }
            if !require_sequences && (!self.fly || b.n[i] > 0) {
                consume(b, &[i; 3], false, anchor, &mut |next| {
                    d.sets.push(SetGroup::Triplet(t));
                    self.walk(next, d);
                    d.sets.pop();
                });
            }
            if !forbid_sequences && i < 27 {
                let starts = if anchor.is_some() {
                    i.saturating_sub(2).max(i / 9 * 9)..=i.min(i / 9 * 9 + 6)
                } else {
                    i..=i.min(i / 9 * 9 + 6)
                };
                for s in starts {
                    consume(b, &[s, s + 1, s + 2], false, anchor, &mut |next| {
                        if self.fly && b.wild.len() - next.wild.len() > 1 {
                            return;
                        }
                        d.sets.push(SetGroup::Sequence(face(s)));
                        self.walk(next, d);
                        d.sets.pop();
                    });
                }
            }
        }
    }
}
fn fill(wild: &[Wild], needs: &mut Vec<usize>) -> bool {
    if needs.is_empty() {
        return true;
    }
    let Some((&w, rest)) = wild.split_first() else {
        return false;
    };
    for j in 0..needs.len() {
        if !w.permits(needs[j], true) {
            continue;
        }
        let i = needs.swap_remove(j);
        let ok = fill(rest, needs);
        needs.push(i);
        let end = needs.len() - 1;
        needs.swap(j, end);
        if ok {
            return true;
        }
    }
    false
}
fn pairs(b: &Bag, dup: bool) -> bool {
    if !dup && b.n.iter().any(|&n| n > 2) {
        return false;
    }
    // Match each odd tile once, then form the remaining pairs entirely from wildcards.
    fn pair_wild(b: &Bag, dup: bool) -> bool {
        if b.wild.is_empty() {
            return b.n.iter().all(|n| n % 2 == 0);
        }
        let w = b.wild[0];
        for i in 0..34 {
            if !w.permits(i, true) || b.n[i] >= if dup { 4 } else { 2 } {
                continue;
            }
            if b.n[i] % 2 == 0 && !b.wild[1..].iter().any(|v| v.permits(i, true)) {
                continue;
            }
            let mut next = b.clone();
            next.n[i] += 1;
            next.wild.remove(0);
            if pair_wild(&next, dup) {
                return true;
            }
        }
        false
    }
    let mut odds: Vec<_> = (0..34).filter(|&i| b.n[i] % 2 == 1).collect();
    match odds.len().cmp(&b.wild.len()) {
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => fill(&b.wild, &mut odds),
        _ => pair_wild(b, dup),
    }
}

pub(crate) fn standard(sets: u8) -> HandPattern {
    HandPattern::SetsAndPair {
        sets,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: None,
    }
}
struct Hand<'a> {
    tiles: &'a [TileKind],
    melds: &'a [Meld],
    flowers: &'a [TileKind],
    bag: Bag,
    locked: Vec<SetGroup>,
    fly: bool,
}
impl Hand<'_> {
    fn solutions(&self, p: &HandPattern) -> Vec<Decomposition> {
        use HandPattern::*;
        let b = &self.bag;
        let n = self.tiles.len();
        let mut d = Decomposition {
            pattern: p.clone(),
            pair: None,
            sets: self.locked.clone(),
            wildcards_used: b.wild.len() as u8,
        };
        let closed = self.locked.is_empty();
        let ok = match p {
            SetsAndPair {
                sets,
                require_sequences,
                forbid_sequences,
                ..
            } => {
                if n + self.locked.len() * 3 != *sets as usize * 3 + 2
                    || self.locked.iter().any(|g| {
                        if matches!(g, SetGroup::Sequence(_)) {
                            *forbid_sequences
                        } else {
                            *require_sequences
                        }
                    })
                {
                    return vec![];
                }
                let mut search = Search {
                    pattern: p,
                    fixed: self.locked.len(),
                    fly: self.fly,
                    output: BTreeSet::new(),
                };
                search.walk(b, &mut d);
                return search.output.into_iter().collect();
            }
            SevenPairs { allow_duplicates } => closed && n == 14 && pairs(b, *allow_duplicates),
            ThirteenOrphans if closed && n == 14 => {
                return ORPHANS
                    .iter()
                    .filter_map(|&pair| {
                        let mut holes = vec![];
                        for i in ORPHANS {
                            let count = 1 + u8::from(pair == i);
                            if b.n[i] > count {
                                return None;
                            }
                            for _ in b.n[i]..count {
                                holes.push(i)
                            }
                        }
                        if holes.len() == b.wild.len() && fill(&b.wild, &mut holes) {
                            Some(Decomposition {
                                pair: Some(face(pair)),
                                ..d.clone()
                            })
                        } else {
                            None
                        }
                    })
                    .collect()
            }
            ThirteenOrphans => false,
            FlowerHand { min_flowers } => self.flowers.len() >= *min_flowers as usize,
            AllHonors => {
                n > 0
                    && b.n[..27].iter().all(|&x| x == 0)
                    && b.wild.iter().all(|w| (27..34).any(|i| w.permits(i, false)))
                    && self
                        .melds
                        .iter()
                        .filter(|m| ordinary(m))
                        .flat_map(|m| &m.tiles)
                        .all(|t| t.is_honor())
            }
            AnyOf(ps) => return ps.iter().flat_map(|p| self.solutions(p)).collect(),
            AllOf(ps) => {
                let mut candidates = vec![d];
                for sub in ps {
                    let ds = self.solutions(sub);
                    if ds.is_empty() {
                        return vec![];
                    }
                    if ds
                        .iter()
                        .any(|d| d.pair.is_some() || matches!(d.pattern, SevenPairs { .. }))
                    {
                        if candidates[0].pair.is_none()
                            && !matches!(candidates[0].pattern, SevenPairs { .. })
                        {
                            candidates = ds
                        } else {
                            candidates
                                .retain(|d| ds.iter().any(|o| d.pair == o.pair && d.sets == o.sets))
                        }
                        if candidates.is_empty() {
                            return vec![];
                        }
                    }
                }
                return candidates;
            }
            Not(inner) => self.solutions(inner).is_empty(),
            Custom(id) => match id.as_str() {
                "san_jin_dao" => b.wild.len() >= 3,
                "si_hong_zhong" => copies(self.tiles, TileKind::Dragon(Dragon::Red)) == 4,
                "shi_san_lan" => closed && n == 14 && separated(&b.n),
                "zi_shun" if n + self.locked.len() * 3 == 14 => return self.honor_runs(p),
                "qi_dui" | "long_qi_dui" | "qing_qi_dui" | "qing_long_qi_dui" => {
                    closed
                        && n == 14
                        && pairs(b, true)
                        && (!id.as_str().contains("long") || b.n.contains(&4))
                        && (!id.as_str().starts_with("qing")
                            || is_flush_clean(self.tiles, self.melds))
                }
                "shi_san_yao" | "kokushi" => !self.solutions(&ThirteenOrphans).is_empty(),
                "qing_yi_se" | "hun_yi_se" if !b.wild.is_empty() && n % 3 == 2 => {
                    return self
                        .solutions(&standard(((n - 2) / 3 + self.locked.len()) as u8))
                        .into_iter()
                        .filter(|d| {
                            d.represented()
                                .is_some_and(|v| flush(&v, &[], id.as_str() == "hun_yi_se"))
                        })
                        .collect()
                }
                "qing_yi_se" => is_flush_clean(self.tiles, self.melds),
                "hun_yi_se" => is_flush_mixed(self.tiles, self.melds),
                "jiang_jiang_hu" => full(self.tiles, self.melds)
                    .iter()
                    .all(|t| matches!(t.rank(), Some(2 | 5 | 8))),
                "yao_jiu" => has_yaojiu(self.tiles, self.melds),
                "gen" => b.n.contains(&4),
                "peng_peng_hu" | "dui_dui_hu" | "toitoi" | "qing_dui" | "jin_gou_diao" => {
                    let mut s = standard(4);
                    if let SetsAndPair {
                        forbid_sequences, ..
                    } = &mut s
                    {
                        *forbid_sequences = true
                    }
                    return self
                        .solutions(&s)
                        .into_iter()
                        .filter(|_| match id.as_str() {
                            "qing_dui" => is_flush_clean(self.tiles, self.melds),
                            "jin_gou_diao" => self.locked.len() == 4,
                            _ => true,
                        })
                        .collect();
                }
                name @ ("qi_xing_bu_kao"
                | "quan_bu_kao"
                | "zu_he_long"
                | "greater_honors_and_knitted_tiles"
                | "lesser_honors_and_knitted_tiles"
                | "knitted_straight") => return self.knitted(name, &d),
                _ => false,
            },
        };
        if ok {
            vec![d]
        } else {
            vec![]
        }
    }
    fn honor_runs(&self, p: &HandPattern) -> Vec<Decomposition> {
        if self.tiles.len() < 5 || self.tiles.len() + self.locked.len() * 3 > 14 {
            return vec![];
        }
        let mut out = vec![];
        for group in [
            [27, 28, 29],
            [27, 28, 30],
            [27, 29, 30],
            [28, 29, 30],
            [31, 32, 33],
        ] {
            if group.iter().any(|&i| self.bag.n[i] == 0) {
                continue;
            }
            let mut bag = self.bag.clone();
            for i in group {
                bag.n[i] -= 1
            }
            let h = Hand {
                bag,
                tiles: &self.tiles[3..],
                locked: self.locked.clone(),
                ..*self
            };
            for mut d in h
                .solutions(&standard(((h.tiles.len() - 2) / 3 + h.locked.len()) as u8))
                .into_iter()
                .chain(h.honor_runs(p))
            {
                d.sets.push(SetGroup::Sequence(face(group[0])));
                d.pattern = p.clone();
                out.push(d)
            }
        }
        out
    }
    fn knitted(&self, name: &str, d: &Decomposition) -> Vec<Decomposition> {
        if self.tiles.len() + 3 * self.locked.len() != 14 {
            return vec![];
        }
        let mut out = vec![];
        for perm in KNITTED {
            let ranks: Vec<_> = (0..27).filter(|i| i % 3 == perm[i / 9]).collect();
            let honors = self.bag.n[27..].iter().filter(|&&v| v > 0).count();
            match name {
                "greater_honors_and_knitted_tiles"
                | "lesser_honors_and_knitted_tiles"
                | "qi_xing_bu_kao"
                | "quan_bu_kao" => {
                    if self.locked.is_empty()
                        && honors + ranks.iter().filter(|&&i| self.bag.n[i] > 0).count() == 14
                        && (honors == 7)
                            == matches!(name, "greater_honors_and_knitted_tiles" | "qi_xing_bu_kao")
                    {
                        return vec![d.clone()];
                    }
                }
                "knitted_straight" | "zu_he_long" if ranks.iter().all(|&i| self.bag.n[i] > 0) => {
                    let mut bag = self.bag.clone();
                    for i in ranks {
                        bag.n[i] -= 1
                    }
                    let h = Hand {
                        bag,
                        tiles: &self.tiles[9..],
                        locked: self.locked.clone(),
                        ..*self
                    };
                    for mut dec in h.solutions(&standard(1)) {
                        dec.pattern = d.pattern.clone();
                        out.push(dec)
                    }
                }
                _ => {}
            }
        }
        out
    }
}
fn separated(n: &Counts) -> bool {
    (0..34).all(|i| {
        n[i] <= 1
            && (i >= 27 || n[i] == 0 || (i + 1..(i + 3).min(i / 9 * 9 + 9)).all(|j| n[j] == 0))
    })
}

pub(crate) fn solve(
    r: &ResolvedRuleset,
    tiles: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    dynamic: &[TileKind],
) -> Vec<Decomposition> {
    if r.setup.tile_inventory == TileInventorySpec::Malaysian3p84 {
        if let Some(idx) = melds
            .iter()
            .position(|m| ordinary(m) && m.tiles.contains(&TileKind::Joker(JokerSlot::General)))
        {
            return with_fly_calls(r, tiles, melds, flowers, dynamic, idx);
        }
    }
    let flower_only = tiles.last().is_some_and(|t| t.is_flower());
    let tiles = if flower_only {
        &tiles[..tiles.len() - 1]
    } else {
        tiles
    };
    let Some(bag) = bag(tiles, &r.setup.wildcards, dynamic) else {
        return vec![];
    };
    let Some(locked) = declared(melds) else {
        return vec![];
    };
    let mut playable = [true; 34];
    if !bag.wild.is_empty() {
        playable.fill(false);
        for (_, t) in expand_inventory(&r.setup.tile_inventory) {
            if let Some(i) = index(t) {
                playable[i] = !r
                    .setup
                    .bonuses
                    .iter()
                    .any(|b| b.auto_replace && b.bonus_tiles.contains(&t));
            }
        }
    }
    let h = Hand {
        tiles,
        melds,
        flowers,
        bag,
        locked,
        fly: r.setup.tile_inventory == TileInventorySpec::Malaysian3p84,
    };
    r.winning
        .accepted_shapes
        .iter()
        .filter(|p| !flower_only || matches!(p, HandPattern::FlowerHand { .. }))
        .flat_map(|p| h.solutions(p))
        .filter(|d| {
            d.wildcards_used == 0
                || d.represented()
                    .is_none_or(|v| v.iter().all(|&t| index(t).is_some_and(|i| playable[i])))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub fn find_decompositions(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    winning_tile: TileKind,
    melds: &[Meld],
    flowers: &[TileKind],
) -> Vec<Decomposition> {
    let mut tiles = concealed.to_vec();
    tiles.push(winning_tile);
    solve(ruleset, &tiles, melds, flowers, &[])
}
/// Match a complete hand, including its winning tile. Listed wildcards can stand for any playable face.
pub fn matches_pattern(
    pattern: &HandPattern,
    concealed: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    wildcards: &[TileKind],
) -> bool {
    let (Some(bag), Some(locked)) = (bag(concealed, &[], wildcards), declared(melds)) else {
        return false;
    };
    !Hand {
        tiles: concealed,
        melds,
        flowers,
        bag,
        locked,
        fly: false,
    }
    .solutions(pattern)
    .is_empty()
}
/// Remaining physical faces that complete a shape. A supplied availability map
/// describes copies still drawable, independently of the player's own tiles.
pub fn winning_tiles(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    missing_suit: Option<Suit>,
    available_counts: Option<&TileCounts>,
) -> Vec<TileKind> {
    if missing_suit.is_some_and(|s| hand_has_missing_suit(concealed, melds, s)) {
        return vec![];
    }
    let held = TileCounts::from_tiles(
        concealed
            .iter()
            .chain(melds.iter().flat_map(|m| &m.tiles))
            .copied(),
    );
    let stock = TileCounts::from_tiles(
        expand_inventory(&ruleset.setup.tile_inventory)
            .into_iter()
            .map(|(_, t)| t),
    );
    stock
        .iter()
        .filter_map(|(t, n)| {
            if held.get(t) >= n
                || t.is_bonus()
                || (missing_suit.is_some() && t.suit() == missing_suit)
                || available_counts.is_some_and(|a| a.get(t) == 0)
                || ruleset
                    .setup
                    .bonuses
                    .iter()
                    .any(|b| b.auto_replace && b.bonus_tiles.contains(&t))
            {
                return None;
            }
            find_decompositions(ruleset, concealed, t, melds, flowers)
                .iter()
                .any(|d| {
                    !matches!(d.pattern, HandPattern::FlowerHand { .. })
                        && !missing_suit.is_some_and(|s| {
                            d.wildcards_used > 0
                                && d.represented()
                                    .is_some_and(|v| hand_has_missing_suit(&v, &[], s))
                        })
                })
                .then_some(t)
        })
        .collect()
}
