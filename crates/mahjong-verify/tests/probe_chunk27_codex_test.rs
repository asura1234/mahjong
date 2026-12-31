mod replay_contract {
    use mahjong_core::{Game, ReplayJsonl};
    use mahjong_rules_core::RulesetExt;
    use mahjong_rules_presets::{sichuan::cancel_gang_changes, sichuan_xuezhan};
    use mahjong_types::*;

    fn opening() -> (Game, Transition) {
        let ruleset = sichuan_xuezhan().resolve(&[]).unwrap();
        let seats = ruleset
            .seat_count()
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect();
        Game::start(GameConfig {
            id: "opening".into(),
            sorting: ruleset
                .seat_count()
                .seats()
                .map(|s| (s, SortPlan::Manual))
                .collect(),
            ruleset,
            seats,
            dealer_streak: 0,
            honba: 0,
            dealer: SeatId::EAST,
            seed: ShuffleSeed(23),
        })
        .unwrap()
    }

    fn reply(g: &mut Game) -> Transition {
        let access = g.bind_seats();
        let GameStatus::Waiting(keys) = g.status() else {
            panic!("expected setup")
        };
        let key = keys.last().unwrap().clone();
        let token = access.get(key.seat).unwrap();
        let d = g.decision(token, key.clone()).unwrap();
        let action = d.legal_actions()[0].clone();
        g.submit(token, Command::Attempt { key, action }).unwrap()
    }

    fn position(snapshot: Snapshot) -> SavedPosition {
        SavedPosition {
            source: RecordRef {
                run_id: None,
                game_id: snapshot.game_id.clone(),
                archive_path: None,
            },
            at: snapshot.cursor,
            snapshot,
        }
    }

    #[test]
    fn fork_transition_keeps_append_only_log_contiguous_after_partial_exchange() {
        let (mut g, deal) = opening();
        let mut stream = Vec::new();
        ReplayJsonl::write_events(&mut stream, &deal.events).unwrap();
        let partial = reply(&mut g);
        assert!(partial.events.is_empty());
        ReplayJsonl::write_events(&mut stream, &partial.events).unwrap();
        let (child, fork) = g.fork(BranchId(1)).unwrap();
        ReplayJsonl::write_events(&mut stream, &fork.events).unwrap();
        let expected = child.full_record();
        let loaded = ReplayJsonl::read_local(&expected.meta, stream.as_slice())
            .expect("appending the deal, reply and fork must reproduce the child's full history");
        assert_eq!(loaded, expected);
    }

    #[test]
    fn training_position_excludes_already_submitted_choices() {
        let (mut g, _) = opening();
        reply(&mut g);
        let saved = position(g.snapshot());
        let normal = Game::restore(saved.snapshot.clone()).unwrap();
        assert_eq!(
            normal
                .snapshot()
                .pending_window
                .unwrap()
                .submitted_replies
                .len(),
            1
        );
        let write = ReplayJsonl::write_position(&mut Vec::new(), &saved);
        let resumed = Game::resume_from(&saved, "training".into());
        assert_eq!(
            (write, resumed.is_err()),
            (Err(HistoryError::InvalidPosition), true)
        );
    }

    #[test]
    fn branch_training_position_excludes_parent_continuation() {
        let (mut g, _) = opening();
        let start = g.snapshot().cursor;
        for _ in 0..4 {
            reply(&mut g);
        }
        let original = g.full_record();
        let rewound = Game::replay(&original, start).unwrap();
        let (child, transition) = rewound.fork(BranchId(1)).unwrap();
        assert_eq!(transition.events.len(), 1);
        assert_eq!(transition.events[0].kind, EventKind::BranchStarted(start));
        assert!(child.full_record().events.starts_with(&original.events));
        let mut data = Vec::new();
        ReplayJsonl::write_position(&mut data, &position(child.snapshot())).unwrap();
        let saved = ReplayJsonl::read_position(&mut data.as_slice())
            .unwrap()
            .unwrap();
        let parent_choices = saved
            .snapshot
            .events
            .iter()
            .filter(|e| {
                e.branch == start.branch
                    && e.sequence.0 > start.sequence.0
                    && matches!(e.kind, EventKind::Attempted(Action::Exchange(_)))
            })
            .count();
        assert_eq!(
            parent_choices, 0,
            "original exchange answers persisted after rewind"
        );
        assert_eq!(saved.at, child.snapshot().cursor);
        assert!(saved.snapshot.cursor.sequence < saved.at.sequence);
        assert_eq!(
            Game::restore(saved.snapshot.clone()).unwrap().status(),
            child.status()
        );
        assert!(Game::resume_from(&saved, "practice".into())
            .unwrap()
            .full_record()
            .events
            .iter()
            .all(|e| !matches!(e.kind, EventKind::Attempted(Action::Exchange(_)))));
    }

    #[test]
    fn restore_rejects_broken_inactive_branch_before_it_can_be_reexported() {
        let (mut g, _) = opening();
        let start = g.snapshot().cursor;
        for _ in 0..4 {
            reply(&mut g);
        }
        let rewound = Game::replay(&g.full_record(), start).unwrap();
        let (child, _) = rewound.fork(BranchId(1)).unwrap();
        let mut snapshot = child.snapshot();
        let attempt = snapshot
            .events
            .iter_mut()
            .find(|e| e.branch == start.branch && matches!(e.kind, EventKind::Attempted(_)))
            .unwrap();
        assert!(attempt.cause.take().is_some());
        assert!(matches!(
            Game::restore(snapshot),
            Err(EngineError::InvalidRecord)
        ));
    }

    #[test]
    fn archive_never_substitutes_a_different_resolved_rule_variant() {
        let original = opening().0.full_record();
        let mut catalog = ArchiveCatalog::new();
        catalog.register(original.meta.ruleset.clone());
        let mut bytes = Vec::new();
        ReplayJsonl::write_game(&mut bytes, &original, &catalog).unwrap();
        let variant = sichuan_xuezhan().resolve(&cancel_gang_changes()).unwrap();
        assert_ne!(variant, original.meta.ruleset);
        catalog.register(variant.clone());
        assert_eq!(
            ReplayJsonl::read_game(&mut bytes.as_slice(), &catalog).unwrap(),
            Some(original.clone())
        );
        let key = ArchiveCatalog::key_for(&original.meta.ruleset);
        catalog.rulesets.insert(key.clone(), variant);
        assert_eq!(
            ReplayJsonl::read_game(&mut bytes.as_slice(), &catalog),
            Err(HistoryError::MissingDefinition(key))
        );
    }

    #[test]
    fn restore_same_game_preserves_origin() {
        let mut original = opening().0.full_record();
        original.meta.source = GameSource::Evaluation;
        let game = Game::replay(&original, original.meta.resume_point).unwrap();
        assert_eq!(game.full_record().meta.source, GameSource::Evaluation);
        let restored = Game::restore(game.snapshot()).unwrap();
        assert_eq!(restored.full_record().meta.source, GameSource::Evaluation);
    }

    #[test]
    fn seat_reader_rejects_east_deal_relabelled_as_south() {
        let mut bytes = Vec::new();
        ReplayJsonl::write_seat(&mut bytes, &opening().0.full_record(), SeatId::EAST).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["seat"] = serde_json::to_value(SeatId::SOUTH).unwrap();
        value["view"] = serde_json::to_value(RecordView::Seat(SeatId::SOUTH)).unwrap();
        let mut line = serde_json::to_vec(&value).unwrap();
        line.push(b'\n');
        let result = ReplayJsonl::read_seat(&mut line.as_slice());
        assert!(
            result.is_err(),
            "accepted East's OwnDeal as South's despite a PublicDeal for South"
        );
    }

    #[test]
    fn incompatible_engine_has_a_separate_version_diagnostic() {
        let mut full = opening().0.full_record();
        let expected = full.meta.engine_version.clone();
        let recorded = "future-build".to_string();
        let mut catalog = ArchiveCatalog::new();
        catalog.register(full.meta.ruleset.clone());
        let mut bytes = Vec::new();
        ReplayJsonl::write_game(&mut bytes, &full, &catalog).unwrap();
        let mut wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        wire["engine_version"] = recorded.clone().into();
        let mut encoded = serde_json::to_vec(&wire).unwrap();
        encoded.push(b'\n');
        assert_eq!(
            ReplayJsonl::read_game(&mut encoded.as_slice(), &catalog),
            Err(HistoryError::IncompatibleEngine {
                recorded: recorded.clone(),
                expected: expected.clone()
            })
        );
        full.meta.engine_version = recorded.clone();
        assert_eq!(
            Game::replay(&full, full.meta.resume_point).unwrap_err(),
            EngineError::IncompatibleEngine { recorded, expected }
        );
    }

    #[test]
    fn nested_training_forks_replay_only_their_own_exchange_and_discard() {
        let (mut parent, _) = opening();
        let initial = parent.snapshot().cursor;
        for _ in 0..4 {
            reply(&mut parent);
        }
        let (mut first, _) = Game::replay(&parent.full_record(), initial)
            .unwrap()
            .fork(BranchId(1))
            .unwrap();
        for _ in 0..4 {
            reply(&mut first);
        }
        let missing = first.snapshot().cursor;
        for _ in 0..4 {
            reply(&mut first);
        }
        let (mut second, _) = Game::replay(&first.full_record(), missing)
            .unwrap()
            .fork(BranchId(2))
            .unwrap();
        for _ in 0..4 {
            reply(&mut second);
        }
        let tokens = second.bind_seats();
        let GameStatus::Waiting(keys) = second.status() else {
            panic!("expected discard")
        };
        let key = keys[0].clone();
        let token = tokens.get(key.seat).unwrap();
        let d = second.decision(token, key.clone()).unwrap();
        let action = d
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Discard(_)))
            .unwrap()
            .clone();
        second
            .submit(token, Command::Attempt { key, action })
            .unwrap();
        let mut line = Vec::new();
        let original = position(second.snapshot());
        ReplayJsonl::write_position(&mut line, &original).unwrap();
        let saved = ReplayJsonl::read_position(&mut line.as_slice())
            .unwrap()
            .unwrap();
        assert_eq!(saved.at, original.at);
        assert_eq!(
            saved
                .snapshot
                .events
                .iter()
                .filter(|e| matches!(e.kind, EventKind::Attempted(Action::Exchange(_))))
                .count(),
            4
        );
        assert_eq!(
            saved
                .snapshot
                .events
                .iter()
                .filter(|e| matches!(e.kind, EventKind::Attempted(Action::ChooseMissingSuit(_))))
                .count(),
            4
        );
        let mut restored = Game::restore(saved.snapshot.clone()).unwrap();
        assert_eq!(restored.status(), second.status());
        let access = restored.bind_seats();
        for seat in SeatCount::Four.seats() {
            assert_eq!(
                second.view(tokens.get(seat).unwrap()).unwrap(),
                restored.view(access.get(seat).unwrap()).unwrap()
            );
        }
        let mut again = Vec::new();
        ReplayJsonl::write_position(&mut again, &saved).unwrap();
        assert_eq!(again, line);
    }

    #[test]
    fn fork_after_local_restart_does_not_repeat_a_durable_exchange_reply() {
        let (mut game, _) = opening();
        assert!(reply(&mut game).events.is_empty());
        let checkpoint = game.full_record();
        let mut stream = Vec::new();
        ReplayJsonl::write_events(&mut stream, &checkpoint.events).unwrap();
        let loaded = ReplayJsonl::read_local(&checkpoint.meta, stream.as_slice()).unwrap();
        let restarted = Game::replay(&loaded, loaded.meta.resume_point).unwrap();

        let (child, fork) = restarted.fork(BranchId(1)).unwrap();
        ReplayJsonl::write_events(&mut stream, &fork.events).unwrap();
        let expected = child.full_record();
        let recovered = ReplayJsonl::read_local(&expected.meta, stream.as_slice())
            .expect("appending a fork to a durable partial window must keep the log readable");
        assert_eq!(recovered, expected);
    }

    #[test]
    fn fork_after_private_snapshot_restore_appends_the_uncommitted_exchange_reply() {
        let (mut game, deal) = opening();
        let mut stream = Vec::new();
        ReplayJsonl::write_events(&mut stream, &deal.events).unwrap();
        let partial = reply(&mut game);
        assert!(partial.events.is_empty());
        ReplayJsonl::write_events(&mut stream, &partial.events).unwrap();

        // A private snapshot does not append any transition to the host log.
        let restored = Game::restore(game.snapshot()).unwrap();
        let (child, fork) = restored.fork(BranchId(1)).unwrap();
        ReplayJsonl::write_events(&mut stream, &fork.events).unwrap();
        let expected = child.full_record();
        let recovered = ReplayJsonl::read_local(&expected.meta, stream.as_slice())
            .expect("restoring a private snapshot must preserve the next append position");
        assert_eq!(recovered, expected);
    }
}
