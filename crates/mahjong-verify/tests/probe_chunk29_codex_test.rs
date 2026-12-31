use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Account::Seat;

fn d(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn b(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

struct Table(Game, SeatMap<SeatAccess>);

impl Table {
    // Specify hands in deal order and replacements/flips in reverse tail order.
    fn deal(id: &str, hands: &[Vec<TileKind>], tail: &[TileKind]) -> Self {
        Self::deal_with_draws(id, hands, tail, &[])
    }

    fn deal_with_draws(
        id: &str,
        hands: &[Vec<TileKind>],
        tail: &[TileKind],
        draws: &[TileKind],
    ) -> Self {
        let ruleset = preset_by_id(id).unwrap().resolve(&[]).unwrap();
        let n = ruleset.seat_count();
        let count = n.as_u8() as usize;
        let wall = ruleset.setup.wall_procedure.clone();
        let dice = vec![
            DiceRoll::new(vec![3; wall.dice.num_dice as usize]);
            wall.dice.rolls_per_hand as usize
        ];
        let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
        let len = stock.len();
        let offset = Wall::build_with_fixed_dice(wall, stock.clone(), SeatId(0), dice.clone())
            .unwrap()
            .break_index();
        let mut slots = vec![None; len];
        let mut put = |pos: usize, face| {
            let i = stock.iter().position(|t| t.1 == face).unwrap();
            assert!(slots[pos].replace(stock.remove(i)).is_none());
        };
        for (p, hand) in hands.iter().enumerate() {
            for (i, &k) in hand.iter().enumerate() {
                let pos = match i {
                    0..=11 => i / 4 * count * 4 + p * 4 + i % 4,
                    12 => 12 * count + p,
                    13 if p == 0 => 13 * count,
                    _ => unreachable!(),
                };
                put(pos, k);
            }
        }
        for (i, &face) in tail.iter().enumerate() {
            put(len - 1 - i, face);
        }
        for (i, &face) in draws.iter().enumerate() {
            put(13 * count + 1 + i, face);
        }
        DeterministicRng::from_seed(ShuffleSeed(42), 0).shuffle(&mut stock);
        stock.sort_by_key(|t| !t.1.is_flower());
        let mut tiles: Vec<_> = slots
            .into_iter()
            .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
            .collect();
        tiles.rotate_right(offset);
        let config = GameConfig {
            id: "settlement".into(),
            ruleset,
            dealer: SeatId(0),
            seed: ShuffleSeed(42),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: true,
                })
                .collect(),
            dealer_streak: 0,
            honba: 0,
            sorting: n.seats().map(|p| (p, SortPlan::Manual)).collect(),
        };
        let mut game = Game::start_with_fixed_dice(config, tiles, dice).unwrap().0;
        let seats = game.bind_seats();
        Self(game, seats)
    }

    fn keys(&self) -> Vec<DecisionKey> {
        match self.0.status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => vec![],
        }
    }

    fn step(&mut self, choose: impl Fn(&Decision) -> Action) {
        let keys = self.keys();
        assert!(!keys.is_empty());
        for key in keys {
            let access = self.1.get(key.seat).unwrap();
            let decision = self.0.decision(access, key.clone()).unwrap();
            let action = choose(&decision);
            assert!(
                decision.legal_actions().contains(&action),
                "{action:?} for {key:?} {:?}",
                decision.legal_actions()
            );
            self.0
                .submit(access, Command::Attempt { key, action })
                .unwrap();
        }
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }

    fn discard(&mut self, face: TileKind) {
        self.step(|decision| {
            Action::Discard(
                decision
                    .view()
                    .hand
                    .iter()
                    .find(|t| t.kind == face)
                    .unwrap()
                    .handle,
            )
        });
    }

    fn events(&self) -> Vec<EventKind> {
        self.0
            .full_record()
            .events
            .into_iter()
            .map(|e| e.kind)
            .collect()
    }

    fn paid(&self, reason: PaymentReason) -> Vec<(Account, Account, ExactRatio)> {
        self.events()
            .into_iter()
            .filter_map(|e| match e {
                EventKind::Paid(t) if t.reason == reason => Some((t.from, t.to, t.native)),
                _ => None,
            })
            .collect()
    }

    fn open_kong(id: &str) -> Self {
        let south = vec![
            d(9),
            d(9),
            d(9),
            d(1),
            d(2),
            d(3),
            b(4),
            b(5),
            b(6),
            b(1),
            b(2),
            b(3),
            d(7),
        ];
        let mut table = Self::deal(
            id,
            &[vec![d(9)], south],
            &[d(7), d(2), d(3), d(4), b(5), d(1), b(9)],
        );
        if table.0.snapshot().phase == Phase::Setup {
            table.step(|_| Action::Pass);
        }
        table.discard(d(9));
        table.step(|decision| {
            if decision.key.seat == SeatId(1) {
                decision
                    .legal_actions()
                    .iter()
                    .find(|a| matches!(a, Action::Kong(Kong::Open(_))))
                    .unwrap()
                    .clone()
            } else {
                Action::Pass
            }
        });
        table
    }
}

#[test]
fn direct_kong_fee_depends_on_preset() {
    let fees = [
        "guangdong-tuidaohu",
        "guangdong-huizhou",
        "hunan-hongzhong",
        "hunan-zhuanzhuan",
        "dazhong-jj",
    ]
    .map(|id| Table::open_kong(id).paid(PaymentReason::Kong(MeldKind::OpenKong)));
    assert_eq!(
        fees,
        [3, 3, 3, 1, 3].map(|v| vec![(Seat(SeatId(0)), Seat(SeatId(1)), ExactRatio::from_int(v))])
    );
}

#[test]
fn tuidaohu_immediate_replacement_win_charges_supplier_all_three_shares() {
    let mut table = Table::open_kong("guangdong-tuidaohu");
    table.step(|_| Action::Win);
    let mut debits = [0i128; 4];
    for (from, _, amount) in table.paid(PaymentReason::SelfDrawWin) {
        if let Seat(p) = from {
            debits[p.index()] += amount.num();
        }
    }
    assert_eq!(debits, [3, 0, 0, 0]);
}

#[test]
fn hunan_four_red_dragons_on_deal_settle_immediately_with_birds() {
    let table = Table::deal(
        "hunan-hongzhong",
        &[vec![TileKind::Dragon(Dragon::Red); 4]],
        &[b(1), d(2)],
    );
    table.0.verify_tile_conservation().unwrap();
    table.0.verify_ledger_conservation().unwrap();
    let state = table.0.snapshot();
    assert_eq!(
        (state.phase, state.seat_states[0].score),
        (Phase::Settlement, NativeScore(25009))
    );
}

#[test]
fn dazhong_shared_discard_win_skips_flips() {
    let wait = vec![
        d(1),
        d(2),
        d(3),
        b(1),
        b(2),
        b(3),
        b(4),
        b(5),
        b(6),
        d(7),
        d(8),
        b(9),
        b(9),
    ];
    let mut table = Table::deal("dazhong-jj", &[vec![d(9)], wait.clone(), wait], &[]);
    table.discard(d(9));
    table.step(|decision| {
        if matches!(decision.key.seat, SeatId(1 | 2)) {
            Action::Win
        } else {
            Action::Pass
        }
    });
    let events = table.events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, EventKind::Won { .. }))
            .count(),
        2
    );
    assert!(!events
        .iter()
        .any(|e| matches!(e, EventKind::PostWinFlipped(_))));
}

fn draw_payments(id: &str, ready: Vec<TileKind>) -> Vec<(Account, Account, ExactRatio)> {
    let red = TileKind::Dragon(Dragon::Red);
    let green = TileKind::Dragon(Dragon::Green);
    let unready = vec![
        red,
        red,
        green,
        green,
        d(2),
        d(4),
        d(6),
        d(8),
        b(1),
        b(3),
        b(5),
        b(7),
        b(9),
    ];
    let mut east = unready.clone();
    east.push(TileKind::Dragon(Dragon::White));
    let mut table = Table::deal(id, &[east, ready, unready], &[]);
    table.discard(TileKind::Dragon(Dragon::White));
    for _ in 0..150 {
        if table.keys().is_empty() {
            break;
        }
        table.step(|decision| match decision.view().phase {
            Phase::Draw => Action::Draw,
            Phase::Discard => Action::Discard(decision.view().drawn.unwrap()),
            Phase::DiscardClaims => Action::Pass,
            _ => unreachable!(),
        });
    }
    assert!(table.events().iter().any(
        |e| matches!(e, EventKind::HandSettled(s) if s.reason == SettlementReason::WallExhausted)
    ));
    table.paid(PaymentReason::ChaJiao)
}

#[test]
fn shiyan_plain_self_draw_wait_counts_at_exhaustion() {
    let wait = vec![
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        b(1),
        b(2),
        b(3),
        b(7),
        b(8),
        b(9),
        b(4),
    ];
    let payments = draw_payments("kawuxing-shiyan", wait);
    assert_eq!(
        payments,
        [0, 2].map(|p| (Seat(SeatId(p)), Seat(SeatId(1)), ExactRatio::ONE))
    );
}

#[test]
fn suizhou_charges_one_for_pure_suit_wait() {
    let wait = vec![
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        d(7),
        d(8),
        d(9),
        d(1),
        d(2),
        d(3),
        d(7),
    ];
    let payments = draw_payments("kawuxing-suizhou", wait);
    assert_eq!(
        payments,
        [0, 2].map(|p| (Seat(SeatId(p)), Seat(SeatId(1)), ExactRatio::ONE))
    );
}

#[test]
fn xiaogan_excludes_concealed_triplet_fee_from_draw_check() {
    let wait = vec![
        d(1),
        d(1),
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        d(7),
        d(7),
        d(8),
        d(9),
        d(9),
    ];
    let payments = draw_payments("kawuxing-xiaogan", wait);
    assert_eq!(
        payments,
        [0, 2].map(|p| (Seat(SeatId(p)), Seat(SeatId(1)), ExactRatio::from_int(4)))
    );
}

#[test]
fn huizhou_one_horse_hit_doubles_concealed_kong_income() {
    let east = vec![
        d(9),
        d(9),
        d(9),
        d(9),
        d(1),
        d(2),
        d(3),
        b(4),
        b(5),
        b(6),
        b(1),
        b(2),
        b(3),
        d(7),
    ];
    let mut table = Table::deal(
        "guangdong-huizhou",
        &[east],
        &[d(7), d(2), d(3), d(4), b(5), d(6), b(7)],
    );
    table.step(|decision| {
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
            .unwrap()
            .clone()
    });
    table.step(|_| Action::Win);
    assert_eq!(
        table.paid(PaymentReason::SelfDrawWin),
        [1, 2, 3].map(|p| (Seat(SeatId(p)), Seat(SeatId(0)), ExactRatio::from_int(2)))
    );
    // Three players each owe 2 for the win and 4 for the doubled kong.
    assert_eq!(table.0.snapshot().seat_states[0].score, NativeScore(25018));
}

#[test]
fn dazhong_sole_winner_flips_six_extra_tiles_for_direct_kong() {
    let mut table = Table::open_kong("dazhong-jj");
    table.step(|_| Action::Win);
    let flips: usize = table
        .events()
        .iter()
        .map(|e| match e {
            EventKind::PostWinFlipped(batch) => batch.tiles.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(flips, 11);
}

#[test]
fn hong_kong_seventh_flower_replacement_waives_declaration() {
    let south = Flower::STANDARD_EIGHT[..6]
        .iter()
        .copied()
        .map(TileKind::Flower)
        .collect();
    let mut table = Table::deal_with_draws(
        "hong-kong-qingzhang",
        &[vec![d(9)], south],
        &[b(1), d(2), d(3), b(4), d(5), d(6), b(7)],
        &[TileKind::Flower(Flower::Bamboo)],
    );
    table.discard(d(9));
    table.step(|_| Action::Pass);
    table.step(|_| Action::Draw);
    table.step(|decision| {
        assert!(decision.legal_actions().contains(&Action::FlowerWin));
        Action::ExposeFlower(decision.view().drawn.unwrap())
    });
    let key = table.keys()[0].clone();
    let decision = table
        .0
        .decision(table.1.get(key.seat).unwrap(), key)
        .unwrap();
    let replacement = decision.view().drawn.unwrap();
    assert!(decision
        .view()
        .hand
        .iter()
        .any(|t| t.handle == replacement && t.kind == b(7)));
    assert!(!decision.legal_actions().contains(&Action::FlowerWin));
}

fn completed_deal() -> Vec<TileKind> {
    vec![
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        b(1),
        b(2),
        b(3),
        b(4),
        b(5),
        b(6),
        b(7),
        b(7),
    ]
}

#[test]
fn tuidaohu_dealer_completed_deal_doubles_as_heavenly_hand() {
    let mut table = Table::deal("guangdong-tuidaohu", &[completed_deal()], &[]);
    table.step(|_| Action::Win);
    assert_eq!(table.0.snapshot().seat_states[0].score, NativeScore(25006));
}

#[test]
fn sichuan_completed_deal_after_matching_exchange_pays_heavenly_base() {
    let pass = vec![d(1), d(2), d(3)];
    let mut table = Table::deal(
        "sichuan-xuezhan",
        &[completed_deal(), pass.clone(), pass.clone(), pass],
        &[],
    );
    table.step(|decision| {
        let hand = &decision.view().hand;
        let handles = [1, 2, 3].map(|i| hand.iter().find(|t| t.kind == d(i)).unwrap().handle);
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Exchange(hs) if hs.iter().all(|h| handles.contains(h))))
            .unwrap()
            .clone()
    });
    table.step(|_| Action::ChooseMissingSuit(Suit::Wan));
    table.step(|_| Action::Win);
    // Each active opponent owes capped 8 plus the self-draw share of 1.
    assert_eq!(table.0.snapshot().seat_states[0].score, NativeScore(25027));
}

#[test]
fn sichuan_all_ready_hand_awards_precede_kong_refunds() {
    let east = vec![
        d(1),
        d(2),
        d(3),
        d(9),
        d(9),
        d(9),
        d(9),
        b(1),
        b(3),
        b(5),
        b(7),
        b(9),
        d(4),
        d(6),
    ];
    let mut south = completed_deal();
    south.pop();
    let other = vec![
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(7),
        d(8),
        b(1),
        b(3),
        b(4),
        b(6),
        b(7),
        b(9),
    ];
    let mut table = Table::deal("sichuan-xuezhan", &[east, south, other.clone(), other], &[]);
    table.step(|decision| {
        let hand = &decision.view().hand;
        let handles = [1, 2, 3].map(|i| hand.iter().find(|t| t.kind == d(i)).unwrap().handle);
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Exchange(hs) if hs.iter().all(|h| handles.contains(h))))
            .unwrap()
            .clone()
    });
    table.step(|_| Action::ChooseMissingSuit(Suit::Wan));
    table.step(|decision| {
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
            .unwrap()
            .clone()
    });
    for _ in 0..180 {
        if table.keys().is_empty() {
            break;
        }
        table.step(|decision| match decision.view().phase {
            Phase::Draw => Action::Draw,
            Phase::Discard => Action::Discard(decision.view().drawn.unwrap()),
            Phase::DiscardClaims => Action::Pass,
            _ => unreachable!(),
        });
    }
    let record = table.0.full_record();
    let replayed = Game::replay(&record, record.meta.resume_point).unwrap();
    assert_eq!(table.0.snapshot(), replayed.snapshot());
    use PaymentReason::{ChaJiao, KongRefund};
    let adjustments = table
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EventKind::Paid(t) if matches!(t.reason, ChaJiao | KongRefund) => Some(t.reason),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        adjustments,
        [ChaJiao, ChaJiao, ChaJiao, KongRefund, KongRefund, KongRefund]
    );
}

#[test]
fn harbin_accepted_pong_ting_natural_treasure_draw_pays_four() {
    let south = vec![
        d(9),
        d(9),
        b(9),
        d(1),
        d(2),
        d(3),
        b(4),
        b(5),
        b(6),
        b(1),
        b(2),
        b(3),
        d(7),
    ];
    let mut table = Table::deal_with_draws(
        "harbin",
        &[vec![d(9)], south],
        &[d(7)],
        &[b(8), b(2), b(5), d(7)],
    );
    table.discard(d(9));
    table.step(|decision| {
        if decision.key.seat != SeatId(1) {
            return Action::Pass;
        }
        let handle = decision
            .view()
            .hand
            .iter()
            .find(|t| t.kind == b(9))
            .unwrap()
            .handle;
        decision
            .legal_actions()
            .iter()
            .find(|a| {
                matches!(a, Action::Declare(decl)
            if decl.kind == DeclarationKind::PongTing && decl.discard == Some(handle))
            })
            .unwrap()
            .clone()
    });
    table.step(|_| Action::Pass);
    for p in [1, 2] {
        let view = table.0.view(table.1.get(SeatId(p)).unwrap()).unwrap();
        assert_eq!(
            view.table[1]
                .revealed
                .iter()
                .any(|t| t.reason == "bao" && t.kind == d(7)),
            p == 1
        );
    }
    for _ in 0..3 {
        table.step(|_| Action::Draw);
        table.step(|decision| Action::Discard(decision.view().drawn.unwrap()));
        table.step(|_| Action::Pass);
    }
    table.step(|_| Action::Draw);
    table.step(|_| Action::Win);
    assert_eq!(
        table.paid(PaymentReason::SelfDrawWin),
        [0, 2, 3].map(|p| (Seat(SeatId(p)), Seat(SeatId(1)), ExactRatio::from_int(4)))
    );
}

#[test]
fn kong_tariff_defaults_and_features_preserve_each_supplier_rate() {
    let default: SettlementRule = serde_json::from_str(r#"{"KongTariffs":{}}"#).unwrap();
    assert_eq!(
        default,
        SettlementRule::KongTariffs {
            open_supplier: NativeAmount(2),
            added_each: NativeAmount(1),
            concealed_each: NativeAmount(2)
        }
    );
    let mut f = preset_by_id("hunan-zhuanzhuan")
        .unwrap()
        .resolve(&[])
        .unwrap()
        .features();
    let hash = f.compute_canonical_hash();
    f.settlement_rules.reverse();
    assert_eq!(hash, f.compute_canonical_hash());
    let fee = f
        .settlement_rules
        .iter_mut()
        .find(|r| matches!(r, SettlementRule::KongTariffs { .. }))
        .unwrap();
    *fee = default;
    assert_ne!(hash, f.compute_canonical_hash());
}

#[test]
fn xueliu_second_self_draw_does_not_repeat_earthly_hand() {
    let pass = vec![d(1), d(2), d(3)];
    let mut south = completed_deal();
    south.pop();
    let mut table = Table::deal_with_draws(
        "sichuan-xueliu",
        &[pass.clone(), south, pass.clone(), pass.clone()],
        &[],
        &[b(7), b(9), b(9), b(9), b(7)],
    );
    table.step(|decision| {
        let hand = &decision.view().hand;
        let handles = pass
            .iter()
            .map(|&k| hand.iter().find(|t| t.kind == k).unwrap().handle)
            .collect::<Vec<_>>();
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Exchange(hs) if hs.iter().all(|h| handles.contains(h))))
            .unwrap()
            .clone()
    });
    table.step(|_| Action::ChooseMissingSuit(Suit::Wan));
    let discard = |decision: &Decision| {
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Discard(_)))
            .unwrap()
            .clone()
    };
    table.step(discard);
    table.step(|_| Action::Pass);
    table.step(|_| Action::Draw);
    table.step(|_| Action::Win);
    for _ in 0..3 {
        table.step(|_| Action::Draw);
        table.step(discard);
        table.step(|_| Action::Pass);
    }
    table.step(|_| Action::Draw);
    table.step(|_| Action::Win);
    let gains = table
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EventKind::Won {
                seat: SeatId(1),
                source: WinSource::SelfDraw { .. },
                score,
            } => Some(score.native_gain.0),
            _ => None,
        })
        .collect::<Vec<_>>();
    // South's first draw pays 3 × (8 + 1), then the ordinary hand pays 3 × (1 + 1).
    assert_eq!(gains, [27, 6]);
}
