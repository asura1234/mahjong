use super::*;

/// Distance to a completed shape, independent of scoring circumstances.
/// A player in tenpai needs one more draw, hence distance zero.
pub fn shanten(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    missing_suit: Option<Suit>,
) -> i8 {
    let Some(locked) = declared(melds) else {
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
    let Some(b) = bag(&tiles, &ruleset.setup.wildcards, &[]) else {
        return 99;
    };
    let mut distance = ruleset
        .winning
        .accepted_shapes
        .iter()
        .map(|p| distance(p, &b, &locked))
        .min()
        .unwrap_or(99);
    // Constrained substitutions and compound shapes can invalidate a nominal
    // ready hand. Confirm the boundary using the actual inventory and solver.
    if distance <= 0
        && (!b.wild.is_empty()
            || b.n.contains(&4)
            || ruleset
                .winning
                .accepted_shapes
                .iter()
                .any(|p| matches!(p, HandPattern::AllOf(_) | HandPattern::Custom(_))))
    {
        let len = concealed.len() + locked.len() * 3;
        if len == ruleset.setup.starting_hand_size as usize + 1 {
            if tiles.len() == concealed.len()
                && !solve(ruleset, concealed, melds, &[], &[]).is_empty()
            {
                return -1;
            }
            distance = 0;
        } else if len == ruleset.setup.starting_hand_size as usize {
            distance = i8::from(
                winning_tiles(ruleset, concealed, melds, &[], missing_suit, None).is_empty(),
            );
        }
    }
    distance
}

fn distance(p: &HandPattern, b: &Bag, locked: &[SetGroup]) -> i8 {
    let wild = b.wild.len() as i8;
    match p {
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
                return 99;
            }
            let mut search = Distance {
                run: !*forbid_sequences,
                pung: !*require_sequences,
                pair_ranks: pair_ranks.as_deref(),
                best: 0,
            };
            let left = *sets - locked.len() as u8;
            let mut counts = b.n;
            search.walk(&mut counts, 0, left, true, 0, 0);
            (left as i8 * 3 + 1 - search.best as i8 - wild).max(-1)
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
        HandPattern::AnyOf(ps) | HandPattern::AllOf(ps) => ps
            .iter()
            .map(|p| distance(p, b, locked))
            .min()
            .unwrap_or(99),
        HandPattern::AllHonors => {
            (13 - b.n[27..].iter().sum::<u8>() as i8 - wild - 3 * locked.len() as i8).max(-1)
        }
        HandPattern::Custom(id) if id.as_str() == "san_jin_dao" => (2 - wild).max(-1),
        HandPattern::Custom(id) if id.as_str() == "si_hong_zhong" => (3 - wild).max(-1),
        HandPattern::Custom(id)
            if matches!(id.as_str(), "qi_xing_bu_kao" | "quan_bu_kao" | "zu_he_long") =>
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
                        "qi_xing_bu_kao" if locked.is_empty() => 13 - honors - used.min(7),
                        "quan_bu_kao" if locked.is_empty() => (13 - honors.min(6) - used).max(-1),
                        "zu_he_long" if locked.len() <= 1 => {
                            9 - used + distance(&standard(1), &rest, locked)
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
            (13 - count - b.n[27..].iter().filter(|&&n| n > 0).count() as i8).max(-1)
        }
        _ => 99,
    }
}

// Maximize the number of tiles retained in a legal target. Each branch uses
// the lowest remaining face exactly once, as part of a set, partial set, pair
// or singleton. Skipped singletons can still start otherwise empty sets.
struct Distance<'a> {
    run: bool,
    pung: bool,
    pair_ranks: Option<&'a [u8]>,
    best: u8,
}
impl Distance<'_> {
    fn walk(&mut self, n: &mut Counts, start: usize, sets: u8, head: bool, kept: u8, singles: u8) {
        if kept + 3 * sets + 2 * u8::from(head) <= self.best {
            return;
        }
        let Some(i) = (start..34).find(|&i| n[i] > 0) else {
            self.best = self.best.max(kept + sets.min(singles));
            return;
        };
        n[i] -= 1;
        if sets > 0 {
            if self.pung && n[i] >= 2 {
                n[i] -= 2;
                self.walk(n, i, sets - 1, head, kept + 3, singles);
                n[i] += 2;
            }
            if self.run && i < 27 {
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
        self.walk(
            n,
            i,
            sets,
            head,
            kept,
            singles + u8::from(self.pung || i < 27),
        );
        n[i] += 1;
    }
}
