# What I want to accomplish

[Why I’m building this game](motivation.md)

## What the trainer is for

**Our ultimate measure of success is whether players get better at Mahjong inside the app.** Think Zwift for Mahjong. Playing the game is how people practice. Make it enjoyable enough to keep playing and let them ask why, rewind and try again whenever they want. Measure improvement later, when they face unfamiliar hands in the app without help.

For example, after practicing missed 碰 calls, can I hear a bot announce a discard, spot the opportunity in time and decide whether calling helps my hand with prompts turned off?

## Does the trainer make me better at 四川麻将?

My main measure is how many costly mistakes I make per 100 scored decisions in fresh hands without help. I’ll measure that before I start training and again after I’ve had time to forget the examples. I want to see that number come down under my in-laws’ rules, even on days when I’m unlucky.

- Practice my in-laws’ house rules against opponents I can keep up with. Move up a difficulty when I’m ready.
- Learn 牌型 one puzzle at a time. I want to spot every tile I can 胡, work out what to discard and ask the teacher follow-up questions until I can explain the hand myself.
- Play a few games to find out where I stand. Keep my starting score and progress on my device so I can see whether playing with the teacher gets me to 筑基, 心转手 and eventually 上层.
- Work toward 上层 with help from the strongest coach I can build. After a lesson, recognize the same pattern in a different hand and make the decision on my own.
- Give my in-laws an Android game they can enjoy offline, even if I never release it in an app store.

## Spring Festival wrap-up

**By February 13, 2027**, I want to wrap up this round of development and decide whether to launch the app publicly or keep it as a passion project. I want to look at what I can actually play, whether my Mahjong has improved and how much I enjoyed building it.

Either way, I plan to open-source Mahjong alongside Bus so people can see how I built the game with coding agents.

I also want to get back to a healthier routine. That means taking full days off, exercising regularly and spending more time with carbon beings than silicon beings.

## What I want to learn by building it

- **Model training** — Train a small generalist model through self-play in Rust across 国标、日本立直、广东 and 四川. Rent cloud GPUs for training and benchmark the checkpoints on my Mac mini.
- **Agent design** — Build a coach that can explain why one discard was better than another, given what I knew at the time. Learn when the evidence is too weak to say anything useful.
- **Backend development** — Build and run the coaching service on a Mac mini. Learn what happens when a request is slow, fails or gets retried halfway through a game.
- **Web development** — Take the time to learn React and TypeScript properly. I want to be able to read, explain and change what the coding agents produce.
- **Canvas architecture** — Show how I design an interactive canvas through the [Mahjong table](engineering/architecture.md#typescript-canvas-renderer). A player should be able to rearrange a hand, cancel a drag or swipe to discard across platforms. I want to [record those gestures](engineering/methodology.md#record-now-and-assert-later) while playing and turn them into repeatable UI tests.

## Questions I’d love to answer

- Can one model play 国标、日本立直、广东 and 四川 well enough to beat specialists at their own rules?
- Does introducing 四川血战到底 early help the model learn the other rules faster? How does it compare with the reverse order or mixing all four from the start?
- Can we save training time by [resuming earlier self-play games](training/playing-model.md#starting-from-saved-positions) near 听牌? Does that help more in games with 东南西北中发白?
- Can an opponent learn something useful from the way I rearrange my tiles? If it can, can I bluff it by moving a tile to the second row?
- Do I make fewer mistakes in new hands after a coach explains the trade-off than after seeing only the recommended move and its estimated advantage?

## What counts as success

Compare an [in-app baseline and delayed follow-up](product/teacher-agent.md#how-to-judge-success) under the same rules, assistance settings and scoring criteria. Use fresh hands matched for skill and difficulty. Look for fewer costly mistakes and check whether the improvement lasts.

I want those skills to carry over to other online platforms and the family table at 春节. That’s why we practice with realistic rules, voices and timing. We can’t control the opponents or conditions elsewhere, so outside results don’t enter the success metric. In-app improvement alone can’t establish how well those skills transfer.

I’d also love for my in-laws to enjoy a few hands on their phones and for me to have fun learning how to build it.

Shipping publicly and earning back some compute costs would be a bonus. When choosing what to build next, I’ll favor what sounds fun to play or interesting to learn.
