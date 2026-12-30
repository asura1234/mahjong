# Why I’m building a mahjong game

My in-laws are from Sichuan. Every Chinese New Year, they play 四川麻将. I suck at it.

**The question I care about most is whether I’m getting better at Mahjong inside the app.** Give me fresh hands of comparable difficulty under the same rules a few weeks apart. With the teacher and prompts off, do I catch mistakes I used to make?

I think of it as **Zwift for Mahjong**. Playing a hand is the training. I’m sorting my tiles when I hear someone call out 六万. Can I tell who threw it, notice I can 碰 and decide in time whether I should? That’s something I want to practice until it feels natural. A satisfying animation when I finally make a 清一色 makes me want to play another hand.

I want to practice the way they play, figure out which mistakes I keep making and get better by the time we sit down together for 春节. I’d also love to put the game on their phones so they can have fun with it. I can install the APK myself. That gets the game to everyone I’m building it for.

## I want a 鬼神 coach even when I’m playing beginners

If I spend every evening losing to three mahjong gods, I might get very good at losing without learning much. I want opponents I can keep up with and a much stronger player looking over my shoulder.

What I find frustrating about chess and Go engine analysis is getting a best move and a win-rate graph and still having the same question. What did I miss that I could spot for myself next time?

Mahjong seems like a good place to try answering that. On a discard, I can see every tile I could throw. Often I’m torn between just two. I want to see what each choice leaves in my hand, which draws would help and how many of those tiles I’ve already seen on the table.

My hunch is that a small set of immediate choices makes those comparisons easier to teach. Hidden hands still make the consequences hard to predict. That’s where I want to draw the line between the playing model and the LLM. The model evaluates the choices. The LLM turns a difference we can verify into a lesson I can remember.

## I want to explain away 神之一手

My favorite thing about coding with AI is that when it does something I don’t understand, I can ask, “Why did you do that? What would break if we did it my way?” Then we can run the code and find out.

I want to have that conversation about a Go or chess move that makes even the pros go “What the hell was that?” And I want the answer to make sense to somebody like me.

Mahjong adds a question that’s easy to miss once everyone turns their tiles over. “How could I have guessed that from my seat?” I can know every rule and still miss why someone took that risk. Show me the clue, what else it could have meant and how wrong I could afford to be.

Say the mahjong AI breaks up what looks like the best part of my hand. Show me what I’m counting on if I keep it. Point to the tiles on the table I overlooked. Then show me a nearly identical position where keeping it is right. Let me try to spot what changed.

The moves I can’t explain are the ones I’m most curious about. I want a commentator who can see how the playing model rated the options and say “Here’s my best guess.” Can I challenge that guess, try the alternative and learn to spot the same opportunity in a different hand?

I want the teacher to explain a brilliant read better than the narrator of 《闘牌伝説アカギ》. I want to interrupt halfway through and ask, “Wait, why would he throw that tile?” Then let me play the other seat and see whether I’d throw it too.

My bet is that players in Japan and China would enjoy discovering that kind of story in their own games. Can we make a 四川血战到底 replay as compelling in Chinese as a 立直 replay in Japanese, with each lesson grounded in the rules people actually play?

I hope those skills carry over. I’d love to be sitting across from my in-laws, see the move myself and have them ask why the hell I did that.

## I want to be a beginner again

I’ve spent most of my career building mobile and desktop apps. This is my chance to have fun doing work nobody is likely to pay me to do professionally. I want to train a model, design an agent and run a backend. I’m curious how far I can get with coding agents when I have time to read the code, try things and understand why they work.

I want to train a Mahjong model because I want to find out how good a player I can build. I’d still do it if someone else already had a better one and I knew I’d never make a yuan from mine. I’m especially curious whether self-play can produce a 鬼神 that seems to know what everyone is holding, even though it can only see what I could see from the same seat.

There are three different things I want to bring together at one table. [Local speech recognition](engineering/architecture.md#spoken-command-recognition) lets me say “三万” to discard. A [playing model trained through self-play](training/playing-model.md#fair-play-in-self-play) decides whether an opponent should 碰. The [LLM teacher](engineering/architecture.md#teacher-agent-and-chat-ui) lets me ask why the opponent passed and challenge the answer.

I imagine someone who’s been playing for thirty years sitting down after lunch. I doubt they care how I built any of this. But if they ask “你怎么知道我听三万？”, I want the teacher to be able to point out which clues made 三万 look dangerous and how uncertain that read was.

[What I want to accomplish](goals.md)
