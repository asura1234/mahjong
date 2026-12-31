use mahjong_core::Game;
use mahjong_rules_core::expand_inventory;
use mahjong_rules_core::{classify_attempt, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn rules(id: &str) -> ResolvedRuleset {
    let preset = preset_by_id(id).unwrap_or_else(|| panic!("missing preset {id}"));
    resolve_ruleset(&preset, &[]).unwrap_or_else(|e| panic!("resolve {id}: {e}"))
}

#[test]
fn regional_china_practice_presets_classify_concealed_and_added_kong_as_legal() {
    for preset in mahjong_rules_presets::regional_china::regional_china_presets()
        .into_iter()
        .chain(mahjong_rules_presets::asian_variants::asian_variant_presets())
    {
        let id = preset.id.as_str();
        let r = resolve_ruleset(&preset, &[]).unwrap();
        assert!(
            matches!(classify_attempt(&r, ActionKind::Kong, |f| *f == Fact::OwnDiscardTurn),
            Ruling::Punishable(ref plan) if plan.code.as_str() == "wrong_kong")
        );
        let concealed = classify_attempt(&r, ActionKind::Kong, |f| {
            matches!(f, Fact::OwnDiscardTurn | Fact::HasConcealedKong)
        });
        assert_eq!(
            concealed,
            Ruling::Legal,
            "{id}: OwnDiscardTurn + HasConcealedKong must be Legal, got {concealed:?}"
        );
        let added = classify_attempt(&r, ActionKind::Kong, |f| {
            matches!(f, Fact::OwnDiscardTurn | Fact::HasAddedKong)
        });
        assert_eq!(
            added,
            Ruling::Legal,
            "{id}: OwnDiscardTurn + HasAddedKong must be Legal, got {added:?}"
        );
    }
}

#[test]
fn jj_charges_and_flip_credits_resolve_together() {
    let r = rules("dazhong-jj");
    let [SettlementRule::DazhongJj(spec)] = r.payments.settlement_rules.as_slice() else {
        panic!("JJ needs a single call and flip schedule")
    };
    assert!(r.setup.wall_procedure.post_win_flips.is_empty());
    let fees = [
        spec.chi,
        spec.pong,
        spec.open_kong,
        spec.added_kong,
        spec.concealed_kong,
        spec.bao_ting,
    ];
    assert_eq!(
        fees.map(|f| (f.native.0, f.flip_credits)),
        [(1, 2), (2, 4), (3, 6), (1, 2), (2, 6), (1, 2)]
    );
    assert!(spec.reverse_same_face_chi);
    assert_eq!(
        (spec.base_flips, spec.max_flips, spec.native_per_match.0),
        (5, 20, 1)
    );
}

#[test]
fn nanchang_and_asian_robberies_use_distinct_payer_policies() {
    for (id, policy) in [
        (
            "nanchang",
            RobbedKongPayment::Split {
                promoter: 4,
                each_other: 1,
            },
        ),
        ("malaysia-3p", RobbedKongPayment::AsDiscard),
        ("vietnam-160", RobbedKongPayment::AsDiscard),
    ] {
        assert!(
            rules(id)
                .payments
                .settlement_rules
                .contains(&SettlementRule::RobbedAddedKong(policy)),
            "{id}"
        );
    }
}

fn game_config(r: &ResolvedRuleset, seed: u64) -> GameConfig {
    let n = r.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("probe-{}-{seed}", r.id)),
        ruleset: r.clone(),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    }
}

fn fixed_wall(r: &ResolvedRuleset, slots: &[(usize, TileKind)]) -> Vec<(PhysicalTileId, TileKind)> {
    let mut pool = expand_inventory(&r.setup.tile_inventory);
    let mut ring: Vec<Option<(PhysicalTileId, TileKind)>> = vec![None; pool.len()];
    for &(slot, kind) in slots {
        let idx = pool
            .iter()
            .position(|(_, k)| *k == kind)
            .unwrap_or_else(|| panic!("tile {kind:?} unavailable for slot {slot}"));
        ring[slot] = Some(pool.remove(idx));
    }
    let mut rest = pool.into_iter();
    ring.into_iter()
        .map(|entry| entry.unwrap_or_else(|| rest.next().unwrap()))
        .collect()
}

fn man(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
#[test]
fn dazhong_jj_pong_charges_supplier_immediately() {
    // 108-tile dazhong-jj: 14/13/14/13 stacks = 54 stacks.
    // Dealer=East(0), dice [4, 1] => sum=5 => break_seat=East(0), skip 5 stacks => ring_start = 10.
    let r = rules("dazhong-jj");
    let to_ring = |wall_idx: usize| (10 + wall_idx) % 108;

    // East gets 1m at wall[0]; South (seat 1) gets 1m, 1m at wall[4], wall[5].
    let slots = [
        (to_ring(0), man(1)),
        (to_ring(4), man(1)),
        (to_ring(5), man(1)),
    ];
    let ring = fixed_wall(&r, &slots);
    let dice = vec![DiceRoll::new(vec![4, 1])];
    let (mut game, _) = Game::start_with_fixed_dice(game_config(&r, 3), ring, dice).unwrap();
    let access = game.bind_seats();

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected East discard");
    };
    let d_east = game
        .decision(access.get(SeatId::EAST).unwrap(), keys[0].clone())
        .unwrap();
    let one_m = d_east
        .view()
        .hand
        .iter()
        .find(|t| t.kind == man(1))
        .unwrap()
        .handle;
    game.submit(
        access.get(SeatId::EAST).unwrap(),
        Command::Attempt {
            key: d_east.key,
            action: Action::Discard(one_m),
        },
    )
    .unwrap();

    // South pongs East's 1m; West and North pass.
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected claim window");
    };
    let south = SeatId(1);
    for k in keys {
        let d = game
            .decision(access.get(k.seat).unwrap(), k.clone())
            .unwrap();
        let action = if k.seat == south {
            d.legal_actions()
                .iter()
                .find(|a| matches!(a, Action::Pong(_)))
                .expect("South must be able to Pong 1m")
                .clone()
        } else {
            Action::Pass
        };
        game.submit(
            access.get(k.seat).unwrap(),
            Command::Attempt { key: k, action },
        )
        .unwrap();
    }

    // Per docs/product/rulesets.md:459, Pong in dazhong-jj charges the supplier 2 immediately.
    let view = game.view(access.get(south).unwrap()).unwrap();
    let south_score = view.table[south.index()].score.0;
    let east_score = view.table[SeatId::EAST.index()].score.0;
    assert_eq!(
        (south_score, east_score),
        (2, -2),
        "dazhong-jj Pong must charge supplier 2 immediately, got south={south_score}, east={east_score}"
    );
}
