# Mahjong rule language

**Proposed design.** A rule describes one mechanic. A ruleset selects rules. For example, 四川麻将 can include 定缺, 血战到底, 碰 and 七对. Each has a stable ID. Changing the response to 错碰 should require editing only the 碰 rule or its permitted parameters.

A named ruleset version exposes only approved, bounded overrides. Resolve defaults once and use the resulting definition for preview, execution, replay identity and model features. New mechanics require reviewed Rust primitives.

The [engine API](game-engine.md#rules-and-rulesets) accepts typed Rust values. The text syntax below is a compact way to author the same values. Parse once, resolve the entire ruleset before dealing and use the same compiled rules for play, scoring, training and replay.

## Player count

Each ruleset must include exactly one [seat count rule](game-engine.md#seat-count). Use `on setup => set_seat_count(4)` for a four-player game or `on setup => set_seat_count(3)` for a three-player game. The starting count stays fixed when a winner retires. Use `active_seats` for continuation decisions.

## Visibility of rule facts

The validator tracks which seat can observe every fact, including facts derived from other predicates. A rule that affects attempts, legal actions, ordering, masks or pre-action feedback may read only the [recipient’s permitted evidence](game-engine.md#seat-access-and-bot-inputs). Reject definitions that depend on hidden information, whether entered as Rust or text.

For example, 东’s discard options may depend on 东’s 定缺 choice. A guard that hides 三万 because 西 could 胡 on it would disclose 西’s wait and must fail validation. After 东 discards, Rust checks 西’s own eligibility privately for 西. Resolve competing responses before reporting the public result. Settlement can inspect private hands for rules like 查叫 and publishes only the prescribed outcome.

## Action rulings

A rule can define when a particular attempt is legal, when it incurs a penalty and when it is impossible. This example uses the provisional four-seat practice amounts.

```text
rule pong {
  on attempt(pong) when discard_response & has_pair(offered) & may_claim => legal
  on attempt(pong) when own_discard_turn => punish(
    wrong_pong,
    pay(actor, other_seats, each(beans(200)), now),
    retry_same_obligation
  )
  on attempt(pong) when discard_response & !(has_pair(offered) & may_claim) => punish(
    wrong_pong,
    pay(actor, other_seats, each(beans(200)), at_resolution),
    forfeit_claim
  )
  on attempt(pong) otherwise => impossible
}
```

| Situation | Ruling | Consequence |
| --- | --- | --- |
| 吃 has no rule in 四川麻将 | Impossible | Exclude the attempt. A direct submission changes nothing. |
| A player owes a draw and tries to discard | Impossible | Keep the draw pending. No penalty. |
| A player owes a discard and declares 碰 | Punishable | Pay the three other seats 200 金豆 each. Keep the discard due. |
| An eligible player holds two matching tiles and claims a discard | Legal | Enter claim resolution. Only the winning claim consumes tiles. |

`discard_response` and `own_discard_turn` refer to the acting seat’s decision. `has_pair(offered)` checks its own usable tiles. `may_claim` checks claim restrictions independent of rival replies. A declaration can be punishable even when it has no valid target. Use the [practice ruling table](../product/rulesets.md#required-steps-and-violations). Here `other_seats` includes retired seats. At three seats use 300 each. Freeze recipients when the window opens and commit response fines with the other rulings.

**Resolution order**

1. Rust validates the seat, decision key and references. Malformed commands never enter the rule evaluator.
2. Each supported action has one owning rule. Match its guarded clauses against the frozen decision. Use `otherwise` only when no guard matches. An absent action or missing match is impossible. Other rules may add restrictions to an otherwise legal action.
3. A restriction may block the action or specify a violation plan. Reject overlapping outcomes during resolution. If the validator cannot prove guards disjoint, require disjoint cases or one explicit fallback. Never let file order decide or silently stack two fines.
4. `classify` returns the ruling without side effects. `submit` rechecks the ruling and commits once. A punishable attempt records the rule, violation code, payer, recipients, amount, payment timing and recovery. A rejected command consumes nothing. Resolve legal claims together before moving any tiles.

`retry_same_obligation` gives the actor a fresh decision key with the same outstanding duty and deadline. Retrying an old key cannot charge twice. `forfeit_claim` consumes the response. `end_hand` enters settlement. Validate recovery against the hook and reject missing payment terms, undefined recipients or a recovery with no way to continue.

Use separate hooks for missed obligations and settlement. In practice a timed discard expiring triggers 漏打 once and leaves the discard due. An optional claim expiring resolves as 过. 查花猪 and 查叫 depend on the final position and [reason play ended](../product/rulesets.md#sichuan-settlement-checks). They can cost 金豆 even when every preceding action was legal. A bot watchdog failure has no gameplay hook.

## Hand patterns

Match an unordered collection of tiles and locked melds. Each atom consumes a disjoint group. A successful whole-hand match accounts for every playable tile exactly once, including the proposed winning tile. Bonus tiles stay separate.

| Expression | Meaning |
| --- | --- |
| `(seq \| triplet \| kong){4} pair` | Four sets and a pair. A declared kong consumes four tiles and fills one set slot. |
| `pair{7}` | Seven pairs. A ruleset can allow two pairs of the same kind. |
| `(triplet \| kong){4} pair` | A decomposition with no sequences. |
| `pair{7} & distinct_pairs` | Seven pairs of different kinds. |

`|` offers alternatives, adjacency combines groups and `{n}` requires an exact bounded count. `&` combines tests on the same hand or decomposition. `!` negates a predicate. Group order and tile arrangement are irrelevant. Preserve locked melds. A kong atom requires a declared kong. Try all valid decompositions when scoring, then apply the ruleset’s combination, exclusion and cap rules.

```text
rule seven_pairs {
  on check_shape when closed & matches(pair{7}) => accept_shape
}
```

For example, `11223344556677万` matches both seven pairs and four sequences plus a pair. Preserve both interpretations for scoring. Passing a shape test alone does not establish a legal 胡. Restrictions like 定缺, win source and minimum score still apply.

## Rules across phases

One rule may govern several steps. This illustrative 定缺 rule blocks a wrong-suit discard while the player still holds the suit they chose to clear. A separate false-win rule can specify what happens on a failed 胡 declaration.

```text
rule ding_que {
  on opening => require_missing_suit
  on restrict(discard) when holds_missing & !is_missing(tile) => impossible
  on check_win when winning_hand_has_missing => deny_win
}

rule xue_zhan_dao_di {
  on wins_resolved => retire_winners
  on after_retirement when active_seats <= 1 => end_hand
}
```

Check 胡 against the complete candidate hand, including a claimed discard. Resolve all winners on one discard before retiring any seat. The ordinary wall exhaustion rule still applies. To keep winners active, replace 血战到底 with 血流成河 in the ruleset. 定缺 is unchanged.

## Win circumstances

A hand pattern matches tiles. A circumstance rule matches the [winning event and its cause](game-engine.md#win-circumstances). The following fragments illustrate a one-番 direct draw bonus, the discard case of 杠上炮 and a separate optional payment rule. Resolve their values and exclusions per ruleset.

```text
rule gang_shang_hua {
  on score_win when self_draw & draw_cause(kong_replacement) => award(gang_shang_hua, fan(1))
}
rule gang_shang_pao {
  on score_win when discard_win & first_discard_after_kong => award(gang_shang_pao, fan(1))
}
rule hu_jiao_zhuan_yi {
  on wins_resolved when discard_win & first_discard_after_kong => adjust_kong(transfer_to_winners)
}
```

`draw_cause` checks the immediate source. `first_discard_after_kong` checks the discarder’s linked turn, even when the discarded tile came from the original hand. A robbed 加杠 is a different win source. An edition that also counts a second 加杠 as 杠上炮 must match the preceding completed 杠 separately and define how awards combine. Reject competing cancellation and transfer policies for the same proceeds. An award can change qualification or value. Only settlement moves 金豆.

## Rules for the playing model

Both DSL text and native Rust definitions resolve to the same typed rules. Derive the proposed [model input](../training/playing-model.md#learning-what-rules-mean) from those resolved rules. A change in spelling, whitespace, display name or order of independent clauses must leave the features unchanged. A change in a payout, condition, priority or continuation rule must remain distinguishable when it changes play.

Validate the feature schema against the checkpoint before assigning a neural seat. If a rule cannot be represented, report the unsupported mechanic explicitly. Never silently drop a condition or substitute a familiar regional default. Keep the raw DSL available for authoring and inspection.

## Rust representation

These two declarations describe the same clause.

```text
on wins_resolved => retire_winners
```

```rust
Clause {
    hook: Hook::WinsResolved,
    when: Predicate::Always,
    effect: Effect::RetireWinners,
}
```

`rule.rs` defines the typed vocabulary. `rule_dsl.rs` parses text and reports the source location of invalid syntax. `ruleset.rs` validates both input paths. `adjudication.rs` classifies attempts. Only Rust transitions change tile ownership, seat status or ledger balances.

Keep hooks, facts and effects finite and typed. Reject unavailable facts such as `offered` outside a claim context, unknown effects, unbounded repetition and contradictory continuation rules. Bound pattern work by the tile inventory and allowed group count. New primitives require Rust support, replay versioning, rule features and independent fixtures. Recombining known primitives only requires a new validated ruleset.

For parity tests, build the same rules through both paths. Compare normalized definitions, candidate lists, rulings, violation plans, events and balances on fixed deals. Verify that changing a penalty changes the payment without changing a legal claim or the wall order.
