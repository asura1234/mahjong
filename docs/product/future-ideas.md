# Things I’d love to try someday

The private game can be complete without any of these additions. A public release or paid offering brings one requirement of its own.

## DeepSeek gateway before public release

**Required before public release or monetization, whichever comes first.** Extend the existing [teacher service](../engineering/architecture.md#teacher-service) to protect the provider key and prevent unauthorized spending.

- Keep the key server-side and rotate it without updating clients. Verify that client builds, browser responses, logs and traces contain no provider credentials.
- Authenticate coaching requests, enforce request and spending limits, and verify paid access when applicable. Allow only supported coaching operations.
- Test with a fake provider. Unauthorized and over-budget requests must make zero provider calls. Ordinary play and spoken game commands must still work when the service is unavailable.

## Could I talk to the teacher while looking at my hand?

I’d like to open a hint or pause a 复盘 and ask “为什么不能碰？那打三万呢？” without typing. Free-form speech recognition can come later. Keep the question tied to the selected decision and let me correct a misheard tile name.

If paid coaching launches, the teacher can use hosted transcription for questions the player explicitly directs to it. Include transcription in the cost of coaching. While the teacher is listening, suspend [spoken game commands](requirements.md#spoken-commands). Saying 碰 or 三万 in a question must never declare a call or discard a tile. Never forward game microphone input to the teacher as a fallback.

## Could the AI sit at our family table?

I’d like to get there in three steps. First the AI tells me what to play from a photo. Then it follows a whole game while I handle the tiles. Eventually it gets its own seat.

### 1. 拍照问牌

I take a photo from my seat and ask “这手打哪张？” This feature can require an internet connection. A separate hosted vision model locates the visible tiles in the photo and fills in [自摆牌型](requirements.md#自摆牌型) with my hand, exposed sets and discards. It flags uncertain tiles so I can tap to correct them. I confirm the ruleset and fill in any missing facts that affect the decision, like which suit I chose for 定缺.

If the discards are scattered, count the visible copies of each tile. Use [ordered piles by seat](../training/playing-model.md#two-ways-to-observe-discards) only when we can tell who played each tile and in what order within their pile. If I only photograph my hand, offer hand improvement analysis and leave opponent risk open.

Once I confirm the position, the existing playing model recommends a move. Highlight the suggested discard in the photo. Let me tap another tile and ask the teacher “那打这张呢？”

**Possible pricing.** Charge once per assisted turn, when I receive a usable recommendation. Show the price before I upload. Retakes, corrections and retries for that same decision share one charge. An unreadable photo, a failed request or cancellation before delivery costs nothing. Asking for advice on my next turn starts a new request. Keep this separate from the teacher’s conversation limits. The price is open.

### 2. 实时看牌

With everyone’s agreement, I set up a phone at my seat to record a practice game. The app follows draws, discards, 吃、碰、杠 and whose turn it is. When it’s my turn, it highlights the actual tile on the live camera view and shows a short prompt like “打六万”. I still decide what to play.

The interesting test is what happens when somebody’s hand blocks the camera. Clear the old prompt as soon as the position changes. If the app loses track, let me correct the table before it offers advice again.

Afterward, open the recording in 复盘. Jump to a moment when I ignored the suggestion and ask the teacher to compare both choices using only what was visible then. I’d also like to try a game with the prompts hidden and see how often I spot the same moves on my own.

### 3. 机器人上桌

My wife works at a company that builds robotic arms for surgery. Maybe I could ask some of her colleagues to teach me enough robotics to build an arm that plays mahjong.

- Reuse the live camera view and the playing model. Can the arm pick up the exact tile the app would have highlighted, then check the camera to see whether it succeeded?
- The arm draws a real tile, finds a place for it in the hand and discards another. I wonder which is harder, getting the model to choose the right tile or picking it up without knocking over the row.
- If the robot can read how people rearrange their tiles, can my in-laws learn to read the robot’s movements too?

I’d love to bring it to 春节 one year and hear someone say “三缺一，把你那个机器人叫来。”

## Would anyone watch four AI players play mahjong?

I’d like a **观战模式** where I can watch four bots play and leave a **24/7 livestream** running. The [all-bot table](../engineering/architecture.md#seat-assignment) plays at a pace viewers can follow, shows the 金豆 settlement and automatically deals the next game. Keep a running leaderboard so someone joining halfway through can see who’s ahead.

- **All hands visible** — Show every player’s concealed tiles, draws and exposed sets to viewers and the commentator by default. Keep the remaining 牌山 face down. A viewer can follow one seat to guess along with the player, then switch back to all four hands.
- **Fair play** — The broadcast gets a read-only view. Each bot still receives only [its own permitted information](../engineering/game-engine.md#seat-access-and-bot-inputs). Commentary and spectator controls can never influence a bot’s decisions.
- **A match with a story** — Can the latest version beat the one I trained last month? What happens when a model that reads tile movements meets one that likes to bluff?
- **Live commentary** — Give an LLM the visible hands and recent events. Let it spot a turning point and write a short line for the audio engine to speak via text-to-speech. For example, “西家在等三万，东家刚好摸到一张。你们看，他会打吗？” Leave room for tile calls and table sounds. Skip a line if the action has already moved on.
- **Running overnight** — Set an hourly budget for commentary and speech. If either service goes offline or the budget runs out, keep the match and stream going with table sounds alone. After a restart, resume from the last saved position and pick up commentary at the current turn.
- **The replay** — Go back to the moment that changed the hand. Show what the player could see then, even if the audience already knows how it ended.

The first stream I’d want to watch is “这台麻将 AI 能看懂你理牌，能不能骗它？” The fun would be seeing viewers guess when the bluff worked.
