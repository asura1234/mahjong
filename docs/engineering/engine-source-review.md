# Mahjong engine source review

This review informs the [Rust engine design](game-engine.md), [rule language](rule-language.md) and [playing model](../training/playing-model.md#encoding-one-decision). It covers source inspection only. The links below pin the files examined. The proposed behavior and tests are our own design decisions. House rules still come from the selected [ruleset](../product/rulesets.md).

## Playable games

### Sichuan Mahjong

[huacnlee/mahjong](https://github.com/huacnlee/mahjong) implements a playable 血战到底 table. Its [claim resolution](https://github.com/huacnlee/mahjong/blob/bc99fe1334e8f271917abe309262304686271b61/game/engine.ts#L379-L433) collects responses, orders winners from the source seat and handles a robbed 补杠. Its [wall exhaustion logic](https://github.com/huacnlee/mahjong/blob/bc99fe1334e8f271917abe309262304686271b61/game/engine.ts#L459-L492) separates 花猪, ready and unready seats.

**Adopt** one decision window per offered tile and one settlement pass over the eligible seats. Make simultaneous-win policy, winner retirement, next turn and penalty overlap explicit rules. Keep the fourth tile pending until 抢杠胡 resolves. This avoids temporarily completing a 杠 and then undoing it. Preserve the player’s actual mistaken attempt when a rule defines a violation.

### 電脳麻将

[kobalab/Majiang](https://github.com/kobalab/Majiang) [loads](https://github.com/kobalab/Majiang/blob/bc4fc6a14b340daa811a8c2079aaed4ae4cc5ce5/src/js/majiang.js#L9) [kobalab/majiang-core](https://github.com/kobalab/majiang-core). The core records the full [initial hands and draws](https://github.com/kobalab/majiang-core/blob/7e964296dd8eb5ff5a32f8182acdc6a0c2a81cbb/lib/game.js#L249-L289) and constructs separate messages for each player. [Replacement draws](https://github.com/kobalab/majiang-core/blob/7e964296dd8eb5ff5a32f8182acdc6a0c2a81cbb/lib/game.js#L395-L416) receive the same protection.

**Adopt** one authoritative history and a distinct view for each recipient. Construct the permitted event fields explicitly in Rust. Reuse that projection for live play, replay and export so a new private field in the full record stays private by default.

## Training and simulation

### Sichuan self-play

[xubzhlin/mjai](https://github.com/xubzhlin/mjai) pairs a Rust simulator with a Python training loop. The [self-play driver](https://github.com/xubzhlin/mjai/blob/eddb1c2f1c07b3ad6f7eaa72bd2c2beb141c58bc/mjai/selfplay.py#L202-L245) processes 换三张 and 定缺 before normal turns. The [Rust response detector](https://github.com/xubzhlin/mjai/blob/eddb1c2f1c07b3ad6f7eaa72bd2c2beb141c58bc/engine/src/arena/game.rs#L454-L479) groups responders by action.

**Adopt** explicit opening choices and separate response windows. Use one common decision interface for all phases. Enumerate every allowed alternative for a seat before comparing claims across seats. A seat able to 胡 can still choose 碰 or 过 where permitted. Keep the complete eligibility lists private.

### When a count reveals a hidden tile

The [Rust encoder’s remaining-count calculation](https://github.com/xubzhlin/mjai/blob/eddb1c2f1c07b3ad6f7eaa72bd2c2beb141c58bc/engine/src/observation/encoder.rs#L157-L183) subtracts tiles in all active hands. Other channels use [initial missing-suit information and clearing progress](https://github.com/xubzhlin/mjai/blob/eddb1c2f1c07b3ad6f7eaa72bd2c2beb141c58bc/engine/src/observation/encoder.rs#L244-L277). Under our visibility rules, those inputs can reveal private facts even if the model never receives an opponent’s hand directly.

Assume four copies of 三万, one in 东’s hand and one publicly discarded. Keep the visible history and tile totals fixed. Swap one concealed 三万 in 西’s hand with an unseen 七筒 in the wall.

| From 东’s perspective | Before swap | After swap |
| --- | ---: | ---: |
| Own and public 三万 | 2 | 2 |
| 三万 in 西’s hand, known only to the simulator | 1 | 0 |
| 三万 in the wall, assuming no other hidden copies | 1 | 2 |
| Unseen 三万 the policy may derive | 2 | 2 |

**Decision.** The model encoder takes only the engine’s `PolicyInput`. No board, seat lookup or replay handle enters it. If a change to the hidden deal changes any input feature, candidate or mask for 东, block training on that path. The same rule applies to the value, opponent and risk heads.

### RiichiEnv

[smly/RiichiEnv](https://github.com/smly/RiichiEnv) builds [per-seat observations and incremental events](https://github.com/smly/RiichiEnv/blob/d14ff66006dc1e82e0c4aed8aa543b2435ce5947/riichienv-core/src/state/mod.rs#L181-L253). Its [draw visibility tests](https://github.com/smly/RiichiEnv/blob/d14ff66006dc1e82e0c4aed8aa543b2435ce5947/riichienv-core/tests/observation_drawn_tile.rs#L84-L165) exercise 抢杠胡 in live and replay paths.

**Adopt** incremental visible events with a caller-held cursor. Reading the same decision twice must return the same input, including after a bot timeout. Keep the offered tile separate from the latest private draw. Use the same rule when replaying a saved position. Hand analysis remains with the player and teacher.

### MahJax

[nissymori/mahjax](https://github.com/nissymori/mahjax) rotates [action history into the observer’s frame](https://github.com/nissymori/mahjax/blob/f4f1b8003878abdcd7ba842c568b557aa7ecb7e1/mahjax/mahjong_4p/observation.py#L172-L180), guards [draw visibility at response and terminal states](https://github.com/nissymori/mahjax/blob/f4f1b8003878abdcd7ba842c568b557aa7ecb7e1/mahjax/mahjong_4p/observation.py#L215-L227) and has a [separate privileged observation](https://github.com/nissymori/mahjax/blob/f4f1b8003878abdcd7ba842c568b557aa7ecb7e1/mahjax/mahjong_4p/observation.py#L372-L397).

**Adopt** observer-relative rows for all four heads. Preserve the original seat mapping across 血战到底 retirements. Give a missing fourth seat and a retired fourth player different masks. Reserve full information for simulation, authorized replay and verification. Exclude it from every head, including during training.

## Regression cases

These are planned acceptance tests. Use fixed deals and compare live decisions with JSONL replay and restored starts. Run the same cases against the CPU reference and each accelerated backend before training.

| Case | Manipulation | Expected result |
| --- | --- | --- |
| Hidden count | Swap 西’s concealed 三万 with a wall tile as above | Identical 东 input bytes, masks and deterministic choice. A later public discard can change the next input. |
| Claimed discard | 西 discards 三万 and 南 exposes two more to 碰 | 东 sees three public copies. The history entry for the claimed discard adds no fourth copy. |
| 抢杠胡 | 西 draws 八筒 but adds a previously held 五万 to a 碰 | 东 sees the offered 五万. Varying 八筒 changes nothing for 东. If robbed, the 碰 remains and no replacement or 杠 payment occurs. |
| 一炮多响 | Two seats 胡 the same discard and a third requests 碰. Reverse response arrival order. | Identical winners and transfers under the multiple-win rule, one physical tile and no 错碰 fine for the legal losing claim. |
| Retry and fork | Read one cursor twice, retry a stalled worker, then fork before its decision | Identical repeated reads, no skipped event, old cursor rejected on the new branch. |
| Three versus four | Compare a three-player deal with a four-player deal after one winner retires | Both have three active seats. Only the second retains the winner’s public record and applicable settlement claims. |
| Last decision | Finish a hand while a private draw is still recorded | No terminal action sampled. No carryover of the previous private tile into the next deal. |
