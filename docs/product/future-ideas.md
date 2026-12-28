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

I take a photo from my seat and ask “这手打哪张？” The app fills in [自摆牌型](requirements.md#自摆牌型) with the tiles it recognized in my hand, the exposed sets and the discards. I can tap a misread tile to fix it and fill in anything the photo can’t show, like which suit I chose for 定缺.

Once I confirm the position, highlight the suggested discard in the photo. Let me tap another tile and ask the teacher “那打这张呢？” If I only photograph my hand, explain what I can draw to improve it and leave opponent risk open.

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

If I ever want more people to discover the game, I could stream matches between models and give an AI commentator the microphone.

- **A match with a story** — Can the latest version beat the one I trained last month? What happens when a model that reads tile movements meets one that likes to bluff?
- **Live commentary** — Pick a decision worth watching, point out the clues and give viewers a moment to make their own call. Let ordinary turns go by in silence.
- **Two ways to watch** — Follow one seat and guess along with the player, or see all four hands and watch a trap develop. Keep the commentator’s extra information out of the players’ decisions.
- **The replay** — Go back to the moment that changed the hand. Show what the player could see then, even if the audience already knows how it ended.

The first stream I’d want to watch is “这台麻将 AI 能看懂你理牌，能不能骗它？” The fun would be seeing viewers guess when the bluff worked.
