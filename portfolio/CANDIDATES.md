# Outreach candidates

Persistent working table for the dependency-advisory PR campaign: repositories from the
portfolio scan that still have a small advisory footprint and no PR/issue from us yet.

- source: `portfolio/summaries.json` (updatedAt 2026-12-27T15:51Z, deps-watch 1.131.0) and `submissions.json` (52 PRs, 7 issues)
- filter: `errors = 0`, `1 <= vulnerable <= 5`, repo not in `submissions.json`
- `vulnerable` = packages with at least one advisory; `critical` / `high` = advisory counts (can exceed vulnerable)
- sorted by vulnerable asc, high desc, critical desc, outdated asc; stars from `portfolio/repo-meta.json` (2026-12-14)
- 747 current untriaged candidates with vulnerable > 0; the 325-row table below is the original 2026-12-18 screen. Refresh this file after a portfolio refresh.

How to pick the next one: prefer a repository that is open to outside PRs (run
`node repo-openness.mjs <owner/repo> --json` first), has a supported lockfile
(`package-lock.json`, `Cargo.lock`, `go.sum`, `composer.lock`, `Gemfile.lock`,
`packages.lock.json`) and 1–2 **direct production** advisories fixable inside the
declared range. pnpm/yarn/bun/uv locks are not parsed by deps-watch.

## Candidates

| # | repository | eco | deps | outdated | vulnerable | critical | high | stars | scan date |
|---:|---|---|---:|---:|---:|---:|---:|---:|---|
| 1 | [trailhq/Trail-Code](https://github.com/trailhq/Trail-Code) | npm | 26 | 9 | 1 | 0 | 22 | 11791 | 2026-12-12 |
| 2 | [n8n-io/nod](https://github.com/n8n-io/nod) | npm | 114 | 34 | 1 | 0 | 22 | 7537 | 2026-12-12 |
| 3 | [holoviz/panel](https://github.com/holoviz/panel) | pypi | 28 | 16 | 1 | 3 | 17 |  | 2026-12-16 |
| 4 | [xingpingcn/enhanced-FaaS-in-China](https://github.com/xingpingcn/enhanced-FaaS-in-China) | pypi | 2 | 2 | 1 | 0 | 14 | 3151 | 2026-12-12 |
| 5 | [ahujasid/mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) | pypi | 2 | 2 | 1 | 0 | 4 | 38977 | 2026-12-14 |
| 6 | [facefusion/facefusion](https://github.com/facefusion/facefusion) | pypi | 8 | 2 | 1 | 0 | 4 |  | 2026-12-16 |
| 7 | [apache/parquet-java](https://github.com/apache/parquet-java) | maven | 17 | 4 | 1 | 3 | 3 | 3098 | 2026-12-13 |
| 8 | [helloHub1212/dsh-windows-mcp](https://github.com/helloHub1212/dsh-windows-mcp) | npm | 1 | 1 | 1 | 0 | 3 | 3703 | 2026-12-14 |
| 9 | [radix-ui/primitives](https://github.com/radix-ui/primitives) | npm | 9 | 6 | 1 | 5 | 2 |  | 2026-12-16 |
| 10 | [TauricResearch/TradingAgents](https://github.com/TauricResearch/TradingAgents) | npm | 21 | 7 | 1 | 1 | 2 | 126321 | 2026-12-16 |
| 11 | [wevm/wagmi](https://github.com/wevm/wagmi) | npm | 41 | 34 | 1 | 1 | 2 |  | 2026-12-17 |
| 12 | [Nano-Collective/nanocoder](https://github.com/Nano-Collective/nanocoder) | npm | 65 | 42 | 1 | 1 | 2 | 2608 | 2026-12-14 |
| 13 | [fla-org/flash-linear-attention](https://github.com/fla-org/flash-linear-attention) | pypi | 1 | 1 | 1 | 0 | 2 | 6140 | 2026-12-12 |
| 14 | [huginn/huginn](https://github.com/huginn/huginn) | rubygems | 31 | 5 | 1 | 0 | 2 | 50772 | 2026-12-11 |
| 15 | [coreui/coreui-free-react-admin-template](https://github.com/coreui/coreui-free-react-admin-template) | npm | 18 | 8 | 1 | 0 | 2 |  | 2026-12-16 |
| 16 | [Querz/mcaselector](https://github.com/Querz/mcaselector) | maven | 16 | 9 | 1 | 0 | 2 | 5047 | 2026-12-13 |
| 17 | [librosa/librosa](https://github.com/librosa/librosa) | pypi | 11 | 10 | 1 | 0 | 2 |  | 2026-12-16 |
| 18 | [quic-go/quic-go](https://github.com/quic-go/quic-go) | go | 15 | 11 | 1 | 0 | 2 | 11884 | 2026-12-13 |
| 19 | [GoogleChrome/lighthouse-ci](https://github.com/GoogleChrome/lighthouse-ci) | npm | 25 | 11 | 1 | 0 | 2 |  | 2026-12-16 |
| 20 | [sveltejs/kit](https://github.com/sveltejs/kit) | npm | 33 | 24 | 1 | 0 | 2 | 20948 | 2026-12-14 |
| 21 | [streamyfin/streamyfin](https://github.com/streamyfin/streamyfin) | npm | 98 | 63 | 1 | 0 | 2 |  | 2026-12-17 |
| 22 | [seerr-team/seerr](https://github.com/seerr-team/seerr) | npm | 155 | 96 | 1 | 0 | 2 | 13524 | 2026-12-12 |
| 23 | [timqian/chinese-independent-blogs](https://github.com/timqian/chinese-independent-blogs) | npm | 2 | 1 | 1 | 0 | 1 | 24810 | 2026-12-12 |
| 24 | [sympy/sympy](https://github.com/sympy/sympy) | pypi | 1 | 1 | 1 | 0 | 1 |  | 2026-12-17 |
| 25 | [onlook-dev/onlook](https://github.com/onlook-dev/onlook) | npm | 62 | 3 | 1 | 0 | 1 | 28316 | 2026-12-12 |
| 26 | [FreeTubeApp/FreeTube](https://github.com/FreeTubeApp/FreeTube) | npm | 61 | 3 | 1 | 0 | 1 | 22704 | 2026-12-12 |
| 27 | [kysely-org/kysely](https://github.com/kysely-org/kysely) | npm | 15 | 3 | 1 | 0 | 1 |  | 2026-12-16 |
| 28 | [buefy/buefy](https://github.com/buefy/buefy) | npm | 58 | 4 | 1 | 0 | 1 | 9506 | 2026-12-12 |
| 29 | [apache/shardingsphere-elasticjob](https://github.com/apache/shardingsphere-elasticjob) | maven | 4 | 4 | 1 | 0 | 1 | 8191 | 2026-12-13 |
| 30 | [Intervention/image](https://github.com/Intervention/image) | composer | 6 | 5 | 1 | 0 | 1 | 14385 | 2026-12-13 |
| 31 | [firecrawl/firecrawl-mcp-server](https://github.com/firecrawl/firecrawl-mcp-server) | npm | 14 | 5 | 1 | 0 | 1 | 8063 | 2026-12-12 |
| 32 | [symfony/var-exporter](https://github.com/symfony/var-exporter) | composer | 5 | 5 | 1 | 0 | 1 | 2095 | 2026-12-14 |
| 33 | [realworld-apps/vue-realworld-example-app](https://github.com/realworld-apps/vue-realworld-example-app) | npm | 6 | 5 | 1 | 0 | 1 |  | 2026-12-16 |
| 34 | [omniauth/omniauth](https://github.com/omniauth/omniauth) | rubygems | 10 | 6 | 1 | 0 | 1 | 8101 | 2026-12-13 |
| 35 | [staniel359/muffon](https://github.com/staniel359/muffon) | npm | 41 | 6 | 1 | 0 | 1 | 2281 | 2026-12-14 |
| 36 | [bilalgursen/liquid-glass](https://github.com/bilalgursen/liquid-glass) | npm | 18 | 8 | 1 | 0 | 1 | 6697 | 2026-12-12 |
| 37 | [microsoft/playwright](https://github.com/microsoft/playwright) | npm | 25 | 12 | 1 | 0 | 1 | 102501 | 2026-12-17 |
| 38 | [danger/danger](https://github.com/danger/danger) | rubygems | 16 | 13 | 1 | 0 | 1 | 5700 | 2026-12-13 |
| 39 | [KoljaB/RealtimeSTT](https://github.com/KoljaB/RealtimeSTT) | pypi | 20 | 15 | 1 | 0 | 1 |  | 2026-12-16 |
| 40 | [detekt/detekt](https://github.com/detekt/detekt) | maven | 55 | 16 | 1 | 0 | 1 | 7140 | 2026-12-13 |
| 41 | [slackapi/node-slack-sdk](https://github.com/slackapi/node-slack-sdk) | npm | 29 | 17 | 1 | 0 | 1 |  | 2026-12-16 |
| 42 | [RaspAP/raspap-webgui](https://github.com/RaspAP/raspap-webgui) | composer | 23 | 19 | 1 | 0 | 1 | 5240 | 2026-12-13 |
| 43 | [strawberry-graphql/strawberry](https://github.com/strawberry-graphql/strawberry) | pypi | 24 | 19 | 1 | 0 | 1 |  | 2026-12-17 |
| 44 | [Athou/commafeed](https://github.com/Athou/commafeed) | maven | 84 | 22 | 1 | 0 | 1 | 3661 | 2026-12-13 |
| 45 | [openai/openai-agents-python](https://github.com/openai/openai-agents-python) | pypi | 31 | 26 | 1 | 0 | 1 |  | 2026-12-16 |
| 46 | [cakephp/cakephp](https://github.com/cakephp/cakephp) | composer | 32 | 29 | 1 | 0 | 1 | 8794 | 2026-12-13 |
| 47 | [danog/MadelineProto](https://github.com/danog/MadelineProto) | composer | 70 | 30 | 1 | 0 | 1 | 3581 | 2026-12-13 |
| 48 | [downshift-js/downshift](https://github.com/downshift-js/downshift) | npm | 51 | 34 | 1 | 0 | 1 | 12304 | 2026-12-12 |
| 49 | [bggRGjQaUbCoE/PiliPlus](https://github.com/bggRGjQaUbCoE/PiliPlus) | pub | 77 | 58 | 1 | 0 | 1 | 22167 | 2026-12-13 |
| 50 | [quartznet/quartznet](https://github.com/quartznet/quartznet) | nuget | 117 | 63 | 1 | 0 | 1 | 7116 | 2026-12-14 |
| 51 | [wallabag/wallabag](https://github.com/wallabag/wallabag) | composer | 129 | 77 | 1 | 0 | 1 | 13095 | 2026-12-15 |
| 52 | [koel/koel](https://github.com/koel/koel) | composer | 116 | 92 | 1 | 0 | 1 | 17367 | 2026-12-13 |
| 53 | [halo-dev/halo](https://github.com/halo-dev/halo) | maven | 185 | 106 | 1 | 0 | 1 | 40681 | 2026-12-14 |
| 54 | [osm-search/Nominatim](https://github.com/osm-search/Nominatim) | pypi | 2 | 2 | 1 | 3 | 0 |  | 2026-12-16 |
| 55 | [openai/openai-python](https://github.com/openai/openai-python) | pypi | 5 | 5 | 1 | 1 | 0 |  | 2026-12-16 |
| 56 | [apache/iceberg](https://github.com/apache/iceberg) | maven | 104 | 47 | 1 | 1 | 0 | 9501 | 2026-12-13 |
| 57 | [lineofflight/frankfurter](https://github.com/lineofflight/frankfurter) | rubygems | 0 | 0 | 1 | 0 | 0 | 2206 | 2026-12-13 |
| 58 | [jsdom/jsdom](https://github.com/jsdom/jsdom) | npm | 42 | 1 | 1 | 0 | 0 | 21774 | 2026-12-13 |
| 59 | [haraka/Haraka](https://github.com/haraka/Haraka) | npm | 21 | 1 | 1 | 0 | 0 | 5658 | 2026-12-12 |
| 60 | [nicholas-fedor/watchtower](https://github.com/nicholas-fedor/watchtower) | go | 202 | 1 | 1 | 0 | 0 | 4988 | 2026-12-12 |
| 61 | [endoflife-date/endoflife.date](https://github.com/endoflife-date/endoflife.date) | rubygems | 10 | 1 | 1 | 0 | 0 | 3480 | 2026-12-13 |
| 62 | [Niek/chatgpt-web](https://github.com/Niek/chatgpt-web) | npm | 44 | 1 | 1 | 0 | 0 | 2004 | 2026-12-12 |
| 63 | [wrong-nebula/sculta](https://github.com/wrong-nebula/sculta) | cargo | 4 | 2 | 1 | 0 | 0 | 25593 | 2026-12-15 |
| 64 | [sidekiq/sidekiq](https://github.com/sidekiq/sidekiq) | rubygems | 2 | 2 | 1 | 0 | 0 | 13581 | 2026-12-13 |
| 65 | [symfony/process](https://github.com/symfony/process) | composer | 2 | 2 | 1 | 0 | 0 | 7450 | 2026-12-14 |
| 66 | [bethington/ghidra-mcp](https://github.com/bethington/ghidra-mcp) | maven | 27 | 2 | 1 | 0 | 0 | 6497 | 2026-12-13 |
| 67 | [php/frankenphp](https://github.com/php/frankenphp) | go | 195 | 2 | 1 | 0 | 0 |  | 2026-12-16 |
| 68 | [Panniantong/Agent-Reach](https://github.com/Panniantong/Agent-Reach) | pypi | 4 | 4 | 1 | 0 | 0 | 120249 | 2026-12-17 |
| 69 | [remoteintech/remote-jobs](https://github.com/remoteintech/remote-jobs) | npm | 7 | 4 | 1 | 0 | 0 |  | 2026-12-16 |
| 70 | [krahets/hello-algo](https://github.com/krahets/hello-algo) | pypi | 5 | 5 | 1 | 0 | 0 | 133261 | 2026-12-17 |
| 71 | [tipsy/profile-summary-for-github](https://github.com/tipsy/profile-summary-for-github) | npm | 6 | 5 | 1 | 0 | 0 | 19942 | 2026-12-14 |
| 72 | [google/tunix](https://github.com/google/tunix) | pypi | 6 | 6 | 1 | 0 | 0 | 2543 | 2026-12-12 |
| 73 | [simonw/llm](https://github.com/simonw/llm) | pypi | 8 | 7 | 1 | 0 | 0 | 13020 | 2026-12-12 |
| 74 | [physicsdolphin/nv-uefi-unlocker](https://github.com/physicsdolphin/nv-uefi-unlocker) | cargo | 9 | 7 | 1 | 0 | 0 |  | 2026-12-16 |
| 75 | [koajs/koa](https://github.com/koajs/koa) | npm | 25 | 8 | 1 | 0 | 0 | 35671 | 2026-12-12 |
| 76 | [emmett-framework/granian](https://github.com/emmett-framework/granian) | cargo | 31 | 9 | 1 | 0 | 0 |  | 2026-12-16 |
| 77 | [postalsys/emailengine](https://github.com/postalsys/emailengine) | npm | 74 | 10 | 1 | 0 | 0 | 2258 | 2026-12-12 |
| 78 | [sindresorhus/eslint-plugin-unicorn](https://github.com/sindresorhus/eslint-plugin-unicorn) | npm | 60 | 11 | 1 | 0 | 0 | 5304 | 2026-12-12 |
| 79 | [lobsters/lobsters](https://github.com/lobsters/lobsters) | rubygems | 12 | 11 | 1 | 0 | 0 | 4869 | 2026-12-13 |
| 80 | [BookStackApp/BookStack](https://github.com/BookStackApp/BookStack) | composer | 68 | 12 | 1 | 0 | 0 | 19177 | 2026-12-13 |
| 81 | [ubicloud/ubicloud](https://github.com/ubicloud/ubicloud) | rubygems | 23 | 13 | 1 | 0 | 0 | 12463 | 2026-12-14 |
| 82 | [tidain/YunX-Desktop](https://github.com/tidain/YunX-Desktop) | maven | 15 | 13 | 1 | 0 | 0 | 9839 | 2026-12-14 |
| 83 | [Renhuai123/ziwei-doushu](https://github.com/Renhuai123/ziwei-doushu) | npm | 22 | 17 | 1 | 0 | 0 | 21310 | 2026-12-13 |
| 84 | [github/github-mcp-server](https://github.com/github/github-mcp-server) | go | 55 | 18 | 1 | 0 | 0 | 35269 | 2026-12-14 |
| 85 | [embabel/embabel-agent](https://github.com/embabel/embabel-agent) | maven | 20 | 19 | 1 | 0 | 0 | 4586 | 2026-12-14 |
| 86 | [microsoft/TypeScript](https://github.com/microsoft/TypeScript) | go | 43 | 20 | 1 | 0 | 0 | 112050 | 2026-12-17 |
| 87 | [nuxt/ui](https://github.com/nuxt/ui) | npm | 28 | 20 | 1 | 0 | 0 | 7142 | 2026-12-14 |
| 88 | [NASA-AMMOS/3DTilesRendererJS](https://github.com/NASA-AMMOS/3DTilesRendererJS) | npm | 35 | 21 | 1 | 0 | 0 | 2563 | 2026-12-13 |
| 89 | [netbox-community/netbox](https://github.com/netbox-community/netbox) | pypi | 67 | 23 | 1 | 0 | 0 |  | 2026-12-16 |
| 90 | [JuliusBrussee/caveman](https://github.com/JuliusBrussee/caveman) | go | 37 | 24 | 1 | 0 | 0 | 126698 | 2026-12-16 |
| 91 | [deltazefiro/Amarok-Hider](https://github.com/deltazefiro/Amarok-Hider) | maven | 43 | 26 | 1 | 0 | 0 | 3386 | 2026-12-13 |
| 92 | [ClickHouse/clickhouse-go](https://github.com/ClickHouse/clickhouse-go) | go | 59 | 26 | 1 | 0 | 0 | 3364 | 2026-12-12 |
| 93 | [PrismJS/prism](https://github.com/PrismJS/prism) | npm | 44 | 28 | 1 | 0 | 0 | 13118 | 2026-12-14 |
| 94 | [owncloud/android](https://github.com/owncloud/android) | maven | 72 | 31 | 1 | 0 | 0 | 4186 | 2026-12-14 |
| 95 | [lysine-dev/okhttp](https://github.com/lysine-dev/okhttp) | maven | 91 | 33 | 1 | 0 | 0 | 47140 | 2026-12-11 |
| 96 | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) | pypi | 35 | 34 | 1 | 0 | 0 | 160847 | 2026-12-12 |
| 97 | [jd-opensource/nutui](https://github.com/jd-opensource/nutui) | npm | 40 | 34 | 1 | 0 | 0 |  | 2026-12-16 |
| 98 | [Mahmud0808/Iconify](https://github.com/Mahmud0808/Iconify) | maven | 57 | 36 | 1 | 0 | 0 | 3316 | 2026-12-13 |
| 99 | [cpamp-hq/cpamp](https://github.com/cpamp-hq/cpamp) | go | 44 | 38 | 1 | 0 | 0 | 4148 | 2026-12-14 |
| 100 | [authelia/authelia](https://github.com/authelia/authelia) | go | 211 | 53 | 1 | 0 | 0 | 29931 | 2026-12-12 |
| 101 | [apache/shenyu](https://github.com/apache/shenyu) | maven | 67 | 53 | 1 | 0 | 0 | 8964 | 2026-12-14 |
| 102 | [podman-container-tools/podman](https://github.com/podman-container-tools/podman) | go | 251 | 60 | 1 | 0 | 0 |  | 2026-12-16 |
| 103 | [Flow-Tube/Flow](https://github.com/Flow-Tube/Flow) | maven | 93 | 68 | 1 | 0 | 0 | 4126 | 2026-12-14 |
| 104 | [livekit/livekit](https://github.com/livekit/livekit) | go | 163 | 69 | 1 | 0 | 0 | 22682 | 2026-12-12 |
| 105 | [hound-search/hound](https://github.com/hound-search/hound) | npm | 307 | 71 | 1 | 0 | 0 | 5907 | 2026-12-12 |
| 106 | [projectdiscovery/katana](https://github.com/projectdiscovery/katana) | go | 167 | 95 | 1 | 0 | 0 | 17990 | 2026-12-12 |
| 107 | [trufflesecurity/trufflehog](https://github.com/trufflesecurity/trufflehog) | go | 303 | 168 | 1 | 0 | 0 |  | 2026-12-17 |
| 108 | [CursorTouch/Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | pypi | 17 | 13 | 2 | 6 | 38 | 12901 | 2026-12-13 |
| 109 | [anthropics/skills](https://github.com/anthropics/skills) | pypi | 6 | 6 | 2 | 5 | 38 | 207960 | 2026-12-17 |
| 110 | [microsoft/markitdown](https://github.com/microsoft/markitdown) | pypi | 9 | 8 | 2 | 5 | 37 | 201798 | 2026-12-12 |
| 111 | [ollm/OpenComic](https://github.com/ollm/OpenComic) | npm | 56 | 12 | 2 | 0 | 21 | 2078 | 2026-12-13 |
| 112 | [getkimchi/kimchi](https://github.com/getkimchi/kimchi) | npm | 80 | 50 | 2 | 0 | 21 | 2292 | 2026-12-14 |
| 113 | [rany2/edge-tts](https://github.com/rany2/edge-tts) | pypi | 4 | 4 | 2 | 1 | 15 |  | 2026-12-16 |
| 114 | [youshandefeiyang/sub-web-modify](https://github.com/youshandefeiyang/sub-web-modify) | npm | 6 | 4 | 2 | 0 | 14 |  | 2026-12-17 |
| 115 | [Misakago/langcore-live2d-studio](https://github.com/Misakago/langcore-live2d-studio) | npm | 17 | 7 | 2 | 0 | 14 | 3242 | 2026-12-12 |
| 116 | [ExplosiveCoderflome/AI-Novel-Writing-Assistant](https://github.com/ExplosiveCoderflome/AI-Novel-Writing-Assistant) | npm | 97 | 37 | 2 | 0 | 14 | 3707 | 2026-12-12 |
| 117 | [liyown/ai-trend-publish](https://github.com/liyown/ai-trend-publish) | npm | 56 | 41 | 2 | 0 | 10 | 3284 | 2026-12-13 |
| 118 | [darkroomengineering/lenis](https://github.com/darkroomengineering/lenis) | npm | 15 | 14 | 2 | 1 | 8 | 17797 | 2026-12-14 |
| 119 | [un-pany/v3-admin-vite](https://github.com/un-pany/v3-admin-vite) | npm | 15 | 8 | 2 | 0 | 8 |  | 2026-12-17 |
| 120 | [yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp) | pypi | 5 | 4 | 2 | 0 | 7 | 215457 | 2026-12-17 |
| 121 | [anomalyco/models.dev](https://github.com/anomalyco/models.dev) | npm | 8 | 5 | 2 | 0 | 6 | 7925 | 2026-12-12 |
| 122 | [evalstate/fast-agent](https://github.com/evalstate/fast-agent) | pypi | 48 | 23 | 2 | 0 | 6 |  | 2026-12-16 |
| 123 | [docmirror/dev-sidecar](https://github.com/docmirror/dev-sidecar) | npm | 38 | 2 | 2 | 0 | 5 | 25460 | 2026-12-12 |
| 124 | [dedicatedcode/reitti](https://github.com/dedicatedcode/reitti) | maven | 12 | 10 | 2 | 0 | 5 | 2745 | 2026-12-14 |
| 125 | [unopim/unopim](https://github.com/unopim/unopim) | composer | 43 | 25 | 2 | 0 | 5 | 11249 | 2026-12-14 |
| 126 | [keleus/BewlyCat](https://github.com/keleus/BewlyCat) | npm | 45 | 33 | 2 | 0 | 5 | 4861 | 2026-12-13 |
| 127 | [kenn-io/msgvault](https://github.com/kenn-io/msgvault) | go | 264 | 122 | 2 | 0 | 4 | 2246 | 2026-12-12 |
| 128 | [kunchenguid/lavish-axi](https://github.com/kunchenguid/lavish-axi) | npm | 9 | 9 | 2 | 1 | 3 |  | 2026-12-16 |
| 129 | [getgrav/grav](https://github.com/getgrav/grav) | composer | 49 | 29 | 2 | 1 | 3 | 15745 | 2026-12-13 |
| 130 | [projectsend/projectsend](https://github.com/projectsend/projectsend) | composer | 86 | 72 | 2 | 1 | 3 | 2083 | 2026-12-13 |
| 131 | [gloom-sh/gloomberb](https://github.com/gloom-sh/gloomberb) | npm | 33 | 20 | 2 | 0 | 3 | 2921 | 2026-12-14 |
| 132 | [wotakumoe/wotaku](https://github.com/wotakumoe/wotaku) | npm | 43 | 32 | 2 | 0 | 3 |  | 2026-12-17 |
| 133 | [200ok-ch/organice](https://github.com/200ok-ch/organice) | npm | 78 | 61 | 2 | 0 | 3 | 2721 | 2026-12-14 |
| 134 | [elysia395/dsh-wallpaper-engine](https://github.com/elysia395/dsh-wallpaper-engine) | npm | 6 | 3 | 2 | 1 | 2 | 9636 | 2026-12-13 |
| 135 | [danbooru/danbooru](https://github.com/danbooru/danbooru) | rubygems | 139 | 32 | 2 | 1 | 2 | 2959 | 2026-12-13 |
| 136 | [fuma-nama/fumadocs](https://github.com/fuma-nama/fumadocs) | npm | 225 | 101 | 2 | 1 | 2 | 13830 | 2026-12-13 |
| 137 | [KnpLabs/snappy](https://github.com/KnpLabs/snappy) | composer | 7 | 7 | 2 | 0 | 2 | 4469 | 2026-12-13 |
| 138 | [termux/termux-app](https://github.com/termux/termux-app) | maven | 17 | 12 | 2 | 0 | 2 | 67016 | 2026-12-18 |
| 139 | [fontsource/fontsource](https://github.com/fontsource/fontsource) | npm | 96 | 15 | 2 | 0 | 2 | 6329 | 2026-12-12 |
| 140 | [color-js/color.js](https://github.com/color-js/color.js) | npm | 23 | 21 | 2 | 0 | 2 | 2336 | 2026-12-14 |
| 141 | [Freika/dawarich](https://github.com/Freika/dawarich) | rubygems | 46 | 24 | 2 | 0 | 2 | 11131 | 2026-12-13 |
| 142 | [realidkroo/Mochy-Music](https://github.com/realidkroo/Mochy-Music) | maven | 76 | 63 | 2 | 0 | 2 | 7536 | 2026-12-11 |
| 143 | [pytest-dev/pytest](https://github.com/pytest-dev/pytest) | pypi | 27 | 11 | 2 | 1 | 1 |  | 2026-12-16 |
| 144 | [cloudnative-pg/cloudnative-pg](https://github.com/cloudnative-pg/cloudnative-pg) | go | 138 | 52 | 2 | 1 | 1 | 9738 | 2026-12-14 |
| 145 | [maxrave-dev/SimpMusic](https://github.com/maxrave-dev/SimpMusic) | maven | 103 | 4 | 2 | 0 | 1 | 14702 | 2026-12-13 |
| 146 | [PrivateBin/PrivateBin](https://github.com/PrivateBin/PrivateBin) | composer | 18 | 4 | 2 | 0 | 1 | 8806 | 2026-12-14 |
| 147 | [foliojs/pdfkit](https://github.com/foliojs/pdfkit) | npm | 43 | 6 | 2 | 0 | 1 | 10744 | 2026-12-12 |
| 148 | [openai-php/client](https://github.com/openai-php/client) | composer | 15 | 9 | 2 | 0 | 1 | 5832 | 2026-12-13 |
| 149 | [datamodel-code-generator/datamodel-code-generator](https://github.com/datamodel-code-generator/datamodel-code-generator) | pypi | 10 | 9 | 2 | 0 | 1 | 4078 | 2026-12-14 |
| 150 | [GitTools/GitVersion](https://github.com/GitTools/GitVersion) | nuget | 120 | 10 | 2 | 0 | 1 | 3147 | 2026-12-14 |
| 151 | [qier222/YesPlayMusic](https://github.com/qier222/YesPlayMusic) | pub | 26 | 14 | 2 | 0 | 1 | 34038 | 2026-12-11 |
| 152 | [vega/vega](https://github.com/vega/vega) | npm | 54 | 22 | 2 | 0 | 1 |  | 2026-12-17 |
| 153 | [experientiallabs/experiential](https://github.com/experientiallabs/experiential) | pypi | 74 | 41 | 2 | 0 | 1 | 23148 | 2026-12-12 |
| 154 | [syncthing/syncthing](https://github.com/syncthing/syncthing) | go | 108 | 46 | 2 | 0 | 1 | 91720 | 2026-12-17 |
| 155 | [elie222/rakazo](https://github.com/elie222/rakazo) | npm | 233 | 127 | 2 | 0 | 1 | 11854 | 2026-12-12 |
| 156 | [mne-tools/mne-python](https://github.com/mne-tools/mne-python) | pypi | 8 | 8 | 2 | 0 | 0 | 3635 | 2026-12-14 |
| 157 | [GoogleChrome/chrome-extensions-samples](https://github.com/GoogleChrome/chrome-extensions-samples) | npm | 12 | 8 | 2 | 0 | 0 |  | 2026-12-16 |
| 158 | [zotero/zotero](https://github.com/zotero/zotero) | npm | 12 | 9 | 2 | 0 | 0 |  | 2026-12-17 |
| 159 | [junegunn/fzf](https://github.com/junegunn/fzf) | go | 15 | 10 | 2 | 0 | 0 | 84982 | 2026-12-17 |
| 160 | [mozilla/web-ext](https://github.com/mozilla/web-ext) | npm | 55 | 13 | 2 | 0 | 0 | 3161 | 2026-12-14 |
| 161 | [wild-linker/wild](https://github.com/wild-linker/wild) | cargo | 74 | 13 | 2 | 0 | 0 |  | 2026-12-17 |
| 162 | [morluto/rea](https://github.com/morluto/rea) | npm | 89 | 15 | 2 | 0 | 0 | 499175 | 2026-12-12 |
| 163 | [superdesigndev/treg](https://github.com/superdesigndev/treg) | pypi | 30 | 15 | 2 | 0 | 0 | 10892 | 2026-12-12 |
| 164 | [T-Auto/dsh-ops](https://github.com/T-Auto/dsh-ops) | npm | 74 | 16 | 2 | 0 | 0 | 6323 | 2026-12-14 |
| 165 | [melonjs/melonJS](https://github.com/melonjs/melonJS) | npm | 49 | 20 | 2 | 0 | 0 | 6562 | 2026-12-12 |
| 166 | [selkies-project/selkies](https://github.com/selkies-project/selkies) | cargo | 223 | 22 | 2 | 0 | 0 | 2775 | 2026-12-13 |
| 167 | [gin-gonic/gin](https://github.com/gin-gonic/gin) | go | 32 | 24 | 2 | 0 | 0 | 89784 | 2026-12-17 |
| 168 | [PrimeIntellect-ai/prime-rl](https://github.com/PrimeIntellect-ai/prime-rl) | pypi | 34 | 29 | 2 | 0 | 0 | 2311 | 2026-12-12 |
| 169 | [jax-ml/jax](https://github.com/jax-ml/jax) | pypi | 112 | 43 | 2 | 0 | 0 | 36781 | 2026-12-12 |
| 170 | [earendil-works/pi](https://github.com/earendil-works/pi) | npm | 92 | 44 | 2 | 0 | 0 | 127108 | 2026-12-16 |
| 171 | [bjarneo/cliamp](https://github.com/bjarneo/cliamp) | go | 101 | 53 | 2 | 0 | 0 | 4805 | 2026-12-12 |
| 172 | [bytecodealliance/wasmtime](https://github.com/bytecodealliance/wasmtime) | cargo | 131 | 70 | 2 | 0 | 0 |  | 2026-12-16 |
| 173 | [cli/cli](https://github.com/cli/cli) | go | 190 | 74 | 2 | 0 | 0 |  | 2026-12-16 |
| 174 | [tasks/tasks](https://github.com/tasks/tasks) | maven | 176 | 83 | 2 | 0 | 0 | 5873 | 2026-12-14 |
| 175 | [gohugoio/hugo](https://github.com/gohugoio/hugo) | go | 182 | 92 | 2 | 0 | 0 | 90719 | 2026-12-17 |
| 176 | [charmbracelet/crush](https://github.com/charmbracelet/crush) | go | 202 | 94 | 2 | 0 | 0 | 29686 | 2026-12-14 |
| 177 | [serverless/serverless](https://github.com/serverless/serverless) | npm | 172 | 95 | 2 | 0 | 0 |  | 2026-12-16 |
| 178 | [hairyhenderson/gomplate](https://github.com/hairyhenderson/gomplate) | go | 189 | 101 | 2 | 0 | 0 | 3222 | 2026-12-12 |
| 179 | [felangel/bloc](https://github.com/felangel/bloc) | pub | 120 | 108 | 2 | 0 | 0 | 12497 | 2026-12-13 |
| 180 | [temporalio/temporal](https://github.com/temporalio/temporal) | go | 222 | 126 | 2 | 0 | 0 | 25062 | 2026-12-14 |
| 181 | [kedacore/keda](https://github.com/kedacore/keda) | go | 361 | 140 | 2 | 0 | 0 | 10777 | 2026-12-14 |
| 182 | [miso-belica/sumy](https://github.com/miso-belica/sumy) | pypi | 6 | 5 | 3 | 4 | 37 | 3699 | 2026-12-14 |
| 183 | [pipecat-ai/pipecat](https://github.com/pipecat-ai/pipecat) | pypi | 24 | 18 | 3 | 5 | 36 | 17797 | 2026-12-12 |
| 184 | [ManimCommunity/manim](https://github.com/ManimCommunity/manim) | pypi | 24 | 24 | 3 | 5 | 35 |  | 2026-12-16 |
| 185 | [jsdoc/jsdoc](https://github.com/jsdoc/jsdoc) | npm | 66 | 1 | 3 | 0 | 21 | 15475 | 2026-12-12 |
| 186 | [Javis603/token-monitor](https://github.com/Javis603/token-monitor) | npm | 26 | 6 | 3 | 0 | 21 | 4355 | 2026-12-12 |
| 187 | [langchain-ai/open-swe](https://github.com/langchain-ai/open-swe) | pypi | 143 | 96 | 3 | 1 | 17 |  | 2026-12-16 |
| 188 | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | npm | 55 | 40 | 3 | 4 | 16 | 137408 | 2026-12-17 |
| 189 | [Minidoracat/mcp-feedback-enhanced](https://github.com/Minidoracat/mcp-feedback-enhanced) | npm | 19 | 18 | 3 | 0 | 12 |  | 2026-12-16 |
| 190 | [youlaitech/vue3-element-admin](https://github.com/youlaitech/vue3-element-admin) | npm | 74 | 18 | 3 | 0 | 11 | 2663 | 2026-12-12 |
| 191 | [apache/polaris](https://github.com/apache/polaris) | maven | 104 | 34 | 3 | 1 | 9 | 2141 | 2026-12-13 |
| 192 | [immerjs/immer](https://github.com/immerjs/immer) | npm | 25 | 21 | 3 | 3 | 5 |  | 2026-12-16 |
| 193 | [manyfold3d/manyfold](https://github.com/manyfold3d/manyfold) | rubygems | 154 | 37 | 3 | 1 | 5 | 2288 | 2026-12-13 |
| 194 | [unovue/inspira-ui](https://github.com/unovue/inspira-ui) | npm | 41 | 29 | 3 | 0 | 5 |  | 2026-12-17 |
| 195 | [fmhy/edit](https://github.com/fmhy/edit) | npm | 54 | 9 | 3 | 0 | 4 | 13274 | 2026-12-12 |
| 196 | [ffroliva/gflow-cli](https://github.com/ffroliva/gflow-cli) | pypi | 46 | 29 | 3 | 0 | 4 | 2245 | 2026-12-12 |
| 197 | [algolia/docsearch](https://github.com/algolia/docsearch) | npm | 53 | 30 | 3 | 0 | 4 |  | 2026-12-16 |
| 198 | [kushagrasinghx/BitChord](https://github.com/kushagrasinghx/BitChord) | maven | 112 | 84 | 3 | 0 | 4 | 8618 | 2026-12-14 |
| 199 | [liguobao/ds-harness-remote](https://github.com/liguobao/ds-harness-remote) | npm | 99 | 61 | 3 | 2 | 3 | 4628 | 2026-12-13 |
| 200 | [vladmihalcea/hypersistence-utils](https://github.com/vladmihalcea/hypersistence-utils) | maven | 22 | 15 | 3 | 1 | 3 | 2675 | 2026-12-14 |
| 201 | [PHPOffice/PhpSpreadsheet](https://github.com/PHPOffice/PhpSpreadsheet) | composer | 19 | 18 | 3 | 1 | 3 | 14010 | 2026-12-13 |
| 202 | [symfony/asset](https://github.com/symfony/asset) | composer | 5 | 5 | 3 | 0 | 3 | 3143 | 2026-12-14 |
| 203 | [phpmd/phpmd](https://github.com/phpmd/phpmd) | composer | 14 | 14 | 3 | 0 | 3 | 2463 | 2026-12-13 |
| 204 | [openai/openai-agents-js](https://github.com/openai/openai-agents-js) | npm | 77 | 49 | 3 | 0 | 3 |  | 2026-12-16 |
| 205 | [google/adk-go](https://github.com/google/adk-go) | go | 120 | 73 | 3 | 0 | 3 | 9092 | 2026-12-14 |
| 206 | [projectdiscovery/nuclei](https://github.com/projectdiscovery/nuclei) | go | 450 | 233 | 3 | 0 | 3 |  | 2026-12-16 |
| 207 | [wenzhixin/bootstrap-table](https://github.com/wenzhixin/bootstrap-table) | npm | 52 | 8 | 3 | 1 | 2 | 11806 | 2026-12-12 |
| 208 | [symfony/http-foundation](https://github.com/symfony/http-foundation) | composer | 12 | 12 | 3 | 0 | 2 | 8614 | 2026-12-14 |
| 209 | [CodeWithCJ/SparkyFitness](https://github.com/CodeWithCJ/SparkyFitness) | npm | 197 | 118 | 3 | 0 | 2 |  | 2026-12-16 |
| 210 | [elie222/inbox-zero](https://github.com/elie222/inbox-zero) | npm | 197 | 133 | 3 | 0 | 2 |  | 2026-12-16 |
| 211 | [rushiranpise/Shizuku-Next](https://github.com/rushiranpise/Shizuku-Next) | maven | 47 | 28 | 3 | 1 | 1 | 3716 | 2026-12-13 |
| 212 | [99designs/gqlgen](https://github.com/99designs/gqlgen) | go | 93 | 36 | 3 | 1 | 1 |  | 2026-12-16 |
| 213 | [symfony/mime](https://github.com/symfony/mime) | composer | 13 | 13 | 3 | 0 | 1 | 2827 | 2026-12-14 |
| 214 | [quantumlib/Cirq](https://github.com/quantumlib/Cirq) | pypi | 19 | 17 | 3 | 0 | 1 |  | 2026-12-16 |
| 215 | [glincker/thesvg](https://github.com/glincker/thesvg) | npm | 31 | 19 | 3 | 0 | 1 |  | 2026-12-16 |
| 216 | [zhukunpenglinyutong/jetbrains-cc-gui](https://github.com/zhukunpenglinyutong/jetbrains-cc-gui) | maven | 27 | 21 | 3 | 0 | 1 | 8006 | 2026-12-16 |
| 217 | [apache/nullaway](https://github.com/apache/nullaway) | maven | 63 | 25 | 3 | 0 | 1 | 4144 | 2026-12-13 |
| 218 | [symfony/framework-bundle](https://github.com/symfony/framework-bundle) | composer | 64 | 57 | 3 | 0 | 1 | 3560 | 2026-12-14 |
| 219 | [cert-manager/cert-manager](https://github.com/cert-manager/cert-manager) | go | 213 | 84 | 3 | 0 | 1 | 14208 | 2026-12-13 |
| 220 | [onetimesecret/onetimesecret](https://github.com/onetimesecret/onetimesecret) | rubygems | 191 | 115 | 3 | 0 | 1 | 3011 | 2026-12-13 |
| 221 | [nextcloud/server](https://github.com/nextcloud/server) | composer | 45 | 14 | 3 | 1 | 0 | 37850 | 2026-12-18 |
| 222 | [skim-rs/skim](https://github.com/skim-rs/skim) | cargo | 38 | 3 | 3 | 0 | 0 |  | 2026-12-16 |
| 223 | [microsoft/coreutils](https://github.com/microsoft/coreutils) | cargo | 9 | 6 | 3 | 0 | 0 |  | 2026-12-16 |
| 224 | [cloud-hypervisor/cloud-hypervisor](https://github.com/cloud-hypervisor/cloud-hypervisor) | cargo | 72 | 7 | 3 | 0 | 0 | 6654 | 2026-12-12 |
| 225 | [alecthomas/chroma](https://github.com/alecthomas/chroma) | go | 19 | 7 | 3 | 0 | 0 | 5103 | 2026-12-14 |
| 226 | [esm-dev/esm.sh](https://github.com/esm-dev/esm.sh) | go | 13 | 8 | 3 | 0 | 0 | 4203 | 2026-12-13 |
| 227 | [mozilla/pdf.js](https://github.com/mozilla/pdf.js) | npm | 53 | 14 | 3 | 0 | 0 | 54289 | 2026-12-13 |
| 228 | [FreshRSS/FreshRSS](https://github.com/FreshRSS/FreshRSS) | composer | 22 | 14 | 3 | 0 | 0 | 16786 | 2026-12-13 |
| 229 | [walidboulanouar/freefall](https://github.com/walidboulanouar/freefall) | pypi | 87 | 15 | 3 | 0 | 0 |  | 2026-12-17 |
| 230 | [fastly/pushpin](https://github.com/fastly/pushpin) | cargo | 33 | 23 | 3 | 0 | 0 |  | 2026-12-16 |
| 231 | [team-spotube/spotube](https://github.com/team-spotube/spotube) | maven | 109 | 28 | 3 | 0 | 0 | 51353 | 2026-12-11 |
| 232 | [RustAudio/cpal](https://github.com/RustAudio/cpal) | cargo | 50 | 38 | 3 | 0 | 0 | 4054 | 2026-12-12 |
| 233 | [apache/arrow-rs](https://github.com/apache/arrow-rs) | cargo | 111 | 40 | 3 | 0 | 0 | 3694 | 2026-12-14 |
| 234 | [mornyeapp/Mornye](https://github.com/mornyeapp/Mornye) | pub | 160 | 56 | 3 | 0 | 0 | 8616 | 2026-12-13 |
| 235 | [ArcReel/ArcReel](https://github.com/ArcReel/ArcReel) | pypi | 111 | 69 | 4 | 6 | 42 | 7596 | 2026-12-12 |
| 236 | [puma/puma](https://github.com/puma/puma) | rubygems | 14 | 13 | 4 | 1 | 29 | 7939 | 2026-12-11 |
| 237 | [jekyll/jekyll](https://github.com/jekyll/jekyll) | rubygems | 16 | 15 | 4 | 4 | 24 | 51822 | 2026-12-11 |
| 238 | [rollup/rollup](https://github.com/rollup/rollup) | npm | 107 | 24 | 4 | 0 | 22 | 26312 | 2026-12-13 |
| 239 | [appium/appium](https://github.com/appium/appium) | npm | 93 | 24 | 4 | 0 | 22 | 22333 | 2026-12-13 |
| 240 | [gotify/server](https://github.com/gotify/server) | go | 110 | 49 | 4 | 1 | 17 |  | 2026-12-16 |
| 241 | [zauberzeug/nicegui](https://github.com/zauberzeug/nicegui) | pypi | 65 | 41 | 4 | 2 | 16 | 16407 | 2026-12-15 |
| 242 | [Human-Agent-Society/reef](https://github.com/Human-Agent-Society/reef) | pypi | 36 | 24 | 4 | 0 | 13 | 7601 | 2026-12-13 |
| 243 | [ZiChuanLan/freebie-radar](https://github.com/ZiChuanLan/freebie-radar) | npm | 29 | 22 | 4 | 1 | 11 | 5636 | 2026-12-12 |
| 244 | [hotwired/turbo](https://github.com/hotwired/turbo) | npm | 13 | 0 | 4 | 0 | 11 | 7412 | 2026-12-12 |
| 245 | [PrefectHQ/fastmcp](https://github.com/PrefectHQ/fastmcp) | pypi | 44 | 27 | 4 | 2 | 9 |  | 2026-12-16 |
| 246 | [TeamPiped/Piped](https://github.com/TeamPiped/Piped) | npm | 37 | 11 | 4 | 0 | 6 | 10343 | 2026-12-12 |
| 247 | [HKUDS/LightRAG](https://github.com/HKUDS/LightRAG) | pypi | 129 | 69 | 4 | 0 | 6 | 41170 | 2026-12-13 |
| 248 | [ranaroussi/yfinance](https://github.com/ranaroussi/yfinance) | pypi | 11 | 11 | 4 | 0 | 5 |  | 2026-12-16 |
| 249 | [conductor-oss/conductor](https://github.com/conductor-oss/conductor) | maven | 163 | 128 | 4 | 0 | 5 | 32586 | 2026-12-13 |
| 250 | [coreui/coreui-free-vue-admin-template](https://github.com/coreui/coreui-free-vue-admin-template) | npm | 22 | 6 | 4 | 1 | 4 | 3406 | 2026-12-12 |
| 251 | [fatedier/frp](https://github.com/fatedier/frp) | go | 68 | 31 | 4 | 1 | 4 | 111220 | 2026-12-17 |
| 252 | [usesend/useSend](https://github.com/usesend/useSend) | npm | 112 | 99 | 4 | 0 | 4 |  | 2026-12-17 |
| 253 | [anchore/grype](https://github.com/anchore/grype) | go | 358 | 133 | 4 | 0 | 4 |  | 2026-12-16 |
| 254 | [HoshinoSuzumi/chronoframe](https://github.com/HoshinoSuzumi/chronoframe) | npm | 98 | 74 | 4 | 1 | 3 | 2003 | 2026-12-14 |
| 255 | [Dokploy/dokploy](https://github.com/Dokploy/dokploy) | npm | 174 | 142 | 4 | 1 | 3 | 39062 | 2026-12-14 |
| 256 | [symfony/monolog-bridge](https://github.com/symfony/monolog-bridge) | composer | 12 | 11 | 4 | 0 | 3 | 2579 | 2026-12-14 |
| 257 | [omdsh-dev/DSH-better-sidebar](https://github.com/omdsh-dev/DSH-better-sidebar) | npm | 107 | 43 | 4 | 0 | 3 | 5486 | 2026-12-13 |
| 258 | [Acode-Foundation/Acode](https://github.com/Acode-Foundation/Acode) | npm | 141 | 61 | 4 | 0 | 3 | 8175 | 2026-12-13 |
| 259 | [kube-vip/kube-vip](https://github.com/kube-vip/kube-vip) | go | 155 | 79 | 4 | 0 | 3 | 3020 | 2026-12-14 |
| 260 | [tbphp/gpt-load](https://github.com/tbphp/gpt-load) | go | 180 | 106 | 4 | 0 | 3 | 7262 | 2026-12-12 |
| 261 | [di-sukharev/opencommit](https://github.com/di-sukharev/opencommit) | npm | 34 | 30 | 4 | 1 | 2 | 7557 | 2026-12-13 |
| 262 | [tractorjuice/arc-kit](https://github.com/tractorjuice/arc-kit) | npm | 8 | 8 | 4 | 0 | 2 | 2296 | 2026-12-14 |
| 263 | [margbug01/MyDouyin](https://github.com/margbug01/MyDouyin) | go | 30 | 19 | 4 | 0 | 2 | 4540 | 2026-12-13 |
| 264 | [dgtlmoon/changedetection.io](https://github.com/dgtlmoon/changedetection.io) | pypi | 55 | 25 | 4 | 0 | 2 | 36404 | 2026-12-14 |
| 265 | [Nwflower/Reims-Go](https://github.com/Nwflower/Reims-Go) | go | 48 | 29 | 4 | 0 | 2 | 4369 | 2026-12-13 |
| 266 | [react/metro](https://github.com/react/metro) | npm | 74 | 48 | 4 | 0 | 2 |  | 2026-12-16 |
| 267 | [NVIDIA/Megatron-LM](https://github.com/NVIDIA/Megatron-LM) | pypi | 17 | 15 | 4 | 1 | 1 | 18755 | 2026-12-12 |
| 268 | [github/awesome-copilot](https://github.com/github/awesome-copilot) | npm | 38 | 31 | 4 | 1 | 1 |  | 2026-12-16 |
| 269 | [node-red/node-red](https://github.com/node-red/node-red) | npm | 80 | 37 | 4 | 0 | 1 | 23976 | 2026-12-14 |
| 270 | [square/leakcanary](https://github.com/square/leakcanary) | maven | 63 | 43 | 4 | 0 | 1 | 30021 | 2026-12-14 |
| 271 | [HeyPuter/puter](https://github.com/HeyPuter/puter) | npm | 86 | 62 | 4 | 0 | 1 |  | 2026-12-16 |
| 272 | [TNTcraftHIM/Piik](https://github.com/TNTcraftHIM/Piik) | npm | 148 | 68 | 4 | 0 | 1 | 5210 | 2026-12-12 |
| 273 | [Significant-Gravitas/AutoGPT](https://github.com/Significant-Gravitas/AutoGPT) | pypi | 202 | 107 | 4 | 0 | 1 | 188513 | 2026-12-17 |
| 274 | [coder/xum](https://github.com/coder/xum) | npm | 227 | 147 | 4 | 0 | 1 | 2083 | 2026-12-12 |
| 275 | [better-auth/better-auth](https://github.com/better-auth/better-auth) | npm | 241 | 200 | 4 | 0 | 1 |  | 2026-12-16 |
| 276 | [EthanYoQ/Pagekin](https://github.com/EthanYoQ/Pagekin) | npm | 125 | 71 | 4 | 1 | 0 | 3335 | 2026-12-12 |
| 277 | [nicolargo/glances](https://github.com/nicolargo/glances) | pypi | 29 | 5 | 4 | 0 | 0 | 34112 | 2026-12-12 |
| 278 | [DEEIX-AI/cpui](https://github.com/DEEIX-AI/cpui) | cargo | 47 | 11 | 4 | 0 | 0 | 2130 | 2026-12-12 |
| 279 | [vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop) | cargo | 73 | 26 | 4 | 0 | 0 | 28994 | 2026-12-12 |
| 280 | [harry0703/MoneyPrinterTurbo](https://github.com/harry0703/MoneyPrinterTurbo) | pypi | 37 | 27 | 4 | 0 | 0 | 149155 | 2026-12-12 |
| 281 | [golang/go](https://github.com/golang/go) | go | 37 | 27 | 4 | 0 | 0 | 139473 | 2026-12-16 |
| 282 | [Gentleman-Programming/engram](https://github.com/Gentleman-Programming/engram) | go | 58 | 35 | 4 | 0 | 0 |  | 2026-12-16 |
| 283 | [jenkins-x/jx](https://github.com/jenkins-x/jx) | go | 89 | 47 | 4 | 0 | 0 | 4693 | 2026-12-13 |
| 284 | [cwuom/NeriPlayer](https://github.com/cwuom/NeriPlayer) | maven | 90 | 51 | 4 | 0 | 0 | 4931 | 2026-12-13 |
| 285 | [drakkan/sftpgo](https://github.com/drakkan/sftpgo) | go | 180 | 69 | 4 | 0 | 0 | 12942 | 2026-12-13 |
| 286 | [chenhg5/cc-connect](https://github.com/chenhg5/cc-connect) | go | 118 | 82 | 4 | 0 | 0 | 16650 | 2026-12-12 |
| 287 | [wiremock/wiremock](https://github.com/wiremock/wiremock) | maven | 73 | 30 | 5 | 22 | 44 | 7468 | 2026-12-15 |
| 288 | [zyronon/TypeWords](https://github.com/zyronon/TypeWords) | npm | 29 | 25 | 5 | 0 | 39 |  | 2026-12-17 |
| 289 | [lima-vm/lima](https://github.com/lima-vm/lima) | go | 390 | 122 | 5 | 0 | 28 | 22656 | 2026-12-13 |
| 290 | [fastify/fastify](https://github.com/fastify/fastify) | npm | 53 | 33 | 5 | 1 | 27 | 37504 | 2026-12-12 |
| 291 | [electerm/electerm](https://github.com/electerm/electerm) | npm | 79 | 11 | 5 | 1 | 25 | 15855 | 2026-12-12 |
| 292 | [kestra-io/kestra](https://github.com/kestra-io/kestra) | maven | 180 | 84 | 5 | 0 | 23 | 30513 | 2026-12-14 |
| 293 | [yudaocode/yudao-ui-admin-vue3](https://github.com/yudaocode/yudao-ui-admin-vue3) | npm | 69 | 40 | 5 | 1 | 15 |  | 2026-12-17 |
| 294 | [supercorp-ai/supergateway](https://github.com/supercorp-ai/supergateway) | npm | 43 | 12 | 5 | 0 | 12 | 3063 | 2026-12-12 |
| 295 | [dundee/gdu](https://github.com/dundee/gdu) | go | 62 | 20 | 5 | 1 | 9 | 6278 | 2026-12-12 |
| 296 | [openai/openai-node](https://github.com/openai/openai-node) | npm | 27 | 25 | 5 | 0 | 9 |  | 2026-12-16 |
| 297 | [reflex-dev/reflex](https://github.com/reflex-dev/reflex) | pypi | 137 | 81 | 5 | 1 | 8 |  | 2026-12-16 |
| 298 | [google/adk-python](https://github.com/google/adk-python) | pypi | 35 | 34 | 5 | 0 | 8 |  | 2026-12-16 |
| 299 | [bitwarden/android](https://github.com/bitwarden/android) | maven | 93 | 33 | 5 | 2 | 7 | 9791 | 2026-12-13 |
| 300 | [GUI-for-Cores/GUI.for.SingBox](https://github.com/GUI-for-Cores/GUI.for.SingBox) | npm | 83 | 18 | 5 | 1 | 7 | 8244 | 2026-12-12 |
| 301 | [meta/jscodeshift](https://github.com/meta/jscodeshift) | npm | 21 | 18 | 5 | 1 | 6 |  | 2026-12-16 |
| 302 | [letta-ai/letta-code](https://github.com/letta-ai/letta-code) | npm | 43 | 19 | 5 | 1 | 5 | 4012 | 2026-12-12 |
| 303 | [getzep/graphiti](https://github.com/getzep/graphiti) | pypi | 22 | 22 | 5 | 1 | 5 |  | 2026-12-16 |
| 304 | [cure53/DOMPurify](https://github.com/cure53/DOMPurify) | npm | 32 | 19 | 5 | 0 | 5 | 17589 | 2026-12-12 |
| 305 | [frappe/helpdesk](https://github.com/frappe/helpdesk) | npm | 41 | 25 | 5 | 0 | 5 | 3546 | 2026-12-12 |
| 306 | [hypit-ai/hypit](https://github.com/hypit-ai/hypit) | npm | 30 | 21 | 5 | 0 | 4 | 33287 | 2026-12-12 |
| 307 | [EvoScientist/EvoScientist](https://github.com/EvoScientist/EvoScientist) | pypi | 32 | 27 | 5 | 0 | 3 | 5172 | 2026-12-13 |
| 308 | [cozystack/cozystack](https://github.com/cozystack/cozystack) | go | 234 | 144 | 5 | 0 | 3 | 2429 | 2026-12-14 |
| 309 | [schemathesis/schemathesis](https://github.com/schemathesis/schemathesis) | pypi | 14 | 13 | 5 | 4 | 2 | 3895 | 2026-12-12 |
| 310 | [gkjohnson/three-mesh-bvh](https://github.com/gkjohnson/three-mesh-bvh) | npm | 28 | 0 | 5 | 0 | 2 | 3632 | 2026-12-12 |
| 311 | [ArchiveBox/ArchiveBox](https://github.com/ArchiveBox/ArchiveBox) | pypi | 48 | 34 | 5 | 1 | 1 | 29216 | 2026-12-12 |
| 312 | [angr/angr](https://github.com/angr/angr) | pypi | 43 | 15 | 5 | 0 | 1 | 9506 | 2026-12-13 |
| 313 | [evcc-io/evcc](https://github.com/evcc-io/evcc) | go | 303 | 78 | 5 | 0 | 1 | 7733 | 2026-12-12 |
| 314 | [cargo-bins/cargo-binstall](https://github.com/cargo-bins/cargo-binstall) | cargo | 84 | 7 | 5 | 0 | 0 | 3014 | 2026-12-12 |
| 315 | [Lemxy/WinRust](https://github.com/Lemxy/WinRust) | cargo | 29 | 13 | 5 | 0 | 0 |  | 2026-12-16 |
| 316 | [FrigadeHQ/yogurt](https://github.com/FrigadeHQ/yogurt) | npm | 30 | 16 | 5 | 0 | 0 |  | 2026-12-16 |
| 317 | [casey/just](https://github.com/casey/just) | cargo | 38 | 19 | 5 | 0 | 0 |  | 2026-12-16 |
| 318 | [zizmorcore/zizmor](https://github.com/zizmorcore/zizmor) | cargo | 54 | 27 | 5 | 0 | 0 | 7312 | 2026-12-16 |
| 319 | [zed-industries/gpui](https://github.com/zed-industries/gpui) | cargo | 159 | 30 | 5 | 0 | 0 | 6620 | 2026-12-12 |
| 320 | [akitaonrails/ai-memory](https://github.com/akitaonrails/ai-memory) | cargo | 89 | 36 | 5 | 0 | 0 | 17015 | 2026-12-14 |
| 321 | [ELY-Open-Source/ElyOffice](https://github.com/ELY-Open-Source/ElyOffice) | cargo | 93 | 48 | 5 | 0 | 0 | 2088 | 2026-12-12 |
| 322 | [pola-rs/polars](https://github.com/pola-rs/polars) | cargo | 169 | 51 | 5 | 0 | 0 | 40846 | 2026-12-14 |
| 323 | [go-musicfox/go-musicfox](https://github.com/go-musicfox/go-musicfox) | go | 117 | 57 | 5 | 0 | 0 | 2697 | 2026-12-12 |
| 324 | [inkeep/openknowledge](https://github.com/inkeep/openknowledge) | npm | 228 | 156 | 5 | 0 | 0 |  | 2026-12-16 |
| 325 | [gastownhall/beads](https://github.com/gastownhall/beads) | go | 290 | 181 | 5 | 0 | 0 | 29637 | 2026-12-13 |

## Triaged — do not re-check

| repository | eco | verdict | why |
|---|---|---|---|
| NVIDIA/NOCA | go | no PR — blocked | deps-watch scan #26: 232 advisories / 103 packages; repo policy collaborators_only; needs separate scoped work |
| Ray-lea/Argus | cargo | no PR — blocked | deps-watch scan #24: 5 unmaintained advisories remain after gpui-kit 1.1.0; repo policy collaborators_only blocks PR creation |
| HuhDept/WinRust | cargo | PR #2173 | deps-watch scan #25: ed25519-dalek 3.0/curve25519-dalek 5.1.0 clears RUSTSEC-2026-0620; 5->4 advisories, rest unmaintained |
| D-Robotics/moss | npm | PR #203 | deps-watch scan #27: 16->0 advisories; eslint/typescript-eslint bump pulls minimatch 11; typecheck/lint pass |
| AlexsJones/llmfit | npm | PR #1487 | deps-watch scan #23: split after review to llmfit-web only; web toolchain majors + allowedHosts fix; targeted web scan 33 advisories on 14 packages → 0; npm ci, 43 tests and build pass; Cargo.lock removed, Rust updates deferred to separate targeted follow-up; awaiting re-review |
| zed-industries/gpui | cargo | PR #977 | deps-watch scan: Cargo.lock-only refresh, 42->25 outdated; 5 unmaintained advisories remain with no fixed releases |
| longbridge/gpui-kit | cargo | PR #5106 | deps-watch scan #22: 18 advisories cleared (62->44), 45->40 packages, outdated 91->67; Astro/Vite/Cargo locks, 44 remain mostly unmaintained |
| rokartur/rscode | cargo | PR #1648 | deps-watch scan #21: cargo update compatible lock refresh; 6 unmaintained advisories remain without fixed releases |
| gkjohnson/three-mesh-bvh | npm | PR #1058 | dev advisory refresh 7 -> 2 by npm update, then jsdom 26->31.3.0 + puppeteer 25->26.3.0 clears parse5 and zod -> 0; tests 31508 passed |
| hairyhenderson/gomplate | go | PR #3054 closed | owner hairyhenderson: brotli is not compiled into gomplate; govulncheck clean; closed as invalid — do not re-open |
| JuliusBrussee/caveman | go | PR #1725 | gobwas/ws 1.5.0 -> 1.6.1 only (go.mod/go.sum); GO-2026-7150; 4 -> 3 vulnerable overall, rest already covered by #1692/#1691, #1700, #1701 |
| NASA-AMMOS/3DTilesRendererJS | npm | PR #1844 | semver 6.3.1 -> 6.3.2 and colord 2.9.3 -> 2.14.1 (lockfile only); GHSA-rfgr-cjwv-66j6, GHSA-2wm5-q62r-hmrv; vulnerable 2 -> 0; npm test 787 passed |
| physicsdolphin/nv-uefi-unlocker | cargo | PR #353 | rustix 1.1.5 -> 1.1.6 (Cargo.lock only); RUSTSEC-2026-0486; vulnerable 1 -> 0; cargo xt passes |
| danbooru/danbooru | npm | PR #7328 | minimatch 11.0.9 -> 11.0.19 (lockfile only, dev); GHSA-3924-r96c-gp9w low; vulnerable 1 -> 0 |
| GitTools/GitVersion | npm | PR #5609 | npm overrides: glob 14.0.3 -> 14.0.6, minimatch 11.0.2 -> 11.0.10, semver 7.8.5 -> 7.8.6; vulnerable 3 -> 0 |
| projectdiscovery/nuclei | go | PR #9060 | gobwas/ws 1.5.0 -> 1.6.1 only (GO-2026-7150), issue #9070; dropped unused go-sdk bump after dwisiswant0 review; vulnerable 2 -> 1; closed by maintainer: nuclei does not import the affected wsflate package, so not affected |
| TauricResearch/TradingAgents | npm | PR #1801 | cross-spawn 7.0.6 → 7.1.2 via `npm update` (3 lockfile lines); GHSA-ghv9-86vm-4v8m critical + 2 high; 1 → 0 vulnerable |
| huginn/huginn | rubygems | skip | re-scan by deps-watch 1.123.1: 0 vulnerable (summary in summaries.json is stale) |
| coreui/coreui-free-react-admin-template | npm | skip | re-scan by deps-watch 1.123.1: 0 vulnerable (summary is stale) |
| 99designs/gqlgen | go+npm | skip | re-scan: 6 vulnerable — @apollo/gateway critical, @apollo/server, @apollo/composition, minimatch, yaml, edwards25519; several direct npm deps → not a clean single bump |
| livekit/livekit | go | PR #5373 | golang.org/x/net v0.63.0 → v0.65.0 (GO-2026-7051/7052); 1 → 0 vulnerable; outdated 65 → 61 |
| koajs/koa | npm | skip | semver 7.7.2 fixable (7.8.6), but glob 7.2.3 via rimraf ^7.1.3 is fixed only in glob 14.0.6 (major) → not a clean lock bump |
| jsdom/jsdom | npm | skip | glob 13.0.7 via test-exclude ^13.0.6 is fixed only in glob 14.0.6 (major) → not a clean lock bump |
| authelia/authelia | go | skip | the v0.56.0 x/net finding comes from the nested internal/suites/example/compose/authelia/resources/go.mod (dev tools), which already has `replace golang.org/x/net => v0.65.0`; root go.mod is on v0.65.0 |
| Renhuai123/ziwei-doushu | npm | skip (for now) | semver 7.8.5 → 7.8.6 fixable; i18next 23.16.8 via iztro ^23.5.1 is fixed only in 26.3.4 (major) → not a clean lock bump |
| elysia395/dsh-wallpaper-engine | npm | skip | repo-openness: issue-link-required (has package-lock.json, 2 vulnerable) |
| [ClickHouse/clickhouse-go](https://github.com/ClickHouse/clickhouse-go) | go | PR #2371 | golang.org/x/net v0.63.0 → v0.65.0 (GO-2026-7051/7052); 1 → 0 vulnerable |
| palxiao/poster-design | npm | skip | noisy: dozens of vulnerable packages (38 at scan) and 621 targets — too broad for a focused PR |
| trailhq/Trail-Code | npm | skip | after `npm update semver` the remaining tar 7.5.24 (22 advisories) is fixed only in tar 8.x — major |
| ollm/OpenComic | npm | skip | glob 7.2.3 + tar 7.5.24 are dev transitive; no non-breaking fix |
| jsdoc/jsdoc | npm | skip | glob/minimatch/semver/tar all transitive; `npm update` fixed only semver |
| darkroomengineering/lenis | npm | skip | bun.lock — deps-watch does not parse it |
| FxEmbed/FxEmbed | npm | skip | 16 vulnerable, all indirect, Renovate-managed |
| pipecat-ai/pipecat | pypi | skip | uv.lock unsupported → findings come from pyproject ranges |
| Misakago/langcore-live2d-studio | npm | skip | repo-openness: issue-link-required |
| Javis603/token-monitor | npm | skip | repo-openness: issue-link-required |
| mwilliamson/mammoth.js | npm | skip | PR template says PRs are not accepted → issue #496 opened instead |
| quic-go/quic-go | go | skip | false positive: integrationtests/gomodvendor/go.mod requires v0.21.0 with replace ../../ |
| vega/vega | npm | skip | gated: policy-bot, external-merged-ratio |
| slackapi/node-slack-sdk | npm | skip | gated: cla-required, external-merged-ratio |
| node-red/node-red | npm | skip | gated: base-branch, cla-required, external-merged-ratio |
| buefy/buefy | npm | skip | issue-link-required + base-branch |
| microsoft/playwright | npm | skip | gated: cla-required, external-merged-ratio |
| google/adk-go | go | skip | gated: base-branch, cla-required |
| kalil0321/reverse-api-engineer | pypi | PR #331 | deps-watch scan #30: brotli>=1.0.0 -> >=1.2.1 in examples/ashby/requirements.txt clears GHSA-2qfp-q593-8484 + GHSA-5v8v-66v8-mwm7 + PYSEC-2026-4322; vulnerable 1 -> 0; uv lock resolves 1.2.1 |
| tiann/iDroid | go | PR #5410 | deps-watch scan #31: gopkg.in/yaml.v3 pseudo-version -> v3.0.1 in tools/fwprep clears GHSA-hp87-p4gw-j4gq; vulnerable 1 -> 0; go mod verify; DCO sign-off |
| onlook-dev/onlook | npm | PR #3505 | deps-watch scan #33: parse5 8.0.1 -> 8.1.1, semver ~7.7.3 -> ~7.8.6, vite ^7.3.6 -> ^7.3.8 in apps/studio clears 8 advisories on 3 dev packages; vulnerable 3 -> 0; lockfile + compliance + empty changeset |
| tediousjs/node-mssql | npm | PR #2016 | deps-watch scan #34: npm audit fix lockfile refresh; tedious 19.2.2 -> 20.6.0 clears direct GHSA-2mw9-3rwf-qwcg; es-toolkit and micromatch also cleared; vulnerable packages 6 -> 3 (remaining dev-only); npm test 649 passing; closed by maintainer: lockfile has no effect on consumers, Dependabot handles updates |
| rust-glancer/rust-glancer | cargo+npm | PR #353 | deps-watch scan #38: 86 advisories on 25 packages, 52 outdated; npm audit fix in editors/code (lockfile only) -> npm audit 39→18, deps-watch 25 advisories/13 vulnerable packages; extension checks pass; remaining Cargo/test-fixture/deeper npm findings; opened at repo owner explicit request despite AGENTS policy |
| renovatebot/renovate | npm | PR #49334 | deps-watch scan #39: direct minimatch 11.0.22→11.0.31 for GHSA-p9q2-3w37-w9wr; narrow release-age exclusions; 166→165 advisories; pnpm check passes; CLA signed; ready for review |
| aquasecurity/trivy | pypi | PR #12088 | deps-watch scan #40: docs/build MkDocs requirements refresh; mkdocs-material 9.7.0→9.8.3; targeted docs scan 22 advisories on 9 packages → 0; uv pip check and mkdocs build --strict pass; CLA signed; workflows awaiting maintainer approval |
| ahujasid/mcp-for-blender | pypi | PR #520 | New Year refresh: uv lock --upgrade, uv.lock only; mcp 1.29→1.30, pyjwt 2.13→2.15.1, starlette 0.46→1.7/1.11.2, h11/idna/python-dotenv/anyio/certifi refreshed; deps-watch 33 advisories on 8 packages → 0; uv check/sync pass, pytest 986 passed/98 skipped/2 pre-existing Windows failures; no CLA/CI configured |

## Next scan shortlist — 2026-12-24

Fresh deps-watch checks of untriaged candidates; all are marked open by repo-openness.

| repository | eco | fresh scan | repo-openness caveats | note |
|---|---|---|---|---|
| [onlook-dev/onlook](https://github.com/onlook-dev/onlook) | npm | 62 deps; 3 vulnerable packages / 8 advisories (parse5, semver, vite) | external-merged-ratio | primary next target; active app |
| [n8n-io/nod](https://github.com/n8n-io/nod) | npm | 112 deps; 1 vulnerable package / 23 advisories (tar 7.5.23) | issue-link-required, external-merged-ratio | big advisory count in one package; open an issue first |
| [downshift-js/downshift](https://github.com/downshift-js/downshift) | npm | 51 deps; 1 vulnerable package / 1 advisory (rollup 4.57.1) | external-merged-ratio | small backup; broad npm update surfaced more advisories, so use targeted bumps |

FreeTubeApp/FreeTube was fresh-scanned at 0 advisories and removed from consideration.

## Openness spot-checks — open, not attempted yet

From `repo-openness.mjs <owner/repo> --json` (2026-12-18). `open` is not a guarantee,
but it is the first filter; the reasons column lists the remaining caveats.

| repository | eco | repo-openness verdict |
|---|---|---|
| 99designs/gqlgen | go | open; base-branch, external-merged-ratio |
| cert-manager/cert-manager | go | open; external-merged-ratio |
| Intervention/image | composer | open; external-merged-ratio |
| KnpLabs/snappy | composer | open; external-merged-ratio |
| cakephp/cakephp | composer | open; invitation-mentioned, external-merged-ratio |
| danger/danger | rubygems | open; external-merged-ratio |
| omniauth/omniauth | rubygems | open; external-merged-ratio |

See also: [SUBMISSIONS.md](SUBMISSIONS.md) (status page), [submissions.json](../submissions.json)
(the record of PRs/issues opened), [CI-RECIPES.md](../CI-RECIPES.md), [README.md](../README.md).

## Promotion PRs (directory listings)

| PR | what |
|---|---|
| [yzfly/Awesome-MCP-ZH#1730](https://github.com/yzfly/Awesome-MCP-ZH/pull/1730) | listing deps-watch in the Chinese MCP directory (🔒 安全与分析, 7.9k★ repo); links the Chinese docs |
| [punkpeye/awesome-mcp-servers#23669](https://github.com/punkpeye/awesome-mcp-servers/pull/23669) | listing deps-watch in the biggest MCP directory (Developer Tools, 99k★ repo); Glama badge backlink added to README (5496010) |
