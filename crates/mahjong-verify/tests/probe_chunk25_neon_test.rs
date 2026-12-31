use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn start_with_changes(
    id: &str,
    changes: &[RuleChange],
) -> (Game, SeatMap<mahjong_core::SeatAccess>) {
    let base = preset_by_id("riichi-wrc-2025").unwrap();
    let ruleset = resolve_ruleset(&base, changes).unwrap();
    let n = ruleset.seat_count();
    let cfg = GameConfig {
        id: GameId::new(id),
        ruleset,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(7),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        dealer_streak: 0,
        honba: 0,
        sorting: n.seats().map(|seat| (seat, SortPlan::Automatic)).collect(),
    };
    let (mut game, _) = Game::start(cfg).unwrap();
    let access = game.bind_seats();
    (game, access)
}

fn east_decision(game: &Game, access: &SeatMap<mahjong_core::SeatAccess>) -> Decision {
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected waiting status");
    };
    let key = keys
        .into_iter()
        .find(|k| k.seat == SeatId::EAST)
        .expect("east decision key");
    game.decision(access.get(SeatId::EAST).unwrap(), key)
        .unwrap()
}

#[test]
fn expiry_plan_evaluates_non_phase_facts() {
    let base = preset_by_id("riichi-wrc-2025").unwrap();
    let mut missed = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "penalty.missed_discard")
        .unwrap()
        .clone();
    missed.clauses[0].when = Predicate::All(vec![
        Predicate::Fact(Fact::OwnDiscardTurn),
        Predicate::Fact(Fact::IsDealer),
    ]);

    let (mut game, access) = start_with_changes("dealer-expiry-fact", &[RuleChange::Set(missed)]);
    let d = east_decision(&game, &access);
    let res = game.submit(
        access.get(SeatId::EAST).unwrap(),
        Command::Expire {
            key: d.key,
            obligation: d.obligation,
        },
    );
    let total_paid = res.as_ref().map(|t| {
        t.events
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Paid(p) => Some(p.beans),
                _ => None,
            })
            .sum::<ExactRatio>()
    });
    assert_eq!(
        total_paid,
        Ok(ExactRatio::from_int(600)),
        "dealer-guarded ObligationExpired clause should punish dealer expiry"
    );
}

#[test]
fn explicit_unsupported_end_turn_is_not_overridden_by_expiry_plan() {
    let base = preset_by_id("riichi-wrc-2025").unwrap();
    let mut actions = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "actions.core")
        .unwrap()
        .clone();
    actions.clauses.push(Clause {
        hook: Hook::Attempt(ActionKind::EndTurn),
        when: Predicate::Fact(Fact::OwnDiscardTurn),
        effect: Effect::Impossible(BlockReason::UnsupportedAction),
    });

    let (mut game, access) =
        start_with_changes("unsupported-end-turn", &[RuleChange::Set(actions)]);
    let d = east_decision(&game, &access);
    let res = game.submit(
        access.get(SeatId::EAST).unwrap(),
        Command::Attempt {
            key: d.key,
            action: Action::EndTurn,
        },
    );
    assert_eq!(
        res.map(|_| ()),
        Err(EngineError::Impossible(BlockReason::UnsupportedAction)),
        "explicit Attempt(EndTurn) Impossible(UnsupportedAction) must not fall back to expiry_plan"
    );
}
