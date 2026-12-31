use super::*;

/// Distance to a completed shape, independent of scoring circumstances.
/// A player in tenpai needs one more draw, hence distance zero.
pub fn shanten(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    missing_suit: Option<Suit>,
) -> i8 {
    shanten_with_wildcards(ruleset, concealed, melds, missing_suit, &[])
}

/// As [`shanten`], including the current indicator-selected wildcard faces.
pub fn shanten_with_wildcards(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    missing_suit: Option<Suit>,
    dynamic: &[TileKind],
) -> i8 {
    let fly = ruleset.setup.tile_inventory == TileInventorySpec::Malaysian3p84;
    let Some(locked) = declared(melds, fly) else {
        return 99;
    };
    if missing_suit.is_some_and(|s| hand_has_missing_suit(&[], melds, s)) {
        return 99;
    }
    let tiles: Vec<_> = concealed
        .iter()
        .copied()
        .filter(|t| !t.is_bonus() && (missing_suit.is_none() || t.suit() != missing_suit))
        .collect();
    let Some(b) = bag(&tiles, &ruleset.setup.wildcards, dynamic) else {
        return 99;
    };
    if fly
        && b.wild.len()
            + melds
                .iter()
                .flat_map(|m| &m.tiles)
                .filter(|t| t.is_joker())
                .count()
            > 4
    {
        return 99;
    }
    // A fifth represented copy needs a joker, either held or drawable.
    // Credit the extra natural tile here, never the future draw itself.
    let mut quad_wild = vec![];
    let configs = &ruleset.setup.wildcards;
    if b.n.contains(&4) && (!configs.is_empty() || !dynamic.is_empty()) {
        let mut used = vec![0; configs.len()];
        let mut exposed =
            TileCounts::from_tiles(melds.iter().flat_map(|m| m.tiles.iter().copied()));
        for (_, t) in expand_inventory(&ruleset.setup.tile_inventory) {
            if exposed.remove(t, 1)
                || t.is_bonus()
                || missing_suit.is_some_and(|s| t.suit() == Some(s))
                || ruleset
                    .setup
                    .bonuses
                    .iter()
                    .any(|b| b.auto_replace && b.bonus_tiles.contains(&t))
            {
                continue;
            }
            if let Some((i, w)) = wild_config(t, configs, dynamic) {
                used[i] += 1;
                if configs[i]
                    .max_per_hand
                    .is_none_or(|m| used[i] <= usize::from(m))
                {
                    quad_wild.push(w);
                }
            } else if dynamic.contains(&t.base_kind()) {
                quad_wild.push(Wild {
                    rule: WildcardConstraint::AnyPlayable,
                    slot: None,
                });
            }
        }
    }
    let start = ruleset.setup.starting_hand_size;
    let shapes = &ruleset.winning.accepted_shapes;
    let estimate_for = |bag: &Bag| best_estimate(shapes, bag, &locked, &quad_wild, start);
    let estimate = estimate_for(&b);
    if let Some(bound) = estimate {
        if bound > 0 {
            return bound;
        }
    }

    // On an ordinary four-copy table, a natural ready shape needs no
    // further search unless a possible completion is already exhausted.
    let ordinary = b.wild.is_empty()
        && !matches!(
            ruleset.setup.tile_inventory,
            TileInventorySpec::Custom(_) | TileInventorySpec::Sanma108
        )
        && shapes.iter().all(|p| {
            matches!(
                p,
                HandPattern::SetsAndPair {
                    pair_ranks: None,
                    ..
                } | HandPattern::SevenPairs { .. }
                    | HandPattern::ThirteenOrphans
            )
        });
    if ordinary {
        let mut held = b.n;
        for i in melds
            .iter()
            .flat_map(|m| &m.tiles)
            .filter_map(|&t| index(t))
        {
            held[i] += 1;
        }
        if let Some(e) = estimate {
            if e == -1 || !held.contains(&4) {
                return e;
            }
        }
    }

    // A partial estimate can rank non-ready hands, but must never rule
    // out a completion or wait supplied by an unestimated alternative.
    let positive_fallback = || {
        if estimate.is_none() {
            known_estimate(shapes, &b, &locked, &quad_wild, start)
                .unwrap_or(1)
                .max(1)
        } else {
            1
        }
    };
    let len = concealed.len() + locked.len() * 3;
    let ready = |hand: &[TileKind]| {
        !winning_tiles_with_wildcards(ruleset, hand, melds, &[], missing_suit, None, dynamic)
            .is_empty()
    };
    if len == usize::from(start) {
        return if ready(concealed) {
            0
        } else {
            positive_fallback()
        };
    }
    if len != usize::from(start) + 1 {
        return estimate.unwrap_or_else(positive_fallback);
    }
    if tiles.len() == concealed.len()
        && solve(ruleset, concealed, melds, &[], dynamic, None)
            .iter()
            .any(|(d, _)| {
                !missing_suit.is_some_and(|s| {
                    d.represented()
                        .is_some_and(|v| hand_has_missing_suit(&v, &[], s))
                })
            })
    {
        return -1;
    }
    let mut rest = concealed.to_vec();
    for (i, &t) in concealed.iter().enumerate() {
        if concealed[..i].contains(&t) {
            continue;
        }
        // A natural discard that already loses a necessary group cannot
        // leave a live wait. Skip the more expensive inventory search.
        if ordinary {
            if let Some(face) = index(t) {
                let mut after = b.clone();
                if after.n[face] > 0 {
                    after.n[face] -= 1;
                    if estimate_for(&after).is_some_and(|e| e > 0) {
                        continue;
                    }
                }
            }
        }
        rest.remove(i);
        if ready(&rest) {
            return 0;
        }
        rest.insert(i, t);
    }
    positive_fallback()
}

// An unestimated alternative could beat every known distance. Only prune
// when every accepted shape has a bound, including nested alternatives.
fn best_estimate(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    quad_wild: &[Wild],
    start: u8,
) -> Option<i8> {
    ps.iter().try_fold(99, |best, p| {
        Some(best.min(distance(p, b, locked, quad_wild, start)?))
    })
}

// An impossible shape offers no useful distance when a sibling is unknown.
fn known_estimate(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    quad_wild: &[Wild],
    start: u8,
) -> Option<i8> {
    ps.iter()
        .filter_map(|p| match p {
            HandPattern::AnyOf(options) => known_estimate(options, b, locked, quad_wild, start),
            _ => distance(p, b, locked, quad_wild, start),
        })
        .filter(|&bound| bound < 99)
        .min()
}

// None means there is no estimate for this predicate. A known impossible
// target (for example a closed shape after a call) still has distance 99.
fn distance(
    p: &HandPattern,
    b: &Bag,
    locked: &[SetGroup],
    quad_wild: &[Wild],
    start: u8,
) -> Option<i8> {
    let wild = b.wild.len() as i8;
    Some(match p {
        HandPattern::SetsAndPair {
            sets,
            require_sequences,
            forbid_sequences,
            pair_ranks,
        } => {
            if locked.len() > *sets as usize
                || locked.iter().any(|g| {
                    if matches!(g, SetGroup::Sequence(_)) {
                        *forbid_sequences
                    } else {
                        *require_sequences
                    }
                })
            {
                return Some(99);
            }
            let mut search = Distance {
                run: !*forbid_sequences,
                pung: !*require_sequences,
                pair_ranks: pair_ranks.as_deref(),
                quad_wild,
                best: 0,
            };
            let left = *sets - locked.len() as u8;
            search.missing(b.n, left, true, &b.wild, 0..34) - 1
        }
        HandPattern::SevenPairs { allow_duplicates } if locked.is_empty() => {
            let pairs: u8 =
                b.n.iter()
                    .map(|&n| {
                        if *allow_duplicates {
                            n / 2
                        } else {
                            u8::from(n >= 2)
                        }
                    })
                    .sum();
            let single =
                b.n.iter()
                    .filter(|&&n| {
                        if *allow_duplicates {
                            n % 2 == 1
                        } else {
                            n == 1
                        }
                    })
                    .count() as u8;
            let usable = b
                .wild
                .iter()
                .filter(|w| w.rule != WildcardConstraint::SetsOnly)
                .count() as i8;
            (13 - (pairs * 2 + single.min(7u8.saturating_sub(pairs))) as i8 - usable).max(-1)
        }
        HandPattern::ThirteenOrphans if locked.is_empty() => {
            let distinct = ORPHANS.iter().filter(|&&i| b.n[i] != 0).count() as i8;
            let pair = ORPHANS.iter().any(|&i| b.n[i] > 1);
            (13 - distinct - i8::from(pair) - wild).max(-1)
        }
        HandPattern::AnyOf(ps) => return best_estimate(ps, b, locked, quad_wild, start),
        HandPattern::AllOf(ps) => return conjunction_distance(ps, b, locked, quad_wild, start),
        HandPattern::Custom(id)
            if matches!(id.as_str(), "qing_yi_se" | "hun_yi_se" | "jiang_jiang_hu") =>
        {
            return conjunction_distance(std::slice::from_ref(p), b, locked, quad_wild, start)
        }
        HandPattern::AllHonors => {
            if locked
                .iter()
                .any(|g| !matches!(*g, SetGroup::Triplet(t)|SetGroup::Kong(t) if t.is_honor()))
            {
                return Some(99);
            }
            let usable = b
                .wild
                .iter()
                .filter(|w| (27..34).any(|i| w.permits(i, false)))
                .count();
            (start as i8
                - b.n[27..].iter().sum::<u8>() as i8
                - usable as i8
                - 3 * locked.len() as i8)
                .max(-1)
        }
        HandPattern::Custom(id) if id.as_str() == "zi_shun" => {
            honor_distance(b, locked, 4, 0, quad_wild, start)
        }
        HandPattern::Custom(id) if id.as_str() == "san_jin_dao" => (2 - wild).max(-1),
        HandPattern::Custom(id) if id.as_str() == "si_hong_zhong" => (3 - wild).max(-1),
        // Harbin's private treasure is awarded only at scoring time.
        HandPattern::Custom(id) if id.as_str() == "mo_bao" => 99,
        HandPattern::Custom(id)
            if matches!(
                id.as_str(),
                "qi_xing_bu_kao"
                    | "quan_bu_kao"
                    | "zu_he_long"
                    | "greater_honors_and_knitted_tiles"
                    | "lesser_honors_and_knitted_tiles"
                    | "knitted_straight"
            ) =>
        {
            let honors = b.n[27..].iter().filter(|&&n| n > 0).count() as i8;
            KNITTED
                .iter()
                .map(|perm| {
                    let mut rest = b.clone();
                    let mut used = 0;
                    for i in 0..27 {
                        if i % 3 == perm[i / 9] && rest.n[i] > 0 {
                            used += 1;
                            rest.n[i] -= 1;
                        }
                    }
                    match id.as_str() {
                        "qi_xing_bu_kao" | "greater_honors_and_knitted_tiles"
                            if locked.is_empty() =>
                        {
                            13 - honors - used.min(7)
                        }
                        "quan_bu_kao" | "lesser_honors_and_knitted_tiles" if locked.is_empty() => {
                            (13 - honors.min(6) - used).max(-1)
                        }
                        "zu_he_long" | "knitted_straight" if locked.len() <= 1 => {
                            9 - used
                                + distance(&standard(1), &rest, locked, quad_wild, start)
                                    .expect("standard distance")
                        }
                        _ => 99,
                    }
                })
                .min()
                .unwrap_or(99)
        }
        HandPattern::Custom(id) if id.as_str() == "shi_san_lan" && locked.is_empty() => {
            let mut count = 0;
            for suit in b.n[..27].as_chunks::<9>().0 {
                let mut start = 0;
                for (i, &n) in suit.iter().enumerate() {
                    if n > 0 && i >= start {
                        count += 1;
                        start = i + 3
                    }
                }
            }
            (13 - wild - count - b.n[27..].iter().filter(|&&n| n > 0).count() as i8).max(-1)
        }
        HandPattern::Custom(id) if id.as_str() == "shi_san_lan" => 99,
        HandPattern::Custom(id) => {
            // Extra requirements such as a quad or four calls can only
            // increase the distance to the underlying structural shape.
            let shape = match id.as_str() {
                "shi_san_yao" | "kokushi" => HandPattern::ThirteenOrphans,
                "qi_dui" | "long_qi_dui" | "qing_qi_dui" | "qing_long_qi_dui" => {
                    HandPattern::SevenPairs {
                        allow_duplicates: true,
                    }
                }
                "peng_peng_hu" | "dui_dui_hu" | "toitoi" | "jin_gou_diao" | "qing_dui" => {
                    HandPattern::SetsAndPair {
                        sets: 4,
                        require_sequences: false,
                        forbid_sequences: true,
                        pair_ranks: None,
                    }
                }
                _ => return None,
            };
            if matches!(id.as_str(), "qing_qi_dui" | "qing_long_qi_dui" | "qing_dui") {
                return conjunction_distance(
                    &[shape, HandPattern::Custom("qing_yi_se".into())],
                    b,
                    locked,
                    quad_wild,
                    start,
                );
            }
            return distance(&shape, b, locked, quad_wild, start);
        }
        HandPattern::Not(_) => return None,
        _ => 99,
    })
}

fn conjunction_distance(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    quad_wild: &[Wild],
    start: u8,
) -> Option<i8> {
    // A conjunction needs at least as many draws as every required
    // component. Apply face restrictions before retaining groups.
    let pure = ps
        .iter()
        .any(|q| matches!(q, HandPattern::Custom(id) if id.as_str()=="qing_yi_se"));
    let mixed = ps
        .iter()
        .any(|q| matches!(q, HandPattern::Custom(id) if id.as_str()=="hun_yi_se"));
    let jiang = ps
        .iter()
        .any(|q| matches!(q, HandPattern::Custom(id) if id.as_str()=="jiang_jiang_hu"));
    let honors = ps.contains(&HandPattern::AllHonors);
    if (pure && (mixed || honors)) || (mixed && (honors || jiang)) || (jiang && honors) {
        return Some(99);
    }
    let constrained = |suit| {
        let allows = |t: TileKind| {
            (!pure || t.suit() == Some(suit))
                && (!mixed || t.suit() == Some(suit) || t.is_honor())
                && (!jiang || matches!(t.rank(), Some(2 | 5 | 8)))
                && (!honors || t.is_honor())
        };
        if locked.iter().any(|g| match *g {
            SetGroup::Sequence(t) => jiang || !allows(t),
            SetGroup::Triplet(t) | SetGroup::Kong(t) => !allows(t),
        }) {
            return Some(99);
        }
        let mut filtered = b.clone();
        for (i, n) in filtered.n.iter_mut().enumerate() {
            if !allows(face(i)) {
                *n = 0
            }
        }
        filtered
            .wild
            .retain(|w| (0..34).any(|i| allows(face(i)) && w.permits(i, false)));
        ps.iter()
            .filter_map(|q| match q {
                HandPattern::Custom(id)
                    if matches!(id.as_str(), "qing_yi_se" | "hun_yi_se" | "jiang_jiang_hu") =>
                {
                    Some(
                        (start as i8
                            - 3 * locked.len() as i8
                            - filtered.n.iter().sum::<u8>() as i8
                            - filtered.wild.len() as i8)
                            .max(-1),
                    )
                }
                _ => distance(q, &filtered, locked, quad_wild, start),
            })
            .max()
    };
    if pure || mixed {
        Suit::ALL.into_iter().filter_map(constrained).min()
    } else {
        constrained(Suit::Wan)
    }
}

// Reserve one or more honor groups. A natural tile shared by two
// candidate groups counts once, whichever of the groups retains it.
fn honor_distance(
    b: &Bag,
    locked: &[SetGroup],
    sets: u8,
    offset: usize,
    quad_wild: &[Wild],
    start: u8,
) -> i8 {
    if sets as usize <= locked.len() {
        return 99;
    }
    let mut best = 99;
    for (i, group) in HONOR_RUNS.iter().enumerate().skip(offset) {
        let mut rest = b.clone();
        let mut missing = 0;
        for &t in group {
            if rest.n[t] > 0 {
                rest.n[t] -= 1
            } else {
                missing += 1
            }
        }
        let used = rest.wild.len().min(missing);
        rest.wild.truncate(rest.wild.len() - used);
        let cost = (missing - used) as i8;
        best = best.min(
            cost + distance(&standard(sets - 1), &rest, locked, quad_wild, start)
                .expect("standard distance"),
        );
        if missing < 3 && cost <= best {
            best = best.min(cost + honor_distance(&rest, locked, sets - 1, i, quad_wild, start));
        }
    }
    best
}

// Maximize the number of tiles retained in a legal target. Each branch uses
// the lowest remaining face exactly once, as part of a set, partial set, pair
// or singleton. Skipped singletons can still start otherwise empty sets.
struct Distance<'a> {
    run: bool,
    pung: bool,
    pair_ranks: Option<&'a [u8]>,
    best: u8,
    quad_wild: &'a [Wild],
}
impl Distance<'_> {
    // A set never straddles two suits or a suit and honors. Split the
    // target at each joker domain (suit, suited, winds, dragons, honors),
    // distributing whole sets and the single pair between the two sides.
    // The domains nest or are disjoint, so broader jokers can fill any
    // remaining hole after narrower ones have been placed.
    fn missing(
        &mut self,
        mut n: Counts,
        sets: u8,
        head: bool,
        wild: &[Wild],
        domain: std::ops::Range<usize>,
    ) -> i8 {
        let slots = 3 * sets as i8 + 2 * i8::from(head);
        if slots == 0 {
            return 0;
        }
        if domain.start >= 27 && ((!self.pung && sets > 0) || (head && self.pair_ranks.is_some())) {
            return 100;
        }
        let Some(split) = wild
            .iter()
            .filter_map(|w| {
                let mut allowed = domain.clone().filter(|&i| w.permits(i, false));
                let first = allowed.next()?;
                let last = allowed.next_back().unwrap_or(first);
                (first != domain.start || last + 1 != domain.end).then_some(first..last + 1)
            })
            .max_by_key(|r| r.len())
        else {
            self.best = 0;
            self.walk(&mut n, domain.start, sets, head, 0, 0);
            return (slots - self.best as i8 - wild.len() as i8).max(0);
        };
        let mut inside = [0; 34];
        inside[split.clone()].copy_from_slice(&n[split.clone()]);
        n[split.clone()].fill(0);
        let mut inner = vec![];
        let mut outer = vec![];
        let mut free = 0;
        for &w in wild {
            if domain.clone().all(|i| w.permits(i, false)) {
                free += 1
            } else if split.clone().any(|i| w.permits(i, false)) {
                inner.push(w)
            } else {
                outer.push(w)
            }
        }
        let mut best = 100;
        for take in 0..=sets {
            for pair in [false, true].into_iter().take(1 + usize::from(head)) {
                let a = self.missing(inside, take, pair, &inner, split.clone());
                if a >= best {
                    continue;
                }
                let b = self.missing(n, sets - take, head && !pair, &outer, domain.clone());
                best = best.min(a.saturating_add(b));
            }
        }
        (best - free).max(0)
    }

    fn walk(&mut self, n: &mut Counts, start: usize, sets: u8, head: bool, kept: u8, singles: u8) {
        if kept + 3 * sets + 2 * u8::from(head) <= self.best {
            return;
        }
        let Some(i) = (start..34).find(|&i| n[i] > 0) else {
            self.best = self.best.max(kept + sets.min(singles));
            return;
        };
        if !self.run || i >= 27 {
            let copies = n[i];
            let pair = head
                && self
                    .pair_ranks
                    .is_none_or(|r| face(i).rank().is_some_and(|v| r.contains(&v)));
            if self.pung && sets > 0 {
                self.walk(n, i + 1, sets - 1, head, kept + copies.min(3), singles);
                if copies == 4 {
                    // With one joker the four naturals can form a pair and
                    // a pung (even for SetsOnly). Two jokers permit two pungs.
                    let usable = self
                        .quad_wild
                        .iter()
                        .filter(|w| w.permits(i, false))
                        .take(2)
                        .count();
                    if pair && usable >= 1 {
                        self.walk(n, i + 1, sets - 1, false, kept + 4, singles);
                    }
                    if sets >= 2 && usable == 2 {
                        self.walk(n, i + 1, sets - 2, head, kept + 4, singles);
                    }
                }
            }
            if pair {
                self.walk(n, i + 1, sets, false, kept + copies.min(2), singles);
            }
            self.walk(n, i + 1, sets, head, kept, singles);
            return;
        }
        n[i] -= 1;
        if sets > 0 {
            if self.pung && n[i] >= 2 {
                n[i] -= 2;
                self.walk(n, i, sets - 1, head, kept + 3, singles);
                n[i] += 2;
            }
            if i % 9 <= 6 && n[i + 1] > 0 && n[i + 2] > 0 {
                n[i + 1] -= 1;
                n[i + 2] -= 1;
                self.walk(n, i, sets - 1, head, kept + 3, singles);
                n[i + 1] += 1;
                n[i + 2] += 1;
            }
            for j in i + 1..(i + 3).min(i / 9 * 9 + 9) {
                if n[j] > 0 {
                    n[j] -= 1;
                    self.walk(n, i, sets - 1, head, kept + 2, singles);
                    n[j] += 1
                }
            }
            if self.pung && n[i] > 0 {
                n[i] -= 1;
                self.walk(n, i, sets - 1, head, kept + 2, singles);
                n[i] += 1;
            }
        }
        if head
            && self
                .pair_ranks
                .is_none_or(|r| face(i).rank().is_some_and(|v| r.contains(&v)))
        {
            if n[i] > 0 {
                n[i] -= 1;
                self.walk(n, i, sets, false, kept + 2, singles);
                n[i] += 1
            }
            self.walk(n, i, sets, false, kept + 1, singles);
        }
        self.walk(n, i, sets, head, kept, singles + 1);
        n[i] += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> ResolvedRuleset {
        use crate::RulesetExt;
        Ruleset {
            id: "distance".into(),
            version: "1".into(),
            name: "Distance".into(),
            edition_status: EditionStatus::Provisional,
            allowed_changes: ChangePolicy::Locked,
            rules: vec![Rule {
                id: "setup".into(),
                clauses: vec![Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::SetSeatCount(SeatCount::Four),
                }],
            }],
        }
        .resolve(&[])
        .unwrap()
    }

    fn two_replacements() -> [TileKind; 13] {
        // 123456789 wan, 1 tong, 9 tiao, East and South.
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 26, 27, 28].map(face)
    }

    #[test]
    fn orphan_aliases_preserve_improvement_toward_a_standard_wait() {
        let mut rules = rules();
        let hand = two_replacements();
        let b = bag(&hand, &[], &[]).unwrap();
        let mut drawn = hand.to_vec();
        drawn.push(face(9));
        for id in ["kokushi", "shi_san_yao"] {
            let alias = HandPattern::Custom(id.into());
            // Six distinct orphans and no pair.
            assert_eq!(distance(&alias, &b, &[], &[], 13), Some(7));
            rules.winning.accepted_shapes = vec![standard(4), alias];
            assert_eq!(
                (
                    shanten(&rules, &hand, &[], None),
                    shanten(&rules, &drawn, &[], None)
                ),
                (2, 1),
                "{id}"
            );
        }
    }

    #[test]
    fn structural_aliases_count_pairs_triplets_and_off_suit_tiles() {
        // Three tong triplets, a tong pair, and an East pair.
        let tiles = [9, 9, 9, 10, 10, 10, 11, 11, 11, 12, 12, 27, 27].map(face);
        let hand = bag(&tiles, &[], &[]).unwrap();
        let estimate = |id: &str| distance(&HandPattern::Custom(id.into()), &hand, &[], &[], 13);
        for id in ["qi_dui", "long_qi_dui"] {
            assert_eq!(estimate(id), Some(1), "{id}");
        }
        for id in ["qing_qi_dui", "qing_long_qi_dui", "qing_dui", "qing_yi_se"] {
            assert_eq!(estimate(id), Some(2), "{id}");
        }
        for id in [
            "peng_peng_hu",
            "dui_dui_hu",
            "toitoi",
            "jin_gou_diao",
            "hun_yi_se",
        ] {
            assert_eq!(estimate(id), Some(0), "{id}");
        }
    }

    #[test]
    fn tile_restrictions_use_the_configured_hand_size() {
        let mut rules = rules();
        for start in [10, 16] {
            rules.setup.starting_hand_size = start;
            for (shape, faces) in [
                (HandPattern::Custom("qing_yi_se".into()), [0, 1, 2, 3, 4]),
                (HandPattern::Custom("hun_yi_se".into()), [9, 10, 11, 12, 27]),
                (
                    HandPattern::Custom("jiang_jiang_hu".into()),
                    [1, 4, 7, 10, 13],
                ),
                (HandPattern::AllHonors, [27, 28, 29, 30, 31]),
            ] {
                rules.winning.accepted_shapes = vec![shape];
                let mut tiles: Vec<_> = faces
                    .into_iter()
                    .cycle()
                    .take(usize::from(start))
                    .map(face)
                    .collect();
                assert_eq!(shanten(&rules, &tiles, &[], None), 0);
                tiles[1] = face(18);
                tiles[2] = face(20);
                assert_eq!(shanten(&rules, &tiles, &[], None), 2);
            }
        }
    }

    #[test]
    fn incompatible_tile_restrictions_are_impossible() {
        use HandPattern::*;
        let hand = bag(&two_replacements(), &[], &[]).unwrap();
        let pure = Custom("qing_yi_se".into());
        let mixed = Custom("hun_yi_se".into());
        let jiang = Custom("jiang_jiang_hu".into());
        for pair in [
            [pure.clone(), mixed.clone()],
            [pure, AllHonors],
            [mixed.clone(), AllHonors],
            [mixed, jiang.clone()],
            [jiang, AllHonors],
        ] {
            assert_eq!(conjunction_distance(&pair, &hand, &[], &[], 13), Some(99));
        }
    }

    #[test]
    fn unknown_alternatives_preserve_positive_distances_and_exact_waits() {
        use HandPattern::*;
        let mut rules = rules();
        let unknown = Custom("gen".into());
        let hand = two_replacements();
        let mut drawn = hand.to_vec();
        drawn.push(face(9));
        let mut unhelpful = hand.to_vec();
        unhelpful.push(face(29));
        // Only gen can win with a fourth 1-wan among these scattered tiles.
        let root = [0, 0, 0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 0].map(face);
        for shapes in [
            vec![standard(4), unknown.clone()],
            vec![AnyOf(vec![unknown.clone(), AnyOf(vec![standard(4)])])],
        ] {
            rules.winning.accepted_shapes = shapes;
            let score = |tiles: &[TileKind]| shanten(&rules, tiles, &[], None);
            assert_eq!((score(&hand), score(&drawn)), (2, 1));
            assert_eq!(score(&unhelpful), 2);
            assert_eq!(score(&hand[..9]), 4);
            assert_eq!((score(&root[..13]), score(&root)), (0, -1));
        }
        rules.winning.accepted_shapes = vec![Custom("mo_bao".into()), unknown];
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
    }

    #[test]
    fn an_unknown_alternative_cannot_force_an_honors_bound_or_hide_a_standard_wait() {
        use HandPattern::*;
        let mut tiles = [1, 2, 3, 4, 5, 6, 7, 8, 9, 5]
            .map(|n| TileKind::suited(Suit::Wan, n))
            .to_vec();
        tiles.extend([TileKind::Wind(Wind::East); 3]);
        let hand = bag(&tiles, &[], &[]).unwrap();
        let unknown = Custom("gen".into());
        let alternatives = AnyOf(vec![AllHonors, unknown.clone()]);
        assert_eq!(distance(&alternatives, &hand, &[], &[], 13), None);
        let shapes = [AnyOf(vec![unknown, standard(4)])];
        assert_eq!(best_estimate(&shapes, &hand, &[], &[], 13), None);

        let mut rules = rules();
        let mixed = |other: &str| {
            AllOf(vec![
                AnyOf(vec![standard(4), Custom(other.into())]),
                Custom("hun_yi_se".into()),
            ])
        };
        let mut complete = tiles.clone();
        complete.push(TileKind::suited(Suit::Wan, 5));
        for shapes in [
            vec![mixed("qi_dui")],
            vec![mixed("gen")],
            vec![mixed("gen"), ThirteenOrphans],
        ] {
            // The mixed flush alone supplies a zero lower bound, even
            // when an alternative inside the conjunction is unknown.
            assert_eq!(best_estimate(&shapes, &hand, &[], &[], 13), Some(0));
            rules.winning.accepted_shapes = shapes;
            let shanten =
                |tiles: &[TileKind]| shanten_with_wildcards(&rules, tiles, &[], None, &[]);
            assert_eq!((shanten(&tiles), shanten(&complete)), (0, -1));
        }
    }

    #[test]
    fn treasure_is_not_a_structural_wait_and_knitted_aliases_have_bounds() {
        let knitted = [0, 3, 6, 10, 13, 16, 20, 23, 26].map(face);
        let hand = bag(&knitted, &[], &[]).unwrap();
        let estimate =
            |id: &str| best_estimate(&[HandPattern::Custom(id.into())], &hand, &[], &[], 13);
        assert_eq!(estimate("mo_bao"), Some(99));
        // Seven unique honors, five unique honors, or one set and a pair.
        assert_eq!(estimate("greater_honors_and_knitted_tiles"), Some(6));
        assert_eq!(estimate("lesser_honors_and_knitted_tiles"), Some(4));
        assert_eq!(estimate("knitted_straight"), Some(4));
    }
}
