# Cloud training infrastructure and budget

**Plan for about ¥10,000 across the project.** Use this figure to forecast costs and report variance. Count all playing-model training attempts, evaluation, storage, transfers, taxes and currency costs. Coaching and web hosting are separate operating costs. Use direct cloud providers only.

**Set the workload in games.** Run as many pilots as needed. Each pilot must cover fewer games than the planned full run. Use game counts as the stopping rule. Track yuan as an outcome. The five-run limit applies only to full training runs. Restoring an interrupted run keeps its original count and remaining games.

## What the budget buys

- [MahJax](https://huggingface.co/nissymorimori/mahjax-baselines) reports 18 million four-player riichi games in 16 hours on eight A100s. That is 128 GPU-hours at roughly 313 completed games per second across the node.
- Its 5.6M parameters tell us little about end-to-end cost. Measure simulation, feature encoding, inference, training updates and checkpointing together. Include time spent waiting for host coordination and data transfers.
- Compare strength per yuan and cost per million fresh learner decisions by stage and ruleset. Also report hands and complete matches separately. Do not count repeated optimizer passes as fresh decisions.
- Run [routine benchmarks on the Mac mini](playing-model.md#mac-mini-benchmarks). Download selected checkpoints and release the training node without waiting for local tournaments. Cloud evaluation is a contingency if measured local throughput falls short.
- Forecast archive size from measured compressed bytes per game and expected game counts. Budget for uploads, storage over the planned retention period and post-run retrieval and transfer to a local drive.

## Cloud game archive

**The training infrastructure writes every self-play game to cloud object storage. An active run never needs to read the archive.** Keep learning batches and recovery checkpoints separate from the [牌谱 archive](../engineering/game-history.md#storage-and-retrieval).

Between runs, we can [prepare selected starting positions](../engineering/game-history.md#positions-for-future-training) from the local archive. Stage that compact dataset alongside the next run's inputs before training starts. Count preparation and transfer costs when comparing it with starting every game from the deal.

- Batch and compress completed games locally. Upload files in the background under the run ID. Retain pending batches until storage acknowledges them. Retry interrupted uploads without counting a batch twice.
- Build the index and manifest as batches are written. Before releasing the GPU node, finish pending uploads and match upload confirmations and game counts against the run totals. No archive download is required for this check.
- During the pilot, verify that training completes with archive reads disabled. Measure upload throughput and the effect on games per second. Test restoring a sample after training.
- After the run, [verify a local drive copy](../engineering/game-history.md#keeping-a-run-after-training) independently of the GPU node. Compare storage tiers using expected retention, restore time and total cost including that download. Provider, storage tier and retention period remain open.

## Public prices checked 25 December 2026

Estimates use ¥7.20 per US dollar for planning. The prices cover the specified compute only. Recheck the live quote, region, account eligibility, GPU quota and available capacity before committing funds.

| Provider and region | Whole instance | Rate | Illustrative cost |
| --- | --- | ---: | ---: |
| [Alibaba Cloud ACS](https://help.aliyun.com/zh/cs/product-overview/product-billing-rules), mainland China | [1 A10, 8 vCPU, 32 GiB](https://help.aliyun.com/zh/cs/user-guide/gpu-families-supported-by-acs), default GPU pod | ¥8.34/h | ¥33.36 for 4 h |
| [火山引擎 ML](https://docs.volcengine.com/docs/ml-platform/instance-specifications-and-pricing?lang=zh), confirm region | ml.gni2.7xlarge, [1 A10, 28 vCPU](https://docs.volcengine.com/docs/ecs/gpu-accelerated?lang=zh) | ¥10.63/h | ¥42.52 for 4 h |
| [Google Compute Engine](https://cloud.google.com/products/compute/pricing/accelerator-optimized), Iowa | a2-highgpu-1g, 1 A100, Flex-start | $2/h | ¥57.60 for 4 h |
| [Google Compute Engine](https://cloud.google.com/products/compute/pricing/accelerator-optimized), Iowa | a2-highgpu-8g, 8 A100s, Flex-start | $16/h | ¥1,843 for 16 h |
| Google Compute Engine, Iowa | Same node, on demand | $29.38708/h | ¥3,385 for 16 h |
| [AWS EC2 Capacity Blocks](https://aws.amazon.com/ec2/capacityblocks/pricing/), N. Virginia | p4d.24xlarge, 8 A100s | $13.57/h listed | ¥2,345 per 24 h reserved |
| [火山引擎 ML](https://docs.volcengine.com/docs/ml-platform/instance-specifications-and-pricing?lang=zh), confirm region | ml.hpcpni2.28xlarge, [8 A100s](https://docs.volcengine.com/docs/gpu/1330948?lang=zh) | ¥350.67/h | ¥5,611 for 16 h |

- **Start locally.** [Play and test the game](../engineering/methodology.md#play-and-test-the-game-before-training) on the Macs first. Once the training runner exists, check checkpoint restoration and evaluation locally. Verify the same hands on a Linux GPU before training or booking a large node.
- **First cloud pilot.** Check [Alibaba PAI’s trial](https://help.aliyun.com/zh/pai/product-overview/free-trial-guide) before creating any PAI instances. Its DSW example gives eligible new users about 107 A10 hours. ACS is a separate paid service. For managed [PAI-DLC jobs](https://help.aliyun.com/zh/pai/create-a-training-task), get a live quote and set a short timeout.
- **Preferred scale-up.** Try [Google Flex-start](https://docs.cloud.google.com/compute/docs/instances/about-flex-start-vms) if eligible. Capacity may take time or fail to allocate. Compare one and eight GPUs on identical workloads before choosing. Eight GPUs only help if the Rust trainer can use them.
- **Alternatives.** AWS [prices vary and are prepaid](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/capacity-blocks-pricing-billing.html). The [minimum reservation is one day](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/capacity-blocks-how.html) and instance termination begins 30 minutes early. 火山’s [ML onboarding guide](https://docs.volcengine.com/docs/ml-platform/prerequisites-account-setup?lang=zh) lists enterprise verification and allowlisting for its public beta.

## Pilots and baseline

**The pilots should produce a [筑基 checkpoint](playing-model.md#qualifying-for-筑基) that consistently beats the playable tree-search bot.** A working training pipeline is the first milestone. Start full neural self-play only after the model qualifies. Keep the qualifying weights as the baseline and resume from the same optimizer state for stage 3.

Do the [engine checks](../engineering/tree-search-bot.md#before-training) and a hand-checked optimizer update locally before renting anything. Use [CPU tables and GPU learning](playing-model.md#cpu-simulation-and-gpu-learning) with the same four-head architecture throughout. Start small and measure GPU idle time, CPU bottlenecks, throughput and cost per million fresh learner decisions.

| Pilot objective | Evidence to collect |
| --- | --- |
| Verify the pipeline | Match known hands and payments on Linux. Teach obvious choices without leaking legality labels. Interrupt and restore the next update. Verify archive integrity and local export. Test stage 3 losses on a disposable batch and discard those weights. |
| Learn hand building | Train on saved positions against 摸啥打啥. Measure progress on unseen wins, 多面听 and payout choices before moving to stage 2. |
| Beat 初学者 | Continue against the frozen tree-search bots. Introduce earlier starts and full deals across all four families. Verify claims, payments and penalties. Benchmark each candidate on the Mac mini. |

These objectives can span any number of pilots. After each pilot, release cloud resources and review progress by ruleset. Continue from a clean checkpoint when the model is improving. Investigate plateaus or regressions before adding games. Choose the next pilot size from the learning curve and the question it needs to answer. A pilot ending at its game limit does not qualify the model for promotion.

## Game limits and cost tracking

- Before launch, record the planned full-run game count and the smaller pilot count. For each run, split the count into games starting from the deal and games resumed from a scenario. Give each group its own quota. A scenario-only pilot can have zero fresh deals. Choose actual counts after local measurements.
- Count one completed training game per table through final settlement, including draws. A scenario played to settlement consumes one scenario slot. Record the two totals separately alongside hands and fresh learner decisions. Only fresh deals in stage 3 advance the [difficulty counter](playing-model.md#difficulty-from-self-play-checkpoints).
- Reserve a slot before starting a table so parallel workers cannot overshoot. Preserve game IDs, outstanding slots and completed counts across recovery. Exclude duplicate replays, repeated optimizer passes and evaluation matches. Stop at the planned count or earlier if the objective is met.
- Estimate time and cost from the planned games, measured throughput, minimum bookings, storage, transfer and taxes. Track actual and pending costs across attempts. Use an independent [expiry](https://docs.cloud.google.com/compute/docs/instances/limit-vm-runtime) for stalled jobs, disable automatic paid fallback and retries, and verify resource cleanup.
- Save recoverable state at least every five minutes during pilots. Stop immediately for inconsistent replay or payments, a hidden-information leak, invalid numbers or a failed recovery check. Pause to diagnose sustained throughput below 70% of rehearsal for two measurement windows or three consecutive checks without the predefined useful improvement. Freeze measurement intervals before launch.
- Save the parent checkpoint, seed, engine and rules versions, inputs, action schema, objective, optimizer, training mix, code revision, evaluation set and actual costs. Resume interruptions exactly. For a changed recipe, fork a new run and collect fresh decisions. Quarantine examples and descendants affected by a leak or incorrect rewards. Restart from the last verified clean state.

## Overseas eligibility

- No blanket China-only requirement was identified for this synthetic self-play workload. Personal eligibility for a particular GPU remains unverified. Confirm provider approval for the actual customer, access location, workload and region before paying. [US BIS guidance](https://www.bis.gov/media/documents/faq-12.1.2026.pdf) addresses aggregate access for covered entities. One small job alone cannot establish eligibility.
- Keep training inputs synthetic. Exclude player accounts, actual hand histories and behavioral telemetry from overseas jobs. Reassess [China’s cross-border data rules](https://www.cac.gov.cn/2024-03/22/c_1712776611775634.htm) before introducing real user data.
