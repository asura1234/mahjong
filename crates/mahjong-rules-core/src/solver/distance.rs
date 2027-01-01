use super::{
    bag, declared, expand_inventory, face, fly_calls, hand_has_missing_suit, index, ordinary,
    solve, wild_config, winning_tiles_with_wildcards, Bag, Counts, HandPattern, Meld,
    ResolvedRuleset, SetGroup, Suit, TileCounts, TileInventorySpec, TileKind, Wild,
    WildcardConstraint, HONOR_RUNS, KNITTED, ORPHANS,
};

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
    let Some(variants) = declared_variants(melds, fly) else {
        return 99;
    };
    let shapes = &ruleset.winning.accepted_shapes;
    let (physical_table, wilds) = table_stock(
        ruleset,
        &tiles,
        melds,
        missing_suit,
        dynamic,
        b.n.contains(&4),
    );
    let start = usize::from(physical_table.start);
    let interpretations = || {
        variants.iter().map(|(locked, declared)| {
            (
                locked,
                TableStock {
                    declared: *declared,
                    ..physical_table
                },
            )
        })
    };
    let estimate_for = |bag: &Bag| {
        interpretations().try_fold(99, |best, (locked, table)| {
            Some(best.min(best_estimate(shapes, bag, locked, &wilds, &table)?))
        })
    };
    let estimate = estimate_for(&b);
    if let Some(bound) = estimate {
        if bound > 0 {
            return bound;
        }
    }

    let ordinary = ordinary_table(ruleset, &b, melds);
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

    let len = concealed.len() + variants[0].0.len() * 3;
    let ready = |hand: &[TileKind], available: Option<&TileCounts>| {
        !winning_tiles_with_wildcards(ruleset, hand, melds, &[], missing_suit, available, dynamic)
            .is_empty()
    };
    let positive_distance = || {
        if estimate.is_some() {
            return 1;
        }
        let known_min = interpretations()
            .filter_map(|(locked, table)| known_estimate(shapes, &b, locked, &wilds, &table))
            .min();
        // A known sibling cannot rule out a closer unresolved alternative.
        // Only promote the lower bound after testing every replacement.
        if known_min.is_some_and(|k| k >= 2)
            && !has_one_replacement_wait(
                ruleset,
                concealed,
                melds,
                missing_suit,
                len == start + 1,
                ready,
            )
        {
            return 2;
        }
        1
    };
    if len == start {
        return if ready(concealed, None) {
            0
        } else {
            positive_distance()
        };
    }
    if len != start + 1 {
        return estimate.unwrap_or(1);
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
        if ready(&rest, None) {
            return 0;
        }
        rest.insert(i, t);
    }
    positive_distance()
}

fn ordinary_table(ruleset: &ResolvedRuleset, b: &Bag, melds: &[Meld]) -> bool {
    // On an ordinary four-copy table, a natural ready shape needs no
    // further search unless a possible completion is already exhausted.
    b.wild.is_empty()
        && !melds.iter().flat_map(|m| &m.tiles).any(|t| t.is_joker())
        && !matches!(
            ruleset.setup.tile_inventory,
            TileInventorySpec::Custom(_) | TileInventorySpec::Sanma108
        )
        && ruleset.winning.accepted_shapes.iter().all(|p| {
            matches!(
                p,
                HandPattern::SetsAndPair {
                    pair_ranks: None,
                    ..
                } | HandPattern::SevenPairs { .. }
                    | HandPattern::ThirteenOrphans
            )
        })
}

fn hand_count(count: usize) -> i8 {
    // Preserve the signed low byte even for oversized custom hands.
    count.to_le_bytes()[0].cast_signed()
}

// Use the same Cartesian expansion as solve. Only the declared faces change
// between interpretations. Inventory and exact waits still use physical calls.
fn declared_variants(melds: &[Meld], fly: bool) -> Option<Vec<(Vec<SetGroup>, Counts)>> {
    if fly {
        if let Some(calls) = fly_calls(melds) {
            let mut variants = Vec::new();
            for (expanded, _) in calls {
                variants.extend(declared_variants(&expanded, true)?);
            }
            return (!variants.is_empty()).then_some(variants);
        }
    }
    let locked = declared(melds, false)?;
    let mut counts = [0; 34];
    for &t in melds.iter().filter(|m| ordinary(m)).flat_map(|m| &m.tiles) {
        counts[index(t)?] += 1;
    }
    Some(vec![(locked, counts)])
}

fn has_one_replacement_wait(
    ruleset: &ResolvedRuleset,
    concealed: &[TileKind],
    melds: &[Meld],
    missing_suit: Option<Suit>,
    drawn: bool,
    ready: impl Fn(&[TileKind], Option<&TileCounts>) -> bool,
) -> bool {
    // Discards cannot return to the wall, even as the eventual winning draw.
    let mut stock = TileCounts::from_tiles(
        expand_inventory(&ruleset.setup.tile_inventory)
            .into_iter()
            .map(|(_, t)| t)
            .filter(|&t| playable(ruleset, t, missing_suit)),
    );
    for &t in concealed.iter().chain(melds.iter().flat_map(|m| &m.tiles)) {
        stock.remove(t, 1);
    }
    let draws: Vec<_> = stock.iter().map(|(t, _)| t).collect();
    let mut after = concealed.to_vec();
    after.sort_unstable();
    // With a drawn hand, first discard one tile, then replace another.
    // Order the discarded pair to visit each multiset once.
    let discard_choices = if drawn { after.len() } else { 1 };
    for i in 0..discard_choices {
        if i > 0 && after[i] == after[i - 1] {
            continue;
        }
        let discard = drawn.then(|| after.remove(i));
        for j in i..after.len() {
            let old = after[j];
            if j > i && old == after[j - 1] {
                continue;
            }
            for &draw in &draws {
                if draw == old || Some(draw) == discard {
                    continue;
                }
                after[j] = draw;
                stock.remove(draw, 1);
                if ready(&after, Some(&stock)) {
                    return true;
                }
                stock.add(draw, 1);
            }
            after[j] = old;
        }
        if let Some(t) = discard {
            after.insert(i, t);
        }
    }
    false
}

#[derive(Clone, Copy)]
struct TableStock {
    start: u8,
    printed_simples: i8,
    printed: Counts,
    in_conjunction: bool,
    capped_joker_quads: i8,
    uncapped_joker_quads: u8,
    physical_declared: Counts,
    declared: Counts,
    stock: Counts,
    natural_honors: [u8; 7],
    wild_supply: Counts,
    has_wildcards: bool,
}

impl TableStock {
    fn slots(&self, locked: &[SetGroup]) -> usize {
        (usize::from(self.start) + 1).saturating_sub(locked.len() * 3)
    }

    // Tiles filtered out of the bag must be replaced. A drawn hand has
    // one spare discard, so its deficit can be negative.
    fn deficit(&self, b: &Bag, locked: &[SetGroup]) -> i8 {
        self.start.cast_signed()
            - 3 * hand_count(locked.len())
            - (b.n.iter().sum::<u8>().cast_signed() + hand_count(b.wild.len()))
    }

    fn available(&self, i: usize) -> bool {
        self.stock[i] > 0 || self.wild_supply[i] > 0
    }

    fn held(&self, b: &Bag, i: usize) -> usize {
        usize::from(b.n[i])
            + usize::from(self.declared[i])
            + b.wild.iter().filter(|w| w.permits(i, false)).count()
    }
}

// Keep the ordinary search independent of inventory expansion.
fn needs_stock(p: &HandPattern) -> bool {
    match p {
        HandPattern::AnyOf(ps) | HandPattern::AllOf(ps) => ps.iter().any(needs_stock),
        HandPattern::Custom(id) => matches!(id.as_str(), "gen" | "yao_jiu" | "zi_shun"),
        HandPattern::Not(_) => true,
        HandPattern::SetsAndPair { .. }
        | HandPattern::SevenPairs { .. }
        | HandPattern::ThirteenOrphans
        | HandPattern::AllHonors
        | HandPattern::FlowerHand { .. } => false,
    }
}

fn playable(ruleset: &ResolvedRuleset, t: TileKind, missing_suit: Option<Suit>) -> bool {
    !t.is_bonus()
        && !missing_suit.is_some_and(|s| t.suit() == Some(s))
        && !ruleset
            .setup
            .bonuses
            .iter()
            .any(|b| b.auto_replace && b.bonus_tiles.contains(&t))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TableWild {
    wild: Wild,
    cfg: Option<usize>,
}

#[derive(Clone, Default)]
struct WildSupply {
    held: Vec<TableWild>,
    deck: Vec<TableWild>,
    limits: Vec<usize>,
}

fn table_stock(
    ruleset: &ResolvedRuleset,
    tiles: &[TileKind],
    melds: &[Meld],
    missing_suit: Option<Suit>,
    dynamic: &[TileKind],
    has_quad: bool,
) -> (TableStock, WildSupply) {
    let setup = &ruleset.setup;
    let configs = &setup.wildcards;
    let mut table = TableStock {
        start: setup.starting_hand_size,
        printed_simples: hand_count(tiles.iter().filter(|t| !t.is_terminal_or_honor()).count()),
        printed: [0; 34],
        in_conjunction: false,
        capped_joker_quads: 0,
        uncapped_joker_quads: 0,
        physical_declared: [0; 34],
        declared: [0; 34],
        stock: [0; 34],
        natural_honors: [0; 7],
        wild_supply: [0; 34],
        has_wildcards: !configs.is_empty() || !dynamic.is_empty(),
    };
    // A pong and a concealed singleton can also form a quad.
    let stock_required = ruleset.winning.accepted_shapes.iter().any(needs_stock);
    let need_quad = (has_quad || stock_required) && table.has_wildcards;
    if !need_quad && !stock_required {
        return (table, WildSupply::default());
    }
    let mut wilds = WildSupply {
        limits: configs
            .iter()
            .map(|c| c.max_per_hand.map_or(usize::MAX, usize::from))
            .collect(),
        ..WildSupply::default()
    };
    let table_wild = |t: TileKind| {
        if let Some((k, wild)) = wild_config(t, configs, dynamic) {
            Some(TableWild { wild, cfg: Some(k) })
        } else {
            dynamic.contains(&t.base_kind()).then_some(TableWild {
                wild: Wild {
                    rule: WildcardConstraint::AnyPlayable,
                    slot: None,
                },
                cfg: None,
            })
        }
    };
    let mut held_jokers = TileCounts::new();
    let mut joker_stock = TileCounts::new();
    let mut held_counts = TileCounts::new();
    for &t in tiles {
        held_counts.add(t, 1);
        if need_quad {
            wilds.held.extend(table_wild(t));
        }
        if let Some(i) = index(t) {
            table.printed[i] += 1;
        } else if t.is_joker() {
            held_jokers.add(t, 1);
        }
    }
    for &t in melds.iter().filter(|m| ordinary(m)).flat_map(|m| &m.tiles) {
        if let Some(i) = index(t) {
            table.physical_declared[i] += 1;
        }
    }
    // Table stock includes calls. A fifth represented copy for a standard
    // set and pair can use only a joker outside those calls.
    let mut exposed = TileCounts::from_tiles(melds.iter().flat_map(|m| m.tiles.iter().copied()));
    let mut cfg_supply = vec![[0u8; 34]; configs.len()];
    for (_, t) in expand_inventory(&setup.tile_inventory) {
        if !playable(ruleset, t, missing_suit) {
            continue;
        }
        let printed = index(t);
        if let Some(i) = printed {
            table.stock[i] = table.stock[i].saturating_add(1);
        } else if t.is_joker() {
            joker_stock.add(t, 1);
        }
        let non_exposed = !exposed.remove(t, 1);
        let in_deck = non_exposed && !held_counts.remove(t, 1);
        let Some(tw) = table_wild(t) else {
            // A printed wildcard makes its face playable but cannot be
            // drawn as a natural copy of that honor.
            if let Some(i) = printed.filter(|&i| in_deck && i >= 27) {
                table.natural_honors[i - 27] = table.natural_honors[i - 27].saturating_add(1);
            }
            continue;
        };
        // Slots sharing a limit can serve different faces. Cap each face
        // independently and keep each distinct slot for the joint search.
        let (supply, limit) = if let Some(k) = tw.cfg {
            let limit = wilds.limits[k];
            if need_quad && in_deck && wilds.deck.iter().filter(|&&x| x == tw).count() < limit {
                wilds.deck.push(tw);
            }
            (&mut cfg_supply[k], u8::try_from(limit).unwrap_or(u8::MAX))
        } else {
            if need_quad && in_deck {
                wilds.deck.push(tw);
            }
            (&mut table.wild_supply, u8::MAX)
        };
        for (i, count) in supply.iter_mut().enumerate() {
            if *count < limit && printed != Some(i) && tw.wild.permits(i, false) {
                *count += 1;
            }
        }
    }
    for supply in cfg_supply {
        for (count, n) in table.wild_supply.iter_mut().zip(supply) {
            *count = count.saturating_add(n);
        }
    }
    // Keep the configuration of each held copy aligned with Bag::wild.
    wilds.held.sort_by_key(|tw| tw.wild);
    for (joker, held) in held_jokers.iter() {
        if held == 4 {
            if joker_stock.get(joker) <= 4 {
                table.capped_joker_quads += 1;
            } else {
                table.uncapped_joker_quads += 1;
            }
        }
    }
    (table, wilds)
}

// An unestimated alternative could beat every known distance. Only prune
// when every accepted shape has a bound, including nested alternatives.
fn best_estimate(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
) -> Option<i8> {
    ps.iter().try_fold(99, |best, p| {
        Some(best.min(distance(p, b, locked, wilds, table)?))
    })
}

// Used only after exact checks exclude a win and a wait.
fn known_estimate(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
) -> Option<i8> {
    ps.iter()
        .filter_map(|p| match p {
            HandPattern::AnyOf(parts) => known_estimate(parts, b, locked, wilds, table),
            HandPattern::SetsAndPair { .. }
            | HandPattern::SevenPairs { .. }
            | HandPattern::ThirteenOrphans
            | HandPattern::AllHonors
            | HandPattern::FlowerHand { .. }
            | HandPattern::AllOf(_)
            | HandPattern::Not(_)
            | HandPattern::Custom(_) => distance(p, b, locked, wilds, table),
        })
        .filter(|&k| k < 99)
        .min()
}

// None means there is no estimate for this predicate. A known impossible
// target (for example a closed shape after a call) still has distance 99.
fn distance(
    p: &HandPattern,
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
) -> Option<i8> {
    let wild = hand_count(b.wild.len());
    Some(match p {
        HandPattern::SetsAndPair {
            sets,
            require_sequences,
            forbid_sequences,
            pair_ranks,
        } => standard_distance(
            b,
            locked,
            *sets,
            SetOptions {
                run: !*forbid_sequences,
                pung: !*require_sequences,
                pair_ranks: pair_ranks.as_deref(),
            },
            wilds,
            table.has_wildcards,
        ),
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
            let single = u8::try_from(
                b.n.iter()
                    .filter(|&&n| {
                        if *allow_duplicates {
                            n % 2 == 1
                        } else {
                            n == 1
                        }
                    })
                    .count(),
            )
            .ok()?;
            let usable = hand_count(
                b.wild
                    .iter()
                    .filter(|w| w.rule != WildcardConstraint::SetsOnly)
                    .count(),
            );
            (13 - (pairs * 2 + single.min(7u8.saturating_sub(pairs))).cast_signed() - usable)
                .max(-1)
        }
        HandPattern::ThirteenOrphans if locked.is_empty() => {
            let distinct = hand_count(ORPHANS.iter().filter(|&&i| b.n[i] != 0).count());
            let pair = ORPHANS.iter().any(|&i| b.n[i] > 1);
            (13 - distinct - i8::from(pair) - wild).max(-1)
        }
        HandPattern::AnyOf(ps) => return best_estimate(ps, b, locked, wilds, table),
        HandPattern::AllOf(ps) => return conjunction_distance(ps, b, locked, wilds, table),
        HandPattern::Custom(id)
            if matches!(id.as_str(), "qing_yi_se" | "hun_yi_se" | "jiang_jiang_hu") =>
        {
            return conjunction_distance(std::slice::from_ref(p), b, locked, wilds, table)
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
            (table.start.cast_signed()
                - b.n[27..].iter().sum::<u8>().cast_signed()
                - hand_count(usable)
                - 3 * hand_count(locked.len()))
            .max(-1)
        }
        HandPattern::Custom(id) => return custom_distance(id.as_str(), b, locked, wilds, table),
        HandPattern::Not(inner) => return negated_distance(inner, b, locked, wilds, table),
        HandPattern::SevenPairs { .. }
        | HandPattern::ThirteenOrphans
        | HandPattern::FlowerHand { .. } => 99,
    })
}

fn custom_distance(
    name: &str,
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
) -> Option<i8> {
    let wild = hand_count(b.wild.len());
    Some(match name {
        "zi_shun" => honor_distance(b, locked, 4, 0, wilds, table),
        "san_jin_dao" => (2 - wild).max(-1),
        "si_hong_zhong" => (3 - wild).max(-1),
        "gen" => {
            let slots = table.slots(locked);
            (0..34)
                .filter_map(|i| {
                    let held = table.held(b, i);
                    if held >= 4 {
                        Some(-1)
                    } else if usize::from(table.declared[i]) + slots >= 4
                        && table.stock[i].saturating_add(table.wild_supply[i]) >= 4
                    {
                        Some(3 - i8::try_from(held).ok()?)
                    } else {
                        None
                    }
                })
                .min()
                .map_or(99, |root| root.max(table.deficit(b, locked)))
        }
        "yao_jiu" => {
            let terminal_or_honor = if ORPHANS.iter().any(|&i| table.held(b, i) > 0) {
                -1
            } else if table.slots(locked) > 0 && ORPHANS.iter().any(|&i| table.available(i)) {
                0
            } else {
                return Some(99);
            };
            terminal_or_honor.max(table.deficit(b, locked))
        }
        "qi_xing_bu_kao"
        | "quan_bu_kao"
        | "zu_he_long"
        | "greater_honors_and_knitted_tiles"
        | "lesser_honors_and_knitted_tiles"
        | "knitted_straight" => {
            let honors = hand_count(b.n[27..].iter().filter(|&&n| n > 0).count());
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
                    match name {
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
                                + standard_distance(
                                    &rest,
                                    locked,
                                    1,
                                    SetOptions::ANY,
                                    wilds,
                                    table.has_wildcards,
                                )
                        }
                        _ => 99,
                    }
                })
                .min()
                .unwrap_or(99)
        }
        "shi_san_lan" if locked.is_empty() => {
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
            (13 - wild - count - hand_count(b.n[27..].iter().filter(|&&n| n > 0).count())).max(-1)
        }
        "shi_san_lan" => 99,
        _ => {
            // Extra requirements such as a quad or four calls can only
            // increase the distance to the underlying structural shape.
            let shape = match name {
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
                // The solver rejects all other custom shapes, including
                // mo_bao, which is awarded only at scoring time.
                _ => return Some(99),
            };
            if matches!(name, "qing_qi_dui" | "qing_long_qi_dui" | "qing_dui") {
                return conjunction_distance(
                    &[shape, HandPattern::Custom("qing_yi_se".into())],
                    b,
                    locked,
                    wilds,
                    table,
                );
            }
            return distance(&shape, b, locked, wilds, table);
        }
    })
}

#[derive(Clone, Copy)]
struct QuadFace {
    // Printed jokers have no natural face and can only use their own fifth.
    face: Option<usize>,
    locked: bool,
    own_fifth: bool,
    need_slots: usize,
}

struct QuadSearch<'a> {
    uncapped: &'a [QuadFace],
    wild_supply: &'a Counts,
    limits: &'a [usize],
    held_cfg: Vec<usize>,
    used_cfg: Vec<usize>,
    drawn_cfg: Vec<usize>,
    total_quads: usize,
    deficit: i8,
    best: i8,
}

impl QuadSearch<'_> {
    fn search(
        &mut self,
        idx: usize,
        slots_left: usize,
        extended: usize,
        ext_draws: usize,
        held_wild: &mut [TableWild],
        deck_wild: &mut [TableWild],
    ) {
        let Some(&q) = self.uncapped.get(idx) else {
            // One exchange can break a quad and extend another. The winning
            // draw can supply the last fifth without a prior exchange.
            // A drawn extension can displace a held sibling from its
            // allowance, even if that sibling extends no quad.
            let evictions: usize = self
                .held_cfg
                .iter()
                .zip(&self.drawn_cfg)
                .zip(self.limits)
                .map(|((&h, &d), &limit)| h.saturating_add(d).saturating_sub(limit))
                .sum();
            let removals = hand_count(self.total_quads - extended + evictions);
            let draw_bound = hand_count(ext_draws) - 1;
            self.best = self
                .best
                .min((self.deficit + removals).max(draw_bound).max(-1));
            return;
        };
        if !q.locked {
            self.search(
                idx + 1,
                slots_left,
                extended,
                ext_draws,
                held_wild,
                deck_wild,
            );
        }
        let Some(slots) = slots_left.checked_sub(q.need_slots) else {
            return;
        };

        // A locked face has no discard branch. Each successful path must
        // cover it with its own fifth or a distinct compatible wildcard.
        let deck_face = q.face.filter(|&i| self.wild_supply[i] > 0);
        let mut extend =
            |held: &mut [TableWild], deck: &mut [TableWild], cfg: Option<usize>, draw| {
                if let Some(k) = cfg {
                    if self.used_cfg[k] >= self.limits[k] {
                        return;
                    }
                    self.used_cfg[k] += 1;
                    self.drawn_cfg[k] += draw;
                }
                self.search(idx + 1, slots, extended + 1, ext_draws + draw, held, deck);
                if let Some(k) = cfg {
                    self.used_cfg[k] -= 1;
                    self.drawn_cfg[k] -= draw;
                }
            };
        if let Some(face) = q.face {
            for_matching_wild(held_wild, face, |rest, cfg| extend(rest, deck_wild, cfg, 0));
        }
        if q.own_fifth {
            extend(held_wild, deck_wild, None, 1);
        }
        if let Some(face) = deck_face {
            for_matching_wild(deck_wild, face, |rest, cfg| extend(held_wild, rest, cfg, 1));
        }
    }
}

// Try each eligible domain and allowance once, reserving that copy for this face.
fn for_matching_wild(
    wilds: &mut [TableWild],
    face: usize,
    mut visit: impl FnMut(&mut [TableWild], Option<usize>),
) {
    for i in 0..wilds.len() {
        let tw = wilds[i];
        if !tw.wild.permits(face, false) || wilds[..i].contains(&tw) {
            continue;
        }
        wilds.swap(0, i);
        visit(&mut wilds[1..], tw.cfg);
        wilds.swap(0, i);
    }
}

// Standalone predicates can inspect printed jokers, while conjunctions
// can test represented faces. A Fly can even turn a four-copy root into
// five copies. Leave uncertain negations to the exact wait and win checks.
fn negated_distance(
    inner: &HandPattern,
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
) -> Option<i8> {
    match inner {
        HandPattern::Custom(id) if id.as_str() == "gen" => {
            // A called Fly adds a copy only to the face it represents.
            let fly_bonus = |i: usize| table.declared[i].saturating_sub(table.physical_declared[i]);
            let capped = |i: usize| {
                let supply = table.stock[i].saturating_add(fly_bonus(i));
                if table.in_conjunction {
                    supply.saturating_add(table.wild_supply[i]) <= 4
                } else {
                    supply <= 4
                }
            };
            let concealed = if table.in_conjunction {
                &b.n
            } else {
                &table.printed
            };
            if (0..34).any(|i| table.declared[i] == 4 && capped(i)) {
                return Some(99);
            }
            let mut capped_quads = 0;
            let mut uncapped = Vec::new();
            for (i, &held) in concealed.iter().enumerate() {
                if held + table.declared[i] != 4 {
                    continue;
                }
                if capped(i) {
                    capped_quads += 1;
                } else {
                    uncapped.push(QuadFace {
                        face: Some(i),
                        locked: table.declared[i] == 4,
                        own_fifth: table.stock[i].saturating_add(fly_bonus(i)) > 4,
                        need_slots: 5 - usize::from(table.declared[i]),
                    });
                }
            }
            if !table.in_conjunction {
                capped_quads += isize::from(table.capped_joker_quads).cast_unsigned();
                uncapped.extend(std::iter::repeat_n(
                    QuadFace {
                        face: None,
                        locked: false,
                        own_fifth: true,
                        need_slots: 5,
                    },
                    usize::from(table.uncapped_joker_quads),
                ));
            }
            uncapped.sort_by_key(|q| !q.locked);

            let (mut held_wild, mut deck_wild) = if table.in_conjunction {
                (wilds.held.clone(), wilds.deck.clone())
            } else {
                (Vec::new(), Vec::new())
            };
            // Conjunction filtering already charged discarded wildcards in the deficit.
            let mut held_cfg = vec![0; wilds.limits.len()];
            for k in held_wild.iter().filter_map(|tw| tw.cfg) {
                held_cfg[k] += 1;
            }
            let mut search = QuadSearch {
                uncapped: &uncapped,
                wild_supply: &table.wild_supply,
                limits: &wilds.limits,
                held_cfg,
                used_cfg: vec![0; wilds.limits.len()],
                drawn_cfg: vec![0; wilds.limits.len()],
                total_quads: capped_quads + uncapped.len(),
                deficit: table.deficit(b, locked),
                best: 99,
            };
            search.search(0, table.slots(locked), 0, 0, &mut held_wild, &mut deck_wild);
            if search.best > 0 || uncapped.is_empty() {
                Some(search.best)
            } else {
                None
            }
        }
        HandPattern::Custom(id) if id.as_str() == "yao_jiu" => {
            if ORPHANS.iter().any(|&i| table.declared[i] > 0) {
                return Some(99);
            }
            // Standalone negation checks printed faces, including wildcards.
            // Conjunctions retain only wildcards able to represent a simple.
            let allowed_simples = if table.in_conjunction {
                (0..27)
                    .filter(|&i| !face(i).is_terminal_or_honor())
                    .map(|i| b.n[i].cast_signed())
                    .sum::<i8>()
                    + hand_count(b.wild.len())
            } else {
                table.printed_simples
            };
            let needed = table.start.cast_signed() - 3 * hand_count(locked.len()) - allowed_simples;
            if needed >= 0
                && !table.has_wildcards
                && !(0..27).any(|i| !face(i).is_terminal_or_honor() && table.available(i))
            {
                return Some(99);
            }
            Some(needed.max(-1))
        }
        HandPattern::SetsAndPair { .. }
        | HandPattern::SevenPairs { .. }
        | HandPattern::ThirteenOrphans
        | HandPattern::AllHonors
        | HandPattern::FlowerHand { .. }
        | HandPattern::AllOf(_)
        | HandPattern::AnyOf(_)
        | HandPattern::Not(_)
        | HandPattern::Custom(_) => None,
    }
}

fn conjunction_distance(
    ps: &[HandPattern],
    b: &Bag,
    locked: &[SetGroup],
    wilds: &WildSupply,
    table: &TableStock,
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
    let simples = ps.iter().any(|q| {
        matches!(q, HandPattern::Not(inner)
            if matches!(inner.as_ref(), HandPattern::Custom(id) if id.as_str() == "yao_jiu"))
    });
    if simples && honors {
        return Some(99);
    }
    if (pure && (mixed || honors)) || (mixed && (honors || jiang)) || (jiang && honors) {
        return Some(99);
    }
    let constrained = |suit| {
        let allows = |t: TileKind| {
            (!pure || t.suit() == Some(suit))
                && (!mixed || t.suit() == Some(suit) || t.is_honor())
                && (!jiang || matches!(t.rank(), Some(2 | 5 | 8)))
                && (!honors || t.is_honor())
                && (!simples || !t.is_terminal_or_honor())
        };
        if (simples && ORPHANS.iter().any(|&i| table.declared[i] > 0))
            || locked.iter().any(|g| match *g {
                SetGroup::Sequence(t) => jiang || !allows(t),
                SetGroup::Triplet(t) | SetGroup::Kong(t) => !allows(t),
            })
        {
            return Some(99);
        }
        let mut filtered = b.clone();
        let mut table = *table;
        table.in_conjunction = true;
        for (i, n) in filtered.n.iter_mut().enumerate() {
            if !allows(face(i)) {
                *n = 0;
                table.stock[i] = 0;
                table.wild_supply[i] = 0;
            }
        }
        let allowed_wild = |w: &Wild| (0..34).any(|i| allows(face(i)) && w.permits(i, false));
        filtered.wild.retain(allowed_wild);
        let mut filtered_wilds = wilds.clone();
        filtered_wilds.held.retain(|tw| allowed_wild(&tw.wild));
        ps.iter()
            .filter_map(|q| match q {
                HandPattern::Custom(id)
                    if matches!(id.as_str(), "qing_yi_se" | "hun_yi_se" | "jiang_jiang_hu") =>
                {
                    Some(table.deficit(&filtered, locked).max(-1))
                }
                HandPattern::SetsAndPair { .. }
                | HandPattern::SevenPairs { .. }
                | HandPattern::ThirteenOrphans
                | HandPattern::AllHonors
                | HandPattern::FlowerHand { .. }
                | HandPattern::AllOf(_)
                | HandPattern::AnyOf(_)
                | HandPattern::Not(_)
                | HandPattern::Custom(_) => distance(q, &filtered, locked, &filtered_wilds, &table),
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
    wilds: &WildSupply,
    table: &TableStock,
) -> i8 {
    honor_distance_with_wall(b, locked, sets, offset, wilds, table, table.natural_honors)
}

fn honor_distance_with_wall(
    b: &Bag,
    locked: &[SetGroup],
    sets: u8,
    offset: usize,
    wilds: &WildSupply,
    table: &TableStock,
    natural: [u8; 7],
) -> i8 {
    if sets as usize <= locked.len() {
        return 99;
    }
    let mut best = 99;
    for (i, group) in HONOR_RUNS.iter().enumerate().skip(offset) {
        // Even a wildcard may only represent a playable face.
        if group.iter().any(|&t| table.stock[t] == 0) {
            continue;
        }
        let mut rest = b.clone();
        let mut missing = Vec::new();
        for &t in group {
            if rest.n[t] > 0 {
                rest.n[t] -= 1;
            } else {
                missing.push(t);
            }
        }
        let mut score =
            |remaining_rest: &Bag, remaining_wilds: &WildSupply, remaining_natural, cost| {
                let standard_cost = standard_distance(
                    remaining_rest,
                    locked,
                    sets - 1,
                    SetOptions::ANY,
                    remaining_wilds,
                    table.has_wildcards,
                );
                best = best.min(cost + standard_cost);
                if missing.len() < 3 && cost <= best {
                    let more = honor_distance_with_wall(
                        remaining_rest,
                        locked,
                        sets - 1,
                        i,
                        remaining_wilds,
                        table,
                        remaining_natural,
                    );
                    best = best.min(cost + more);
                }
            };
        assign_honor_missing(&missing, &rest, wilds, natural, 0, &mut score);
    }
    best
}

// Visit each feasible remainder after filling the missing faces of one run.
fn assign_honor_missing(
    missing: &[usize],
    rest: &Bag,
    wilds: &WildSupply,
    mut natural: [u8; 7],
    cost: i8,
    visit: &mut impl FnMut(&Bag, &WildSupply, [u8; 7], i8),
) {
    let Some((&face, more)) = missing.split_first() else {
        return visit(rest, wilds, natural, cost);
    };

    // Both spending and discarding a held copy must preserve the sorted
    // correspondence between the bag and the physical supply.
    let remove_held = |next: &mut WildSupply, j: usize| {
        let mut bag = rest.clone();
        bag.wild.remove(j);
        next.held.remove(j);
        bag
    };
    for (j, &tw) in wilds.held.iter().enumerate() {
        if !tw.wild.permits(face, false) || wilds.held[..j].contains(&tw) {
            continue;
        }
        let mut next = wilds.clone();
        let bag = remove_held(&mut next, j);
        if let Some(k) = tw.cfg {
            next.limits[k] = next.limits[k].saturating_sub(1);
        }
        assign_honor_missing(more, &bag, &next, natural, cost, visit);
    }

    // A natural draw costs the same as drawing a joker and leaves every
    // wildcard allowance available to the rest of the hand.
    if natural[face - 27] > 0 {
        natural[face - 27] -= 1;
        return assign_honor_missing(more, rest, wilds, natural, cost + 1, visit);
    }
    for (j, &tw) in wilds.deck.iter().enumerate() {
        if !tw.wild.permits(face, false) || wilds.deck[..j].contains(&tw) {
            continue;
        }
        let mut next = wilds.clone();
        next.deck.remove(j);
        if let Some(k) = tw.cfg {
            let Some(limit) = wilds.limits[k].checked_sub(1) else {
                continue;
            };
            next.limits[k] = limit;
            // At the limit, the draw must displace a held sibling. Different
            // slots in the same configuration can serve different faces.
            if wilds.held.iter().filter(|h| h.cfg == Some(k)).count() > limit {
                for (d, &held) in wilds.held.iter().enumerate() {
                    if held.cfg != Some(k) || wilds.held[..d].contains(&held) {
                        continue;
                    }
                    let mut exchanged = next.clone();
                    let bag = remove_held(&mut exchanged, d);
                    assign_honor_missing(more, &bag, &exchanged, natural, cost + 1, visit);
                }
                continue;
            }
        }
        assign_honor_missing(more, rest, &next, natural, cost + 1, visit);
    }
}

struct SetOptions<'a> {
    run: bool,
    pung: bool,
    pair_ranks: Option<&'a [u8]>,
}

impl SetOptions<'_> {
    const ANY: Self = Self {
        run: true,
        pung: true,
        pair_ranks: None,
    };
}

fn standard_distance(
    b: &Bag,
    locked: &[SetGroup],
    sets: u8,
    options: SetOptions<'_>,
    wilds: &WildSupply,
    has_wildcards: bool,
) -> i8 {
    let SetOptions {
        run,
        pung,
        pair_ranks,
    } = options;
    let Ok(called) = u8::try_from(locked.len()) else {
        return 99;
    };
    let Some(left) = sets.checked_sub(called) else {
        return 99;
    };
    if locked.iter().any(|g| {
        if matches!(g, SetGroup::Sequence(_)) {
            !run
        } else {
            !pung
        }
    }) {
        return 99;
    }
    let score = |quad_usable, held: &[Wild]| {
        Distance {
            run,
            pung,
            pair_ranks,
            best: 0,
            quad_usable,
        }
        .missing(b.n, left, true, held, 0..34)
            - 1
    };
    let quads: Vec<_> = (0..34)
        .filter(|&i| b.n[i] == 4 && (!run || i >= 27))
        .collect();
    if quads.is_empty() || !pung || !has_wildcards {
        return score([0; 34], &b.wild);
    }

    let mut best = 99;
    wilds.for_retained(&quads, |retained| {
        let held: Vec<_> = retained.iter().map(|tw| tw.wild).collect();
        for cap in wilds.quad_caps(&quads, retained) {
            let mut usable = [0; 34];
            for (&q, n) in quads.iter().zip(cap) {
                usable[q] = n;
            }
            best = best.min(score(usable, &held));
        }
    });
    best
}

impl WildSupply {
    // Dropping a held joker can only help if a draw for a quad competes
    // for its allowance. Try each multiplicity of those jokers once.
    fn for_retained(&self, quads: &[usize], mut visit: impl FnMut(&[TableWild])) {
        fn choose(
            groups: &[(TableWild, usize)],
            held: &mut Vec<TableWild>,
            visit: &mut impl FnMut(&[TableWild]),
        ) {
            let Some((&(tw, count), rest)) = groups.split_first() else {
                return visit(held);
            };
            let fixed = held.len();
            for keep in 0..=count {
                held.resize(fixed + keep, tw);
                choose(rest, held, visit);
            }
            held.truncate(fixed);
        }

        let mut demand = vec![0; self.limits.len()];
        let draws = self
            .deck
            .iter()
            .filter(|tw| quads.iter().any(|&q| tw.wild.permits(q, false)));
        for k in self.held.iter().chain(draws).filter_map(|tw| tw.cfg) {
            demand[k] += 1;
        }
        let mut held = Vec::new();
        let mut groups: Vec<(TableWild, usize)> = Vec::new();
        for &tw in &self.held {
            if tw.cfg.is_none_or(|k| demand[k] <= self.limits[k]) {
                held.push(tw);
            } else if let Some((_, count)) = groups.iter_mut().find(|(w, _)| *w == tw) {
                *count += 1;
            } else {
                groups.push((tw, 1));
            }
        }
        choose(&groups, &mut held, &mut visit);
    }

    // Reserve all retained copies before splitting the hand into domains.
    // Only deck choices spend additional allowance during assignment.
    fn quad_caps(&self, quads: &[usize], retained: &[TableWild]) -> Vec<Vec<u8>> {
        let mut remaining = self.limits.clone();
        let mut pool = self.deck.clone();
        for &tw in retained {
            if let Some(k) = tw.cfg {
                remaining[k] -= 1;
            }
            pool.push(TableWild { cfg: None, ..tw });
        }
        let mut caps = Vec::new();
        assign_quads(
            quads,
            0,
            &mut pool,
            &mut remaining,
            &mut vec![0; quads.len()],
            &mut caps,
        );
        caps
    }
}

fn assign_quads(
    quads: &[usize],
    i: usize,
    pool: &mut [TableWild],
    remaining: &mut [usize],
    cap: &mut [u8],
    caps: &mut Vec<Vec<u8>>,
) {
    // More capacity only adds options to Distance::walk. Discard a prefix
    // if even two jokers on every remaining quad cannot improve a known cap.
    let covers = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(x, y)| x >= y);
    if caps
        .iter()
        .any(|c| covers(&c[..i], &cap[..i]) && c[i..].iter().all(|&n| n == 2))
    {
        return;
    }
    let Some(&face) = quads.get(i) else {
        caps.retain(|c| !covers(cap, c));
        caps.push(cap.to_vec());
        return;
    };
    if cap[i] < 2 {
        for_matching_wild(pool, face, |rest, cfg| {
            if let Some(k) = cfg {
                if remaining[k] == 0 {
                    return;
                }
                remaining[k] -= 1;
            }
            cap[i] += 1;
            assign_quads(quads, i, rest, remaining, cap, caps);
            cap[i] -= 1;
            if let Some(k) = cfg {
                remaining[k] += 1;
            }
        });
    }
    assign_quads(quads, i + 1, pool, remaining, cap, caps);
}

// Maximize the number of tiles retained in a legal target. Each branch uses
// the lowest remaining face exactly once, as part of a set, partial set, pair
// or singleton. Skipped singletons can still start otherwise empty sets.
struct Distance<'a> {
    run: bool,
    pung: bool,
    pair_ranks: Option<&'a [u8]>,
    best: u8,
    quad_usable: Counts,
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
        let slots = 3 * sets.cast_signed() + 2 * i8::from(head);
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
            return (slots - self.best.cast_signed() - hand_count(wild.len())).max(0);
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
                    let usable = self.quad_usable[i];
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
    use super::super::{standard, winning_tiles};
    use super::*;
    use mahjong_types::{
        BonusConfig, BonusRole, ChangePolicy, Clause, Dragon, EditionStatus, Effect, Hook,
        JokerSlot, MeldId, MeldKind, Predicate, Rule, Ruleset, SeatCount, SeatId, WildcardConfig,
        Wind,
    };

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

    const STANDARD_TABLE: TableStock = TableStock {
        start: 13,
        printed_simples: 0,
        printed: [0; 34],
        in_conjunction: false,
        capped_joker_quads: 0,
        uncapped_joker_quads: 0,
        physical_declared: [0; 34],
        declared: [0; 34],
        stock: [4; 34],
        natural_honors: [0; 7],
        wild_supply: [0; 34],
        has_wildcards: false,
    };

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
            assert_eq!(
                distance(&alias, &b, &[], &WildSupply::default(), &STANDARD_TABLE),
                Some(7)
            );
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
        let estimate = |id: &str| {
            distance(
                &HandPattern::Custom(id.into()),
                &hand,
                &[],
                &WildSupply::default(),
                &STANDARD_TABLE,
            )
        };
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
            assert_eq!(
                conjunction_distance(&pair, &hand, &[], &WildSupply::default(), &STANDARD_TABLE),
                Some(99)
            );
        }
    }

    #[test]
    fn gen_counts_each_copy_and_beats_a_more_distant_standard_shape() {
        use HandPattern::*;
        let mut rules = rules();
        let mut tiles = [0, 0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 27, 1].map(face);
        rules.winning.accepted_shapes = vec![standard(4)];
        assert_eq!(shanten(&rules, &tiles[..13], &[], None), 3);
        let root = Custom("gen".into());
        for shapes in [
            vec![standard(4), root.clone()],
            vec![AnyOf(vec![root.clone(), AnyOf(vec![standard(4)])])],
        ] {
            rules.winning.accepted_shapes = shapes;
            let score = |hand: &[TileKind]| shanten(&rules, hand, &[], None);
            assert_eq!((score(&tiles[..13]), score(&tiles)), (1, 1));
        }
        rules.winning.accepted_shapes = vec![root];
        assert_eq!(shanten(&rules, &tiles[1..], &[], None), 2);
        tiles[12] = face(0);
        tiles[13] = face(0);
        assert_eq!(shanten(&rules, &tiles[..13], &[], None), 0);
        assert_eq!(shanten(&rules, &tiles, &[], None), -1);
    }

    fn call(kind: MeldKind, faces: [usize; 3]) -> Meld {
        Meld {
            id: MeldId(faces[0] as u16),
            kind,
            tiles: faces.map(face).to_vec(),
            from: Some(SeatId::SOUTH),
            claimed_tile: Some(face(faces[0])),
            concealed: false,
        }
    }

    #[test]
    fn gen_counts_declared_faces_and_requires_room_for_the_rest() {
        let mut rules = rules();
        rules.winning.accepted_shapes = vec![HandPattern::Custom("gen".into())];
        let hand = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 0].map(face);
        let pong = [call(MeldKind::Pong, [0; 3])];
        assert_eq!(shanten(&rules, &hand[..10], &pong, None), 0);
        assert_eq!(shanten(&rules, &hand, &pong, None), -1);
        let chis = [0, 3, 9, 18].map(|i| call(MeldKind::Chi, [i, i + 1, i + 2]));
        // The last face of the first chi pairs with the concealed 3-wan.
        assert_eq!(shanten(&rules, &hand[..10], &chis[..1], None), 1);
        // Four disjoint runs leave only two concealed slots.
        assert_eq!(shanten(&rules, &[face(27)], &chis, None), 99);
    }

    #[test]
    fn gen_ignores_a_pair_without_four_copies_in_stock() {
        let mut rules = rules();
        rules.winning.accepted_shapes = vec![HandPattern::Custom("gen".into())];
        let hand = [1, 1, 0, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17].map(face);
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
        rules.setup.tile_inventory = TileInventorySpec::Sanma108;
        // Sanma omits 2-wan. Only the singletons can reach four.
        assert_eq!(shanten(&rules, &hand, &[], None), 2);
    }

    #[test]
    fn gen_limits_wild_supply_and_never_counts_the_printed_face_twice() {
        let mut rules = rules();
        rules.winning.accepted_shapes = vec![HandPattern::Custom("gen".into())];
        let wild = face(1);
        // Eleven singletons keep the hand full without adding another quad target.
        let mut stock = vec![(face(0), 2), (wild, 2)];
        stock.extend((9..20).map(|i| (face(i), 1)));
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        rules.setup.wildcards = vec![WildcardConfig {
            wildcards: vec![wild],
            constraint: WildcardConstraint::RestrictedSuit(Suit::Wan),
            dynamic_indicator: None,
            max_per_hand: Some(1),
            no_wildcard_bonus_fan: None,
        }];
        let pair = [0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19].map(face);
        assert_eq!(shanten(&rules, &pair, &[], None), 99);
        rules.setup.wildcards[0].max_per_hand = Some(2);
        let mut with_wild = pair;
        with_wild[1] = wild;
        assert_eq!(shanten(&rules, &with_wild, &[], None), 1);
        rules.setup.wildcards[0].constraint = WildcardConstraint::HonorOnly;
        assert_eq!(shanten(&rules, &pair, &[], None), 99);
        rules.setup.wildcards.clear();
        assert_eq!(shanten_with_wildcards(&rules, &pair, &[], None, &[wild]), 1);
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![(wild, 2)]);
        assert_eq!(
            shanten_with_wildcards(&rules, &[wild], &[], None, &[wild]),
            99
        );
    }

    #[test]
    fn yao_jiu_needs_a_held_or_drawable_terminal_or_honor() {
        use HandPattern::*;
        let mut rules = rules();
        let yao = Custom("yao_jiu".into());
        rules.winning.accepted_shapes = vec![yao.clone()];
        let mut tiles = [1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15, 8].map(face);
        assert_eq!(shanten(&rules, &tiles[..13], &[], None), 0);
        assert_eq!(shanten(&rules, &tiles, &[], None), -1);
        tiles[13] = face(27);
        assert_eq!(shanten(&rules, &tiles, &[], None), -1);
        let chi = [call(MeldKind::Chi, [6, 7, 8])];
        assert_eq!(shanten(&rules, &tiles[..11], &chi, None), -1);
        rules.setup.tile_inventory =
            TileInventorySpec::Custom(tiles[..13].iter().map(|&t| (t, 4)).collect());
        assert_eq!(shanten(&rules, &tiles[..13], &[], None), 99);
        // Wild supply permits a zero estimate, but the exact check rejects
        // a represented terminal when the inventory contains only simples.
        let dynamic = [face(7)];
        tiles[6] = face(1);
        let hand = &tiles[..13];
        let b = bag(hand, &[], &dynamic).unwrap();
        let (table, wilds) = table_stock(&rules, hand, &[], None, &dynamic, false);
        assert_eq!(distance(&yao, &b, &[], &wilds, &table), Some(0));
        rules.winning.accepted_shapes = vec![AllOf(vec![yao.clone()])];
        assert_eq!(shanten_with_wildcards(&rules, hand, &[], None, &dynamic), 1);
        rules.setup.tile_inventory = TileInventorySpec::Standard136;
        assert_eq!(shanten_with_wildcards(&rules, hand, &[], None, &dynamic), 0);
        rules.winning.accepted_shapes = vec![AllOf(vec![yao, Custom("jiang_jiang_hu".into())])];
        assert_eq!(shanten(&rules, hand, &[], None), 99);
        assert_eq!(
            shanten_with_wildcards(&rules, hand, &[], None, &dynamic),
            99
        );
    }

    #[test]
    fn missing_suit_and_auto_replacement_remove_the_last_gen_targets() {
        let mut rules = rules();
        rules.winning.accepted_shapes = vec![HandPattern::Custom("gen".into())];
        let mut stock = vec![(face(0), 4), (face(27), 4)];
        stock.extend((10..17).map(|i| (face(i), 2)));
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        rules.setup.bonuses.push(BonusConfig {
            bonus_tiles: vec![face(27)],
            role: BonusRole::HonorAsBonus,
            auto_replace: true,
            allow_discard: false,
            flower_win_min: None,
            score_per_bonus: 0,
            counts_toward_minimum: false,
        });
        let hand = [10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16].map(face);
        assert_eq!(shanten(&rules, &hand, &[], None), 3);
        assert_eq!(shanten(&rules, &hand, &[], Some(Suit::Wan)), 99);
    }

    #[test]
    fn an_unknown_alternative_cannot_force_an_honors_bound_or_hide_a_standard_wait() {
        use HandPattern::*;
        let wilds = WildSupply::default();
        let mut tiles = [1, 2, 3, 4, 5, 6, 7, 8, 9, 5]
            .map(|n| TileKind::suited(Suit::Wan, n))
            .to_vec();
        tiles.extend([TileKind::Wind(Wind::East); 3]);
        let hand = bag(&tiles, &[], &[]).unwrap();
        let unknown = Not(Box::new(AllOf(vec![AllHonors])));
        assert_eq!(
            distance(&unknown, &hand, &[], &wilds, &STANDARD_TABLE),
            None
        );
        let alternatives = AnyOf(vec![AllHonors, unknown.clone()]);
        assert_eq!(
            distance(&alternatives, &hand, &[], &wilds, &STANDARD_TABLE),
            None
        );
        let shapes = [AnyOf(vec![unknown.clone(), standard(4)])];
        assert_eq!(
            best_estimate(&shapes, &hand, &[], &wilds, &STANDARD_TABLE),
            None
        );

        let mut rules = rules();
        let mixed = |other| {
            AllOf(vec![
                AnyOf(vec![standard(4), other]),
                Custom("hun_yi_se".into()),
            ])
        };
        let mut complete = tiles.clone();
        complete.push(TileKind::suited(Suit::Wan, 5));
        for shapes in [
            vec![mixed(Custom("qi_dui".into()))],
            vec![mixed(Custom("gen".into()))],
            vec![mixed(unknown.clone())],
            vec![mixed(unknown.clone()), ThirteenOrphans],
        ] {
            // The mixed flush alone supplies a zero lower bound, even
            // when an alternative inside the conjunction is unknown.
            assert_eq!(
                best_estimate(&shapes, &hand, &[], &wilds, &STANDARD_TABLE),
                Some(0)
            );
            rules.winning.accepted_shapes = shapes;
            assert_eq!(shanten(&rules, &tiles, &[], None), 0);
            assert_eq!(shanten(&rules, &complete, &[], None), -1);
        }

        rules.winning.accepted_shapes = vec![standard(4), unknown];
        let scattered = two_replacements();
        assert_eq!(shanten(&rules, &scattered, &[], None), 0);
        let mut drawn = scattered.to_vec();
        drawn.push(face(29));
        assert_eq!(shanten(&rules, &drawn, &[], None), -1);
        // With only honors available, negation cannot win. Seven distinct
        // pairs are also too far from four sets to leave a standard wait.
        rules.setup.tile_inventory =
            TileInventorySpec::Custom((27..34).map(|i| (face(i), 4)).collect());
        let honors = [27, 28, 29, 30, 31, 32, 33, 27, 28, 29, 30, 31, 32, 33].map(face);
        assert_eq!(shanten(&rules, &honors[..9], &[], None), 1);
        // Even after one replacement, at most one triplet is complete.
        for len in [13, 14] {
            assert_eq!(shanten(&rules, &honors[..len], &[], None), 2);
        }
    }

    fn fly_rules() -> ResolvedRuleset {
        let mut rules = rules();
        rules.setup.tile_inventory = TileInventorySpec::Malaysian3p84;
        let fly = TileKind::Joker(JokerSlot::General);
        rules.setup.wildcards = vec![WildcardConfig {
            wildcards: vec![fly],
            constraint: WildcardConstraint::AnyPlayable,
            dynamic_indicator: None,
            max_per_hand: Some(4),
            no_wildcard_bonus_fan: None,
        }];
        rules
    }

    #[test]
    fn fly_calls_supply_represented_faces_for_gen_and_yao_jiu() {
        use HandPattern::*;
        let mut rules = fly_rules();
        let fly = TileKind::Joker(JokerSlot::General);
        let mut pong = call(MeldKind::Pong, [27; 3]);
        pong.tiles[2] = fly;
        let mut chi = call(MeldKind::Chi, [12, 13, 14]);
        chi.tiles[2] = fly;
        // Only 345p supplies a third 3p and only 456p supplies a third 6p.
        rules.winning.accepted_shapes = vec![Custom("gen".into())];
        for (meld, target, pair) in [
            (&pong, 27, [28, 29]),
            (&chi, 11, [11; 2]),
            (&chi, 14, [14; 2]),
        ] {
            let mut hand = [9, 10, 15, 16, 17, 30, 31, 32].map(face).to_vec();
            hand.extend(pair.map(face));
            let calls = std::slice::from_ref(meld);
            assert_eq!(shanten(&rules, &hand, calls, None), 0);
            hand.push(face(target));
            assert_eq!(shanten(&rules, &hand, calls, None), -1);
        }
        rules.winning.accepted_shapes = vec![Custom("yao_jiu".into())];
        let hand = [10, 11, 12, 13, 14, 15, 16, 10, 11, 12, 13].map(face);
        assert_eq!(shanten(&rules, &hand, &[pong], None), -1);
        assert_eq!(shanten(&rules, &hand, std::slice::from_ref(&chi), None), 0);
        // A second call of 23p can represent 123p or 234p independently.
        let mut edge = call(MeldKind::Chi, [10, 11, 12]);
        edge.tiles[2] = fly;
        let calls = [chi, edge];
        let variants = declared_variants(&calls, true).unwrap();
        assert_eq!(variants.len(), 4);
        assert_eq!(shanten(&rules, &hand[..8], &calls, None), -1);
        rules.winning.accepted_shapes = vec![Not(Box::new(Custom("yao_jiu".into())))];
        assert_eq!(shanten(&rules, &hand[..8], &calls, None), -1);
        // Two exposed Fly leave only two physical wildcards.
        assert_eq!(shanten(&rules, &[fly; 3], &calls, None), 99);
        let (_, wilds) = table_stock(&rules, &hand[..8], &calls, None, &[], true);
        assert_eq!(wilds.held.len() + wilds.deck.len(), 2);
    }

    #[test]
    fn all_simples_counts_removals_and_filters_standard_groups() {
        use HandPattern::*;
        let mut rules = rules();
        let simples = Not(Box::new(Custom("yao_jiu".into())));
        let hand = two_replacements();
        rules.winning.accepted_shapes = vec![simples.clone()];
        assert_eq!(shanten(&rules, &hand, &[], None), 6);
        let terminal = [call(MeldKind::Pong, [0; 3])];
        let low = [call(MeldKind::Chi, [0, 1, 2])];
        let high = [call(MeldKind::Chi, [6, 7, 8])];
        for calls in [&terminal, &low, &high] {
            assert_eq!(shanten(&rules, &hand[..10], calls, None), 99);
        }
        let middle = [call(MeldKind::Chi, [1, 2, 3])];
        // Seven concealed simples and one locked run leave three replacements.
        assert_eq!(shanten(&rules, &hand[..10], &middle, None), 3);
        rules.winning.accepted_shapes.push(standard(4));
        let mut drawn = hand.to_vec();
        drawn.push(face(9));
        assert_eq!(
            (
                shanten(&rules, &hand, &[], None),
                shanten(&rules, &drawn, &[], None)
            ),
            (2, 1)
        );

        rules.winning.accepted_shapes = vec![AllOf(vec![standard(4), simples.clone()])];
        // Three complete simple runs, two isolated simples and a terminal pair.
        // Replacing both terminals is necessary to leave a standard wait.
        let mixed = [1, 2, 3, 4, 5, 6, 10, 11, 12, 19, 25, 0, 0].map(face);
        assert_eq!(shanten(&rules, &mixed, &[], None), 2);
        // The terminal triplet cannot be retained. Four incomplete runs and
        // a singleton for the pair keep only nine of the scattered simples.
        let scattered = [0, 0, 0, 1, 3, 5, 7, 10, 12, 14, 16, 19, 21].map(face);
        assert_eq!(shanten(&rules, &scattered, &[], None), 4);
        for calls in [&terminal, &low, &high] {
            assert_eq!(shanten(&rules, &mixed[..10], calls, None), 99);
        }
        rules.winning.accepted_shapes = vec![AllOf(vec![AllHonors, simples.clone()])];
        assert_eq!(shanten(&rules, &hand, &[], None), 99);
        rules.winning.accepted_shapes = vec![simples];
        rules.setup.tile_inventory =
            TileInventorySpec::Custom((27..34).map(|i| (face(i), 4)).collect());
        assert_eq!(shanten(&rules, &hand, &[], None), 99);
        // Dynamic East still counts as a printed honor alongside the other five.
        assert_eq!(
            shanten_with_wildcards(&rules, &hand, &[], None, &[face(27)]),
            6
        );
    }

    fn red_dragon_rules() -> ResolvedRuleset {
        let mut rules = rules();
        rules.setup.wildcards = vec![WildcardConfig {
            wildcards: vec![TileKind::Dragon(Dragon::Red)],
            constraint: WildcardConstraint::AnyPlayable,
            dynamic_indicator: None,
            max_per_hand: Some(4),
            no_wildcard_bonus_fan: None,
        }];
        rules
    }

    #[test]
    fn all_simples_checks_printed_wildcards_only_outside_a_conjunction() {
        use HandPattern::*;
        let simples = Not(Box::new(Custom("yao_jiu".into())));
        for (mut rules, wildcard, dynamic, standalone) in [
            (
                red_dragon_rules(),
                TileKind::Dragon(Dragon::Red),
                vec![],
                (2, 1),
            ),
            (rules(), face(27), vec![face(27)], (2, 1)),
            (rules(), face(0), vec![face(0)], (2, 1)),
            (rules(), face(16), vec![face(16)], (0, -1)),
        ] {
            // Four simple runs after drawing 4-tiao. Both wildcards can form the pair.
            let mut hand = [1, 2, 3, 4, 5, 6, 10, 11, 12, 19, 20, 0, 0, 21].map(face);
            hand[11..13].fill(wildcard);
            for (shape, expected) in [
                (simples.clone(), standalone),
                (AllOf(vec![standard(4), simples.clone()]), (0, -1)),
            ] {
                rules.winning.accepted_shapes = vec![shape];
                let score = |n| shanten_with_wildcards(&rules, &hand[..n], &[], None, &dynamic);
                assert_eq!((score(13), score(14)), expected, "{wildcard:?}");
            }
        }
    }

    #[test]
    fn standalone_all_simples_accepts_printed_honor_only_jokers() {
        use HandPattern::*;
        let mut rules = rules();
        let simples = Not(Box::new(Custom("yao_jiu".into())));
        rules.winning.accepted_shapes = vec![simples.clone()];
        rules.setup.tile_inventory = TileInventorySpec::Vietnamese160;
        let wind = TileKind::Joker(JokerSlot::Specific(6));
        let dragon = TileKind::Joker(JokerSlot::Specific(5));
        rules.setup.wildcards = vec![WildcardConfig {
            wildcards: vec![wind, dragon],
            constraint: WildcardConstraint::HonorOnly,
            dynamic_indicator: None,
            max_per_hand: None,
            no_wildcard_bonus_fan: None,
        }];
        let mut hand = [1, 3, 5, 7, 10, 12, 14, 16, 19, 21, 23, 25, 2, 4].map(face);
        hand[12] = wind;
        for (other, removals) in [(face(25), 1), (dragon, 2)] {
            hand[11] = other;
            let (table, wilds) = table_stock(&rules, &hand[..13], &[], None, &[], false);
            let b = bag(&hand[..13], &rules.setup.wildcards, &[]).unwrap();
            assert_eq!(distance(&simples, &b, &[], &wilds, &table), Some(0));
            assert_eq!(
                conjunction_distance(std::slice::from_ref(&simples), &b, &[], &wilds, &table),
                Some(removals)
            );
            assert_eq!(shanten(&rules, &hand[..13], &[], None), 0);
            assert_eq!(shanten(&rules, &hand, &[], None), -1);
        }
        // No natural simple in stock, but the printed wind joker is drawable.
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![(wind, 1)]);
        let (table, wilds) = table_stock(&rules, &[], &[], None, &[], false);
        let empty = bag(&[], &[], &[]).unwrap();
        assert_eq!(distance(&simples, &empty, &[], &wilds, &table), Some(13));
    }

    #[test]
    fn all_simples_groups_keep_only_jokers_that_can_represent_simples() {
        use HandPattern::*;
        let mut rules = rules();
        rules.setup.tile_inventory = TileInventorySpec::Vietnamese160;
        let simples = Not(Box::new(Custom("yao_jiu".into())));
        // Replace 1 and 9 with 4 and 6 to form 234, 456, 678 and 234 tong.
        // Only the unrestricted joker can stay for the pair.
        let mut hand = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 0, 3].map(face);
        for (slot, constraint, expected) in [
            (0, WildcardConstraint::AnyPlayable, (2, 1)),
            (6, WildcardConstraint::HonorOnly, (3, 2)),
        ] {
            let joker = TileKind::Joker(JokerSlot::Specific(slot));
            hand[12] = joker;
            rules.setup.wildcards = vec![WildcardConfig {
                wildcards: vec![joker],
                constraint,
                dynamic_indicator: None,
                max_per_hand: None,
                no_wildcard_bonus_fan: None,
            }];
            rules.winning.accepted_shapes = vec![simples.clone()];
            assert_eq!(shanten(&rules, &hand[..13], &[], None), 2);
            rules.winning.accepted_shapes = vec![AllOf(vec![standard(4), simples.clone()])];
            assert_eq!(
                (
                    shanten(&rules, &hand[..13], &[], None),
                    shanten(&rules, &hand, &[], None)
                ),
                expected,
                "slot {slot}"
            );
        }
    }

    #[test]
    fn negated_predicates_without_a_safe_bound_remain_unresolved() {
        use HandPattern::*;
        let wilds = WildSupply::default();
        let hand = bag(&two_replacements(), &[], &[]).unwrap();
        for inner in [
            AllHonors,
            Custom("jiang_jiang_hu".into()),
            Custom("qing_yi_se".into()),
            Not(Box::new(Custom("yao_jiu".into()))),
        ] {
            let shape = Not(Box::new(inner));
            assert_eq!(distance(&shape, &hand, &[], &wilds, &STANDARD_TABLE), None);
            let alternatives = [AnyOf(vec![standard(4), shape])];
            assert_eq!(
                best_estimate(&alternatives, &hand, &[], &wilds, &STANDARD_TABLE),
                None
            );
        }
    }

    #[test]
    fn negated_gen_checks_natural_quads_and_discards_exactly() {
        use HandPattern::*;
        let mut rules = rules();
        let no_gen = Not(Box::new(Custom("gen".into())));
        rules.winning.accepted_shapes = vec![no_gen.clone()];
        let mut hand = [0, 0, 0, 0, 1, 1, 1, 2, 3, 4, 5, 6, 7, 8].map(face);
        // A natural quad prevents a win, but discarding one copy leaves a wait.
        assert_eq!(shanten(&rules, &hand[..13], &[], None), 1);
        assert_eq!(shanten(&rules, &hand, &[], None), 0);
        hand[7] = face(1);
        // Both quads must be broken, with one free discard after drawing.
        assert_eq!(shanten(&rules, &hand[..13], &[], None), 2);
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
        let mut kong = call(MeldKind::OpenKong, [27; 3]);
        kong.tiles.push(face(27));
        assert_eq!(
            shanten(&rules, &two_replacements()[..10], &[kong], None),
            99
        );
        assert_eq!(shanten(&rules, &two_replacements(), &[], None), 0);
        rules.winning.accepted_shapes = vec![Not(Box::new(no_gen))];
        assert_eq!(shanten(&rules, &hand, &[], None), -1);
    }

    #[test]
    fn missing_suit_discards_add_to_forced_quad_removals() {
        use HandPattern::*;
        let mut rules = rules();
        rules.setup.tile_inventory = TileInventorySpec::Standard108;
        let gen = Custom("gen".into());
        let no_gen = Not(Box::new(gen.clone()));
        let mut hand = [0, 0, 0, 0, 1, 4, 7, 10, 10, 13, 13, 16, 18, 2].map(face);
        rules.winning.accepted_shapes = vec![no_gen.clone()];
        let score = |rules: &ResolvedRuleset, tiles: &[TileKind]| {
            shanten(rules, tiles, &[], Some(Suit::Tiao))
        };
        // One missing-suit tile and a quad both need a discard.
        assert_eq!(score(&rules, &hand[..13]), 2);
        assert_eq!(score(&rules, &hand), 1);
        // With two missing-suit tiles, even a satisfied predicate needs replacements.
        hand[11] = face(19);
        for shape in [gen, Custom("yao_jiu".into())] {
            rules.winning.accepted_shapes = vec![shape];
            assert_eq!(score(&rules, &hand[..13]), 2);
            assert_eq!(score(&rules, &hand), 1);
        }
        hand[0] = face(5);
        rules.winning.accepted_shapes = vec![no_gen];
        assert_eq!(score(&rules, &hand[..13]), 2);
        assert_eq!(score(&rules, &hand), 1);
    }

    #[test]
    fn standalone_negated_gen_breaks_both_printed_and_natural_quads() {
        use HandPattern::*;
        let mut rules = red_dragon_rules();
        rules.winning.accepted_shapes = vec![Not(Box::new(Custom("gen".into())))];
        let mut hand = [0, 0, 0, 0, 1, 4, 7, 10, 13, 0, 0, 0, 0, 2].map(face);
        hand[9..13].fill(TileKind::Dragon(Dragon::Red));
        assert_eq!(shanten(&rules, &hand[..13], &[], None), 2);
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
        hand[0] = face(5);
        hand[9] = face(6);
        assert_eq!(shanten(&rules, &hand[..13], &[], None), 0);
        assert_eq!(shanten(&rules, &hand, &[], None), -1);
    }

    #[test]
    fn negated_gen_counts_both_wind_quads_despite_a_fifth_suited_copy() {
        use HandPattern::*;
        let mut rules = red_dragon_rules();
        rules.setup.wildcards[0].constraint = WildcardConstraint::SuitedOnly;
        let no_gen = Not(Box::new(Custom("gen".into())));
        rules.winning.accepted_shapes = vec![AllOf(vec![no_gen])];
        // Red can extend the suited quad to five. Both winds must lose a copy.
        let hand = [0, 0, 0, 0, 27, 27, 27, 27, 28, 28, 28, 28, 1, 1].map(face);
        let score = |n| shanten(&rules, &hand[..n], &[], None);
        assert_eq!((score(13), score(14)), (2, 1));
    }

    fn open_kong(i: usize) -> Meld {
        let mut kong = call(MeldKind::OpenKong, [i; 3]);
        kong.tiles.push(face(i));
        kong
    }

    fn joker(slot: u8) -> TileKind {
        TileKind::Joker(JokerSlot::Specific(slot))
    }

    fn no_gen_with_shared_jokers(
        slots: [u8; 2],
        constraint: WildcardConstraint,
    ) -> ResolvedRuleset {
        let mut rules = no_gen_with_suited_red(1);
        rules.setup.tile_inventory = TileInventorySpec::Vietnamese160;
        rules.setup.wildcards[0].wildcards = slots.map(joker).to_vec();
        rules.setup.wildcards[0].constraint = constraint;
        rules
    }

    #[test]
    fn either_held_joker_needs_a_separate_allowance_for_the_second_kong() {
        let shared = no_gen_with_shared_jokers([0, 1], WildcardConstraint::AnyPlayable);
        let mut suited = shared.clone();
        suited.setup.wildcards.push(WildcardConfig {
            wildcards: vec![joker(4)],
            constraint: WildcardConstraint::SuitedOnly,
            ..shared.setup.wildcards[0].clone()
        });
        let calls = [10, 16].map(open_kong);
        for held in [0, 1] {
            let mut hand = [0, 4, 8, 19, 22, 25].map(face).to_vec();
            hand.push(joker(held));
            assert_eq!(shanten(&shared, &hand, &calls, None), 99);
            let before = shanten(&suited, &hand, &calls, None);
            hand.push(joker(4));
            assert_eq!((before, shanten(&suited, &hand, &calls, None)), (0, -1));
        }
    }

    #[test]
    fn extending_east_requires_discarding_the_shared_dragon_joker() {
        let rules = no_gen_with_shared_jokers([5, 6], WildcardConstraint::HonorOnly);
        let calls = [open_kong(27)];
        let mut hand = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(face);
        hand[9] = joker(5);
        let score = |n| shanten(&rules, &hand[..n], &calls, None);
        assert_eq!((score(10), score(11)), (1, 0));

        // Check the eviction cost before the exact wait check can mask a zero bound.
        let b = bag(&hand[..10], &rules.setup.wildcards, &[]).unwrap();
        let (locked, declared) = declared_variants(&calls, false).unwrap().pop().unwrap();
        let (mut table, wilds) = table_stock(&rules, &hand[..10], &calls, None, &[], false);
        table.declared = declared;
        assert_eq!(
            best_estimate(&rules.winning.accepted_shapes, &b, &locked, &wilds, &table),
            Some(1)
        );
    }

    #[test]
    fn east_and_red_cannot_both_draw_from_one_honor_allowance() {
        let rules = no_gen_with_shared_jokers([5, 6], WildcardConstraint::HonorOnly);
        let calls = [27, 31].map(open_kong);
        let hand = [0, 1, 2, 3, 4, 5, 6].map(face);
        assert_eq!(shanten(&rules, &hand, &calls, None), 99);
    }

    #[test]
    fn the_later_wind_joker_can_extend_east() {
        let rules = no_gen_with_shared_jokers([5, 6], WildcardConstraint::HonorOnly);
        let calls = [open_kong(27)];
        let hand = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(face);
        let (table, _) = table_stock(&rules, &hand, &calls, None, &[], false);
        assert_eq!(table.wild_supply[27], 1);
        assert!(winning_tiles(&rules, &hand, &calls, &[], None, None).contains(&joker(6)));
        assert_eq!(shanten(&rules, &hand, &calls, None), 0);
    }

    #[test]
    fn a_held_dynamic_wildcard_is_not_also_a_drawable_extension() {
        use HandPattern::*;
        let mut rules = rules();
        rules.winning.accepted_shapes = vec![AllOf(vec![Not(Box::new(Custom("gen".into())))])];
        let calls = [27, 31].map(open_kong);
        let hand = [0, 1, 2, 3, 4, 5, 6].map(face);
        let dynamic = [face(6)];
        for (copies, expected) in [(1, 99), (2, 0)] {
            let mut stock = vec![(face(27), 4), (face(31), 4), (dynamic[0], copies)];
            stock.extend((0..6).map(|i| (face(i), 1)));
            rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
            assert_eq!(
                shanten_with_wildcards(&rules, &hand, &calls, None, &dynamic),
                expected
            );
        }
    }

    fn standard_with_honor_jokers() -> ResolvedRuleset {
        let mut rules = no_gen_with_shared_jokers([5, 6], WildcardConstraint::HonorOnly);
        rules.winning.accepted_shapes = vec![standard(4)];
        rules
    }

    #[test]
    fn standard_wind_quads_cannot_borrow_the_held_dragon_allowance() {
        let rules = standard_with_honor_jokers();
        let red = TileKind::Dragon(Dragon::Red);
        let mut hand = [27, 27, 27, 27, 28, 28, 28, 28, 29, 29, 29]
            .map(face)
            .to_vec();
        hand.extend([red, joker(5), red]);
        let score = |n| shanten(&rules, &hand[..n], &[], None);
        assert_eq!((score(13), score(14)), (2, 1));
    }

    #[test]
    fn standard_east_quad_can_draw_the_wind_joker_with_a_free_allowance() {
        let rules = standard_with_honor_jokers();
        let hand = [27, 27, 27, 27, 0, 1, 2, 3, 4, 5, 6, 7, 8].map(face);
        assert_eq!(
            winning_tiles(&rules, &hand, &[], &[], None, None),
            [joker(6)]
        );
        assert_eq!(shanten(&rules, &hand, &[], None), 0);
    }

    #[test]
    fn standard_quads_count_each_shared_allowance_once_per_face() {
        let mut rules = no_gen_with_shared_jokers([0, 1], WildcardConstraint::AnyPlayable);
        rules.winning.accepted_shapes = vec![standard(4)];
        for held in [&[][..], &[joker(0)], &[joker(1)]] {
            let (_, wilds) = table_stock(&rules, held, &[], None, &[], true);
            for i in 0..34 {
                assert_eq!(wilds.quad_caps(&[i], &wilds.held), [[1]]);
            }
        }
        let (_, honors) = table_stock(&standard_with_honor_jokers(), &[], &[], None, &[], true);
        assert_eq!(honors.quad_caps(&[27], &[]), [[1]]);
        assert_eq!(honors.quad_caps(&[31], &[]), [[1]]);
        assert_eq!(honors.quad_caps(&[0], &[]), [[0]]);
    }

    #[test]
    fn standard_wind_quads_share_drawable_copies_and_limits() {
        let mut rules = no_gen_with_shared_jokers([0, 1], WildcardConstraint::AnyPlayable);
        rules.winning.accepted_shapes = vec![standard(4)];
        let hand = [27, 27, 27, 27, 28, 28, 28, 28].map(face);
        let caps = |rules: &ResolvedRuleset| {
            let (_, wilds) = table_stock(rules, &hand, &[], None, &[], true);
            let mut caps = wilds.quad_caps(&[27, 28], &[]);
            caps.sort();
            caps
        };
        rules.setup.wildcards[0].wildcards = vec![joker(0)];
        assert_eq!(caps(&rules), [[0, 1], [1, 0]]);
        // A second physical copy under the same limit adds no capacity.
        rules.setup.wildcards[0].wildcards.push(joker(1));
        assert_eq!(caps(&rules), [[0, 1], [1, 0]]);
        rules.setup.wildcards[0].wildcards.pop();
        rules.setup.wildcards.push(WildcardConfig {
            wildcards: vec![joker(1)],
            ..rules.setup.wildcards[0].clone()
        });
        assert_eq!(caps(&rules), [[0, 2], [1, 1], [2, 0]]);
    }

    // (retained jokers, usable copies for East) for each feasible choice.
    fn east_choices(rules: &ResolvedRuleset, hand: &[TileKind]) -> Vec<(usize, u8)> {
        let (_, wilds) = table_stock(rules, hand, &[], None, &[], true);
        let mut choices = Vec::new();
        wilds.for_retained(&[27], |held| {
            for cap in wilds.quad_caps(&[27], held) {
                choices.push((held.len(), cap[0]));
            }
        });
        choices.sort_unstable();
        choices
    }

    #[test]
    fn discarding_the_dragon_joker_frees_the_only_winning_wind_draw() {
        let mut rules = standard_with_honor_jokers();
        // No natural dragon can pair with the held joker on this wall.
        let mut stock: Vec<_> = (27..31).map(|i| (face(i), 4)).collect();
        stock.extend([(joker(5), 1), (joker(6), 1)]);
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        let mut hand = [27, 27, 27, 27, 28, 28, 28, 29, 29, 29, 30, 30, 30]
            .map(face)
            .to_vec();
        assert_eq!(
            winning_tiles(&rules, &hand, &[], &[], None, None),
            [joker(6)]
        );
        assert_eq!(shanten(&rules, &hand, &[], None), 0);
        hand.push(joker(5));
        for i in [0, 4, 7, 10] {
            let mut kept = hand.clone();
            kept.remove(i);
            assert!(winning_tiles(&rules, &kept, &[], &[], None, None).is_empty());
            assert!(shanten(&rules, &kept, &[], None) > 0);
        }
        assert_eq!(east_choices(&rules, &hand), [(0, 1), (1, 0)]);
        assert_eq!(shanten(&rules, &hand, &[], None), 0);
    }

    #[test]
    fn identical_dragon_jokers_can_be_exchanged_individually_for_winds() {
        let mut rules = standard_with_honor_jokers();
        rules.setup.wildcards[0].max_per_hand = Some(2);
        rules.setup.tile_inventory =
            TileInventorySpec::Custom(vec![(face(27), 4), (joker(5), 2), (joker(6), 2)]);
        let mut hand = vec![face(27); 4];
        hand.extend([joker(5); 2]);
        assert_eq!(east_choices(&rules, &hand), [(0, 2), (1, 1), (2, 0)]);
    }

    fn honor_run_rules() -> ResolvedRuleset {
        let mut rules = standard_with_honor_jokers();
        rules.winning.accepted_shapes = vec![HandPattern::Custom("zi_shun".into())];
        rules
    }

    #[test]
    fn a_natural_white_draw_keeps_the_wind_joker_for_east() {
        let rules = honor_run_rules();
        let mut hand = [0, 1, 2, 3, 4, 5, 27, 27, 27, 27, 31, 32]
            .map(face)
            .to_vec();
        hand.push(joker(6));
        let before = shanten(&rules, &hand, &[], None);
        hand.push(face(33));
        assert_eq!((before, shanten(&rules, &hand, &[], None)), (0, -1));
    }

    #[test]
    fn the_dragon_run_and_wind_quads_share_one_joker_limit() {
        let mut rules = honor_run_rules();
        // No West or North, so even a wind joker cannot form a wind run.
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![
            (face(27), 4),
            (face(28), 4),
            (face(0), 4),
            (face(31), 4),
            (face(32), 4),
            (face(33), 4),
            (joker(5), 1),
            (joker(6), 1),
        ]);
        let mut hand = [27, 27, 27, 27, 28, 28, 28, 28, 0, 0, 0, 31]
            .map(face)
            .to_vec();
        hand.push(joker(5));
        assert_eq!(shanten(&rules, &hand, &[], None), 2);
        rules.setup.wildcards[0].max_per_hand = Some(2);
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
    }

    #[test]
    fn a_second_dragon_run_must_exchange_the_wind_joker_for_a_dragon() {
        let mut rules = honor_run_rules();
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![
            (face(27), 4),
            (face(31), 4),
            (face(32), 4),
            (face(33), 1),
            (joker(5), 1),
            (joker(6), 1),
        ]);
        let mut hand = [31, 32, 33, 31, 32, 27].map(face).to_vec();
        hand.push(joker(6));
        // The only White is held. Drawing slot 5 displaces East's partner
        // unless the two jokers can be kept together.
        for (limit, expected) in [(1, 1), (2, 0)] {
            rules.setup.wildcards[0].max_per_hand = Some(limit);
            let b = bag(&hand, &rules.setup.wildcards, &[]).unwrap();
            let (table, wilds) = table_stock(&rules, &hand, &[], None, &[], false);
            assert_eq!(honor_distance(&b, &[], 2, 4, &wilds, &table), expected);
        }
    }

    #[test]
    fn repeated_dragon_runs_draw_each_natural_or_dynamic_copy_only_once() {
        let mut rules = honor_run_rules();
        rules.setup.wildcards.clear();
        let hand = [31, 32, 31, 32, 27, 27].map(face);
        let b = bag(&hand, &[], &[]).unwrap();
        // Two runs with the East pair need two Whites. With just one,
        // completing a pung after the first run costs an extra draw.
        for (copies, expected) in [(1, 2), (2, 1)] {
            let mut stock = vec![(face(27), 4), (face(31), 4), (face(32), 4)];
            stock.push((face(33), copies));
            rules.setup.tile_inventory = TileInventorySpec::Custom(stock.clone());
            let (table, wilds) = table_stock(&rules, &hand, &[], None, &[], false);
            assert_eq!(honor_distance(&b, &[], 2, 4, &wilds, &table), expected);

            // Lock all Whites in a kong and substitute dynamic draws.
            stock.pop();
            stock.extend([(face(33), 4), (face(0), copies)]);
            rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
            let calls = [open_kong(33)];
            let locked = declared(&calls, false).unwrap();
            let (table, wilds) = table_stock(&rules, &hand, &calls, None, &[face(0)], false);
            assert_eq!(honor_distance(&b, &locked, 3, 4, &wilds, &table), expected);
        }
    }

    #[test]
    fn two_dragon_runs_cannot_reuse_one_allowance_for_a_locked_white() {
        let mut rules = honor_run_rules();
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![
            (face(27), 4),
            (face(31), 4),
            (face(32), 4),
            (face(33), 4),
            (joker(5), 2),
        ]);
        let calls = [open_kong(33)];
        let locked = declared(&calls, false).unwrap();
        let mut hand = [31, 32, 31, 32, 27, 27].map(face).to_vec();
        hand.push(joker(5));
        // One slot 5 is held and the other is in the wall.
        for (limit, expected) in [(1, 1), (2, 0)] {
            rules.setup.wildcards[0].max_per_hand = Some(limit);
            let b = bag(&hand, &rules.setup.wildcards, &[]).unwrap();
            let (table, wilds) = table_stock(&rules, &hand, &calls, None, &[], false);
            assert_eq!(honor_distance(&b, &locked, 3, 4, &wilds, &table), expected);
        }
    }

    #[test]
    fn a_suited_only_red_dragon_is_not_a_natural_honor_draw() {
        let mut rules = no_gen_with_suited_red(1);
        rules.winning.accepted_shapes = vec![HandPattern::Custom("zi_shun".into())];
        rules.setup.tile_inventory = TileInventorySpec::Custom(vec![
            (face(27), 4),
            (face(31), 4),
            (face(32), 4),
            (face(33), 4),
            (joker(5), 1),
        ]);
        let hand = [32, 33, 27, 27].map(face);
        let b = bag(&hand, &rules.setup.wildcards, &[]).unwrap();
        let score = |rules: &ResolvedRuleset| {
            let (table, wilds) = table_stock(rules, &hand, &[], None, &[], false);
            honor_distance(&b, &[], 1, 4, &wilds, &table)
        };
        assert_eq!(score(&rules), 99);
        rules.setup.wildcards.push(WildcardConfig {
            wildcards: vec![joker(5)],
            constraint: WildcardConstraint::HonorOnly,
            ..rules.setup.wildcards[0].clone()
        });
        assert_eq!(score(&rules), 0);
    }

    #[test]
    fn a_joker_spent_on_an_honor_run_cannot_also_extend_east() {
        let mut rules = honor_run_rules();
        let hand = [27, 27, 27, 27, 31, 32, 0].map(face);
        let dynamic = [face(0)];
        let mut stock = vec![
            (face(27), 4),
            (face(31), 4),
            (face(32), 4),
            (face(33), 4),
            (face(0), 1),
        ];
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock.clone());
        let b = bag(&hand, &rules.setup.wildcards, &dynamic).unwrap();
        let (table, wilds) = table_stock(&rules, &hand, &[], None, &dynamic, true);
        // Drawing White leaves the dynamic joker free to pair with East.
        assert_eq!(honor_distance(&b, &[], 2, 4, &wilds, &table), 0);

        // With White locked and no dragon joker to draw, spending the
        // dynamic joker on the run leaves East needing a separate pair.
        let calls = [open_kong(33)];
        let locked = declared(&calls, false).unwrap();
        let (table, wilds) = table_stock(&rules, &hand, &calls, None, &dynamic, true);
        assert_eq!(honor_distance(&b, &locked, 3, 4, &wilds, &table), 1);

        // The dragon joker fills the run, leaving the dynamic joker for East
        // regardless of the order in which they arrived.
        stock.push((joker(5), 1));
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        for pair in [[joker(5), face(0)], [face(0), joker(5)]] {
            let mut complete = hand[..6].to_vec();
            complete.extend(pair);
            let b = bag(&complete, &rules.setup.wildcards, &dynamic).unwrap();
            let (table, wilds) = table_stock(&rules, &complete, &[], None, &dynamic, true);
            assert_eq!(honor_distance(&b, &[], 2, 4, &wilds, &table), -1);
        }
    }

    fn no_gen_with_red_and_green(green_limit: u8) -> ResolvedRuleset {
        let mut rules = no_gen_with_suited_red(1);
        rules.setup.wildcards.push(WildcardConfig {
            wildcards: vec![TileKind::Dragon(Dragon::Green)],
            constraint: WildcardConstraint::HonorOnly,
            max_per_hand: Some(green_limit),
            ..rules.setup.wildcards[0].clone()
        });
        rules
    }

    #[test]
    fn quad_extensions_reserve_the_flexible_wildcard_for_an_honor() {
        let mut rules = no_gen_with_red_and_green(1);
        rules.setup.wildcards[0].constraint = WildcardConstraint::AnyPlayable;
        rules.setup.wildcards[1].constraint = WildcardConstraint::SuitedOnly;
        let calls = [0, 27].map(open_kong);
        let hand = [1, 2, 3, 4, 5, 6, 7].map(face);
        // Green must extend 1-wan so Red stays available for East.
        assert_eq!(shanten(&rules, &hand, &calls, None), 1);
    }

    #[test]
    fn negated_gen_cannot_extend_east_in_place_of_a_locked_suited_kong() {
        use HandPattern::*;
        let mut rules = no_gen_with_red_and_green(1);
        let calls = [10, 16].map(open_kong);
        let hand = [0, 4, 8, 27, 27, 27, 27, 0].map(face);
        let no_gen = Not(Box::new(Custom("gen".into())));
        for shape in [no_gen.clone(), AllOf(vec![no_gen.clone()])] {
            rules.winning.accepted_shapes = vec![shape];
            assert_eq!(shanten(&rules, &hand[..7], &calls, None), 99);
        }
        rules.winning.accepted_shapes = vec![AnyOf(vec![standard(4), AllOf(vec![no_gen])])];
        let score = |n| shanten(&rules, &hand[..n], &calls, None);
        assert_eq!((score(7), score(8)), (2, 1));
    }

    #[test]
    fn negated_gen_cannot_extend_wan_in_place_of_a_locked_honor_kong() {
        let rules = no_gen_with_red_and_green(1);
        let calls = [27, 28].map(open_kong);
        let hand = [0, 0, 0, 0, 10, 13, 16].map(face);
        assert_eq!(shanten(&rules, &hand, &calls, None), 99);
    }

    #[test]
    fn negated_gen_held_suited_wildcard_cannot_save_an_honor_draw() {
        let rules = no_gen_with_red_and_green(2);
        let calls = [27, 28].map(open_kong);
        let mut hand = [0, 0, 0, 0, 10, 13, 16, 0].map(face);
        hand[7] = TileKind::Dragon(Dragon::Red);
        // Check the bound itself. Falling back to the wait check can also give 1.
        let b = bag(&hand, &rules.setup.wildcards, &[]).unwrap();
        let (locked, declared) = declared_variants(&calls, false).unwrap().pop().unwrap();
        let (mut table, wild) = table_stock(&rules, &hand, &calls, None, &[], true);
        table.declared = declared;
        assert_eq!(
            best_estimate(&rules.winning.accepted_shapes, &b, &locked, &wild, &table),
            Some(1)
        );
        assert_eq!(shanten(&rules, &hand, &calls, None), 1);
    }

    #[test]
    fn negated_gen_extensions_must_fit_beside_declared_sets() {
        let mut rules = no_gen_with_suited_red(2);
        let pongs = [27, 28].map(|i| call(MeldKind::Pong, [i; 3]));
        let hand = [0, 0, 0, 0, 8, 8, 8, 8].map(face);
        // Eight slots can fit one extended quad and one broken quad.
        assert_eq!(shanten(&rules, &hand, &pongs, None), 0);
        rules.setup.wildcards[0].constraint = WildcardConstraint::AnyPlayable;
        rules.setup.wildcards[0].max_per_hand = Some(4);
        let mut calls = [0, 8, 27, 28].map(open_kong);
        assert_eq!(shanten(&rules, &[face(5)], &calls, None), 99);
        // Even three mandatory fifths exceed the two remaining slots.
        calls[3] = call(MeldKind::Pong, [28; 3]);
        assert_eq!(shanten(&rules, &[face(5)], &calls, None), 99);
    }

    #[test]
    fn negated_gen_reserves_the_held_wildcard_for_the_kong_without_a_fifth() {
        let mut rules = no_gen_with_suited_red(1);
        let red = TileKind::Dragon(Dragon::Red);
        let mut stock: Vec<_> = (0..=8).map(|i| (face(i), 4)).collect();
        stock[0].1 = 5;
        stock.push((red, 1));
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        let calls = [0, 8].map(open_kong);
        let mut hand = [1, 2, 3, 4, 5, 6, 7].map(face);
        hand[6] = red;
        // Drawing the fifth 1-wan frees the only Red to represent 9-wan.
        assert_eq!(shanten(&rules, &hand, &calls, None), 0);
        assert!(winning_tiles(&rules, &hand, &calls, &[], None, None).contains(&face(0)));
    }

    #[test]
    fn standalone_negated_gen_counts_each_extendable_printed_joker_quad() {
        use HandPattern::*;
        let mut rules = fly_rules();
        let jokers = [JokerSlot::General, JokerSlot::Specific(1)].map(TileKind::Joker);
        rules.setup.wildcards[0].wildcards = jokers.to_vec();
        rules.setup.wildcards[0].max_per_hand = None;
        rules.setup.tile_inventory = TileInventorySpec::Custom(
            jokers
                .into_iter()
                .map(|t| (t, 5))
                .chain((0..5).map(|i| (face(i), 4)))
                .collect(),
        );
        rules.winning.accepted_shapes = vec![Not(Box::new(Custom("gen".into())))];
        let mut hand = [jokers[0]; 13];
        hand[4..8].fill(jokers[1]);
        hand[8..].copy_from_slice(&[0, 1, 2, 3, 4].map(face));
        let (table, wilds) = table_stock(&rules, &hand, &[], None, &[], false);
        assert_eq!(table.uncapped_joker_quads, 2);
        let b = bag(&hand, &rules.setup.wildcards, &[]).unwrap();
        assert_eq!(
            best_estimate(&rules.winning.accepted_shapes, &b, &[], &wilds, &table),
            Some(1)
        );
        assert_eq!(shanten(&rules, &hand, &[], None), 1);
    }

    fn no_gen_with_suited_red(limit: u8) -> ResolvedRuleset {
        use HandPattern::*;
        let mut rules = red_dragon_rules();
        rules.setup.wildcards[0].constraint = WildcardConstraint::SuitedOnly;
        rules.setup.wildcards[0].max_per_hand = Some(limit);
        rules.winning.accepted_shapes = vec![AllOf(vec![Not(Box::new(Custom("gen".into())))])];
        rules
    }

    #[test]
    fn negated_gen_shares_red_dragons_across_concealed_and_split_quads() {
        // 11119999 wan, four East and 5 tong, then draw 6 tong. Even with
        // two Reds, both must be drawn if only East is broken.
        let hand = [0, 0, 0, 8, 8, 8, 27, 27, 27, 0, 8, 27, 13, 14].map(face);
        let calls = [0, 8, 27].map(|i| call(MeldKind::Pong, [i; 3]));
        for (limit, expected) in [(1, (2, 1)), (2, (1, 1))] {
            let rules = no_gen_with_suited_red(limit);
            // With all three pongs, no concealed face has four copies.
            for count in 0..=3 {
                let score = |n| shanten(&rules, &hand[3 * count..n], &calls[..count], None);
                assert_eq!(
                    (score(13), score(14)),
                    expected,
                    "{limit} Reds, {count} pongs"
                );
            }
        }
    }

    #[test]
    fn negated_gen_limits_suited_and_honor_extensions_separately() {
        let mut rules = no_gen_with_red_and_green(1);
        let hand = [0, 0, 0, 0, 8, 8, 8, 8, 27, 27, 27, 27, 28, 28, 28, 28, 14].map(face);
        for (start, expected) in [(13, (1, 1)), (16, (2, 1))] {
            rules.setup.starting_hand_size = start;
            let n = usize::from(start);
            let score = |len| shanten(&rules, &hand[..len], &[], None);
            assert_eq!((score(n), score(n + 1)), expected);
        }
    }

    #[test]
    fn negated_gen_requires_a_distinct_extension_for_each_locked_kong() {
        let calls = [0, 8].map(open_kong);
        let mut hand = [1, 3, 5, 7, 9, 11, 13].map(face);
        let score = |limit, tiles: &[TileKind]| {
            shanten(&no_gen_with_suited_red(limit), tiles, &calls, None)
        };
        assert_eq!(score(1, &hand), 99);
        assert_eq!(score(2, &hand), 1);
        // Holding one Red leaves a live wait on the other.
        hand[6] = TileKind::Dragon(Dragon::Red);
        assert_eq!(score(2, &hand), 0);
    }

    #[test]
    fn standalone_negated_gen_counts_a_printed_fly_quad_until_a_fifth_is_available() {
        use HandPattern::*;
        let mut rules = fly_rules();
        let no_gen = Not(Box::new(Custom("gen".into())));
        rules.winning.accepted_shapes = vec![no_gen.clone()];
        let fly = TileKind::Joker(JokerSlot::General);
        let mut hand = [fly; 14];
        hand[4..].copy_from_slice(&[9, 9, 9, 9, 10, 11, 12, 13, 14, 15].map(face));
        let score = |n| shanten(&rules, &hand[..n], &[], None);
        assert_eq!((score(13), score(14)), (2, 1));

        // Leave only the Fly quad. A conjunction can substitute those jokers.
        hand[4] = face(16);
        let tiles = &hand[..13];
        let b = bag(tiles, &rules.setup.wildcards, &[]).unwrap();
        let (table, wilds) = table_stock(&rules, tiles, &[], None, &[], false);
        assert_eq!(distance(&no_gen, &b, &[], &wilds, &table), Some(1));
        assert_eq!(
            distance(&AllOf(vec![no_gen.clone()]), &b, &[], &wilds, &table),
            Some(0)
        );

        // A custom wall with a fifth printed Fly gives the exact solver a live wait.
        let mut stock: Vec<_> = (9..18).map(|i| (face(i), 4)).collect();
        stock.push((fly, 5));
        rules.setup.tile_inventory = TileInventorySpec::Custom(stock);
        rules.setup.wildcards[0].max_per_hand = None;
        let (table, wilds) = table_stock(&rules, tiles, &[], None, &[], false);
        assert_eq!(distance(&no_gen, &b, &[], &wilds, &table), None);
        assert_eq!(shanten(&rules, tiles, &[], None), 0);
        hand[13] = fly;
        assert_eq!(shanten(&rules, &hand, &[], None), -1);
    }

    #[test]
    fn standalone_negated_gen_only_uncaps_the_face_of_a_called_fly() {
        use HandPattern::*;
        let mut rules = fly_rules();
        rules.winning.accepted_shapes = vec![Not(Box::new(Custom("gen".into())))];
        let mut pong = call(MeldKind::Pong, [27; 3]);
        pong.tiles[2] = TileKind::Joker(JokerSlot::General);
        let calls = [pong];
        // The fourth physical East is still drawable. Both Tong quads need discards.
        let mut hand = [9, 9, 9, 9, 10, 10, 10, 10, 11, 27, 27].map(face);
        let score = |hand: &[TileKind]| shanten(&rules, hand, &calls, None);
        assert_eq!((score(&hand[..10]), score(&hand)), (2, 1));
        hand[0] = face(12);
        hand[4] = face(13);
        assert_eq!((score(&hand[..10]), score(&hand)), (0, -1));
    }

    #[test]
    fn negated_gen_allows_five_represented_east_with_a_called_fly() {
        use HandPattern::*;
        let mut rules = fly_rules();
        let no_gen = Not(Box::new(Custom("gen".into())));
        rules.winning.accepted_shapes = vec![AllOf(vec![standard(4), no_gen.clone()])];
        let mut pong = call(MeldKind::Pong, [27; 3]);
        pong.tiles[2] = TileKind::Joker(JokerSlot::General);
        let calls = [pong];
        let hand = [31, 31, 31, 32, 32, 32, 33, 33, 33, 27, 27].map(face);
        let b = bag(&hand[..10], &[], &[]).unwrap();
        let (locked, declared) = declared_variants(&calls, true).unwrap().pop().unwrap();
        let (mut table, wilds) = table_stock(&rules, &hand[..10], &calls, None, &[], false);
        table.declared = declared;
        assert_eq!(distance(&no_gen, &b, &locked, &wilds, &table), None);
        assert_eq!(shanten(&rules, &hand[..10], &calls, None), 0);
        assert_eq!(shanten(&rules, &hand, &calls, None), -1);
    }

    #[test]
    fn unresolved_negation_tests_replacement_waits_before_using_a_known_bound() {
        use HandPattern::*;
        let wilds = WildSupply::default();
        let mut rules = rules();
        // This property is equivalent to all simples but has no direct estimate.
        let unknown = Not(Box::new(AllOf(vec![Custom("yao_jiu".into())])));
        rules.winning.accepted_shapes =
            vec![AnyOf(vec![unknown.clone(), AnyOf(vec![standard(4)])])];
        let close = [1, 3, 5, 7, 10, 12, 14, 16, 19, 21, 23, 25, 27, 27].map(face);
        let b = bag(&close[..13], &[], &[]).unwrap();
        let shapes = &rules.winning.accepted_shapes;
        assert_eq!(distance(&unknown, &b, &[], &wilds, &STANDARD_TABLE), None);
        assert_eq!(
            best_estimate(shapes, &b, &[], &wilds, &STANDARD_TABLE),
            None
        );
        assert!(known_estimate(shapes, &b, &[], &wilds, &STANDARD_TABLE).unwrap() >= 2);
        let mut far = two_replacements().to_vec();
        far.push(face(29));
        for len in [13, 14] {
            // Discarding the winds and drawing a simple reaches a wait only in close.
            assert_eq!(shanten(&rules, &close[..len], &[], None), 1);
            assert_eq!(shanten(&rules, &far[..len], &[], None), 2);
        }
        // The single spare simple cannot supply both the replacement and win.
        let mut stock: Vec<_> = close.iter().copied().map(|t| (t, 1)).collect();
        for copies in 1..=2 {
            stock.push((face(2), 1));
            rules.setup.tile_inventory = TileInventorySpec::Custom(stock.clone());
            let reachable =
                has_one_replacement_wait(&rules, &close[..13], &[], None, false, |hand, stock| {
                    !winning_tiles(&rules, hand, &[], &[], None, stock).is_empty()
                });
            assert_eq!(reachable, copies == 2);
            assert_eq!(shanten(&rules, &close[..13], &[], None), 3 - copies);
        }
    }

    #[test]
    fn treasure_is_not_a_structural_wait_and_knitted_aliases_have_bounds() {
        let knitted = [0, 3, 6, 10, 13, 16, 20, 23, 26].map(face);
        let hand = bag(&knitted, &[], &[]).unwrap();
        let estimate = |id: &str| {
            best_estimate(
                &[HandPattern::Custom(id.into())],
                &hand,
                &[],
                &WildSupply::default(),
                &STANDARD_TABLE,
            )
        };
        assert_eq!(estimate("mo_bao"), Some(99));
        assert_eq!(estimate("nonexistent"), Some(99));
        // Seven unique honors, five unique honors, or one set and a pair.
        assert_eq!(estimate("greater_honors_and_knitted_tiles"), Some(6));
        assert_eq!(estimate("lesser_honors_and_knitted_tiles"), Some(4));
        assert_eq!(estimate("knitted_straight"), Some(4));
    }
}
