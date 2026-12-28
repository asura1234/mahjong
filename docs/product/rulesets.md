# Mahjong rulesets

The same playing model must support all four families below. 四川血战到底 is a priority for family practice and a candidate for early emphasis in training. Each row describes a published version we can test. Exact house rules and launch presets remain open.

## Ruleset selection

- **Main ruleset** — Choose a named game such as 四川血战到底, 四川血流成河 or 日本立直. Family names such as 四川 group these choices in the menu.
- **Sub-rules** — Resolve the main ruleset’s supported options, including any fixed requirements. For 四川血战到底, record the 定缺 and 换三张 rules, scoring, cap and penalties. Confirm the family’s exact settings before naming a family preset.
- **Preset** — Give each complete configuration a stable ID and version. A setting that changes legal moves or payouts changes the effective preset. Language, voices, bot difficulty and human prompts are separate preferences.
- **Training** — The [shared Rust engine](../engineering/architecture.md#shared-rust-engine) runs the same preset in self-play and on the device. Cover every family over the full run. Track individual sub-rule combinations separately in [training and evaluation](../training/playing-model.md#training-coverage).

## Required families

| Ruleset | Tiles | Decisions the game and model must handle |
| --- | ---: | --- |
| [国标 · MCR](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf) | 144 | Replace flowers. Score [81 patterns](https://www.mdpi.com/1999-4893/16/5/235). A hand needs 8 points before flower bonuses. Completing the tile pattern alone can leave a player short. |
| [日本 · 四人立直, WRC 2025](https://www.worldriichi.org/wrc-rules) | 136 | Check for a yaku. Track 立直, 宝牌 and 振听. A player in 振听 may still win by self-draw. WRC excludes red fives, while the [MahJax baseline](https://huggingface.co/nissymorimori/mahjax-baselines) includes them. |
| [广东 · 鸡平胡](https://www.gametea.com/news/201106/1903.html) | 136 | The next player may 吃. Allow wins on discards subject to 漏胡. Track the scoring cap. |
| [广东 · 推倒胡](https://www.jj.cn/news/320/20111025103000019369.shtml) | 136 | In this version, allow 碰 and 杠, forbid 吃 and ordinary discard wins, and allow 抢加杠胡. |
| [四川 · 血战到底](https://mahjchina.com/zh-cn/games/sichuan/) | 108 | Use suits only. Support optional 换三张, then 定缺. Clear the missing suit first. No 吃. Winners stop playing. Continue until three winners or wall exhaustion. |
| [四川 · 血流成河](https://www.gametea.com/ask/201701/4650.html) | 108 | Winners keep playing and can win again or deal into another win. Settle after the wall runs out. |

## Other regional variants to test later

- [香港清章](https://www.hkmahjong.org/rules) — The local name 廣東牌 can refer to Hong Kong rules. Keep it distinct from the two Guangdong presets above.
- [台湾十六张](https://www.hefenmahjong.com/zh-hant/rules/taiwanese) — A standard win takes five sets and a pair. This tests whether the model assumes a 13-tile starting hand.
- [武汉开口翻](https://www.gameabc.com/news/201707/4178.html) — Wildcards (赖子), exposed sets and special kongs change both tile value and payment.

## Tests that distinguish the rules

- **Same discard, different risk** — Offer an otherwise winning discard to a player with no missed-win restriction. 鸡平胡 can permit 胡. The cited 推倒胡 version forbids it. Even before the discard, the opponent should value the risk differently.
- **Same first win, different future** — In 血战, remove the winner from subsequent turns. In 血流, keep that seat active and continue assigning rewards.
- **Same shape, different eligibility** — In MCR, seven qualifying points plus a flower still fails the minimum. In riichi, test an otherwise valid self-draw separately from a discard blocked by 振听.
- **Same ruleset name, different data** — The [Botzone MCR test set](https://huggingface.co/datasets/Dannibal/mcr-final2026-testset) uses a 136-tile wall. Keep its cases separate from full 144-tile MCR.
