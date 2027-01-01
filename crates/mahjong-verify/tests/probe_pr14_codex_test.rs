use mahjong_core::Game;
use mahjong_rules_core::RulesetExt;
use mahjong_types::*;

#[test]
fn dealer_extra_wildcard_keeps_an_unconditional_opening_win_payable() {
    // The same legal action pays one base unit per opponent on both sides of 255.
    for starting_size in [254, 255] {
        let faces: Vec<_> = (0..=u8::MAX)
            .map(|i| TileKind::Joker(JokerSlot::Specific(i)))
            .collect();
        let stock = faces.iter().map(|&face| (face, 4)).collect();
        let clause = |hook, effect| Clause {
            hook,
            when: Predicate::Always,
            effect,
        };
        let ruleset = Ruleset {
            id: "opening".into(),
            name: "Unconditional opening win".into(),
            version: "1".into(),
            allowed_changes: ChangePolicy::Locked,
            edition_status: EditionStatus::Provisional,
            rules: vec![Rule {
                id: "deal".into(),
                clauses: vec![
                    clause(Hook::Setup, Effect::SetSeatCount(SeatCount::Four)),
                    clause(Hook::Setup, Effect::SetStartingHandSize(starting_size)),
                    clause(
                        Hook::Setup,
                        Effect::SetTileInventory(TileInventorySpec::Custom(stock)),
                    ),
                    clause(
                        Hook::Setup,
                        Effect::ConfigureWildcard(WildcardConfig {
                            wildcards: faces,
                            constraint: WildcardConstraint::AnyPlayable,
                            dynamic_indicator: None,
                            max_per_hand: None,
                            no_wildcard_bonus_fan: None,
                        }),
                    ),
                    clause(Hook::Attempt(ActionKind::OpeningWin), Effect::Legal),
                ],
            }],
        }
        .resolve(&[])
        .unwrap();
        let dealer = SeatId::EAST;
        let config = GameConfig {
            id: "opening".into(),
            seats: SeatCount::Four
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore::ZERO,
                    is_bot_placeholder: false,
                })
                .collect(),
            ruleset,
            sorting: SeatMap::new(),
            dealer,
            dealer_streak: 0,
            honba: 0,
            seed: ShuffleSeed(0),
        };
        let (mut game, _) = Game::start(config).unwrap();
        let seats = game.bind_seats();
        let dealer_tiles = usize::from(starting_size) + 1;
        assert_eq!(
            game.snapshot().seat_states[dealer.index()].hand.len(),
            dealer_tiles
        );
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("expected opening actions");
        };
        for key in keys {
            let access = seats.get(key.seat).unwrap();
            let action = if key.seat == dealer {
                Action::OpeningWin
            } else {
                Action::Pass
            };
            assert_eq!(game.classify(access, &key, &action), Ok(Ruling::Legal));
            let result = game.submit(access, Command::Attempt { key, action });
            assert_eq!(
                result.map(|_| ()),
                Ok(()),
                "{dealer_tiles} dealer wildcards"
            );
        }
        let GameStatus::Finished(result) = game.status() else {
            panic!("the opening win should end the hand");
        };
        assert_eq!(result.final_scores.get(dealer), Some(&NativeScore(3)));
        for seat in SeatCount::Four.seats().filter(|&s| s != dealer) {
            assert_eq!(result.final_scores.get(seat), Some(&NativeScore(-1)));
        }
    }
}
