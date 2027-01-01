//! Structural hand analysis. The winning tile is separate except in matches_pattern.
use crate::expand_inventory;
use mahjong_types::{
    DeclarationKind, Dragon, HandPattern, JokerSlot, Meld, MeldKind, ResolvedRuleset, Suit,
    TileCounts, TileInventorySpec, TileKind, WildcardConfig, WildcardConstraint, WinInput,
    WinSource, Wind,
};
use std::collections::BTreeSet;
mod distance;
pub use distance::{shanten, shanten_with_wildcards};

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
    /// Declared groups cannot contain the winning tile.
    pub locked: usize,
    /// Exact faces for shapes not completely described by standard sets and a pair.
    pub represented_tiles: Option<Vec<TileKind>>,
}
impl Decomposition {
    /// The represented faces after substitution, including locked groups.
    pub(crate) fn represented(&self) -> Option<Vec<TileKind>> {
        if let Some(faces) = &self.represented_tiles {
            return Some(faces.clone());
        }
        if self.pattern == HandPattern::ThirteenOrphans {
            return Some(ORPHANS.into_iter().map(face).chain(self.pair).collect());
        }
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
        .count()
        .to_le_bytes()[0]
}
pub fn has_yaojiu(tiles: &[TileKind], melds: &[Meld]) -> bool {
    full(tiles, melds).iter().any(|t| t.is_terminal_or_honor())
}
pub(crate) fn roles(d: &Decomposition, tile: TileKind, locked: usize) -> Vec<WaitRole> {
    use WaitRole::{ClosedWait, EdgeWait, OpenWait, Other, PairWait, SingleWait};
    let tile = tile.base_kind();
    let mut roles = vec![];
    for set in d.sets.iter().skip(locked) {
        match *set {
            SetGroup::Sequence(TileKind::Suited { suit, rank: s, .. })
                if tile.suit() == Some(suit) =>
            {
                match tile.rank().and_then(|rank| rank.checked_sub(s)) {
                    Some(1) => roles.push(ClosedWait),
                    Some(2) if s == 1 => roles.push(EdgeWait),
                    Some(0) if s == 7 => roles.push(EdgeWait),
                    Some(0 | 2) => roles.push(OpenWait),
                    _ => {}
                }
            }
            SetGroup::Triplet(t) if t == tile => roles.push(PairWait),
            SetGroup::Sequence(_) | SetGroup::Triplet(_) | SetGroup::Kong(_) => {}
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
    roles(d, winning_tile, d.locked)[0]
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
        TileKind::Suited { .. }
        | TileKind::Flower(_)
        | TileKind::Animal(_)
        | TileKind::Joker(_) => None,
    }
}
fn face(i: usize) -> TileKind {
    match i {
        0..27 => TileKind::suited(Suit::ALL[i / 9], u8::try_from(i % 9 + 1).unwrap_or(1)),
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
        use WildcardConstraint::{
            AnyPlayable, ExcludeBonus, HonorOnly, RestrictedSuit, SetsOnly, SuitedOnly,
        };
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
impl Bag {
    fn wildcard_count(&self) -> u8 {
        self.wild.len().to_le_bytes()[0]
    }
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
fn declared(melds: &[Meld], fly: bool) -> Option<Vec<SetGroup>> {
    melds
        .iter()
        .filter(|m| ordinary(m))
        .map(|m| {
            if fly && m.tiles.contains(&TileKind::Joker(JokerSlot::General)) {
                // For distance, alternate Fly runs have the same suit and set
                // credit. Full solving expands each interpretation separately.
                return called_fly(m).into_iter().next();
            }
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
                MeldKind::Chi
                | MeldKind::Pong
                | MeldKind::OpenKong
                | MeldKind::ConcealedKong
                | MeldKind::AddedKong
                | MeldKind::SpecialSingleKong
                | MeldKind::BonusExpose => None,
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
        MeldKind::Chi
        | MeldKind::Pong
        | MeldKind::OpenKong
        | MeldKind::ConcealedKong
        | MeldKind::AddedKong
        | MeldKind::SpecialSingleKong
        | MeldKind::BonusExpose => vec![],
    }
}

fn fly_calls(melds: &[Meld]) -> Option<impl Iterator<Item = (Vec<Meld>, u8)> + '_> {
    let idx = melds
        .iter()
        .position(|m| ordinary(m) && m.tiles.contains(&TileKind::Joker(JokerSlot::General)))?;
    let count = melds[idx].tiles.iter().filter(|v| v.is_joker()).count();
    Some(called_fly(&melds[idx]).into_iter().filter_map(move |g| {
        // Only three-tile calls with at least one natural reach this point.
        let jokers = u8::try_from(count).ok()?;
        let mut expanded = melds.to_owned();
        expanded[idx].tiles = match g {
            SetGroup::Triplet(t) => vec![t; 3],
            SetGroup::Sequence(t) => {
                let next = t.next_in_cycle()?;
                vec![t, next, next.next_in_cycle()?]
            }
            SetGroup::Kong(_) => return None,
        };
        Some((expanded, jokers))
    }))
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
// Each odd count forces one substitution. The remaining wildcards form
// pairs, enumerated in face order to avoid permutations of identical pairs.
fn pair_faces(b: &Bag, dup: bool) -> Vec<Vec<TileKind>> {
    let limit = if dup { 4 } else { 2 };
    let mut counts = b.n;
    let mut needs = vec![];
    for (i, n) in counts.iter_mut().enumerate() {
        if *n > limit {
            return vec![];
        }
        if *n % 2 != 0 {
            *n += 1;
            needs.push(i);
        }
    }
    fn complete(
        wild: &[Wild],
        needs: &mut Vec<usize>,
        counts: &mut Counts,
        limit: u8,
        start: usize,
        out: &mut Vec<Vec<TileKind>>,
    ) {
        if needs.len() >= wild.len() {
            if needs.len() == wild.len() && fill(wild, needs) {
                out.push(
                    counts
                        .iter()
                        .enumerate()
                        .flat_map(|(i, &n)| std::iter::repeat_n(face(i), n as usize))
                        .collect(),
                );
            }
            return;
        }
        for i in start..34 {
            if counts[i] < limit {
                counts[i] += 2;
                needs.extend([i, i]);
                complete(wild, needs, counts, limit, i, out);
                needs.truncate(needs.len() - 2);
                counts[i] -= 2;
            }
        }
    }
    let mut out = vec![];
    complete(&b.wild, &mut needs, &mut counts, limit, 0, &mut out);
    out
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
        use HandPattern::{
            AllHonors, AllOf, AnyOf, Custom, FlowerHand, Not, SetsAndPair, SevenPairs,
            ThirteenOrphans,
        };
        let b = &self.bag;
        let n = self.tiles.len();
        let mut d = Decomposition {
            pattern: p.clone(),
            pair: None,
            sets: self.locked.clone(),
            wildcards_used: b.wildcard_count(),
            locked: self.locked.len(),
            represented_tiles: None,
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
            SevenPairs { allow_duplicates } if closed && n == 14 => {
                return pair_faces(b, *allow_duplicates)
                    .into_iter()
                    .map(|v| Decomposition {
                        represented_tiles: Some(v),
                        ..d.clone()
                    })
                    .collect()
            }
            SevenPairs { .. } => false,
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
            AnyOf(ps) => return ps.iter().flat_map(|part| self.solutions(part)).collect(),
            AllOf(ps) => return self.conjunction(ps, d),
            Not(inner) => self.solutions(inner).is_empty(),
            Custom(id) => return self.custom_solutions(id.as_str(), p, d),
        };
        if ok {
            vec![d]
        } else {
            vec![]
        }
    }

    fn custom_solutions(
        &self,
        name: &str,
        pattern: &HandPattern,
        d: Decomposition,
    ) -> Vec<Decomposition> {
        use HandPattern::{SetsAndPair, SevenPairs, ThirteenOrphans};
        let b = &self.bag;
        let n = self.tiles.len();
        let closed = self.locked.is_empty();
        let ok = match name {
            "san_jin_dao" => b.wild.len() >= 3,
            "si_hong_zhong" => copies(self.tiles, TileKind::Dragon(Dragon::Red)) == 4,
            "shi_san_lan" => {
                let mut counts = b.n;
                closed && n == 14 && separated(&counts) && place_separated(&mut counts, &b.wild)
            }
            "zi_shun" if n + self.locked.len() * 3 == 14 => return self.honor_runs(pattern),
            "qi_dui" | "long_qi_dui" | "qing_qi_dui" | "qing_long_qi_dui" => {
                return self
                    .solutions(&SevenPairs {
                        allow_duplicates: true,
                    })
                    .into_iter()
                    .filter(|solution| {
                        solution.represented_tiles.as_ref().is_some_and(|v| {
                            (!name.contains("long") || count_roots(v, &[]) > 0)
                                && (!name.starts_with("qing") || is_flush_clean(v, &[]))
                        })
                    })
                    .collect()
            }
            "shi_san_yao" | "kokushi" => !self.solutions(&ThirteenOrphans).is_empty(),
            "qing_yi_se" | "hun_yi_se" => {
                let mixed = name == "hun_yi_se";
                let mut fixed = full(&[], self.melds);
                fixed.extend((0..34).filter(|&i| b.n[i] > 0).map(face));
                if b.wild.is_empty() {
                    return if flush(&fixed, &[], mixed) {
                        vec![d]
                    } else {
                        vec![]
                    };
                }
                Suit::ALL.into_iter().any(|s| {
                    let suit = |i: usize| i / 9 == s as usize;
                    let mut has_suit = fixed.iter().any(|t| t.suit() == Some(s));
                    let mut honors = fixed.iter().any(|t| t.is_honor());
                    if fixed.iter().any(|t| t.is_suited() && t.suit() != Some(s))
                        || (honors && !mixed)
                    {
                        return false;
                    }
                    // Track whether each category can still be supplied by distinct wilds.
                    let mut flexible = 0;
                    for &w in &b.wild {
                        match (
                            (0..27).any(|i| suit(i) && w.permits(i, false)),
                            mixed && (27..34).any(|i| w.permits(i, false)),
                        ) {
                            (false, false) => return false,
                            (true, true) => flexible += 1,
                            (true, false) => has_suit = true,
                            (false, true) => honors = true,
                        }
                    }
                    flexible >= i32::from(!has_suit) + i32::from(mixed && !honors)
                })
            }
            "jiang_jiang_hu" => {
                let jiang = |t: TileKind| matches!(t.rank(), Some(2 | 5 | 8));
                (0..34).all(|i| b.n[i] == 0 || jiang(face(i)))
                    && full(&[], self.melds).into_iter().all(jiang)
                    && b.wild
                        .iter()
                        .all(|w| (0..27).any(|i| jiang(face(i)) && w.permits(i, false)))
            }
            "yao_jiu" => has_yaojiu(self.tiles, self.melds),
            "gen" => count_roots(self.tiles, self.melds) > 0,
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
                    .filter(|solution| match name {
                        "qing_dui" => solution
                            .represented()
                            .is_some_and(|v| is_flush_clean(&v, &[])),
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
        };
        if ok {
            vec![d]
        } else {
            vec![]
        }
    }
    // A conjunction needs one source of groups. An alternative can supply
    // those groups only if every branch requires them. In particular, don't
    // bind a nested property conjunction's jokers before choosing the groups.
    fn structural_candidates(&self, pattern: &HandPattern) -> Option<Vec<Decomposition>> {
        use HandPattern::{
            AllHonors, AllOf, AnyOf, Custom, FlowerHand, Not, SetsAndPair, SevenPairs,
            ThirteenOrphans,
        };
        match pattern {
            AllOf(ps) => ps.iter().find_map(|p| self.structural_candidates(p)),
            AnyOf(ps) => {
                let mut candidates = vec![];
                for p in ps {
                    candidates.extend(self.structural_candidates(p)?);
                }
                Some(candidates)
            }
            Not(_) => None,
            // These tests inspect physical tiles until substitution. A
            // joker can still supply the only terminal or fourth copy.
            Custom(id) if !self.bag.wild.is_empty() && matches!(id.as_str(), "yao_jiu" | "gen") => {
                None
            }
            SetsAndPair { .. }
            | SevenPairs { .. }
            | ThirteenOrphans
            | AllHonors
            | FlowerHand { .. }
            | Custom(_) => {
                let ds = self.solutions(pattern);
                ds.iter().all(|d| d.represented().is_some()).then_some(ds)
            }
        }
    }

    fn may_yield_structure(&self, pattern: &HandPattern) -> bool {
        match pattern {
            HandPattern::AnyOf(ps) | HandPattern::AllOf(ps) => {
                ps.iter().any(|p| self.may_yield_structure(p))
            }
            // structural_candidates defers negations and wildcard properties.
            HandPattern::SetsAndPair { .. }
            | HandPattern::SevenPairs { .. }
            | HandPattern::ThirteenOrphans
            | HandPattern::AllHonors
            | HandPattern::FlowerHand { .. }
            | HandPattern::Not(_)
            | HandPattern::Custom(_) => self
                .structural_candidates(pattern)
                .is_some_and(|ds| !ds.is_empty()),
        }
    }

    fn flatten<'a>(p: &'a HandPattern, flat: &mut Vec<&'a HandPattern>) {
        if let HandPattern::AllOf(ps) = p {
            for part in ps {
                Self::flatten(part, flat);
            }
        } else {
            flat.push(p);
        }
    }

    fn conjunction(&self, ps: &[HandPattern], d: Decomposition) -> Vec<Decomposition> {
        let mut flat = Vec::with_capacity(ps.len());
        for p in ps {
            Self::flatten(p, &mut flat);
        }
        self.flat_conjunction(&flat, d)
    }

    // Evaluate every clause on the same represented faces, keeping locked
    // melds separate from the concealed tiles.
    fn flat_conjunction(&self, flat: &[&HandPattern], d: Decomposition) -> Vec<Decomposition> {
        let Some(mut candidates) = flat.iter().find_map(|p| self.structural_candidates(p)) else {
            // A mixed alternative can contribute groups or just a property.
            // Split it only when no other requirement supplies the groups.
            for (idx, &p) in flat.iter().enumerate() {
                let HandPattern::AnyOf(alts) = p else {
                    continue;
                };
                if !self.may_yield_structure(p) {
                    continue;
                }
                let mut results = BTreeSet::new();
                for alt in alts {
                    let mut branch = flat[..idx].to_vec();
                    Self::flatten(alt, &mut branch);
                    branch.extend_from_slice(&flat[idx + 1..]);
                    results.extend(self.flat_conjunction(&branch, d.clone()));
                }
                return results.into_iter().collect();
            }
            if self.bag.wild.is_empty() {
                return if flat.iter().all(|p| !self.solutions(p).is_empty()) {
                    vec![d]
                } else {
                    vec![]
                };
            }
            // Property-only conjunctions have no group search to bind their wilds.
            return self.bind_properties(flat, &self.bag, d);
        };
        candidates.retain(|candidate| {
            let Some(mut tiles) = candidate.represented() else {
                return false;
            };
            for t in self
                .melds
                .iter()
                .filter(|m| ordinary(m))
                .flat_map(|m| &m.tiles)
            {
                let Some(i) = tiles.iter().position(|v| *v == t.base_kind()) else {
                    return false;
                };
                tiles.swap_remove(i);
            }
            #[expect(
                clippy::expect_used,
                reason = "Preserve the fail-fast invariant when rebuilding represented faces overflows u8 capacity so Not(AllOf(..)) cannot turn overflow into a false positive."
            )]
            let bag = bag(&tiles, &[], &[]).expect("represented faces");
            let h = Hand {
                tiles: &tiles,
                bag,
                locked: self.locked.clone(),
                ..*self
            };
            flat.iter().all(|p| {
                h.solutions(p).iter().any(|other| {
                    other.represented().is_none()
                        || (other.pair == candidate.pair
                            && other.sets == candidate.sets
                            && matches!(other.pattern, HandPattern::SevenPairs { .. })
                                == matches!(candidate.pattern, HandPattern::SevenPairs { .. }))
                })
            })
        });
        candidates
    }

    fn bind_properties(
        &self,
        ps: &[&HandPattern],
        b: &Bag,
        mut d: Decomposition,
    ) -> Vec<Decomposition> {
        if let Some((&w, rest)) = b.wild.split_first() {
            let mut next = Bag {
                n: b.n,
                wild: rest.to_vec(),
            };
            for i in 0..34 {
                if !w.permits(i, false) {
                    continue;
                }
                next.n[i] += 1;
                let ds = self.bind_properties(ps, &next, d.clone());
                next.n[i] -= 1;
                if !ds.is_empty() {
                    return ds;
                }
            }
            return vec![];
        }
        let tiles: Vec<_> =
            b.n.iter()
                .enumerate()
                .flat_map(|(i, &n)| std::iter::repeat_n(face(i), n as usize))
                .collect();
        let h = Hand {
            tiles: &tiles,
            bag: b.clone(),
            locked: self.locked.clone(),
            ..*self
        };
        if ps.iter().all(|p| !h.solutions(p).is_empty()) {
            d.represented_tiles = Some(full(&tiles, self.melds));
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
        for group in HONOR_RUNS {
            consume(&self.bag, &group, false, None, &mut |rest| {
                let h = Hand {
                    bag: rest.clone(),
                    tiles: &self.tiles[3..],
                    locked: self.locked.clone(),
                    ..*self
                };
                let Ok(sets) = u8::try_from((h.tiles.len() - 2) / 3 + h.locked.len()) else {
                    return;
                };
                for mut d in h
                    .solutions(&standard(sets))
                    .into_iter()
                    .chain(h.honor_runs(p))
                {
                    let Some(mut faces) = d.represented() else {
                        continue;
                    };
                    faces.extend(group.map(face));
                    d.represented_tiles = Some(faces);
                    d.wildcards_used = self.bag.wildcard_count();
                    d.sets.push(SetGroup::Sequence(face(group[0])));
                    d.pattern = p.clone();
                    out.push(d)
                }
            });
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
const HONOR_RUNS: [[usize; 3]; 5] = [
    [27, 28, 29],
    [27, 28, 30],
    [27, 29, 30],
    [28, 29, 30],
    [31, 32, 33],
];

fn place_separated(n: &mut Counts, wild: &[Wild]) -> bool {
    let Some((&w, rest)) = wild.split_first() else {
        return true;
    };
    (0..34).any(|i| {
        if n[i] != 0 || !w.permits(i, false) {
            return false;
        }
        n[i] = 1;
        let ok = separated(n) && place_separated(n, rest);
        n[i] = 0;
        ok
    })
}

fn separated(n: &Counts) -> bool {
    (0..34).all(|i| {
        n[i] <= 1
            && (i >= 27 || n[i] == 0 || (i + 1..(i + 3).min(i / 9 * 9 + 9)).all(|j| n[j] == 0))
    })
}

// Only the offered physical copy loses substitution power. A dedicated
// joker has no printed playable face outside Vietnam.
fn winning_bag(
    r: &ResolvedRuleset,
    tiles: &[TileKind],
    dynamic: &[TileKind],
    offered: bool,
) -> Option<Bag> {
    if !offered || r.setup.tile_inventory == TileInventorySpec::Vietnamese160 {
        return bag(tiles, &r.setup.wildcards, dynamic);
    }
    let (&tile, concealed) = tiles.split_last()?;
    let mut b = bag(concealed, &r.setup.wildcards, dynamic)?;
    let n = &mut b.n[index(tile)?];
    *n = n.checked_add(1)?;
    Some(b)
}

/// Match an action guard using the table's joker domains. If an offered
/// tile is included it must be the last tile in `tiles`.
pub fn matches_action_pattern(
    r: &ResolvedRuleset,
    pattern: &HandPattern,
    tiles: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    dynamic: &[TileKind],
    offered: bool,
) -> bool {
    let fly = r.setup.tile_inventory == TileInventorySpec::Malaysian3p84;
    if fly {
        if let Some(mut calls) = fly_calls(melds) {
            return calls.any(|(expanded, _)| {
                matches_action_pattern(r, pattern, tiles, &expanded, flowers, dynamic, offered)
            });
        }
    }
    let (Some(bag), Some(locked)) = (
        winning_bag(r, tiles, dynamic, offered),
        declared(melds, false),
    ) else {
        return false;
    };
    !Hand {
        tiles,
        melds,
        flowers,
        bag,
        locked,
        fly,
    }
    .solutions(pattern)
    .is_empty()
}

// A composite shape can return a child decomposition. Keep the accepting
// shape for scoring so its guards run on the actual winning interpretation.
pub(crate) fn solve<'r>(
    r: &'r ResolvedRuleset,
    tiles: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    dynamic: &[TileKind],
    source: Option<&WinSource>,
) -> Vec<(Decomposition, Option<&'r HandPattern>)> {
    if r.setup.tile_inventory == TileInventorySpec::Malaysian3p84 {
        if let Some(calls) = fly_calls(melds) {
            let mut out = vec![];
            for (expanded, count) in calls {
                for (mut d, shape) in solve(r, tiles, &expanded, flowers, dynamic, source) {
                    d.wildcards_used += count;
                    if d.wildcards_used <= 4 {
                        out.push((d, shape));
                    }
                }
            }
            return out;
        }
    }
    let flower_only = tiles.last().is_some_and(|t| t.is_flower());
    let tiles = if flower_only {
        &tiles[..tiles.len() - 1]
    } else {
        tiles
    };
    let offered = !flower_only
        && matches!(
            source,
            Some(WinSource::Discard { .. } | WinSource::RobKong { .. })
        );
    let Some(bag) = winning_bag(r, tiles, dynamic, offered) else {
        return vec![];
    };
    let Some(locked) = declared(melds, false) else {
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
        .flat_map(|p| {
            h.solutions(p)
                .into_iter()
                .map(move |d| (d, source.map(|_| p)))
        })
        .filter(|(d, _)| {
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
    find_decompositions_with_wildcards(ruleset, concealed, winning_tile, melds, flowers, &[])
}

/// Structural draw analysis using the active indicator-selected faces.
pub fn find_decompositions_with_wildcards(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    winning_tile: TileKind,
    melds: &[Meld],
    flowers: &[TileKind],
    dynamic: &[TileKind],
) -> Vec<Decomposition> {
    let mut tiles = concealed.to_vec();
    tiles.push(winning_tile);
    solve(ruleset, &tiles, melds, flowers, dynamic, None)
        .into_iter()
        .map(|(d, _)| d)
        .collect()
}
/// Match a complete hand, including its winning tile. Listed wildcards can stand for any playable face.
pub fn matches_pattern(
    pattern: &HandPattern,
    concealed: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    wildcards: &[TileKind],
) -> bool {
    let (Some(bag), Some(locked)) = (bag(concealed, &[], wildcards), declared(melds, false)) else {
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
    winning_tiles_with_wildcards(
        ruleset,
        concealed,
        melds,
        flowers,
        missing_suit,
        available_counts,
        &[],
    )
}

/// Drawable completions with indicator-selected wildcards active.
pub fn winning_tiles_with_wildcards(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    flowers: &[TileKind],
    missing_suit: Option<Suit>,
    available_counts: Option<&TileCounts>,
    dynamic: &[TileKind],
) -> Vec<TileKind> {
    if missing_suit.is_some_and(|s| hand_has_missing_suit(concealed, melds, s)) {
        return vec![];
    }
    let held = TileCounts::from_tiles(
        concealed
            .iter()
            .chain(melds.iter().flat_map(|m| &m.tiles))
            .chain(flowers)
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
            find_decompositions_with_wildcards(ruleset, concealed, t, melds, flowers, dynamic)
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

/// A private treasure is a scoring circumstance. Structural waits must not
/// depend on the secret wall slot, even for a seat that has declared.
pub(crate) fn treasure_draw(
    r: &ResolvedRuleset,
    input: &WinInput,
    marker: Option<TileKind>,
) -> Option<Decomposition> {
    if marker != Some(input.hand.winning_tile)
        || !matches!(input.source, WinSource::SelfDraw { .. })
        || !input.context.declared.iter().any(|d| {
            matches!(
                d,
                DeclarationKind::BaoTing | DeclarationKind::PongTing | DeclarationKind::ChiTing
            )
        })
        || is_closed_hand(&input.hand.melds)
    {
        return None;
    }
    let pattern = r
        .winning
        .accepted_shapes
        .iter()
        .find(|p| matches!(p,HandPattern::Custom(id) if id.as_str()=="mo_bao"))?;
    let sets = declared(&input.hand.melds, false)?;
    if input.hand.concealed.len() + 3 * sets.len() != usize::from(r.setup.starting_hand_size) {
        return None;
    }
    Some(Decomposition {
        pattern: pattern.clone(),
        locked: sets.len(),
        sets,
        pair: None,
        represented_tiles: None,
        wildcards_used: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_alternative_keeps_groups_and_independent_wildcard_properties() {
        use HandPattern::*;
        let wild = TileKind::Joker(JokerSlot::General);
        let pair = TileKind::suited(Suit::Tong, 5);
        let pattern = AllOf(vec![
            AllOf(vec![AnyOf(vec![standard(4), Custom("gen".into())])]),
            Not(Box::new(AllHonors)),
        ]);
        let east = TileKind::Wind(Wind::East);
        for (fourth_set, has_root) in [
            ([7, 8, 9].map(|n| TileKind::suited(Suit::Tiao, n)), false),
            ([east; 3], true),
        ] {
            let tiles: Vec<_> = Suit::ALL
                .into_iter()
                .flat_map(|s| [1, 2, 3].map(|n| TileKind::suited(s, n)))
                .chain(fourth_set)
                .chain([pair, wild])
                .collect();
            let hand = Hand {
                tiles: &tiles,
                bag: bag(&tiles, &[], &[wild]).unwrap(),
                melds: &[],
                flowers: &[],
                locked: vec![],
                fly: false,
            };
            let ds = hand.solutions(&pattern);
            // A wild 5-dot completes the pair. A wild East can instead
            // satisfy gen only when the fourth set is the East triplet.
            assert_eq!(ds.len(), 1 + usize::from(has_root));
            assert!(ds.iter().any(|d| d.sets.len() == 4 && d.pair == Some(pair)));
            if has_root {
                let property = ds.iter().find(|d| d.pair.is_none()).unwrap();
                assert_eq!(copies(&property.represented().unwrap(), east), 4);
            }
        }
    }

    #[test]
    fn nested_properties_share_the_only_wildcard_with_or_without_groups() {
        use HandPattern::*;
        let wild = TileKind::Joker(JokerSlot::General);
        let mut hand = [2, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 8, 8]
            .map(|n| TileKind::suited(Suit::Tong, n))
            .to_vec();
        hand.push(wild);
        let properties = AnyOf(vec![
            AllOf(vec![Custom("yao_jiu".into()), Custom("qing_yi_se".into())]),
            AllHonors,
        ]);
        let matches = |parts| matches_pattern(&AllOf(parts), &hand, &[], &[], &[wild]);
        // Only representing the joker as 1-dot both completes 123 and supplies a terminal.
        assert!(matches(vec![Custom("yao_jiu".into()), standard(4)]));
        assert!(matches(vec![properties.clone(), standard(4)]));
        assert!(matches(vec![properties.clone()]));
        assert!(!matches(vec![properties, Custom("gen".into())]));
    }
}
