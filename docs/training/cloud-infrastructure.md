# Cloud training infrastructure and budget

**Hard ceiling — ¥10,000 total** across all playing-model training attempts, evaluation, storage, transfers, taxes and currency costs. Coaching and web hosting are separate operating costs. Use direct cloud providers only.

**Run limit — five training runs in total.** The three- and four-run scenarios below must fit within this limit and the cost ceiling. Count a pilot that trains a new model toward the limit. Saving checkpoints and running evaluation tournaments do not start new training runs. Budget for [four difficulty checkpoints](playing-model.md#difficulty-from-self-play-checkpoints) from one continuous run. Additional runs compare training strategies.

## What the budget buys

- [MahJax](https://huggingface.co/nissymorimori/mahjax-baselines) reports 18 million four-player riichi games in 16 hours on eight A100s. That is 128 GPU-hours at roughly 313 completed games per second across the node.
- Its 5.6M parameters tell us little about end-to-end cost. Measure GPU simulation, feature encoding, inference, training updates and checkpointing together. Include time spent waiting for host coordination and data transfers.
- Plan for [three or four generalist training runs](playing-model.md#training-run-comparison) if pilot throughput permits. Matching specialists across four rulesets remains unproven. Compare strength gained per yuan and cost per million completed games within each ruleset.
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

## Three or four runs

These scenarios use the existing planning assumption of $16 per eight-GPU node-hour at ¥7.20 per dollar, or ¥115.20 per node-hour. The ¥6,000 training allocation excludes pilot, evaluation, retries and reserves. Reprice before booking. Each run starts training independently and saves multiple checkpoints.

| Plan | Total node-hours | Training cost | Training allocation left |
| --- | ---: | ---: | ---: |
| 4 × 12 h, three schedules and a repeat, or two fixed mixes with two seeds each | 48 | ¥5,529.60 | ¥470.40 |
| 3 × 16 h, mixed baseline, 四川 first and reverse order | 48 | ¥5,529.60 | ¥470.40 |
| 4 × 16 h | 64 | ¥7,372.80 | ¥1,372.80 over |

Use the pilot to measure billable setup time, games per second by ruleset and strength over time. Prefer four runs if 12 hours including setup and checkpointing produces useful comparisons. If progress needs longer, use three 16-hour runs. If neither works, reduce the experiment scope or run count. The published riichi workload does not establish how long our shared model needs.

## Proposed spending controls

- Allocate ¥500 for pilot runs and ¥6,000 for training. Hold ¥1,500 in reserve for retries or exceptional cloud evaluation and ¥2,000 for overhead and price changes. Routine evaluation has no cloud GPU allocation.
- For a workload the size of the MahJax run, ¥6,000 buys about 52 hours on the Google Flex-start eight-GPU node. That requires at least 96 completed games/s to reach 18 million games. At half that rate the same workload would exceed the entire budget. Game count alone cannot predict strength.
- Before each job, add settled charges, pending usage, active reservations and the maximum new commitment. Refuse jobs that could exceed the remaining allocation. Bound disk size, transfer and retries. Checkpoint before the [automatic VM deletion deadline](https://docs.cloud.google.com/compute/docs/instances/limit-vm-runtime), then verify resources were released. [Alerts alone](https://docs.cloud.google.com/billing/docs/how-to/budgets) do not stop charges.

## Overseas eligibility

- No blanket China-only requirement was identified for this synthetic self-play workload. Personal eligibility for a particular GPU remains unverified. Confirm provider approval for the actual customer, access location, workload and region before paying. [US BIS guidance](https://www.bis.gov/media/documents/faq-12.1.2026.pdf) addresses aggregate access for covered entities. One small job alone cannot establish eligibility.
- Keep training inputs synthetic. Exclude player accounts, actual hand histories and behavioral telemetry from overseas jobs. Reassess [China’s cross-border data rules](https://www.cac.gov.cn/2024-03/22/c_1712776611775634.htm) before introducing real user data.
