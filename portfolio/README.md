# Portfolio: dependency scans and the PRs they produced

Refreshed automatically by [`.github/workflows/portfolio.yml`](../.github/workflows/portfolio.yml):
every run installs the latest published `deps-watch`, scans the next batch of projects at
their current default branch, and rewrites this file. No development session is involved.

Projects: **241** · dependencies: **28,833** ·
packages with advisories: **3844** · critical/high advisories:
**720/5692**.

Last refresh: 2026-12-12T12:27Z · deps-watch: 1.117.0 ·
per-project `scannedAt` is in [`summaries.json`](summaries.json). Every pull request opened from these
scans is tracked on the [submissions status page](SUBMISSIONS.md), refreshed a few times a day.

<p align="center">
  <img src="../assets/portfolio-overview.png" alt="Portfolio at a glance: packages, vulnerable packages and advisory counts" width="860">
</p>

<p align="center">
  <img src="../assets/portfolio-top-projects.png" alt="Top projects by advisories in their dependencies" width="860">
</p>

<p align="center">
  <img src="../assets/portfolio-ecosystems.png" alt="Advisories by ecosystem" width="860">
</p>

## Pull requests opened from these scans

| Project | Finding | Pull request | Status |
|---|---|---|---|
| antares-sql/antares | mysql2 ~3.9.7 -> ~3.22.0 (GHSA-3f6p-5ww8-9rcr, auth plugin downgrade leaks credentials) and vue-i18n ~9.13.1 -> ~9.14.3 (GHSA-p2ph-7g93-hw3m, prototype pollution) | [#1084](https://github.com/antares-sql/antares/pull/1084) | open |
| phcode-dev/phoenix | critical cross-spawn@7.0.6 (GHSA-ghv9-86vm-4v8m, Windows command injection via batch files) — floor raised to ^7.1.0 | [#3321](https://github.com/phcode-dev/phoenix/pull/3321) | open |
| open-webui/open-webui | two critical advisories on the auth path: PyJWT 2.13.0 (GHSA-ffc3-869f-jxw9) and authlib 1.7.2 (GHSA-6v38-4h7w-rj9h); chromadb has no patched release. PR closed by the project bot: contributions need a maintainer invitation, base branch dev, a linked issue and CLA text | [#36168](https://github.com/open-webui/open-webui/pull/36168) | closed by project policy |
| apache/pouchdb | body-parser 1.20.3 -> 1.20.9: DoS via trailing bytes after a compressed body (GHSA-27r3-jxmh-p828) | [#9306](https://github.com/apache/pouchdb/pull/9306) | open |
| colbymchenry/codegraph | no dependency automation: 39 of 53 direct deps outdated, one critical advisory (astro 6.3.7), no .github/dependabot.yml | [#3759](https://github.com/colbymchenry/codegraph/pull/3759) | open |
| 3441293738/creatorhub | Pillow >=12.3.0 -> >=13.0.0: five critical advisories (heap overflows in TIFF/JPEG/FlashPix, stale buffers, Ghostscript argument injection) | [#65](https://github.com/3441293738/creatorhub/pull/65) | open |
| acacode/swagger-typescript-api | axios 1.18.1 -> 1.20.0: HTTP/2 DNS and proxy bypass (GHSA-3pq3-5fj3-cg6v), session init DoS (GHSA-542g-h47m-68v8), fromDataURI ReDoS (GHSA-c29m-xwm3-cm6r) | [#1859](https://github.com/acacode/swagger-typescript-api/pull/1859) | open |
| chojs23/concord | rustls 0.23.44 -> 0.23.49: clears TLS 1.3 encryption-level boundary (GHSA-2mjx-qc3c-rqvc), session Debug secret leak (GHSA-c8m5-c952-6cm4) and brotli decompression DoS (GHSA-h2v8-394m-p7vv) | [#453](https://github.com/chojs23/concord/pull/453) | open |
| brookhong/Surfingkeys | dompurify ^3.4.13 -> ^3.5.0: SAFE_FOR_TEMPLATES bypass via nested form (GHSA-hrxw-jjj6-2g2j) | [#2489](https://github.com/brookhong/Surfingkeys/pull/2489) | open |
| flowsint/flowsint | maplibre-gl ^5.1.1 -> ^5.24.1: critical DOM.sanitize() bypass (GHSA-jrc7-96c5-q579); yarn.lock refreshed | [#260](https://github.com/flowsint/flowsint/pull/260) | open |
| getmaxun/maxun | sequelize ^6.37.3 -> ^6.37.4 (critical Oracle SQLi, GHSA-v8fg-2rw7-q452) and MCP SDK ^1.12.1 -> ^1.26.0 (client data leak, memory exhaustion, OAuth credential leak) | [#1340](https://github.com/getmaxun/maxun/pull/1340) | open |

## Scanned projects

| Project | Ecosystem | Dependencies | Outdated | Packages with advisories | critical | high | PR |
|---|---|---:|---:|---:|---:|---:|---|
| [Shubhamsaboo/awesome-llm-apps](https://github.com/Shubhamsaboo/awesome-llm-apps) | pypi | 478 | 405 | 198 | 48 | 511 | — |
| [oven-sh/bun](https://github.com/oven-sh/bun) | cargo | 793 | 527 | 252 | 69 | 388 | — |
| [npm/cli](https://github.com/npm/cli) | npm | 459 | 164 | 192 | 57 | 269 | — |
| [ag-ui-protocol/ag-ui](https://github.com/ag-ui-protocol/ag-ui) | npm | 555 | 404 | 133 | 48 | 226 | — |
| [vercel/next.js](https://github.com/vercel/next.js) | npm | 1097 | 865 | 133 | 57 | 166 | — |
| [astral-sh/uv](https://github.com/astral-sh/uv) | cargo | 514 | 369 | 57 | 15 | 126 | — |
| [antares-sql/antares](https://github.com/antares-sql/antares) | npm | 93 | 45 | 58 | 9 | 129 | [#1084](https://github.com/antares-sql/antares/pull/1084) |
| [jiangrui1994/CloudSaver](https://github.com/jiangrui1994/CloudSaver) | npm | 53 | 20 | 62 | 6 | 131 | — |
| [phcode-dev/phoenix](https://github.com/phcode-dev/phoenix) | npm | 95 | 40 | 63 | 8 | 110 | [#3321](https://github.com/phcode-dev/phoenix/pull/3321) |
| [AstrBotDevs/AstrBot](https://github.com/AstrBotDevs/AstrBot) | pypi | 126 | 81 | 18 | 7 | 101 | — |
| [AUTOMATIC1111/stable-diffusion-webui](https://github.com/AUTOMATIC1111/stable-diffusion-webui) | pypi | 39 | 32 | 11 | 13 | 93 | — |
| [EKKOLearnAI/ekko-studio](https://github.com/EKKOLearnAI/ekko-studio) | npm | 98 | 17 | 34 | 4 | 102 | — |
| [ruvnet/RuView](https://github.com/ruvnet/RuView) | cargo | 268 | 164 | 80 | 14 | 91 | — |
| [abhigyanpatwari/GitNexus](https://github.com/abhigyanpatwari/GitNexus) | npm | 154 | 49 | 32 | 8 | 97 | — |
| [shadcn-ui/ui](https://github.com/shadcn-ui/ui) | npm | 226 | 183 | 40 | 10 | 90 | — |
| [nexu-io/open-design](https://github.com/nexu-io/open-design) | npm | 95 | 74 | 14 | 12 | 87 | — |
| [react/react](https://github.com/react/react) | npm | 364 | 279 | 73 | 16 | 79 | — |
| [supabase/supabase](https://github.com/supabase/supabase) | npm | 518 | 414 | 29 | 11 | 83 | — |
| [ggml-org/llama.cpp](https://github.com/ggml-org/llama.cpp) | cpp | 151 | 104 | 21 | 11 | 79 | — |
| [ollama/ollama](https://github.com/ollama/ollama) | go | 138 | 85 | 39 | 11 | 69 | — |
| [automeris-io/WebPlotDigitizer](https://github.com/automeris-io/WebPlotDigitizer) | npm | 25 | 3 | 23 | 2 | 78 | — |
| [wandb/wandb](https://github.com/wandb/wandb) | pypi | 733 | 384 | 52 | 15 | 63 | — |
| [nodejs/node](https://github.com/nodejs/node) | npm | 226 | 127 | 51 | 5 | 69 | — |
| [TangSY/echarts-map-demo](https://github.com/TangSY/echarts-map-demo) | npm | 12 | 3 | 44 | 4 | 70 | — |
| [open-webui/open-webui](https://github.com/open-webui/open-webui) | npm | 272 | 191 | 41 | 9 | 61 | [#36168](https://github.com/open-webui/open-webui/pull/36168) (policy) |
| [langchain-ai/langchain](https://github.com/langchain-ai/langchain) | pypi | 43 | 41 | 7 | 10 | 55 | — |
| [deepseek-ai/deepseek-harness](https://github.com/deepseek-ai/deepseek-harness) | npm | 222 | 135 | 30 | 3 | 58 | — |
| [pipipi-pikachu/PPTist](https://github.com/pipipi-pikachu/PPTist) | npm | 57 | 21 | 28 | 3 | 56 | — |
| [airyland/vux](https://github.com/airyland/vux) | npm | 207 | 56 | 34 | 4 | 54 | — |
| [langflow-ai/langflow](https://github.com/langflow-ai/langflow) | pypi | 352 | 255 | 33 | 11 | 46 | — |
| [Comfy-Org/ComfyUI](https://github.com/Comfy-Org/ComfyUI) | pypi | 20 | 17 | 6 | 5 | 50 | — |
| [debpalash/VoiceStudio](https://github.com/debpalash/VoiceStudio) | pypi | 230 | 154 | 18 | 6 | 47 | — |
| [apache/pouchdb](https://github.com/apache/pouchdb) | npm | 59 | 10 | 42 | 6 | 45 | [#9306](https://github.com/apache/pouchdb/pull/9306) |
| [firecrawl/firecrawl](https://github.com/firecrawl/firecrawl) | npm | 240 | 127 | 17 | 5 | 43 | — |
| [infiniflow/ragflow](https://github.com/infiniflow/ragflow) | pypi | 542 | 354 | 44 | 3 | 45 | — |
| [openclaw/openclaw](https://github.com/openclaw/openclaw) | npm | 341 | 171 | 23 | 2 | 46 | — |
| [ArcReel/ArcReel](https://github.com/ArcReel/ArcReel) | pypi | 111 | 45 | 4 | 6 | 42 | — |
| [ginlix-ai/LangAlpha](https://github.com/ginlix-ai/LangAlpha) | pypi | 174 | 105 | 27 | 5 | 42 | — |
| [primefaces/primevue](https://github.com/primefaces/primevue) | npm | 45 | 6 | 32 | 4 | 43 | — |
| [ccch1mneyyy/dsh-Go](https://github.com/ccch1mneyyy/dsh-Go) | pub | 91 | 49 | 21 | 1 | 44 | — |
| [anthropics/skills](https://github.com/anthropics/skills) | pypi | 6 | 6 | 2 | 5 | 38 | — |
| [microsoft/markitdown](https://github.com/microsoft/markitdown) | pypi | 9 | 8 | 2 | 5 | 37 | — |
| [maybe-finance/maybe](https://github.com/maybe-finance/maybe) | rubygems | 14 | 13 | 35 | 6 | 35 | — |
| [pipecat-ai/pipecat](https://github.com/pipecat-ai/pipecat) | pypi | 24 | 18 | 3 | 5 | 36 | — |
| [microsoft/vscode](https://github.com/microsoft/vscode) | npm | 450 | 317 | 40 | 3 | 36 | — |
| [Simon-He95/markstream-vue](https://github.com/Simon-He95/markstream-vue) | npm | 134 | 36 | 22 | 6 | 33 | — |
| [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) | npm | 56 | 28 | 22 | 1 | 37 | [#3759](https://github.com/colbymchenry/codegraph/pull/3759) |
| [immich-app/immich](https://github.com/immich-app/immich) | npm | 350 | 254 | 26 | 3 | 35 | — |
| [3441293738/creatorhub](https://github.com/3441293738/creatorhub) | pypi | 35 | 27 | 3 | 5 | 32 | [#65](https://github.com/3441293738/creatorhub/pull/65) |
| [paperclipai/paperclip](https://github.com/paperclipai/paperclip) | npm | 201 | 158 | 25 | 2 | 33 | — |
| [pulsejet/memories](https://github.com/pulsejet/memories) | npm | 125 | 35 | 15 | 6 | 28 | — |
| [CopilotKit/OpenBot](https://github.com/CopilotKit/OpenBot) | npm | 610 | 260 | 39 | 5 | 28 | — |
| [FxEmbed/FxEmbed](https://github.com/FxEmbed/FxEmbed) | npm | 34 | 4 | 16 | 1 | 32 | — |
| [vueComponent/ant-design-vue](https://github.com/vueComponent/ant-design-vue) | npm | 203 | 21 | 19 | 2 | 31 | — |
| [vybenetwork/solana-swap-api](https://github.com/vybenetwork/solana-swap-api) | npm | 10 | 6 | 13 | 1 | 30 | — |
| [CodebuffAI/freebuff](https://github.com/CodebuffAI/freebuff) | npm | 80 | 39 | 6 | 1 | 28 | — |
| [blueimp/jQuery-File-Upload](https://github.com/blueimp/jQuery-File-Upload) | composer | 9 | 9 | 22 | 3 | 25 | — |
| [jekyll/jekyll](https://github.com/jekyll/jekyll) | rubygems | 16 | 15 | 4 | 4 | 24 | — |
| [BytePioneer-AI/codex-host](https://github.com/BytePioneer-AI/codex-host) | npm | 173 | 78 | 39 | 2 | 26 | — |
| [tiny-craft/tiny-rdm](https://github.com/tiny-craft/tiny-rdm) | npm | 88 | 41 | 21 | 1 | 26 | — |
| [google-gemini/gemini-cli](https://github.com/google-gemini/gemini-cli) | npm | 181 | 143 | 32 | 4 | 22 | — |
| [spring-projects/spring-boot](https://github.com/spring-projects/spring-boot) | maven | 60 | 20 | 16 | 5 | 21 | — |
| [electerm/electerm](https://github.com/electerm/electerm) | npm | 79 | 11 | 5 | 1 | 25 | — |
| [parse-community/parse-server](https://github.com/parse-community/parse-server) | npm | 84 | 22 | 8 | 1 | 25 | — |
| [bannedbook/fanqiang](https://github.com/bannedbook/fanqiang) | maven | 137 | 98 | 19 | 10 | 15 | — |
| [microsoft/TypeScript](https://github.com/microsoft/TypeScript) | go | 73 | 38 | 3 | 1 | 24 | — |
| [n8n-io/n8n](https://github.com/n8n-io/n8n) | npm | 370 | 285 | 14 | 1 | 24 | — |
| [pbakaus/impeccable](https://github.com/pbakaus/impeccable) | cargo | 81 | 70 | 13 | 6 | 19 | — |
| [Chalarangelo/30-seconds-of-code](https://github.com/Chalarangelo/30-seconds-of-code) | npm | 24 | 15 | 21 | 4 | 20 | — |
| [OpenCSGs/csghub](https://github.com/OpenCSGs/csghub) | npm | 126 | 79 | 19 | 8 | 16 | — |
| [react/react-native](https://github.com/react/react-native) | cpp | 210 | 169 | 20 | 1 | 22 | — |
| [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | npm | 116 | 92 | 6 | 5 | 17 | — |
| [nextlevelbuilder/ui-ux-pro-max-skill](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill) | pypi | 22 | 19 | 10 | 3 | 19 | — |
| [cartography-cncf/cartography](https://github.com/cartography-cncf/cartography) | pypi | 72 | 63 | 10 | 2 | 20 | — |
| [ikuaitu/vue-fabric-editor](https://github.com/ikuaitu/vue-fabric-editor) | npm | 59 | 20 | 8 | 2 | 20 | — |
| [n8n-io/nod](https://github.com/n8n-io/nod) | npm | 114 | 34 | 1 | 0 | 22 | — |
| [trailhq/Trail-Code](https://github.com/trailhq/Trail-Code) | npm | 26 | 9 | 1 | 0 | 22 | — |
| [rails/rails](https://github.com/rails/rails) | rubygems | 55 | 45 | 23 | 2 | 19 | — |
| [Javis603/token-monitor](https://github.com/Javis603/token-monitor) | npm | 26 | 6 | 3 | 0 | 21 | — |
| [jsdoc/jsdoc](https://github.com/jsdoc/jsdoc) | npm | 66 | 1 | 3 | 0 | 21 | — |
| [anomalyco/opencode](https://github.com/anomalyco/opencode) | npm | 280 | 172 | 10 | 0 | 20 | — |
| [trekhleb/javascript-algorithms](https://github.com/trekhleb/javascript-algorithms) | npm | 11 | 5 | 12 | 1 | 19 | — |
| [elastic/elasticsearch](https://github.com/elastic/elasticsearch) | maven | 221 | 170 | 19 | 2 | 17 | — |
| [farion1231/cc-switch](https://github.com/farion1231/cc-switch) | cargo | 133 | 110 | 44 | 3 | 16 | — |
| [symfony/symfony](https://github.com/symfony/symfony) | composer | 149 | 141 | 22 | 0 | 18 | — |
| [epicmaxco/vuestic-ui](https://github.com/epicmaxco/vuestic-ui) | npm | 128 | 30 | 12 | 1 | 17 | — |
| [affaan-m/ECC](https://github.com/affaan-m/ECC) | npm | 44 | 30 | 22 | 3 | 14 | — |
| [fatedier/frp](https://github.com/fatedier/frp) | go | 90 | 48 | 16 | 2 | 15 | — |
| [laravel/framework](https://github.com/laravel/framework) | composer | 96 | 93 | 14 | 0 | 17 | — |
| [AppFlowy-IO/AppFlowy](https://github.com/AppFlowy-IO/AppFlowy) | pub | 225 | 183 | 61 | 1 | 14 | — |
| [dotnet/aspnetcore](https://github.com/dotnet/aspnetcore) | nuget | 281 | 239 | 19 | 0 | 15 | — |
| [thedotmack/claude-mem](https://github.com/thedotmack/claude-mem) | npm | 154 | 104 | 14 | 2 | 13 | — |
| [vuejs/vue](https://github.com/vuejs/vue) | npm | 69 | 10 | 12 | 3 | 12 | — |
| [bagisto/bagisto](https://github.com/bagisto/bagisto) | composer | 70 | 40 | 3 | 0 | 14 | — |
| [babel/babel](https://github.com/babel/babel) | npm | 120 | 14 | 14 | 3 | 11 | — |
| [ExplosiveCoderflome/AI-Novel-Writing-Assistant](https://github.com/ExplosiveCoderflome/AI-Novel-Writing-Assistant) | npm | 97 | 37 | 2 | 0 | 14 | — |
| [wechatsync/Wechatsync](https://github.com/wechatsync/Wechatsync) | npm | 69 | 32 | 10 | 4 | 10 | — |
| [xingpingcn/enhanced-FaaS-in-China](https://github.com/xingpingcn/enhanced-FaaS-in-China) | pypi | 2 | 2 | 1 | 0 | 14 | — |
| [HuLaSpark/HuLa](https://github.com/HuLaSpark/HuLa) | npm | 191 | 108 | 71 | 1 | 12 | — |
| [rust-lang/rust](https://github.com/rust-lang/rust) | cargo | 323 | 178 | 47 | 2 | 10 | — |
| [supercorp-ai/supergateway](https://github.com/supercorp-ai/supergateway) | npm | 43 | 12 | 5 | 0 | 12 | — |
| [langgenius/dify](https://github.com/langgenius/dify) | pypi | 112 | 80 | 6 | 2 | 9 | — |
| [rustdesk/rustdesk](https://github.com/rustdesk/rustdesk) | cargo | 107 | 82 | 64 | 0 | 11 | — |
| [hotwired/turbo](https://github.com/hotwired/turbo) | npm | 13 | 0 | 4 | 0 | 11 | — |
| [youlaitech/vue3-element-admin](https://github.com/youlaitech/vue3-element-admin) | npm | 74 | 18 | 3 | 0 | 11 | — |
| [iluwatar/java-design-patterns](https://github.com/iluwatar/java-design-patterns) | maven | 43 | 36 | 7 | 2 | 8 | — |
| [LMCache/LMCache](https://github.com/LMCache/LMCache) | pypi | 99 | 71 | 14 | 1 | 9 | — |
| [varletjs/varlet](https://github.com/varletjs/varlet) | npm | 52 | 24 | 8 | 0 | 10 | — |
| [BigPizzaV3/CodexPlusPlus](https://github.com/BigPizzaV3/CodexPlusPlus) | cargo | 78 | 47 | 34 | 1 | 9 | — |
| [JetBrains/kotlin](https://github.com/JetBrains/kotlin) | maven | 286 | 167 | 13 | 1 | 8 | — |
| [openai/codex](https://github.com/openai/codex) | cargo | 270 | 194 | 33 | 0 | 8 | — |
| [GUI-for-Cores/GUI.for.SingBox](https://github.com/GUI-for-Cores/GUI.for.SingBox) | npm | 83 | 18 | 5 | 1 | 7 | — |
| [kanriapp/kanri](https://github.com/kanriapp/kanri) | npm | 65 | 40 | 26 | 0 | 8 | — |
| [denoland/deno](https://github.com/denoland/deno) | cargo | 411 | 178 | 20 | 3 | 4 | — |
| [NousResearch/hermes-agent](https://github.com/NousResearch/hermes-agent) | pypi | 252 | 158 | 10 | 1 | 6 | — |
| [yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp) | pypi | 5 | 4 | 2 | 0 | 7 | — |
| [acacode/swagger-typescript-api](https://github.com/acacode/swagger-typescript-api) | npm | 29 | 11 | 2 | 0 | 7 | [#1859](https://github.com/acacode/swagger-typescript-api/pull/1859) |
| [anomalyco/models.dev](https://github.com/anomalyco/models.dev) | npm | 8 | 5 | 2 | 0 | 6 | — |
| [google/clusterfuzz](https://github.com/google/clusterfuzz) | pypi | 1 | 1 | 7 | 0 | 6 | — |
| [gptme/gptme](https://github.com/gptme/gptme) | pypi | 151 | 68 | 27 | 1 | 5 | — |
| [letta-ai/letta-code](https://github.com/letta-ai/letta-code) | npm | 43 | 19 | 5 | 1 | 5 | — |
| [schemathesis/schemathesis](https://github.com/schemathesis/schemathesis) | pypi | 14 | 13 | 5 | 4 | 2 | — |
| [TeamPiped/Piped](https://github.com/TeamPiped/Piped) | npm | 37 | 11 | 4 | 0 | 6 | — |
| [thinkgem/jeesite](https://github.com/thinkgem/jeesite) | npm | 97 | 23 | 2 | 0 | 6 | — |
| [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | cargo | 184 | 101 | 11 | 0 | 5 | — |
| [coreui/coreui-free-vue-admin-template](https://github.com/coreui/coreui-free-vue-admin-template) | npm | 22 | 6 | 4 | 1 | 4 | — |
| [docmirror/dev-sidecar](https://github.com/docmirror/dev-sidecar) | npm | 38 | 2 | 2 | 0 | 5 | — |
| [frappe/helpdesk](https://github.com/frappe/helpdesk) | npm | 41 | 25 | 5 | 0 | 5 | — |
| [autobrr/qui](https://github.com/autobrr/qui) | go | 223 | 69 | 9 | 1 | 4 | — |
| [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev) | npm | 149 | 40 | 18 | 0 | 4 | — |
| [JuliusBrussee/caveman](https://github.com/JuliusBrussee/caveman) | go | 56 | 40 | 2 | 1 | 3 | — |
| [fmhy/edit](https://github.com/fmhy/edit) | npm | 54 | 9 | 3 | 0 | 4 | — |
| [mainsail-crew/mainsail](https://github.com/mainsail-crew/mainsail) | npm | 88 | 29 | 9 | 0 | 4 | — |
| [concord-net/FlClash](https://github.com/concord-net/FlClash) | pub | 187 | 71 | 15 | 0 | 3 | — |
| [discourse/discourse](https://github.com/discourse/discourse) | rubygems | 215 | 69 | 6 | 0 | 3 | — |
| [kubernetes/kubernetes](https://github.com/kubernetes/kubernetes) | go | 422 | 144 | 8 | 0 | 3 | — |
| [Significant-Gravitas/AutoGPT](https://github.com/Significant-Gravitas/AutoGPT) | pypi | 253 | 146 | 5 | 0 | 3 | — |
| [TauricResearch/TradingAgents](https://github.com/TauricResearch/TradingAgents) | npm | 29 | 9 | 1 | 1 | 2 | — |
| [wenzhixin/bootstrap-table](https://github.com/wenzhixin/bootstrap-table) | npm | 52 | 8 | 3 | 1 | 2 | — |
| [AnalyseDeCircuit/oxideterm](https://github.com/AnalyseDeCircuit/oxideterm) | cargo | 328 | 205 | 28 | 1 | 2 | — |
| [huginn/huginn](https://github.com/huginn/huginn) | rubygems | 31 | 5 | 1 | 0 | 2 | — |
| [NationalSecurityAgency/ghidra](https://github.com/NationalSecurityAgency/ghidra) | maven | 91 | 46 | 1 | 0 | 2 | — |
| [termux/termux-app](https://github.com/termux/termux-app) | maven | 17 | 12 | 2 | 0 | 2 | — |
| [zed-industries/zed](https://github.com/zed-industries/zed) | cargo | 276 | 177 | 29 | 0 | 2 | — |
| [ArchiveBox/ArchiveBox](https://github.com/ArchiveBox/ArchiveBox) | pypi | 48 | 34 | 5 | 1 | 1 | — |
| [gkjohnson/three-mesh-bvh](https://github.com/gkjohnson/three-mesh-bvh) | npm | 28 | 0 | 5 | 0 | 2 | — |
| [NVIDIA/Megatron-LM](https://github.com/NVIDIA/Megatron-LM) | pypi | 17 | 15 | 4 | 1 | 1 | — |
| [openai/codex-security](https://github.com/openai/codex-security) | npm | 65 | 19 | 2 | 0 | 2 | — |
| [earendil-works/pi](https://github.com/earendil-works/pi) | npm | 102 | 57 | 3 | 0 | 1 | — |
| [flutter/flutter](https://github.com/flutter/flutter) | pub | 191 | 50 | 2 | 0 | 1 | — |
| [microsoft/playwright](https://github.com/microsoft/playwright) | npm | 134 | 73 | 1 | 0 | 1 | — |
| [PowerShell/PowerShell](https://github.com/PowerShell/PowerShell) | nuget | 66 | 40 | 2 | 0 | 1 | — |
| [qier222/YesPlayMusic](https://github.com/qier222/YesPlayMusic) | pub | 26 | 14 | 2 | 0 | 1 | — |
| [stablyai/orca](https://github.com/stablyai/orca) | npm | 234 | 131 | 3 | 0 | 1 | — |
| [syncthing/syncthing](https://github.com/syncthing/syncthing) | go | 108 | 45 | 2 | 0 | 1 | — |
| [4xmen/anubias](https://github.com/4xmen/anubias) | npm | 48 | 28 | 26 | 0 | 1 | — |
| [bilalgursen/liquid-glass](https://github.com/bilalgursen/liquid-glass) | npm | 18 | 8 | 1 | 0 | 1 | — |
| [buefy/buefy](https://github.com/buefy/buefy) | npm | 58 | 4 | 1 | 0 | 1 | — |
| [experientiallabs/experiential](https://github.com/experientiallabs/experiential) | pypi | 74 | 41 | 2 | 0 | 1 | — |
| [firecrawl/firecrawl-mcp-server](https://github.com/firecrawl/firecrawl-mcp-server) | npm | 14 | 5 | 1 | 0 | 1 | — |
| [foliojs/pdfkit](https://github.com/foliojs/pdfkit) | npm | 43 | 6 | 2 | 0 | 1 | — |
| [FreeTubeApp/FreeTube](https://github.com/FreeTubeApp/FreeTube) | npm | 61 | 3 | 1 | 0 | 1 | — |
| [marko-js/marko](https://github.com/marko-js/marko) | npm | 60 | 4 | 4 | 0 | 1 | — |
| [MoeKoeMusic/MoeKoeMusic](https://github.com/MoeKoeMusic/MoeKoeMusic) | npm | 35 | 9 | 1 | 0 | 1 | — |
| [onlook-dev/onlook](https://github.com/onlook-dev/onlook) | npm | 62 | 3 | 1 | 0 | 1 | — |
| [timqian/chinese-independent-blogs](https://github.com/timqian/chinese-independent-blogs) | npm | 2 | 1 | 1 | 0 | 1 | — |
| [TNTcraftHIM/Piik](https://github.com/TNTcraftHIM/Piik) | npm | 148 | 68 | 4 | 0 | 1 | — |
| [anomalyco/rune](https://github.com/anomalyco/rune) | cargo | 137 | 59 | 9 | 0 | 1 | — |
| [coder/xum](https://github.com/coder/xum) | npm | 227 | 87 | 4 | 0 | 1 | — |
| [2dust/v2rayN](https://github.com/2dust/v2rayN) | nuget | 26 | 5 | 0 | 0 | 0 | — |
| [2dust/v2rayNG](https://github.com/2dust/v2rayNG) | maven | 34 | 7 | 0 | 0 | 0 | — |
| [browser-use/browser-use](https://github.com/browser-use/browser-use) | pypi | 10 | 5 | 0 | 0 | 0 | — |
| [composer/composer](https://github.com/composer/composer) | composer | 27 | 12 | 0 | 0 | 0 | — |
| [coollabsio/coolify](https://github.com/coollabsio/coolify) | composer | 83 | 31 | 1 | 0 | 0 | — |
| [fastlane/fastlane](https://github.com/fastlane/fastlane) | rubygems | 23 | 17 | 0 | 0 | 0 | — |
| [filamentphp/filament](https://github.com/filamentphp/filament) | composer | 151 | 71 | 0 | 0 | 0 | — |
| [files-community/Files](https://github.com/files-community/Files) | nuget | 47 | 21 | 0 | 0 | 0 | — |
| [garrytan/gstack](https://github.com/garrytan/gstack) | npm | 22 | 9 | 0 | 0 | 0 | — |
| [gin-gonic/gin](https://github.com/gin-gonic/gin) | go | 32 | 24 | 2 | 0 | 0 | — |
| [github/spec-kit](https://github.com/github/spec-kit) | pypi | 9 | 8 | 0 | 0 | 0 | — |
| [gkd-kit/gkd](https://github.com/gkd-kit/gkd) | maven | 87 | 42 | 0 | 0 | 0 | — |
| [gohugoio/hugo](https://github.com/gohugoio/hugo) | go | 187 | 97 | 2 | 0 | 0 | — |
| [golang/go](https://github.com/golang/go) | go | 24 | 15 | 6 | 0 | 0 | — |
| [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) | pypi | 35 | 34 | 1 | 0 | 0 | — |
| [harry0703/MoneyPrinterTurbo](https://github.com/harry0703/MoneyPrinterTurbo) | pypi | 34 | 25 | 4 | 0 | 0 | — |
| [hiddify/hiddify-app](https://github.com/hiddify/hiddify-app) | pub | 88 | 60 | 0 | 0 | 0 | — |
| [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | nuget | 78 | 46 | 0 | 0 | 0 | — |
| [junegunn/fzf](https://github.com/junegunn/fzf) | go | 15 | 10 | 2 | 0 | 0 | — |
| [krahets/hello-algo](https://github.com/krahets/hello-algo) | pypi | 7 | 7 | 1 | 0 | 0 | — |
| [localsend/localsend](https://github.com/localsend/localsend) | pub | 122 | 84 | 14 | 0 | 0 | — |
| [lysine-dev/okhttp](https://github.com/lysine-dev/okhttp) | maven | 91 | 33 | 1 | 0 | 0 | — |
| [macrozheng/mall](https://github.com/macrozheng/mall) | maven | 1 | 1 | 0 | 0 | 0 | — |
| [mastodon/mastodon](https://github.com/mastodon/mastodon) | rubygems | 261 | 55 | 0 | 0 | 0 | — |
| [morluto/rea](https://github.com/morluto/rea) | npm | 89 | 15 | 2 | 0 | 0 | — |
| [mrdoob/three.js](https://github.com/mrdoob/three.js) | npm | 16 | 5 | 0 | 0 | 0 | — |
| [nextcloud/server](https://github.com/nextcloud/server) | composer | 78 | 22 | 4 | 0 | 0 | — |
| [Panniantong/Agent-Reach](https://github.com/Panniantong/Agent-Reach) | pypi | 4 | 4 | 1 | 0 | 0 | — |
| [Predidit/Kazumi](https://github.com/Predidit/Kazumi) | pub | 60 | 43 | 0 | 0 | 0 | — |
| [ShareX/ShareX](https://github.com/ShareX/ShareX) | nuget | 18 | 8 | 0 | 0 | 0 | — |
| [Snailclimb/JavaGuide](https://github.com/Snailclimb/JavaGuide) | npm | 14 | 7 | 0 | 0 | 0 | — |
| [team-spotube/spotube](https://github.com/team-spotube/spotube) | maven | 109 | 28 | 3 | 0 | 0 | — |
| [topjohnwu/Magisk](https://github.com/topjohnwu/Magisk) | maven | 88 | 43 | 5 | 0 | 0 | — |
| [twbs/bootstrap](https://github.com/twbs/bootstrap) | npm | 66 | 21 | 4 | 0 | 0 | — |
| [ultraworkers/claw-code](https://github.com/ultraworkers/claw-code) | cargo | 36 | 30 | 17 | 0 | 0 | — |
| [BlockRunAI/ClawRouter](https://github.com/BlockRunAI/ClawRouter) | npm | 49 | 19 | 1 | 0 | 0 | — |
| [dankogai/js-base64](https://github.com/dankogai/js-base64) | npm | 7 | 0 | 0 | 0 | 0 | — |
| [dofastted/vm2api](https://github.com/dofastted/vm2api) | npm | 139 | 34 | 6 | 0 | 0 | — |
| [google/tunix](https://github.com/google/tunix) | pypi | 6 | 6 | 1 | 0 | 0 | — |
| [graphieros/vue-data-ui](https://github.com/graphieros/vue-data-ui) | npm | 28 | 1 | 0 | 0 | 0 | — |
| [haraka/Haraka](https://github.com/haraka/Haraka) | npm | 21 | 1 | 1 | 0 | 0 | — |
| [homer-dashboard/homer](https://github.com/homer-dashboard/homer) | npm | 18 | 3 | 0 | 0 | 0 | — |
| [hound-search/hound](https://github.com/hound-search/hound) | npm | 307 | 71 | 1 | 0 | 0 | — |
| [jax-ml/jax](https://github.com/jax-ml/jax) | pypi | 112 | 43 | 2 | 0 | 0 | — |
| [jo-duchan/tapflow](https://github.com/jo-duchan/tapflow) | npm | 108 | 32 | 0 | 0 | 0 | — |
| [leeoniya/uPlot](https://github.com/leeoniya/uPlot) | npm | 12 | 0 | 0 | 0 | 0 | — |
| [melonjs/melonJS](https://github.com/melonjs/melonJS) | npm | 49 | 20 | 2 | 0 | 0 | — |
| [MrLesk/Backlog.md](https://github.com/MrLesk/Backlog.md) | npm | 36 | 0 | 0 | 0 | 0 | — |
| [Niek/chatgpt-web](https://github.com/Niek/chatgpt-web) | npm | 44 | 1 | 1 | 0 | 0 | — |
| [PrimeIntellect-ai/prime-rl](https://github.com/PrimeIntellect-ai/prime-rl) | pypi | 34 | 29 | 2 | 0 | 0 | — |
| [python-pillow/Pillow](https://github.com/python-pillow/Pillow) | pypi | 4 | 3 | 0 | 0 | 0 | — |
| [rorygallagher2024/glasshouse](https://github.com/rorygallagher2024/glasshouse) | npm | 2 | 0 | 0 | 0 | 0 | — |
| [sandeco/reversa](https://github.com/sandeco/reversa) | npm | 4 | 4 | 0 | 0 | 0 | — |
| [simonw/llm](https://github.com/simonw/llm) | pypi | 8 | 7 | 1 | 0 | 0 | — |
| [sindresorhus/eslint-plugin-unicorn](https://github.com/sindresorhus/eslint-plugin-unicorn) | npm | 60 | 11 | 1 | 0 | 0 | — |
| [superdesigndev/treg](https://github.com/superdesigndev/treg) | pypi | 30 | 15 | 2 | 0 | 0 | — |
| [VPN-Subcription-Links/ClashX-V2Ray-TopFreeProxy](https://github.com/VPN-Subcription-Links/ClashX-V2Ray-TopFreeProxy) | pypi | 2 | 1 | 0 | 0 | 0 | — |
| [vuejs/docs](https://github.com/vuejs/docs) | npm | 14 | 3 | 0 | 0 | 0 | — |
| [yangzongzhuan/RuoYi-Vue3](https://github.com/yangzongzhuan/RuoYi-Vue3) | npm | 25 | 8 | 0 | 0 | 0 | — |
| [anomalyco/opencode-rune](https://github.com/anomalyco/opencode-rune) | cargo | 77 | 44 | 14 | 0 | 0 | — |
| [authelia/authelia](https://github.com/authelia/authelia) | go | 211 | 45 | 1 | 0 | 0 | — |
| [bjarneo/cliamp](https://github.com/bjarneo/cliamp) | go | 101 | 53 | 2 | 0 | 0 | — |
| [cargo-bins/cargo-binstall](https://github.com/cargo-bins/cargo-binstall) | cargo | 84 | 6 | 5 | 0 | 0 | — |
| [chenhg5/cc-connect](https://github.com/chenhg5/cc-connect) | go | 118 | 74 | 4 | 0 | 0 | — |
| [ClickHouse/clickhouse-go](https://github.com/ClickHouse/clickhouse-go) | go | 59 | 26 | 1 | 0 | 0 | — |
| [cloud-hypervisor/cloud-hypervisor](https://github.com/cloud-hypervisor/cloud-hypervisor) | cargo | 72 | 7 | 3 | 0 | 0 | — |
| [cowrie/cowrie](https://github.com/cowrie/cowrie) | pypi | 31 | 7 | 0 | 0 | 0 | — |
| [crmne/spotifast](https://github.com/crmne/spotifast) | cargo | 77 | 42 | 14 | 0 | 0 | — |
| [chojs23/concord](https://github.com/chojs23/concord) | — | 0 | 0 | 0 | 0 | 0 | [#453](https://github.com/chojs23/concord/pull/453) |
| [brookhong/Surfingkeys](https://github.com/brookhong/Surfingkeys) | — | 0 | 0 | 0 | 0 | 0 | [#2489](https://github.com/brookhong/Surfingkeys/pull/2489) |
| [flowsint/flowsint](https://github.com/flowsint/flowsint) | — | 0 | 0 | 0 | 0 | 0 | [#260](https://github.com/flowsint/flowsint/pull/260) |
| [getmaxun/maxun](https://github.com/getmaxun/maxun) | — | 0 | 0 | 0 | 0 | 0 | [#1340](https://github.com/getmaxun/maxun/pull/1340) |

Advisory counts are per project and include transitive dependencies. The report distinguishes
production from development dependencies, but the portfolio counts both, so a high number is not
by itself a reason to open a pull request: we only send PRs where the finding is a runtime
dependency and the advisory has a `first_patched_version`.
