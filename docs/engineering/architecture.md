# Mahjong game engineering design

## Application layer

Use TypeScript and React for the app around the table. Share the [C++ Skia table renderer](#shared-skia-renderer) across platforms.

| Target | Application | Surrounding UI |
| --- | --- | --- |
| Web browsers | React web app | React DOM, HTML and CSS |
| Windows and macOS | Electron hosting the shared web app | React DOM, HTML and CSS |
| iOS and Android | React Native | Native components |

- Share the React DOM UI across browsers and both Electron builds. Share React Native components across iPhone, iPad and Android without embedding the web app in a WebView.
- Put feature state, gesture handling, view models, localization and reusable tests in shared TypeScript. Keep rules and game state in the shared Rust engine. Let the table renderer own geometry and animation.
- Isolate platform APIs such as Electron IPC, browser storage and native file pickers behind small adapters. For example, share the analysis export format and archive builder. Each host handles how the player saves the file.

Develop the shared React DOM UI in both the standalone browser and macOS Electron from the start. See the [platform tiers](methodology.md#platform-tiers) and [monorepo and CI plan](methodology.md#monorepo-and-ci).

### Application stack

| Area | Decision | How we use it |
| --- | --- | --- |
| Bundling | [Vite](https://vite.dev/guide/) for standalone web and the Electron renderer, [Metro](https://reactnative.dev/docs/metro) for React Native | Build the same React DOM app for web and desktop. Keep native compilation in the [platform builds](methodology.md#monorepo-and-ci). |
| State | React hooks, [reducers and context](https://react.dev/learn/scaling-up-with-reducer-and-context) | Keep transient UI state near the controls. Subscribe to cached, player-visible Rust snapshots through a shared TypeScript adapter and [useSyncExternalStore](https://react.dev/reference/react/useSyncExternalStore). Keep pointer samples and animation frames out of React state. |
| Components | Semantic HTML and CSS on web and Electron, [React Native core components](https://reactnative.dev/docs/components-and-apis) on mobile | Share behavior, colors, spacing and typography. Start without a third-party component suite or global state library. |
| Localization | [i18next and react-i18next](https://react.i18next.com/) | Bundle all five locales for offline use. Share translations across hosts. Pass localized display strings to the table separately from tile and rule IDs. |

## Shared Skia renderer

**Decision.** Draw the Mahjong table in 2D using Skia directly from C++. Build the renderer natively on macOS, Windows, Android and iOS. Keep Shopify React Native Skia and Three.js out of the stack. React Native still hosts the mobile app.

**Sharing goal.** Use the same C++ source for the table on all five targets. Put tile geometry, layout, drawing order, face styles, preview rendering, animation timing and teacher highlights there. Reuse it for play, puzzles, 自摆牌型, 复盘 and 神视角. Share assets and layout tests. Let the platform supply a drawing surface, screen scale, frame timing and normalized input.

| Host | Integration | What to verify |
| --- | --- | --- |
| Standalone web | Compile the C++ renderer and Skia with [Emscripten](https://emscripten.org/docs/introducing_emscripten/about_emscripten.html) into WebAssembly for an HTML canvas. Use [CanvasKit](https://skia.org/docs/user/modules/canvaskit/) as a build reference. | Measure download size, startup and drag responsiveness. Verify that drawing code is shared with native builds. |
| macOS and Windows Electron | Present native Skia frames in the table area through [shared GPU textures](#desktop-frame-delivery). React DOM draws the surrounding controls and chat. | Check resizing, display scaling, texture lifetime and drag latency while overlays change. |
| Android, iPhone and iPad | Use a Swift or Kotlin native view to host the C++ surface. Try the [Expo Modules view API](https://docs.expo.dev/modules/native-view-tutorial/) within React Native. | Verify surface lifetime, touch delivery and overlay behavior without hand-written Objective-C, Objective-C++ or Java. |

Pass visible table state and changes across the boundary. Animate frames within the renderer. The renderer receives only the faces its current view may show. Training and headless replay verification run without Skia.

### Desktop frame delivery

**Decision.** Share GPU textures across processes on Electron. The native C++ Skia renderer produces table frames. The Electron host presents them beneath the React controls. Send texture handles and frame metadata across the process boundary. Keep full pixel buffers out of JavaScript and React state. Isolate the specific import mechanism in the host adapter because Electron’s [shared texture API](https://www.electronjs.org/docs/latest/api/shared-texture) is experimental.

**Proposed Electron path**

1. Load an offscreen C++ Skia renderer through a Node-API addon in Electron main. Schedule drawing off the main event loop. Keep the [Rust game engine](#host-bindings) in its own utility process.
2. Start on macOS with Metal rendering into an IOSurface. For Windows, try D3D12 rendering into a texture shared through a D3D11 NT handle. Use premultiplied BGRA for the table and verify transparent edges around tiles and shadows.
3. In main, use `sharedTexture.importSharedTexture` and `sendSharedTexture`. Register one `setSharedTextureReceiver` in preload to route frames to the correct HTML canvas. This keeps the table in the same DOM stacking order as the teacher popover, menus and pointer targets.

Start with three texture slots per surface. Identify each use by surface, slot and generation. Release unused frames promptly, including those arriving after the table closes. Reuse a slot only once all consumers have released that generation. If all slots are busy, keep the latest pending draw while preserving every committed game event. On resize or display scale change, retire the old backing safely. A late release from the old surface must never free a new slot.

### Visible table and input coordinates

Use the C++ layout for both drawing and hit testing. Publish the visible tile targets in drawing order with the frame they belong to. TypeScript gestures, accessibility controls and the [gesture CLI](#gesture-cli) can then agree on which copy of 六万 is under the pointer, even while the hand is rearranging.

Convert window input to table-local logical units using the displayed table bounds. Apply the device scale once when sizing and drawing the pixel buffer. Switch hit targets with the displayed frame. When leaving 神视角 or switching seats, immediately hide the previous frame, clear its targets and reject late frames from that view. Reveal the table when a frame for the new seat is ready.

### Gesture feedback

**Gesture handling belongs in shared TypeScript.** C++ exposes table geometry and draws the requested preview. TypeScript interprets pointer input and distinguishes [swipe up to discard](../product/requirements.md#tile-handling) from a move between rows. Rust validates submitted actions and records the outcome. Leave distance and velocity thresholds, hit-test bindings and the exact call gestures for playtesting.

Draw the dragged tile, its outline and the insertion marker in the same Skia frame. A pointer move updates the preview without waiting for a React render or a Rust game action. On mobile, keep immediate feedback on the UI thread and let React Native expose touch targets and accessibility controls.

**From preview to committed move.** If you drag 六万 to the upper row, it should stay there while the committed frame catches up. Rust accepting the move and the player seeing it are separate events. Tag the pending preview with its gesture ID and the accepted revision. Replace it in the first frame that shows the corresponding result on the current branch. A delayed callback for the first drag cannot clear a second drag. If the move fails, show the engine's actual outcome, including any penalty. Only committed events enter the [牌谱](game-history.md#events-and-replay).

### Gesture ownership and handoff

Use the same [interruption rules](../product/requirements.md#changing-or-interrupting-a-gesture) for mouse and touch. On mobile, run the time-sensitive TypeScript gesture logic in UI-thread worklets. Keep React responsible for controls and accessibility.

- **Start.** Resolve the target at pointer down. A control consumes its own input. For a table drag, track the pointer ID, the specific tile and the initial grab offset. Keep that tile even when crossing another slot.
- **Handoff.** When an extra finger joins a [call gesture](../product/requirements.md#call-gestures-to-explore), cancel the pending single-tile action before transferring control. Preserve the selected tiles and measure subsequent movement from their current preview positions. Lifting a finger must never revive the old drag or reinterpret the remaining contact as a fresh swipe.
- **Commit.** Submit at most one action for the completed interaction. Keep intermediate selections local, including tiles pushed forward one at a time. Bind the submission to the original game, branch and turn or response window. Rust decides legality and any penalty.
- **Cancel.** On interruption, loss of focus, 悔棋 or expiry of the response window, clear the preview and restore the latest confirmed layout. Ignore late moves and releases from the cancelled interaction. A new gesture needs a fresh pointer down.

In development builds, check that each pointer has one owner, cancelled interactions submit nothing and duplicate releases cannot submit twice. Record ownership changes alongside the input trace for diagnosis. Replay the inputs so the current gesture logic makes its own decisions.

**Cross-platform check.** At the same logical viewport and replay time, verify the same tile positions, visible faces, hit targets and highlights on web and macOS Electron. Drag a tile to the upper row, then swipe it up to discard. Verify only the swipe produces a discard. Test from both rows and the separate draw position. Open a teacher tip and rewind. Repeat with touch on Android and the remaining targets as they become available.

### Gesture CLI

**Requirement.** Give coding agents [Mahjong commands through `./test`](infra.md#mahjong-commands) for [pre-merge feature QA](methodology.md#pre-merge-feature-qa). Reuse the running instance selected through [`./run`](infra.md#running-instances-and-logs). Support loading a test position, inspecting the visible table, performing gestures and capturing the result. Once the position is ready, drive the same UI a player uses. Calling a Rust discard action directly would bypass the interaction under test.

**Decision.** Expose one [platform-independent CLI](infra.md#two-ways-to-test-the-app) to agents. For `./test discard 4`, shared TypeScript resolves the fourth tile on the displayed table and plans a swipe. The session selects the adapter that delivers the gesture, inspects the result and captures evidence. Use Playwright for web and Electron and [Appium](methodology.md#mobile-end-to-end-tests) for mobile. Keep driver-specific controls behind the adapters, including browser inspection and screenshots. Support cancellation and report unsupported input explicitly.

**Optional exploration.** [OpenAI Skydive](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows) can be tried during interactive desktop QA. Compare recorded inputs and visible outcomes for a drag, cancellation and swipe before trusting a gesture result. Keep it outside CI. Desktop pointer tests cannot establish physical multi-touch behavior.

### Gesture recording

**Decision.** Build a development tool that [turns recorded interactions into editable Playwright scripts](methodology.md#record-now-and-assert-later). Keep recording opt-in and separate from ordinary player history. A 牌谱 records the committed move. A gesture recording must also reproduce the path that led to a wrong move or no move at all.

**Proposed design**

- Capture normalized input just before the shared TypeScript gesture handler interprets it. Keep pointer IDs, device type, buttons, down/move/up/cancel phases, table coordinates and elapsed times on one timeline. Preserve pauses, overlapping contacts and the order in which fingers lift.
- Pair the recording with a versioned fixture that restores the starting hand, turn, rules, tile arrangement, settings, viewport and deterministic bot responses. Reuse the [replay format](game-history.md) for game state. Keep pointer samples in a separate file. Use relative paths so the script also runs on the CI Mac mini.
- Generate named steps in TypeScript with a shared Playwright helper for canvas input. Use [Playwright locators and code generation](https://playwright.dev/docs/codegen) for ordinary controls around the table. Keep generated inputs separate from the editable test so a new capture never overwrites assertions.
- Reproduce the original viewport by default. Map table coordinates to the current canvas bounds and send [mouse input](https://playwright.dev/docs/api/class-mouse) through the UI. Avoid calling the gesture handler or Rust action directly. Wait for the table to be ready before replay and preserve timing within each gesture.
- Label [synthetic touch sequences](https://playwright.dev/docs/touch-events) explicitly. Verify that the host delivers them through the same input path before counting them as coverage. Flag unsupported sequences instead of converting them to a mouse drag. Keep the recording format independent of Playwright so [mobile end-to-end tests](methodology.md#mobile-end-to-end-tests) can reuse it. Check physical multi-finger behavior on Android and later on iPhone and iPad.

**Recorder check.** Capture a cancelled drag that leaves no game event. Save it as a [QA case](methodology.md#saved-qa-cases). Verify the script runs on a clean profile and stays out of CI test discovery. Later, add a check that the tile returned to its slot. Re-record the drag and verify that the assertion survives.

## Shared Rust engine

**Decision** — Training self-play and the playable game use one Rust core. It owns [preset resolution](../product/rulesets.md#ruleset-selection), dealing, turn order, legal actions, simultaneous calls, penalties, scoring, settlement, seat observations and deterministic replay. Puzzles, assessments and teacher comparisons use the same rules and scoring functions.

- Pass a complete versioned preset into each game. Record its exact settings in training trajectories and saves. Include the effective rule features in model input. Use the same policy weights across all supported presets at each trained difficulty. Reject unsupported combinations explicitly.
- Human actions, timeouts and bot decisions all feed the same transition function. The UI owns gestures, prompts, animations and sound. The core checks declarations even when the player selects an illegal action.
- **[Fixed 牌山](../product/requirements.md#fair-play-and-the-牌山).** The Rust engine creates the complete shuffled wall at hand initialization, before the deal, in both client games and GPU self-play. Keep its tile order immutable. Track which positions the preset consumes or reveals for the deal, ordinary draws, replacement draws and indicators. Use independent randomness for the shuffle, bot choices and hypothetical simulations. Never reroll a deal based on its contents.
- Keep the wall private to simulation, rewind and full replay records. Give each bot only its [permitted observation and actions](../training/playing-model.md#fair-play-in-self-play). Give live coaching and decision grading only the acting player's visible evidence. Keep human-facing prompts under the player's control.
- Record every game through the shared Rust engine using the [versioned 牌谱 format](game-history.md). Use one replay reader for human games, self-play and tournaments. Derive seat views from the original events before sending evidence to the teacher or exporting analysis.
- For [神视角](../product/requirements.md#developer-view-神视角), render a separate read-only view of all current hands from local state. Preserve tile order and movement history. Switching views must leave seat observations, random state, legal actions and bot choices unchanged. Verify on a seeded replay that switching back hides private faces again. Keep the live human game's practice flag across saves and 悔棋.
- **Parity check** — Save the preset, seed, exact wall order, actions and timeouts for verified games. Replay them in the browser, Electron and, once built, the headless GPU runner. Compare legal actions, per-seat observations, events, score changes and settlement against expected results after every step. Include a first winner who leaves play while the other seats continue. Vary one sub-rule and check the expected change in every runtime.

### Host bindings

**Decision.** Use [Mozilla UniFFI](https://github.com/mozilla/uniffi-rs) with the third-party [uniffi-bindgen-react-native generator](https://github.com/jhugman/uniffi-bindgen-react-native) (`ubrn`). Describe the client API once in a thin Rust crate and generate target-specific TypeScript bindings. Expose one asynchronous TypeScript interface to the app. Keep the engine independent of binding code so self-play, benchmarks and the Rust backend can call it directly.

| Host | Rust integration |
| --- | --- |
| Standalone web | Run the Rust engine through the generated [wasm-bindgen](https://wasm-bindgen.github.io/wasm-bindgen/) wrapper in a [Web Worker](https://developer.mozilla.org/en-US/docs/Web/API/Web_Workers_API/Using_web_workers). The web teacher runs on the server. |
| macOS and Windows Electron | Load the native Rust library through `@ubjs/node` in an Electron [utility process](https://www.electronjs.org/docs/latest/api/utility-process). Expose specific operations to the renderer through an isolated [preload bridge](https://www.electronjs.org/docs/latest/tutorial/context-isolation). |
| Android, iPhone and iPad | Use the generated React Native JSI bindings and TurboModule. Keep platform-specific view code in Swift and Kotlin. |

Send committed actions to Rust and return the visible snapshot and events. Keep pointer samples, drag previews and [GPU textures](#desktop-frame-delivery) out of the Rust API. The C++ Skia renderer keeps its own platform integration, including [Emscripten](https://emscripten.org/docs/porting/connecting_cpp_and_javascript/Interacting-with-code.html) on web.

**Verification.** Test a deal, discard, 悔棋 and teardown through the same TypeScript interface on every host. Verify that packaged Electron builds load the Node-API runtime and Rust library on macOS and Windows. If the Node runtime proves incompatible, use [napi-rs](https://github.com/napi-rs/napi-rs) for the desktop adapter alone.

### Where the web game runs

**Decision.** Run the same Rust engine locally on every platform. In standalone web, run it as WebAssembly in a Web Worker. The worker owns the hand, bots, response windows and 悔棋. The UI thread handles input, rendering and audio. Once assets and model weights load, a hand can continue if the Mac mini disconnects.

The teacher needs the position the player is asking about. When the player opens a tip or asks about a turn in 复盘, send a read-only snapshot of that seat’s evidence with the rules, game, branch and decision IDs. The backend can run the same Rust analysis on a copy. If the player rewinds while a reply is in flight, keep the reply attached to the original decision.

Measure checkpoint download size, browser memory use and bot response time in [local play benchmarks](../training/playing-model.md). Revisit server-hosted play only if those measurements show local play is impractical.

## Teacher agent and chat UI

**Decision.** Write the teacher agent in Rust and the chat UI in TypeScript. Rust manages context, tool calls and evidence validation. TypeScript renders the conversation, structured findings, tile highlights and follow-up controls through React DOM or React Native. Keep ordinary play and self-play independent of chat and the network.

Share one Rust library between installed apps and the Rust backend. Installed apps invoke the agent through the [existing bindings](#host-bindings). They need no localhost HTTP listener or separately managed service. Keep coaching asynchronous so a slow explanation cannot block the engine.

| Host | Where the teacher runs | How a question reaches the model |
| --- | --- | --- |
| iOS and Android | In the app process, on a background task through the React Native bindings | The local agent calls the Mac mini for LLM access. |
| Windows and macOS | In the existing Electron utility process, reached through IPC | Same flow as mobile. |
| Web | In the Rust service on the Mac mini | The browser sends a question and the relevant player-visible evidence. The server runs the agent and returns the answer. |

- **Shared agent** — Select relevant context, assemble prompts, handle model tool requests, validate returned claims and attach replies to decisions. Give it read-only tools for inspecting a hand, enumerating waits, comparing moves and retrieving reviewed turns. Tools operate on copies. Only the player can change the game.
- **Host adapters** — The installed apps read local history and invoke the Rust engine directly. The web agent uses the same engine against the submitted view. The browser retains the full replay locally. Send a compact summary for ordinary 复盘. For [four-seat review](#four-seat-review), the browser also answers role-specific replay queries locally.
- **Model access** — All hosts call the provider through the Mac mini. Keep the provider key and usage accounting there. A local agent still needs connectivity for new LLM replies. Rules, bots, grading, puzzle solutions, 悔棋 and saved messages work offline once loaded.
- **Example** — For “那打六万呢？”, bind the question to the selected turn and compare 六万 with the original discard. The installed app computes the comparison locally. For web, the Mac mini computes it from the same visible evidence. Neither path sends a full replay, hidden hands or future draws to the model.
- **Trade-off** — Each model round trip from an installed app crosses the LAN. Measure a simple tip and a multi-turn 复盘 on both hosts. Exercise the two paths with identical evidence, evaluator versions, seeds and recorded model replies. Compare tool calls and verified facts.

### Teacher replay permissions

The Rust host gives each agent a read-only [`inspect_turn` tool](game-history.md#teacher-replay-tool) scoped to the player profile, game, hand, branch, role and latest permitted event. Enforce the scope in the local replay reader on every call, including browser requests from the Mac mini. The model cannot set its role, switch seats, extend the cutoff or choose a log file.

| Access | Assigned to | Permitted evidence |
| --- | --- | --- |
| Seat | Live teacher, ordinary decision analysis and each of the four seat agents | That seat’s hand and events visible to it through the assigned cutoff. Other concealed tiles and the remaining wall are unavailable. |
| Spectator | Lead teacher in 四家复盘 after final settlement | All hands, the ordered 牌山 and the recorded continuation on the selected settled branch. |

Build seat results with the engine’s visibility rules before any model call. Reject requests for the wall from a seat, a later boundary or a different branch without disclosing hidden values. To compare before and after a discard, the host creates separate views for each boundary. Keep responses and cached evidence scoped to the same permissions. Ordinary post-game fact checks use the existing local verifier without upgrading a seat agent.

**Permission check** — Give East and South the same decision and request `hands` from each. Verify that each sees only its own concealed tiles under ordinary rules. Repeat a lead’s successful `wall` request as South, including after warming the cache. It must fail. Reject a request for `after` when the cutoff is `before` the same discard.

### Four-seat review

For [四家复盘](../product/teacher-agent.md#四家复盘), the Rust teacher coordinates four independent seat agents and one lead. Bind the review to one game, hand, settled branch and decision. Check final settlement and the availability of a [full replay](game-history.md#file-format) on the device before granting any spectator access. The developer view toggle grants no agent permissions.

- **Seat agents.** Run the four analyses in parallel within the service limits. Give each agent a separate context and tools fixed to one seat and event cutoff. Build its input from that seat’s replay view, including the preset’s visibility rules. Keep other reports, later events, user chat containing spoilers and spectator tools out of scope. For follow-ups, let the lead request a fresh seat assessment using a standard question built from that seat’s visible evidence. Never forward the lead’s free text or hidden-state assumptions.
- **Lead agent.** Give only the lead read-only tools to inspect all four hands, query the original wall in order and follow the recorded actions. Installed apps run these tools in local Rust. For web, the Mac mini requests the check from the browser’s Rust worker. Keep raw hands, wall order, seeds and full replays on the device. Return only relevant verified facts and simulation summaries to the remote teacher. Keep spectator findings in the settled review thread.
- **Simulations.** Run on copies. Seat agents can sample plausible deals from their own evidence. The lead can also replay a different action on the recorded deal. Recompute legal responses and wall consumption after a divergence. Every simulated player acts on its own observation in either mode. Record the starting decision, scenario type, alternative, policies, depth limit, simulation count and uncertainty with each result. Label truncated comparisons and leave unsupported conclusions open.
- **Isolation check.** Hold one seat’s observations fixed while changing hidden hands and the wall. With fixed simulation seeds and stubbed model replies, verify identical inputs, follow-up prompts and sampled comparisons for that seat. The lead’s verified facts should follow the changed replay. Reject early spectator requests, including after the first 胡 in an unfinished 血战到底 game. Verify that 悔棋, grading, live tips and player exports receive no privileged evidence.

### Teacher service

**Decision.** Run [Axum on Tokio](https://docs.rs/axum/latest/axum/) on the Mac mini. Use versioned [JSON requests and responses](https://docs.rs/axum/latest/axum/struct.Json.html) over HTTPS. Return a complete structured reply for validation before display. Use stable message IDs for cancellation and retries. On installed apps, the agent can make multiple requests through the service while handling one question. On web the service runs that loop. The service stays out of the gameplay loop.

For private LAN play, let the existing service read the DeepSeek key at runtime. Keep it out of source control, client bundles and browser code. Skip client pairing and account setup. The [production gateway](../product/future-ideas.md#deepseek-gateway-before-public-release) is required before public release or monetization.

### Concurrent teacher use

**Initial target.** Support several hundred concurrent users of the web teacher. Start with one asynchronous Rust service on a Mac mini. It also forwards LLM requests for installed apps. Keep saves and chat history on the client and send enough context with each question to answer after a restart.

Keep each user's evidence, tool calls, replies and cancellations isolated, even when two devices send identical local game or message IDs. Limit concurrent provider calls and work per user so one long 复盘 cannot monopolize the service. When overloaded, return a retryable busy response. Play and 悔棋 remain available.

**Capacity check.** Start with 300 simulated users actively asking for tips and follow-ups. Mix short questions with longer 复盘 conversations, then have everyone submit a question at once. Use a simulated LLM with realistic delays and throttling. Verify that cancelling one conversation leaves others intact. Measure concurrent requests, completed answers per second, median and 95th-percentile response time, timeouts and busy responses. Report provider capacity separately. This check consumes no LLM tokens and does not establish live provider throughput.

**Scaling later.** Use measured demand and cost per lesson to decide when to revisit capacity. If the provider is the bottleneck, address its quota or reduce calls per answer. If our service is saturated, consider additional instances. Defer distributed infrastructure and planning for a million daily active users. Before charging, ensure retries cannot bill twice for one explanation.

## Application references

- **Native integration** — Write Apple-specific code in Swift and Android-specific code in Kotlin. Use [Swift C++ interoperability](https://www.swift.org/documentation/cxx-interop/) or a small C interface on Apple platforms and [Kotlin with JNI](https://developer.android.com/training/articles/perf-jni) on Android. Prefer supported or generated bindings. Keep Objective-C, Objective-C++ and Java out of hand-written project code. Dependencies may use them internally.
- **Web** — [React with TypeScript](https://react.dev/learn/typescript) covers typed components and hooks. [React DOM](https://react.dev/reference/react-dom/client/createRoot) shows how to mount the UI in a browser.
- **Desktop** — [Electron’s process model](https://www.electronjs.org/docs/latest/tutorial/process-model) explains where the shared web UI runs and how it communicates with the desktop app.
- **Mobile** — [React Native components](https://reactnative.dev/docs/intro-react-native-components) map to iOS and Android views. [Platform-specific code](https://reactnative.dev/docs/platform-specific-code) covers sharing logic while keeping web and native UI separate.

## Private development setup

- Run rules, hand state, saves, AI opponents and 悔棋 on each device. Give rule-based bots, search bots and compatible models the same seat observation and legal actions. Search can sample plausible hidden tiles from that observation and use the shared engine to explore continuations.
- Run the 初学者 (Monkey) bot locally with a shallow tree search and a simple heuristic for evaluating positions. Verify that three opponents at this level can finish a game under each supported preset with no model files installed.
- Save each seat’s bot type, version and settings so resume and 悔棋 preserve mixed difficulty. When using [trained opponents](../training/playing-model.md#difficulty-from-self-play-checkpoints), bundle the selected checkpoints with installed builds and load browser weights before play. Share weights between seats using the same version. Use the strongest validated checkpoint available for coaching regardless of opponent level.
- When Android development begins, build a signed family APK with the JavaScript bundle and playing model included. Verify that a fresh install can start and finish a 四川麻将 game in airplane mode without a development server.
- Use one Mac mini on the private LAN to serve the browser build and one Rust [teacher agent API](../product/teacher-agent.md). Serve both from the same stable HTTPS origin for browser file storage. Configure the LAN endpoint in Electron and React Native development builds.
- Keep the DeepSeek key on the Mac mini. Only the trainer needs outbound API access for live explanations. Use sample explanations for disconnected UI tests.
- Test by disconnecting the Mac mini during a hand. All clients must finish the game, score it and save locally. Only new live explanations become unavailable.
- Defer public hosting and account infrastructure until a launch decision. Leave out ads, ad SDKs, advertising identifiers and store billing until an explicit monetization decision. No multiplayer server or matchmaking.

## Settings and localization

- Persist [game settings](../product/requirements.md#game-settings) per local profile. Snapshot the effective rules, experimental flags and three opponent levels at game start. Version custom rule combinations separately for scoring and history. Restore the snapshot on resume even if preferences changed.
- Use shared message catalogs for English (`en`), Japanese (`ja`), Simplified Chinese (`zh-Hans`), Traditional Chinese (`zh-Hant`) and Korean (`ko`). Keep tile, action and rule IDs language-independent. Changing language updates screens and the locale sent with new teacher requests without resetting the hand or rewriting saved chat.
- Apply the player's [tile face preference](../product/requirements.md#tile-faces) in the shared presentation layer after the engine determines visibility. Map the same visible tile IDs to artwork across the table, puzzles, replay and teacher diagrams. Keep the preference out of rule presets and model inputs.
- Switch tile styles mid-hand and replay the same actions. Verify identical tile order, concealed backs, legal moves, bot observations and scores. Check that corner labels remain readable on small discards.
- Apply the three prompt switches independently to legal calls from the rules engine. Leave manual controls and timing intact. Record effective sorting and prompt settings with each decision and which prompts appeared. Distinguish assisted calls from unprompted recognition in progress reports.
- Store 老师提示 and 复盘分析 independently. Test all four combinations, including a saved game played without tips and later opened for analysis. Disabling both leaves local grading, history, rewind and offline puzzles available.
- Keep the tile animation preference independent of `observe_tile_arrangements`. When animations are off, update visible positions directly. When arrangement reading is off, exclude positional evidence from the bot. Record which observations the evaluator used.
- Verify a mixed table survives save, restart and 悔棋. Test all five locales. Switch from Japanese to Korean during a riichi hand and check that tiles, legal actions and bot voices stay unchanged while new teacher replies use Korean. Test switching to a preset without 吃 and enabling 碰 while 杠 stays off when both are legal.

## Game animation and voice options

**Decision.** Use [miniaudio](https://miniaud.io/) for shared playback, mixing and clip management. Build it natively on desktop and mobile and through Emscripten for web. Use the library's high-level engine for spoken discards, calls, tile sounds and scripted reactions. Keep host code limited to audio session and device changes, interruptions and browser playback activation. Reuse the same sound events and assets across platforms.

Test a fast discard followed by 碰 with speech enabled, then rewind while the clips are queued. Confirm that old announcements stop and that switching devices or resuming the app preserves the chosen volume settings.

**大牌 animations.** Default to Lottie JSON played through Skia’s [Skottie](https://skia.org/docs/user/modules/skottie/) on native targets and in the [web build](https://skia.org/docs/user/modules/canvaskit/). Reserve MP4 for optional pre-rendered scenes. Keep both offline and skippable. The game draws the actual tiles, pattern name and score in every locale. Ordinary tile motion stays in the renderer.

| Asset | Example | What to verify |
| --- | --- | --- |
| Lottie | Accents around the seven pairs as the renderer groups the winning hand | Verify the exported effects in Skottie on web and native builds and check frame rate on phones |
| MP4 | A pre-rendered dragon backdrop for 龙七对 | Check download size, offline decoding, startup time and skipping before the next timed decision |
| 普通话 MP3 | Bundle one shared set of tile names and declaration clips | Check every preset offline, including honor tiles and ruleset-specific calls |

**Core voice pack.** Generate the 普通话 MP3 files once during asset production and bundle them for offline playback through miniaudio. Map public tile and action IDs to clips. Share the pack across all seats, presets, platforms and UI languages. No speech service is needed during play. Defer provider selection for 四川话 and Japanese until those optional packs are in scope. Keep 普通话 as the fallback.

Use the same public table event for speech, tile sounds and visual feedback. Spoken announcements must work with all animations and banter disabled. Keep each seat’s voice stable during a game. Check intelligibility on a mono phone speaker as well as headphones. In a rapid discard and call, lower competing effects under speech and keep the visual sequence in sync. Cancel queued sounds when leaving the table or restoring a position.

### Spoken command recognition

**Decision.** Use [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) locally for [tile names and four declarations](../product/requirements.md#spoken-commands). Its [open-vocabulary keyword spotter](https://k2-fsa.github.io/sherpa/onnx/kws/index.html) takes a keyword list and per-keyword thresholds without retraining. Use the native runtime on installed platforms and WebAssembly in a browser worker. Keep microphone audio local. No backend calls, service keys or custom speech training.

Load only the selected speech pack. Map accepted pronunciations to common tile and action IDs. A larger pretrained speech recognizer can also serve as a local command recognizer if we accept only complete utterances from the command list. Keep all other speech outside the game action path.

| Spoken input | Pretrained candidates to test |
| --- | --- |
| 普通话 | Start with the [WenetSpeech 3.3M Zipformer](https://k2-fsa.github.io/sherpa/onnx/kws/pretrained_models/index.html) and its quantized weights. Test the four single-syllable calls separately from tile names. |
| 四川话 | Test local readings with the small model first. Compare against [四川话 Paraformer](https://k2-fsa.github.io/sherpa/onnx/pretrained_models/offline-paraformer/paraformer-models.html) if needed. The latter is a larger speech recognizer. |
| Japanese | The [Japanese keyword model](https://huggingface.co/mitsu-h/icefall-ja-phoneme-kws-cv25) reports frequent false alarms on its own benchmark. Compare [SenseVoice](https://k2-fsa.github.io/sherpa/onnx/sense-voice/pretrained.html) with strict command matching before enabling automatic moves. SenseVoice also covers Cantonese if selected. |

**Language packs remain open.** Verify vocabulary coverage for regional tile names. Choose pretrained packs after checking accuracy, latency, memory, download size and each model’s redistribution terms.

- Listen only when enabled and during player input windows. Keep listening behavior independent of which calls are legal. Suppress the game's own audio without blocking a quick spoken response to a bot.
- Send a final, confident match through the same action path as manual input. Never infer the nearest legal move from unclear speech. Bind the utterance to its original turn or call window. Drop duplicate or late results after a manual action, timeout or 悔棋.
- Test a bot announcing “三万” on speaker followed immediately by the player saying “碰”. Only the player's command should register. Include silence, similar tile names and phrases such as “不能碰” that contain a command. Measure false actions, missed commands and recognition delay by spoken language.

### Scripted personality

Pair a [character voice pack](../product/requirements.md#bot-personality) with a bot independently of its difficulty checkpoint. Choose prerecorded lines locally from public events and recent table history. Vary the lines and leave time between reactions. Skip a reaction if it would overlap a call or discard announcement. No personality training or live LLM request is needed.

Keep voice selection separate from gameplay randomness. With the same deal, player inputs and model seeds, changing a character or muting banter must leave bot decisions and scores unchanged.

## Live tips and 复盘

- Apply the [live tip thresholds](../product/teacher-agent.md#live-tip-thresholds) in shared Rust code on the device. Tag each claim as exact or estimated. Compare exact wait sets and counts directly, even when the evaluator is unavailable. Apply confidence checks to estimates. Keep the decision ID, evidence, threshold version and reason for offering or skipping a tip. Generate the topic locally. Check that the tip is still valid for the active branch before requesting an explanation.
- Test an isolated 三四六万 with the evaluator disabled. Verify the rules engine can trigger a narrower-wait tip without attaching a probability or grading the discard as a mistake. With the same visible evidence, changing opponents’ hidden tiles must leave that calculation unchanged.
- Test values below, at and above each cutoff. Verify zero LLM requests for disabled, inconclusive, stale or ignored tips. Two taps on the same tip should start one request. Reopen saved explanations locally.
- Store each [live estimate](../product/teacher-agent.md#live-estimates-and-post-game-facts) with the game, hand, branch, decision, observer, opponent, predicted event, probability when available, confidence, evidence and evaluator version. Preserve the original prediction even if the evaluator later changes.
- After final settlement, use the local full replay to display all hands and compute exact facts for the same decision. Provide only the requested verified facts to post-game chat. Keep raw hands and wall order local. Isolate reveal messages and tool results from seat-only estimates, live chats, 悔棋 continuations, grading and the seat-only export.
- Use one [structured response format](../product/teacher-agent.md#structured-analysis-and-open-conversation) across hosts. Bind each finding to its source decisions. Check tile references, actions and numerical claims against the visible evidence and tool results before display. Keep the selected finding with follow-up messages so “为什么？” still has a clear referent after reopening the thread.
- Attach a tip to its game, hand, branch and decision IDs. Offer it outside active response windows. Pause bot progression and timers when the player taps it. On close, offer 继续游戏 and 悔棋 at that exact decision. Late replies may update the saved thread but cannot change play.
- Persist a player-visible event history, including decisions without tips. Use it for a read-only timeline and a [game-level chat](../product/teacher-agent.md#复盘). Link replies to turns. Build each move comparison from events up to that decision. Keep internal snapshots, hidden hands and the wall out of chat.
- Use private snapshots and ordered events to restore any earlier decision, including the start of a response window. Retain enough local state to replay completed games. Fork a new branch and invalidate pending timers, queued sounds and bot decisions from the old continuation. Keep the original decisions for evaluation.
- Test dismissing a tip without pausing, closing chat during a network failure and selecting 悔棋 once after a double tap. Rewind past a missed 胡, a penalty and a settlement. Verify that only the new branch changes and calibration credit is never duplicated.

## Offline puzzles

- Use the same versioned rules engine as the game to generate and grade [牌型练习](../product/requirements.md#牌型练习). Bundle worked examples, then vary one feature at a time for fresh questions. Keep reserved assessment positions out of the generator. Each puzzle records the preset, objective, visible state, win source and any relevant restrictions.
- Enumerate valid decompositions and supported special hands. Evaluate scoring combinations under the selected preset. For 胡什么, test each physically possible tile for 自摸 and 接炮 separately. Distinguish a shape that can be completed from a legal win. Show exhausted waits separately when the question asks for tiles still available.
- For 何切, enumerate distinct legal discards and recompute the objective for each. Count unseen copies by subtracting known copies exactly once, including the proposed discard. Keep all ties. Unseen tiles may be in other hands. Never describe this count as the actual contents of the wall.
- For [teacher chat](../product/teacher-agent.md#conversations-with-the-teacher), link each thread to a puzzle, decision or general topic. Run requested tile substitutions and comparisons on a local copy. Send only relevant results and context to the teacher. Cancel or retry by message ID without duplicating a turn. Verify that switching threads, losing the connection and reopening a saved chat preserve the correct position.

### Manual hand entry

- Use the same editable position for [自摆牌型](../product/requirements.md#自摆牌型), a copy from 复盘 and future photo recognition. Keep unknown fields distinct from confirmed empty ones. Manual entry must work without camera access.
- Validate copy counts across the hand, declared sets and visible table. Account for 杠 and the current turn when checking hand size. Allow incomplete drafts and run only analyses supported by the supplied evidence.
- Save a revision with each question. Bind highlights and replies to that revision, even if the player edits the hand while waiting. Test the examples below through manual entry, then change the visible tiles and verify that the original answer and source replay remain unchanged.

### Worked test cases

Use four copies per tile, 缺条 already cleared and ordinary four-meld-and-pair wins allowed. Assume no additional tiles visible unless specified.

| Question | Hand | Expected result |
| --- | --- | --- |
| 胡什么 | 23456万 12355789筒 | 一、四、七万. The 万子 split into 123 + 456, 234 + 456 or 234 + 567 respectively. |
| Which discard leaves the most unseen winning copies? | 223456万 12355789筒 | Discard 二万 for 11 copies. Discarding 三万 or 六万 leaves 4 copies across 二万 and 五筒. |
| Same question with four 一万, three 四万 and one 七万 visible outside the hand | 223456万 12355789筒 | Accept 三万 and 六万. Both leave 4 copies. Discarding 二万 now leaves just 3 copies of 七万. |

## Local progress and analysis export

- **Files only.** Keep settings and profile summaries in versioned JSON files. Store each local [牌谱](game-history.md#file-format) in its own directory with `game.json` for metadata and resume position and `events.jsonl` for the append-only event log. Keep decision analysis and coaching conversations in separate JSON Lines files linked by ID. Use a small rebuildable file index for browsing. No database or database service is required.
- Use a shared file interface with native app directories on desktop and mobile and the browser's [origin-private file system](https://developer.mozilla.org/en-US/docs/Web/API/File_System_API/Origin_private_file_system). Handle missing storage and quota failures explicitly. Preserve offline export. Verify recovery from interrupted writes and rebuilding the index from saved files.
- Key the history by local profile, rules preset and version. Save each original choice before revealing feedback. Link retries and replays to their source decision.
- Commit settlement and calibration credit once per game ID. Save pending reviews so a restart can resume them. Track opponent checkpoints, coaching checkpoint, rating evaluator, rules preset and metric versions independently. Key grades by decision and evaluator version. Recompute affected [rating windows](../product/teacher-agent.md#rating-through-ordinary-play) on completion without duplicating games. Preserve the initial baseline and dated tier changes.
- Derive [skill metrics](../product/teacher-agent.md#skill-metrics) from saved decision evidence. Store the primary skill, secondary tags, assistance flags and metric version. Keep [deal and draw estimates](../product/teacher-agent.md#luck-versus-skill) separate from grades. Recomputing a diagnostic must leave the published rating unchanged.
- Build the [analysis export](../product/requirements.md#export-for-analysis) from a consistent local snapshot. Write UTF-8 text in a ZIP, with UTC timestamps and stable, profile-local IDs. Export only the acting player's view of a position, never the internal 悔棋 snapshot. Keep provider credentials and service logs out of the export.

| File | Contents |
| --- | --- |
| `manifest.json` and `README.md` | Schema and app versions, export time, filters, record counts, field definitions, scoring formula, windows, tier criteria and versioned preset settings |
| `games.csv` | Game ID, times, effective rules, checkpoint and difficulty per opponent seat, outcome, score change at the table, coaching use, live 神视角 use, calibration status and counts by grade |
| `games.jsonl` | One [seat record](game-history.md#file-format) per selected game, including the player's own decisions, visible events, outcomes and replay branches |
| `ratings.csv` | Game ID, time, scoring version, baseline, window counts, coverage, pending reviews, skill score, tier before and after, and provisional status |
| `skills.csv` | Preset, time window, skill, metric and version, assistance, eligible and scored counts, value, units and uncertainty |
| `luck.jsonl` | Game, hand and turn IDs, deal or draw, observed result, reference distribution summary, policy version, sample count and uncertainty |
| `decisions.jsonl` | Game or test ID, hand and decision IDs, time, visible position, sorting mode, prompt settings and prompts shown, skill, difficulty, original action, replay links, alternatives, estimated differences and intervals, evaluator version, verdict and inclusion or exclusion reason |
| `coaching.jsonl` | Thread and message IDs, context (tip, 复盘, puzzle or 自摆牌型), related game, decision, puzzle attempt or hand revision IDs, structured findings and their evidence references, selected finding, language, topic, timestamps, message text, model, reported token usage when available and request status |
| `hands.jsonl` | Saved custom hand and revision IDs, parent revision, preset, tiles, supplied table details and time |
| `puzzles.jsonl` | Puzzle and attempt IDs, preset, objective, visible position, skill, submission, accepted answers, missed tiles, hints, assistance, retry links and time |
| `assessments.jsonl` | Test ID, set version, time, first responses, skill totals, scoring coverage and unassisted result |

For filtered exports, include opening totals for any rating window that begins before the selected dates. Keep out-of-range hand details private. Escape spreadsheet formulas in CSV text fields and preserve original text in JSON. Stream large histories to avoid loading them all in memory.

**Acceptance checks** — Restart at game 9, resume offline, settle game 10 twice with the same ID and verify one baseline. Open a tip and retry a discard. Confirm only the original contributes. Export, join records by ID and reproduce the baseline and latest score from the full decision history. Check empty and filtered exports, Chinese text, cancelled saves, profile isolation and absence of hidden tiles and secrets.

## Offline assessment

- Generate [assessment positions and scoring tables](../product/teacher-agent.md#shared-decision-scoring) once per version in Rust. Bundle the data with the game for local lookup by the shared core. Use the same data in Rust checkpoint tests and the clients.
- Keep the active position’s scoring table separate from the seat observation. Save the assessment version, preset, position IDs, original choices and results locally. Resume an interrupted assessment without allowing a second attempt at an answered position.
- Verify that both runtimes produce identical verdicts, counts and rates on shared test cases. In airplane mode, finish a baseline, restart the app, complete a follow-up and inspect the saved comparison without contacting the trainer.

## Model training

- After [testing the playable game](methodology.md#play-and-test-the-game-before-training), use the [Rust training stack](../training/playing-model.md#training-stack) for headless PPO self-play. Use Burn for learning and inference and CubeCL with CUDA for batched simulation. Verify shared rules and benchmark GPU execution before scaling. Keep UI, rendering and audio out of training.
- Run [checkpoint benchmarks](../training/playing-model.md#mac-mini-benchmarks) on the Mac mini as a background job independent of the teacher service. Store checkpoint versions, presets, seeds and results locally.
- [Playing model training](../training/playing-model.md) covers the proposed shared model and evaluation. [Ruleset comparison](../product/rulesets.md) covers the differences the game and model must handle.
- [Cloud training infrastructure and budget](../training/cloud-infrastructure.md) compares providers under the ¥10,000 ceiling.
