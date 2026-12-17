<!--
Source: https://claude.ai/artifact/BqbWLxp4NQyfgW8QyJhtMm#d9d33192-4de3
Import of the Claude artifact "Local P2P inference: research brief, piece 1 (the why)".
Extracted from the rendered page (HTML converted to markdown); Dec 16, 2026.
Copied onto branch dev/circle-llm for Circle brief v2 (2026-12-17).
-->

# Local P2P inference: research brief, piece 1 (the why)

Dec 16, 2026 · @someone · for [sacha-l/forge-p2p](https://github.com/sacha-l/forge-p2p) · used by **Circle** (`dev/circle-llm`); originally written for `dev/local-p2p-inference`

> Items marked **[assumed]** are my own estimates or reasoning, not sourced. Everything else links to a source.

## TL;DR

- **Sharding (A) buys capacity, not speed.** A layer-split pipeline lets a model too big for any one machine run at all. For one user it is usually _slower_ than one machine that can hold the model.
- **Privacy (B) is a network boundary, not a sharding feature.** Prompts stay private because every peer sits inside your home. Splitting the model does not hide anything: published attacks recover prompts from the activations peers pass along.
- **A + B together = the household LLM.** Idle home machines pool memory to run a 30–70B model that no single one could, and nothing leaves the LAN. Expect ~1–2 tokens/s for 70B over Wi-Fi on modest hardware ([prima.cpp](https://arxiv.org/abs/2504.08791)). That is usable for chat and too slow for agents.
- **Honest framing for the series:** it is a fun, private and genuinely useful system for people with spare machines, but a single good machine beats it whenever the model fits.

## 1. Concept A: distributed / sharded inference

**What it is:** model weights split across several machines. Each holds part of the model, and an inference pass flows through them.

**What it gives you alone**

- Runs models bigger than any one device's memory. exo's only hard requirement is enough memory _across_ all devices to hold the model ([exo](https://github.com/exo-explore/exo)).
- Puts idle hardware to work. Petals was built so volunteers can add or drop GPUs at any time and use idle time ([Petals, NeurIPS 2023](https://arxiv.org/abs/2312.08361)).
- Beats the main alternative for oversized models: offloading weights to disk or RAM. Petals measured ≥10× faster generation than local offloading ([Petals](https://arxiv.org/abs/2312.08361)). prima.cpp ran Llama 3-70B at 674 ms/token across four home devices, against ~10 s/token for llama.cpp on one device that had to swap ([prima.cpp README](https://github.com/async0x42/prima.cpp)).

**What it costs**

- Per-token network hops, so latency goes up.
- Coordination work: discovery, placement, failure handling.
- Distributing a model that _already fits_ is a loss. On Llama 3-8B, plain llama.cpp did 15 ms/token on one device; prima.cpp did 54 ms and exo 263 ms ([prima.cpp README](https://github.com/async0x42/prima.cpp)).

**Works without B:** yes. Petals shards across strangers on the public internet. That is A with no privacy at all.

## 2. Concept B: local privacy

**What it is:** prompts, context and outputs never leave machines you control or your home network.

**What it gives you alone**

- No exposure to a cloud provider's logging, retention or training policies, and no third-party breach risk. **[assumed: standard argument, not tied to one source\]**
- Works offline and in air-gapped settings (the clinic case study).
- Simplest form: one machine running a small model. That needs no networking at all.

**What it costs**

- A model size ceiling set by your own hardware.
- Quality gap versus frontier cloud models. **[assumed: true today for most open-weight models at home-runnable sizes\]**
- You are the operator: updates, uptime, model choice.

**Works without A:** yes. One laptop with an 8B model is fully private and fully unsharded.

## 3. What changes when you combine them

- **A lifts B's ceiling.** Privacy alone caps you at one machine's model; pooling home machines raises the cap to 30–70B class ([prima.cpp](https://arxiv.org/abs/2504.08791)).
- **B fixes A's biggest weakness.** Activations passed between shards can be inverted back into the prompt. A malicious participant in collaborative inference can recover input text from the activations it receives ([Prompt inversion attack](https://arxiv.org/abs/2503.09022)). Other work reports near-perfect prompt reconstruction from hidden states and broke several permutation-based defenses ([Cascade / ICLR 2025 workshop](https://iclr.cc/virtual/2025/33333), [permutation attack](https://arxiv.org/abs/2505.18332)). Inside the home every peer is trusted, so this attack surface disappears.
- **Key content point: sharding is not encryption.** The privacy in the combined system comes from the network boundary, not from the split.
- **New cost of combining:** you inherit both sets of costs. You get slower tokens than one machine, plus the ops work of several machines.

## 4. How sharded inference works (research questions 1–2)

### Architecture

- **Coordinator or peer ring.** llama.cpp RPC has one main host that pushes work to `rpc-server` workers. It spreads weights and KV cache across devices in proportion to each one's free memory ([llama.cpp RPC README](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md)). exo has no master: devices connect peer-to-peer, find each other automatically, and run layers in a ring, sized to each device's memory ([exo](https://github.com/exo-explore/exo)).
- **Front door.** Both expose an OpenAI-compatible chat endpoint, so apps don't know the model is split ([exo](https://github.com/exo-explore/exo)).
- **Placement is the hard part on mixed hardware.** prima.cpp models compute, memory, disk and network per device. It solves layer assignment as an optimisation problem, Halda ([prima.cpp v1](https://arxiv.org/abs/2504.08791v1)).

### Layer (pipeline) split vs tensor split

|  | Layer / pipeline split | Tensor split |
| --- | --- | --- |
| What's split | Whole layers: node 1 gets layers 1–k, node 2 the next block… | Each layer's matrices, sliced across nodes |
| What crosses the network | One activation vector per token at each stage boundary | Partial results, all-reduced at _every_ layer |
| Network need | Low; fine on commodity links ([comm. patterns study](https://arxiv.org/abs/2507.14392)) | Very high, low-latency links (NVLink, InfiniBand); impractical on commodity networks ([FlexPipe](https://arxiv.org/abs/2510.11938)) |
| Single-user speed | No speedup: stages run one after another ([DeepSpeed Inference](https://arxiv.org/abs/2207.00032)) | Real speedup: pools memory bandwidth |
| Home fit | **Yes**: Wi-Fi tolerant ([prima.cpp](https://arxiv.org/abs/2504.08791)) | Only on special links, e.g. Macs with RDMA over Thunderbolt 5; exo reports up to 1.8× on 2 and 3.2× on 4 devices ([exo fork README](https://github.com/Deepzima/exo), [Jeff Geerling](https://jeffgeerling.com/blog/2025/15-tb-vram-on-mac-studio-rdma-over-thunderbolt-5)) |

- **Real-world check:** one tester running layer-split llama.cpp over 100 Gbps Ethernet said it fixed the lack of RAM but did not improve performance ([NVIDIA forum](https://forums.developer.nvidia.com/t/sparkrun-qwen3-5-gguf-benchmarks-over-llama-cpp-rpc/361088)). On Mac clusters, TCP layer-split throughput stalls or drops as nodes are added, while RDMA tensor-split keeps climbing ([hardware-corner](https://www.hardware-corner.net/mac-rdma-over-thunderbolt-llm/)).

### Why speed works this way

- Generating each token streams all of the model's weights through memory once. So single-user speed tops out at roughly memory bandwidth ÷ model size ([AI accelerators survey](https://arxiv.org/abs/2608.28048)).
- Layer split: every node streams only its own share, but the shares run one after another. Total time ≈ the sum of the stages plus the hops. **[assumed: follows from the above\]** That is why the slowest machine and the worst link set the pace.

### What crosses the wire, and what it costs **[assumed: my arithmetic\]**

- Per token per hop: hidden size × bytes per value. For a 70B Llama (hidden size 8192) at fp16 that is ~16 KB, which is tiny.
- **Prompt processing (prefill)** sends the whole prompt's activations at once. A 2,000-token prompt is ~32 MB per hop: roughly 1 s over typical home Wi-Fi (~250 Mbit/s real) and ~0.3 s over gigabit Ethernet.
- **Generation (decode)** is latency-bound, not bandwidth-bound. Every token pays one round trip per hop. A few ms on Ethernet, but Wi-Fi jitter adds up over hundreds of tokens.

## 5. Tradeoffs (research question 3)

|  | Single local machine | Home P2P cluster (A + B) | Cloud API |
| --- | --- | --- | --- |
| Cost | Hardware you own; one machine's power | Hardware you own; several machines' power **[assumed]** | Pay per token; no hardware |
| Speed | Best when the model fits (e.g. 15 ms/token, 8B) | Slower per token; 70B ≈ 0.7 s/token on 4 home devices | Fast, set by the provider |
| Model size ceiling | One device's RAM/VRAM | Sum of all devices' memory | Frontier models |
| Privacy | Full | Full, _if_ every peer is inside the boundary | Depends on provider policy |
| Setup effort | Low | High: discovery, placement, networking, keeping machines awake | Lowest |
| Reliability | One machine | Each extra node is another failure point **[assumed]** | Provider's SLA |

Speed figures: [prima.cpp README](https://github.com/async0x42/prima.cpp).

## 6. Centerpiece: the household LLM

### Feasibility

- **Hardware mix:** proven with very mixed kit. prima.cpp's test cluster was a Mac M1, two Linux i9 machines with 8 and 11 GiB VRAM, and a Huawei phone ([prima.cpp](https://github.com/tdh-archive/prima.cpp)). Cross-framework mixes can break: one tester's exo run across Apple Silicon and NVIDIA was blocked by missing MLX CUDA ring support, while llama.cpp RPC worked ([dev.to](https://dev.to/ljkunal/distributed-llm-inference-across-nvidia-blackwell-and-apple-silicon-over-10gbe-2feg)).
- **Network:** Wi-Fi works for chat. One developer got distributed chat over Wi-Fi with llama.cpp RPC, but found it not responsive enough for a coding agent ([arXiv 2610.34241](https://arxiv.org/pdf/2610.34241)). Recommend Ethernet for the always-on nodes. **[assumed]**
- **Model sizes:** the sweet spot is 30–70B. The results: QwQ-32B at ~11 tokens/s, Llama 3-70B at ~1.5 tokens/s, and 26 tokens/s for 32B with speculative decoding ([prima.cpp README](https://github.com/strandline/prima.cpp), [paper v2](https://arxiv.org/abs/2504.08791)).
- **Reliability when a machine sleeps or drops:** a plain pipeline breaks: lose one stage and the request fails. Petals shows the fix: servers can leave at any time, and clients re-route around them ([Yandex Research](https://research.yandex.com/blog/petals-decentralized-inference-and-finetuning-of-large-language-models)). For a home, the practical plan is to re-plan shards on membership change, plus a "keep awake while serving" setting. **[assumed]**

### Appeal: who wants this, for what **[assumed: hypotheses to test\]**

- Privacy-minded households and tinkerers who own two or more decent machines.
- Families with sensitive daily use: health questions, finances, kids' homework, journaling.
- A private home assistant. prima.cpp's authors name a "Home Siri" as their goal ([prima.cpp](https://github.com/tdh-archive/prima.cpp)).
- Small offices and clinics that can't send data out: the clinic case study.

### Fit

- **A alone:** pooling idle machines works, but with no trust boundary it is a Petals-style public swarm, not this product.
- **B alone:** one machine with a small model. Simpler and faster, but capped in capability.
- **Both:** the only version that delivers "bigger model _and_ private". This is the household LLM's reason to exist.

### Honest limits

- Slower than one good machine whenever the model fits on it.
- Far below cloud APIs on speed and top-end model quality.
- Power draw and noise of several machines running at once. **[assumed]**
- Slow prompt processing over Wi-Fi hurts long-context uses such as "chat with my documents". **[assumed: from the prefill arithmetic\]**
- A non-technical user won't set it up today. Even exo is labelled experimental ([exo](https://github.com/stephanj/exo)).

## 7. Feature units (each one is a content piece)

Each unit stands alone, with its own question, and plugs into the others through one interface (section 8).

1.  **Discovery & membership.** Who is on the network, and what can they contribute (memory, compute)? _Story:_ zero-config peer finding; exo isolates clusters with a libp2p namespace ([exo fork](https://github.com/kevthehermit/exo)).

2.  **Sharding planner.** Which layers go where? _Story:_ proportional-to-memory vs cost-model placement (llama.cpp vs prima.cpp's Halda); re-planning when someone leaves.

3.  **Transport.** How do activations move between peers? _Story:_ the ~16 KB/token vs ~32 MB/prompt split; Wi-Fi vs Ethernet vs Thunderbolt.

4.  **Node runtime.** Runs one shard and keeps its share of the KV cache. _Story:_ why decode is bound by memory bandwidth.

5.  **Privacy boundary.** The rule that nothing crosses the LAN edge. _Story:_ why sharding ≠ privacy (inversion attacks); the boundary as the real guarantee.

6.  **Status UI.** Nodes, shards, speed and health at a glance. _Story:_ making a distributed system legible to a household.

7.  **Household setup (front door).** One chat UI plus an OpenAI-style API for the family. _Story:_ the everyday experience and the use cases.

## 8. How the units compose

Sign in to see this chart or diagram

household LLM · 7 units, one boundary

A prompt enters at the front door, the planner's layer map routes it through the nodes as activations, and the last node streams each token back. Nothing crosses the boundary.

### Interfaces between units

- **Discovery → Planner:** a live peer list (id, address, free memory, rough speed) and join/leave events.
- **Front door → Planner/Runtime:** a chat request (prompt + settings) on an OpenAI-compatible API.
- **Planner → Node runtimes:** a layer map (which node holds which layers) plus model/version, re-issued when membership changes.
- **Runtime ↔ Runtime, via Transport:** activations per token, in pipeline order; KV cache stays local to each node.
- **Last runtime → Front door:** the next token, streamed back.
- **Runtimes → Status UI:** health and throughput (load progress, tokens/s, errors).
- **Privacy boundary → all:** a constraint, not a message. Peers and transport bind only to LAN addresses, and no unit has an outbound path. **[assumed: proposed design rule\]**

## Open-source landscape

Five open-source projects cover this space. exo is the closest match to the household idea; the others each own one slice of it.

| Project | How it splits the model | Runs on | Best at | Watch out for |
| --- | --- | --- | --- | --- |
| [exo](https://github.com/exo-explore/exo) | Peer-to-peer ring of layers; tensor split over RDMA on Thunderbolt 5 Macs | Apple Silicon is the tested, maintained tier ([exo docs](https://docsearch.algolia.com/mcp/docs/repo/exo-explore/exo)); Linux too | Zero-config discovery, dashboard, OpenAI-compatible API; real speedups on TB5 Mac clusters | Mixing Mac (MLX) and NVIDIA nodes failed in one tester's setup ([dev.to](https://dev.to/ljkunal/distributed-llm-inference-across-nvidia-blackwell-and-apple-silicon-over-10gbe-2feg)) |
| [prima.cpp](https://github.com/Lizonghang/prima.cpp) | Layer split in a "piped ring", placed by a cost model (Halda) | macOS, Linux, Android via Termux; CPU or GPU ([prima.cpp](https://github.com/strandline/prima.cpp)) | Messy home clusters over Wi-Fi; 30–70B models ([ICLR 2026](https://proceedings.iclr.cc/paper_files/paper/2026/hash/e991e5587c1daa49bbf9a818b3f02f9a-Abstract-Conference.html)) | Research code; Windows not yet supported |
| [llama.cpp RPC](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md) | Main host farms layers out to `rpc-server` workers, sized by free memory | Any mix of CUDA, Metal, ROCm, CPU ([benchmarks](https://github.com/kjaiswal/llama-cpp-distributed-benchmarks)) | Most portable, mature engine; works across Mac + NVIDIA | Adds capacity, not speed; no discovery or failure handling of its own |
| [Petals](https://petals.dev) | Pipeline of layers across volunteer servers on the internet | Linux GPUs | Fault tolerance: servers come and go ([Petals](https://arxiv.org/abs/2312.08361)) | No privacy: strangers see your activations |
| [distributed-llama](https://github.com/b4rtaz/distributed-llama) | Tensor split over Ethernet; root node + workers | Linux, macOS, Windows; ARM and x86 CPUs ([README](https://raw.githubusercontent.com/b4rtaz/distributed-llama/main/README.md)) | Raspberry Pi and Mac Mini clusters; supports Qwen3 MoE ([docs](https://docsearch.algolia.com/mcp/docs/repo/b4rtaz/distributed-llama)) | Node count must be 1, 2, 4, 8… and is capped by the model's KV heads ([fork README](https://github.com/zhengpeirong/distributed-llama)) |

- **What none of them is:** a household product. Each is an engine with a developer setup. **[assumed: my read of the READMEs\]**

## Emerging trends

The frontier is moving from "more memory" to "more speed" for home clusters, and the missing piece is the product around the engines.

1.  **Fast consumer links make tensor split viable.** macOS 26.2 added RDMA over Thunderbolt 5, and latency drops sharply versus Ethernet ([hardware-corner](https://www.hardware-corner.net/mac-rdma-over-thunderbolt-llm/)). exo uses it to split each layer across Macs, so adding machines adds speed, not just room ([exo fork](https://github.com/hmbown/exo)). Limits: Macs with Thunderbolt 5 only, and no TB5 switches exist, so every Mac cables to every other ([Jeff Geerling](https://jeffgeerling.com/blog/2025/15-tb-vram-on-mac-studio-rdma-over-thunderbolt-5)).

2.  **Mixture-of-experts (MoE) models suit spreading out.** Only a few experts run per token, so a router can send tokens to experts living on different machines ([Hugging Face docs](https://huggingface.co/docs/transformers/v5.14.0/expert_parallelism.md)). A 2–4 node Mac Studio cluster cut DBRX inference time this way. The catch: the time to exchange expert outputs was about as long as the compute, so network _latency_ matters more than bandwidth ([Apple Silicon MoE study](https://arxiv.org/abs/2506.23635)). Edge research loads experts on demand across small devices ([OD-MoE](https://arxiv.org/abs/2512.03927)).

3.  **Placement that understands mixed hardware.** prima.cpp models each device's compute, memory, disk and link speed to place layers ([prima.cpp](https://arxiv.org/abs/2504.08791v1)). exo's planner weighs link latency and bandwidth between devices ([exo fork](https://github.com/hmbown/exo)).

4.  **Speculative decoding to win back speed.** A small draft model guesses several tokens and the big split model checks them in one pass, so there are fewer slow round trips. prima.cpp reports a 32B model at 26 tokens/s with it ([paper v2](https://arxiv.org/abs/2504.08791)). **[assumed: the round-trip explanation is my summary of how the technique helps here\]**

5.  **OpenAI-compatible endpoints are the standard front door.** exo and llama.cpp both expose one, so existing apps plug in unchanged ([exo](https://github.com/exo-explore/exo)).

6.  **Privacy research is catching up.** Attacks recover prompts from shard activations; proposed defenses split along the sequence instead ([Cascade](https://iclr.cc/virtual/2025/33333)). For a home system the simpler answer remains the network boundary.

**Where demand is unmet [assumed: hypothesis to test with users\]**

- Zero-setup install that a non-technical household member can finish.
- Graceful handling of laptops that sleep or leave the house.
- A status view that explains what's happening in plain words.
- One cluster that mixes Mac, Linux and Windows machines without picking an engine by hand.

## Platform strategy: Mac, Linux and mixed clusters

This is not a Mac-only architecture. Only the fast tensor-split mode needs Macs; the layer-split base runs on anything.

- **Layer split runs everywhere.** prima.cpp's test cluster mixed a Mac, two Linux machines with NVIDIA GPUs and an Android phone over Wi-Fi ([prima.cpp](https://github.com/tdh-archive/prima.cpp)).
- **Mixing software stacks is the real risk.** exo's MLX path couldn't span Apple Silicon and NVIDIA in one tester's setup; llama.cpp RPC worked on the same hardware ([dev.to](https://dev.to/ljkunal/distributed-llm-inference-across-nvidia-blackwell-and-apple-silicon-over-10gbe-2feg)).
- **Recommendation [assumed: design choice\]:** build the core on llama.cpp RPC so Linux, Mac and Windows machines can all join. Add exo/MLX over Thunderbolt 5 as an optional turbo path for households that have those Macs.

Sign in to see this chart or diagram

component stack · 4 layers, default and turbo paths

The app and orchestration layers stay the same on every platform; only the engine and transport underneath swap between the default and turbo paths.

## Why build it: private-first, self-hosted

The pitch: your household's AI runs on hardware you already own, on models you choose, and no third-party provider sees or controls it.

**Advantages**

- **Privacy by architecture.** Prompts and documents never leave the home network (sections 2–3).
- **A bigger model than any one machine holds.** Pooling memory reaches 30–70B models on ordinary devices ([prima.cpp](https://arxiv.org/abs/2504.08791)), and 1T-parameter models on four high-memory boxes ([AMD guide](https://www.amd.com/en/developer/resources/technical-articles/2026/how-to-run-a-one-trillion-parameter-llm-locally-an-amd.html)).
- **Reuse idle hardware** instead of buying a dedicated AI server. Single-box products exist but cost real money: Olares One lists at $4,999 ([Best Local AI Server](https://bestlocalaiserver.com/)).
- **No per-token fees, no provider lock-in.** **[assumed: standard self-hosting argument\]**
- **Model freedom.** Any open-weight model, any quantization, pinned versions that never get deprecated under you. **[assumed]**
- **Works offline** and in air-gapped settings such as the clinic case.

**Counterweights to keep in the story**

- Single machines keep getting better: Simon Willison calls Qwen3.6-27B a very capable local coding model ([Simon Willison](https://feeds.simonwillison.net/tags/local-llms/)). If the model you want fits one box, one box wins ([computingforgeeks](https://computingforgeeks.com/?p=178136)).
- Pooling pays off when you want a model bigger than your best machine, or speed from fast links (section "Emerging trends").

## Reusing old computers: is it possible?

Yes, with honest speed expectations. Old machines contribute memory well and speed poorly, so the pitch works best with sparse (MoE) models and at least one stronger "anchor" machine.

### Evidence it works

- **E-waste cluster:** discarded 2018 ThinkPad L380 boards (Core i5-8250U, 32 GB DDR4 each) run an 80B sparse model at about 4 tokens/s ([HotHardware](https://hothardware.com/news/diy-ai-chatbot-cluster-from-laptop-ewaste)).
- **Old Windows 10 PCs as private servers:** a 2026 study turned a retired workstation with a consumer GPU into an on-premises LLM server that beats mid-range and premium cloud options on cost ([Frontiers](https://www.frontiersin.org/journals/computer-science/articles/10.3389/fcomp.2026.1911927/full)).
- **The floor:** eight Raspberry Pi 4s ran Llama 2 70B at 4.8 seconds _per token_ ([r/LocalLLaMA](https://axebps-redlib.hf.space/r/LocalLLaMA/comments/19bfez0/ive_created_distributed_llama_project_increase/lgokc10/?context=3)). Possible, but not usable for chat.

### Why now: timing

- Windows 10 support ended in October 2025 ([Revelry](https://revelry.co/insights/how-to-run-a-private-llm-server-on-a-laptop/)). One estimate puts 130–155 million working devices at risk of early disposal, with Extended Security Updates running to October 2027 ([Frontiers](https://www.frontiersin.org/journals/computer-science/articles/10.3389/fcomp.2026.1911927/pdf)).
- A product already targets this exact pitch: [RAMDeck](https://ramdeck.com/how-to-use-old-pc-for-local-ai/) markets pooling spare PCs' RAM for 30–70B models. Its speed figures are vendor claims, unverified.

### What makes an old machine useful

- **Memory bandwidth, not core count**, sets generation speed on CPU ([InsiderLLM](https://insiderllm.com/guides/cpu-only-llms-what-actually-works/)). Ordinary dual-channel desktops and laptops suit 3–7B models alone ([InsiderLLM PDF](https://insiderllm.com/pdfs/cpu-only-llms-what-actually-works.pdf)).
- **RAM amount** decides how many layers a machine can hold; **a GPU with VRAM** is the biggest boost. Even a 2013 Xeon without AVX2 plus two 2017 GPUs reached 38–48 tok/s on a large MoE model ([Towards AI](https://pub.towardsai.net/ddr5-costs-five-times-more-my-2013-workstation-runs-a-125b-model-anyway-3e78d3cfe24f)).
- **Sparse (MoE) models** fit old hardware: each token reads only a few experts, so slow memory hurts less. **[assumed: inference from the decode-bandwidth rule and the e-waste result\]**

### Proposed contributor tiers [assumed: design\]

| Tier | Typical machine | Role |
| --- | --- | --- |
| Anchor | Gaming PC with a GPU (8 GB+ VRAM), or any machine with 32 GB+ RAM | Head node; holds most layers; runs prompt processing |
| Helper | Laptop or desktop with 16 GB RAM | Holds a block of layers |
| Too slow | Under 8 GB RAM, or very old CPUs | Front-door / status device only |

### Running cost [assumed: my arithmetic\]

- Four old machines at ~50 W each, always on: ~4.8 kWh/day, about €1.40/day or ~€525/year at €0.30/kWh. Old hardware also does far less work per watt ([HN discussion](https://hn.svelte.dev/item/48353348)).
- So: sleep nodes when idle and wake them on demand (Wake-on-LAN), and show power draw in the status UI.

### Maintenance an old machine needs to join [assumed: checklist to validate\]

- **OS:** move off unsupported Windows 10 to a maintained Linux, or keep ESU until Oct 2027. Lightweight distros suit older hardware ([vucense](https://vucense.com/comparisons-alternatives/best-alternatives/windows-10-eol-the-best-linux-alternatives-for-older-hardware/)).
- **Join-time probe:** RAM, memory bandwidth benchmark, CPU features (AVX2 etc.), GPU and VRAM, disk health → auto-assign a tier.
- **Hardware care:** clean dust and check thermals; check disk health (SMART).
- **Safety:** old laptop batteries left charging 24/7 can swell. Remove the battery where possible, or cap the charge level.
- **Same updates as every node:** lockstep engine builds and security patches (Model lifecycle section).

**Bottom line:** compelling and feasible as a _later_ feature. Start the proof of concept on decent machines, then add an "old computer" tier once the core works (milestone M6 in the plan).

## Claims checked

I re-checked the assertions made earlier in this doc and on our calls. Three were wrong or out of date, and one is a security blocker.

| Earlier claim | Verdict | What the evidence says |
| --- | --- | --- |
| Running llama.cpp RPC on a home LAN is fine | **Wrong: security blocker** | Maintainers say never run it on an open network or in a sensitive environment ([RPC README](https://sources.debian.org/src/llama.cpp/7593%2Bdfsg-3/tools/rpc/README.md)). It has no authentication or TLS ([particula.tech](https://particula.tech/blog/llama-cpp-server-security-hardening-rpc-port)). CVE-2026-137567 is an unauthenticated out-of-bounds write (CVSS 9.8), fixed in b12658 / v1.1.0 ([oflight](https://www.oflight.co.jp/en/columns/llama-cpp-cve-2026-137567-rpc-server-fix-2026)). It must run behind an authenticated, encrypted tunnel. |
| The fast (RDMA) mode is Mac-only | **Out of date** | llama.cpp has added Apple RDMA over Thunderbolt 5 as an RPC transport, reporting 2.26× decode vs TCP on two M3 Ultras ([modelfit](https://modelfit.io/blog/llama-cpp-0-4-0-on-mac-lazy-tensors-rdma-sparse-attention/)). It negotiates RDMA over RoCE on DGX Sparks ([Dataiku](https://dataiku.com/tech-blog/running-glm-5-2-on-two-nvidia-dgx-sparks)), and Microsoft previewed RDMA over USB4 for Windows ([Eleven Forum](https://www.elevenforum.com/t/microsoft-introducing-rdma-over-usb4-on-windows-11-pcs.51022/latest)). Mac TB5 is still the most proven consumer path. |
| exo can't mix Mac and NVIDIA | **Partly wrong** | EXO 1.0 runs prefill on a DGX Spark and decode on a Mac Studio, 2.8× faster end to end on Llama-3.1 8B ([EXO blog](https://blog.exolabs.net/nvidia-dgx-spark/)). What failed for one tester was ring inference across both ([dev.to](https://dev.to/ljkunal/distributed-llm-inference-across-nvidia-blackwell-and-apple-silicon-over-10gbe-2feg)). |
| "The engines exist, the product doesn't" | **Narrower than I said** | Single-box home AI servers exist (Olares, [Umbrel](https://umbrel.com/umbrel-home)). [NVIDIA PAIR](https://www.aimadetools.com/blog/nvidia-pair/) routes requests across home PCs but never splits a model. [peer-llm](https://github.com/p2plabsxyz/peer-llm) and [RAMDeck](https://ramdeck.com/how-to-use-old-pc-for-local-ai/) aim squarely at pooling household devices. The gap is a _polished, trusted_ multi-machine product, not an empty field. |
| llama.cpp RPC doesn't speed anything up | **Needs nuance** | Slower than one machine that fits the model. Faster than offloading: two PCs pooled ran a 70B-class model at 4.9–5.5 tok/s vs 3.16 tok/s with CPU offload ([TakkunBlue](https://note.com/takkunblue/n/n779d0ff53d30?hl=en)). |
| Layer split works over Wi-Fi | **Holds, with a limit** | prima.cpp runs over Wi-Fi ([paper](https://arxiv.org/abs/2504.08791)); peer-llm only splits across devices within a 25 ms round trip by default ([peer-llm](https://github.com/p2plabsxyz/peer-llm)). |
| MoE suits home clusters | **Partly** | Fewer weights read per token helps, but all experts still need memory, and exchanging expert outputs is latency-bound ([Apple Silicon MoE study](https://arxiv.org/abs/2506.23635)). |
| Speculative decoding cuts round trips | **Confirmed** | peer-llm's leader drafts several words so a split pays round-trip cost once per batch ([peer-llm](https://github.com/p2plabsxyz/peer-llm)). |

## Components to stitch together

The system breaks into 13 components in four groups. Each one can be built, tested and written about on its own; the secure link is the one that must exist before anything else touches the network.

Sign in to see this chart or diagram

component map · 13 components, 4 groups

Grouped by what they deal with: the physical home, the cluster itself, change over time, and the people using it.

| Component | What it decides | State of the art | Proof-of-concept default |
| --- | --- | --- | --- |
| Hardware | Which machines join, in what role | Mixed CPUs/GPUs proven ([prima.cpp](https://arxiv.org/abs/2504.08791)) | Two decent machines; old-PC tier later |
| Network | Link speed and latency | Ethernet/Wi-Fi TCP; RDMA on TB5, RoCE, USB4 (Claims checked) | Wired Ethernet |
| Power | Always-on vs wake on demand | No standard in the tools reviewed **[assumed]** | Always on during the PoC |
| Discovery | Who is home and what they offer | exo auto-discovers peers ([exo](https://github.com/exo-explore/exo)); peer-llm uses mDNS on the LAN ([peer-llm](https://github.com/p2plabsxyz/peer-llm)) | forge-p2p's peer layer **[assumed: to confirm in the repo\]** |
| Planner | Layer placement | By free memory ([llama.cpp RPC](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md)); cost model ([prima.cpp](https://arxiv.org/abs/2504.08791v1)) | llama.cpp's built-in split |
| Secure link | Who may talk to the engine | Encrypted tunnel with membership token ([peer-llm](https://github.com/p2plabsxyz/peer-llm)) | Tunnel + patched build (v1.1.0 / b12658+) |
| Engine | Running the shards | llama.cpp RPC most portable; exo for TB5 Macs | llama.cpp RPC |
| App updates | Keeping all nodes in lockstep | Delayed auto-update, security fast-track ([Tailscale](https://tailscale.com/kb/1067/update?tab=ios)) | Manual, same build everywhere |
| Model catalog | What to run and whether it fits | Hash-verified pulls, fit check ([peer-llm](https://github.com/p2plabsxyz/peer-llm)) | One hand-picked GGUF |
| Weight sharing | Getting layers to nodes | Head holds the file; workers cache tensors (`rpc-server -c`) | Same |
| Front door | How the household talks to it | OpenAI-compatible API is standard | llama-server's API |
| Status UI | What people see | exo dashboard ([exo](https://github.com/exo-explore/exo)) | Terminal stats |
| Model lab | Trying new open weights | Ad hoc today **[assumed]** | Later milestone |

## Model lifecycle and updates

Two things change over time: the node software and the model weights. Both need verification and coordination, because every node in a split must match.

### Adding a model

- **Source:** GGUF files from Hugging Face. Verify each file's SHA-256 against a known-good value, as llama.cpp's security policy asks ([SECURITY.md](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-2/SECURITY.md)). peer-llm checks every model against Hugging Face's listed hashes ([peer-llm](https://github.com/p2plabsxyz/peer-llm)).
- **Fit check before download:** show whether a model fits on one machine or needs the cluster. peer-llm's `/models` lists models that fit the current device ([peer-llm](https://github.com/p2plabsxyz/peer-llm)).

### Getting weights to every node

- **Download once.** With llama.cpp RPC the model only needs to sit on the head node; workers receive their share at load time ([Dataiku](https://dataiku.com/tech-blog/running-glm-5-2-on-two-nvidia-dgx-sparks)).
- **Cache on workers.** `rpc-server -c` keeps received tensors in `~/.cache/llama.cpp/rpc`, so the next load skips the transfer ([RPC README](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md)).
- **Alternatives:** a shared Hugging Face cache on a NAS with `HF_HUB_OFFLINE=1` ([HF forum](https://discuss.huggingface.co/t/recommended-tools-for-managing-downloading-and-storing-models-on-lan/169112)), or BitTorrent-style local peer discovery as in libtorrent ([libtorrent](https://en.wikipedia.org/wiki/Libtorrent)).

### Updating node software

- **Lockstep is required.** llama.cpp RPC expects the same build, same commit, on every machine ([benchmarks repo](https://github.com/kjaiswal/llama-cpp-distributed-benchmarks)).
- **Pin and verify builds.** peer-llm pins one llama.cpp build and checks its SHA-256 on first start ([peer-llm](https://github.com/p2plabsxyz/peer-llm)).
- **Delay non-security updates.** Tailscale watches stability for several days before a release goes to auto-updating devices, and flags security updates separately ([Tailscale](https://tailscale.com/kb/1067/update?tab=ios)).
- **Proposed flow [assumed: design\]:** every node pre-downloads the new build → the cluster waits until idle → all nodes switch together → a quick health check → automatic rollback to the previous build if it fails. Security fixes (like the RPC CVE) skip the delay.
- **Caution on pinning:** peer-llm's pinned build b12063 falls inside the CVE-2026-137567 affected range (b11450–b12658), though its RPC runs only inside its encrypted tunnel ([oflight](https://www.oflight.co.jp/en/columns/llama-cpp-cve-2026-137567-rpc-server-fix-2026)). Pinning without a security-update path is a trap.

### Experimenting with open weights

- A "model lab" view: browse, fit-check, try a model on one machine first, then promote it to the cluster. **[assumed: product idea\]**
- Keep the last working model and build as a one-tap fallback. **[assumed]**

## What practitioners are saying

The loudest voices agree that local AI is having its moment, and the big hardware vendors are now building for multi-machine homes. Social posts and talks are summarised below; treat single-source items as signals, not facts.

| Who | Where | Signal |
| --- | --- | --- |
| Alex Cheema (EXO Labs) | [X, Jan 2026](https://x.com/alexocheema/status/2008346623705780675) | Calls 2026 "the year of local AI". |
| EXO Labs | [X, Aug 2026](https://x.com/alexocheema/status/2092467907368202469) | Worked with Apple on RDMA over Thunderbolt 5; exo featured on Apple's M5 Ultra Mac Studio pages. |
| Alex Cheema | [AI Engineer workshop, May 2026](https://www.read.tube/p/videos/ESbWpPT_9-o) | A 1T-parameter model on four Mac Studios costs ~$40,000 and tops out near 20 tok/s; he expects ~100× headroom in both. RDMA cut node-to-node latency from 300 µs to single digits. |
| Alex Cheema | [ThursdAI, Jul 2026](https://thursdai.news/guests/alexocheema) | Launched local.ai, a tracker of local-AI benchmarks. |
| Jeff Geerling | [Blog](https://jeffgeerling.com/blog/2025/15-tb-vram-on-mac-studio-rdma-over-thunderbolt-5) | RDMA makes clustering add performance; no TB5 switches, so cabling is mesh-only. Others report he found the setup unstable ([wetheflywheel](https://wetheflywheel.com/en/guides/self-hosted-llm-platforms/)). |
| Simon Willison | [Blog](https://feeds.simonwillison.net/tags/local-llms/) | Strong single-machine models (Qwen3.6-27B) keep raising the bar a cluster must beat. |
| Home builders | [TakkunBlue](https://note.com/takkunblue/n/n779d0ff53d30?hl=en) | Two PCs over a hub LAN: the network was almost never the bottleneck, but 5 tok/s fell short of a 15–20 tok/s "practical" target. |
| r/LocalLLaMA | [Thread on distributed-llama](https://axebps-redlib.hf.space/r/LocalLLaMA/comments/19bfez0/ive_created_distributed_llama_project_increase/kirf4f3/?context=3) | Users balk at seconds-per-token speeds: honest speed labels matter. |
| NVIDIA | [PAIR, IFA 2026](https://www.datastudios.org/post/nvidia-pair-local-ai-agents-distributed-inference-ollama-lm-studio-multi-pc-compute) | Free router that spreads independent requests across home PCs. |
| AMD | [1T-model cluster guide](https://www.amd.com/en/developer/resources/technical-articles/2026/how-to-run-a-one-trillion-parameter-llm-locally-an-amd.html) | Four Framework Desktops run Kimi K2.5 with llama.cpp RPC. |
| LM Studio + Tailscale | [LM Link, Feb 2026](https://ollamaherd.com/guides/ollama-vs-lm-studio-vs-vllm) | Use models on another of your machines; no splitting. |
| Researchers | [Frontiers, 2026](https://www.frontiersin.org/journals/computer-science/articles/10.3389/fcomp.2026.1911927/full) | Obsolete Windows 10 PCs as private LLM servers beat cloud on cost. |

**Takeaways**

- Apple, NVIDIA, AMD and Microsoft are all investing in multi-machine local AI. The direction is validated.
- Most vendor products stop at _routing_ requests between machines. Splitting one model across a household's mixed machines is still left to hobbyist tools.

## Implementation plan: iterative milestones

Build a working two-machine proof of concept first (M1), lock down security right after (M2), then add one tested slice per milestone. Each milestone is also a content unit for the series. **[assumed: proposed plan, not sourced\]**

Sign in to see this chart or diagram

iterative plan · 8 milestones, proof of concept at M1

The highlighted box is the proof of concept; every later milestone builds on it without changing what came before.

| Milestone | Build | Test / exit criteria |
| --- | --- | --- |
| M0 Baseline | One machine running llama-server; a script that logs tokens/s, time to first token and memory | Numbers for an 8B and a 32B model on the best single machine |
| M1 Two-node PoC | llama.cpp RPC across two machines on wired Ethernet, patched build, isolated LAN | A model too big for either machine runs; compare against M0 and against CPU offload; repeat on Wi-Fi |
| M2 Secure link | RPC only reachable through an authenticated, encrypted tunnel (forge-p2p's layer or WireGuard) | Port scan from another device finds nothing; tunnel drops a peer without the token |
| M3 Auto-cluster | Discovery, free-memory probe, automatic layer map, re-plan on join/leave | Add a node, remove one, sleep a laptop mid-chat: the cluster recovers or fails cleanly |
| M4 Front door | OpenAI-compatible endpoint, chat UI, status view in plain words | A non-technical household member asks a question and reads the status unaided |
| M5 Lifecycle | Model catalog with fit check and hashes; lockstep updates with rollback | Swap models; push a bad build and watch rollback work |
| M6 Old PCs + speed | Join-time hardware probe and tiers; wake-on-LAN; speculative decoding; MoE models | An old laptop joins as a helper; tokens/s improves vs M3 |
| M7 Home pilot | Run it in the household for a few weeks | Usage log, speed, failures, power draw; decide what to productize |

**Testing along the way**

- Keep the M0 benchmark script and rerun it at every milestone, so each step has a before/after number.
- Every milestone ends with a short write-up: what was built, what broke, the numbers.

**Open questions**

- Does forge-p2p's transport already give authenticated, encrypted channels that RPC can tunnel through? (Check the repo before M2.)
- Which two machines are available for M1, and is wired Ethernet possible between them?
- Target model for the PoC: a dense 32B, or a MoE model that suits slower machines?

### M1 setup: Dell XPS (Linux) + MacBook Pro

- **Head node: MacBook Pro.** It holds the model file and runs `llama-server` on Metal. **Worker: Dell XPS** runs `rpc-server` bound to the wired interface only. **[assumed: likely the Mac has more, faster memory; swap the roles if the specs say otherwise\]**
- **Mixed Metal + Linux is supported** by llama.cpp RPC, which works across any combination of Metal, CUDA, ROCm and CPU ([benchmarks repo](https://github.com/kjaiswal/llama-cpp-distributed-benchmarks)).
- **Same build on both,** at least b12658 / v1.1.0 so the RPC security fix is included ([oflight](https://www.oflight.co.jp/en/columns/llama-cpp-cve-2026-137567-rpc-server-fix-2026)).
- **Wiring:** both laptops on Ethernet via USB-C or Thunderbolt adapters, into the router or a small switch. Then repeat the test over Wi-Fi.
- **Model:** pick one bigger than either laptop's free memory but smaller than both combined, with headroom for the OS. **[assumed: sizing rule\]**
- **Still needed:** the M1 MacBook Pro's RAM (it's built into the chip and can't be upgraded; an external SSD only stores model files, it doesn't add usable memory); the XPS's RAM and whether it has a GPU.

**Confirmed:** the MacBook Pro is an M1 with 16 GB of memory (256 GB is its storage). Candidate PoC model: Qwen 3 30B A3B at Q4, about 17 GB ([distributed-llama model list](https://github.com/tdh-archive/distributed-llama)). It is bigger than the Mac can hold alone once macOS takes its share, and it's a MoE model, which suits the slower laptop. **[assumed: fits across both only if the XPS has 16 GB or more; still need the XPS's RAM\]**

### M0.5: Simulated cluster, before any wiring

The first thing to build: a fake household cluster on one machine, so integration problems show up before any cables or hardware. **[assumed: proposed design\]**

- **Several "nodes" on one host.** llama.cpp supports running multiple `rpc-server` instances on one machine on different ports ([RPC README](https://rust-digger.code-maven.com/src/localllm-0.2.0/llama.cpp/examples/rpc/README.md)). Point `llama-server --rpc` at all of them.
- **Make them behave like different machines.** Put each node in its own container with a memory and CPU cap, so one acts like an old 8 GB laptop and another like a stronger desktop.
- **Fake the network.** Use Linux `tc netem` on each container's link to add delay, jitter, packet loss and bandwidth limits. Profiles to try: wired Ethernet, good Wi-Fi, bad Wi-Fi.
- **Fake household chaos.** Pause a container (laptop goes to sleep), kill it (unplugged), restart it (rejoins), and run nodes on mismatched builds (a missed update).
- **Rehearse security early.** Port-scan the simulated network to check the RPC port is only reachable through the tunnel (prototypes M2).
- **Use tiny models** (around 1B parameters) so every scenario runs in seconds.
- **Scripted scenario suite:** each scenario is a test that prints pass/fail plus tokens/s. The same suite later runs against the real machines.
- **What it can't tell you:** real Metal and GPU speed, thermals, real Wi-Fi behaviour, and how macOS actually sleeps. M1 on the real laptops is still needed.
- **Exit criteria:** every scenario either recovers or fails cleanly with a clear message, and each new issue found is logged as a design input.

## 9. Case study reference: the clinic (parked)

- Air-gapped medical setting on `dev/local-p2p-inference`, docs only, with no code divergence from the template.
- Use it in this piece as the strongest example of B: patient data legally can't go to the cloud, so a capacity boost from A is the only way to a bigger model.
- The swarm (drones) work is out of scope.

## 10. Assumed vs sourced: quick list

- **Assumed:** activation sizes and transfer times (section 4); electricity, noise and reliability costs; who wants this; the Ethernet recommendation; re-plan-on-leave design; the privacy-boundary rule; the quality gap vs cloud.
- **Sourced:** all speed figures, the pipeline vs tensor behaviour, inversion attacks, framework architectures, Wi-Fi feasibility.

## Sources

- [exo: run your own AI cluster at home](https://github.com/exo-explore/exo)
- [Petals: distributed inference and fine-tuning over the internet (NeurIPS 2023)](https://arxiv.org/abs/2312.08361)
- [Petals blog, Yandex Research](https://research.yandex.com/blog/petals-decentralized-inference-and-finetuning-of-large-language-models)
- [prima.cpp: 30–70B inference on home clusters](https://arxiv.org/abs/2504.08791) · [README benchmarks](https://github.com/async0x42/prima.cpp)
- [llama.cpp RPC backend README](https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md)
- [Characterizing communication patterns in distributed LLM inference](https://arxiv.org/abs/2507.14392)
- [FlexPipe: tensor vs pipeline on commodity networks](https://arxiv.org/abs/2510.11938)
- [DeepSpeed Inference](https://arxiv.org/abs/2207.00032)
- [AI accelerators and the memory wall](https://arxiv.org/abs/2608.28048)
- [Jeff Geerling: RDMA over Thunderbolt 5](https://jeffgeerling.com/blog/2025/15-tb-vram-on-mac-studio-rdma-over-thunderbolt-5) · [hardware-corner summary](https://www.hardware-corner.net/mac-rdma-over-thunderbolt-llm/)
- [Prompt inversion attack against collaborative inference](https://arxiv.org/abs/2503.09022) · [Hidden No More / Cascade](https://iclr.cc/virtual/2025/33333) · [Breaking permutation-based privacy](https://arxiv.org/abs/2505.18332)
- [Heterogeneous Metal + CUDA over 10GbE (dev.to)](https://dev.to/ljkunal/distributed-llm-inference-across-nvidia-blackwell-and-apple-silicon-over-10gbe-2feg)
- [Small open-weight models for real coding work (Wi-Fi detour)](https://arxiv.org/pdf/2610.34241)
- [llama.cpp RPC benchmarks on DGX Spark (NVIDIA forum)](https://forums.developer.nvidia.com/t/sparkrun-qwen3-5-gguf-benchmarks-over-llama-cpp-rpc/361088)

Added for the landscape and trends sections:

- [distributed-llama](https://github.com/b4rtaz/distributed-llama) · [README](https://raw.githubusercontent.com/b4rtaz/distributed-llama/main/README.md)
- [prima.cpp at ICLR 2026](https://proceedings.iclr.cc/paper_files/paper/2026/hash/e991e5587c1daa49bbf9a818b3f02f9a-Abstract-Conference.html)
- [exo docs overview](https://docsearch.algolia.com/mcp/docs/repo/exo-explore/exo) · [exo fork README with RDMA notes](https://github.com/hmbown/exo)
- [Multi-node expert parallelism on Apple Silicon (DBRX)](https://arxiv.org/abs/2506.23635)
- [OD-MoE: on-demand expert loading on edge devices](https://arxiv.org/abs/2512.03927)
- [Hugging Face: expert parallelism](https://huggingface.co/docs/transformers/v5.14.0/expert_parallelism.md)
- [llama.cpp distributed benchmarks, Metal + CUDA](https://github.com/kjaiswal/llama-cpp-distributed-benchmarks)
