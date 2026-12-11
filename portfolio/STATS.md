# Статистика сканов Top-100 (deps-watch)

Снимок: 2026-12-11T12:05 UTC. Источник — MD-отчёты в этом каталоге.

## Общее

| Показатель | Значение |
|---|---:|
| Проектов просканировано | 132 |
| Клон/скан не удался | 0 |
| Зависимостей всего | 18084 |
| Устаревших | 11615 |
| Уязвимых пакетов | 2221 |
| Advisory critical | 450 |
| Advisory high | 3226 |
| Advisory moderate | 3374 |
| Advisory low | 894 |
| Ошибок инструмента | 452 |

Предупреждение: отчёт различает прямые и транзитивные зависимости, но **не различает
production и development** (deps-watch#3), поэтому advisory из тестового тулинга попадают
в общую сумму. Для решения «куда идти с PR» нужна отдельная сверка по манифестам.

## По экосистемам

| Экосистема | Проектов | Зависимостей | Уязвимых пакетов | critical | high |
|---|---:|---:|---:|---:|---:|
| npm | 36 | 6671 | 713 | 162 | 1055 |
| pypi | 22 | 2462 | 361 | 112 | 966 |
| cargo | 12 | 3396 | 667 | 112 | 680 |
| go | 10 | 1145 | 82 | 15 | 115 |
| cpp | 2 | 361 | 41 | 12 | 101 |
| rubygems | 8 | 615 | 69 | 12 | 83 |
| maven | 16 | 1265 | 86 | 20 | 73 |
| composer | 8 | 663 | 66 | 3 | 74 |
| pub | 8 | 990 | 115 | 2 | 63 |
| nuget | 8 | 516 | 21 | 0 | 16 |
| ? | 2 | 0 | 0 | 0 | 0 |

## Самые частые уязвимые пакеты

Пакет считается один раз на проект; «advisory» — сколько записей найдено в отчётах.

| Пакет | Версия | Проектов | Advisory | Худшая severity |
|---|---|---:|---:|---|
| cross-spawn | 7.0.6 | 23 | 64 | CRITICAL |
| css-what | 6.2.2 | 6 | 18 | MODERATE |
| cross-spawn | 7.0.3 | 5 | 13 | CRITICAL |
| minimatch | 10.2.5 | 5 | 10 | MODERATE |
| tinypool | 1.1.1 | 5 | 10 | CRITICAL |
| extract-zip | 2.0.1 | 5 | 10 | HIGH |
| minimatch | 10.2.6 | 5 | 10 | MODERATE |
| picomatch | 2.3.1 | 5 | 8 | HIGH |
| ws | 8.21.0 | 5 | 5 | HIGH |
| proxy-addr | 2.0.7 | 5 | 5 | CRITICAL |
| brace-expansion | 1.1.11 | 4 | 22 | HIGH |
| @modelcontextprotocol/sdk | 1.29.0 | 4 | 18 | HIGH |
| js-yaml | 4.1.1 | 4 | 14 | HIGH |
| minimatch | 3.1.2 | 4 | 10 | HIGH |
| lodash | 4.17.21 | 4 | 6 | HIGH |
| zod | 4.4.3 | 4 | 4 | HIGH |
| source-map-js | 1.2.1 | 4 | 4 | HIGH |
| glob | 7.2.3 | 4 | 4 | MODERATE |
| Pillow | 10.0.0 | 3 | 72 | CRITICAL |
| tar | 7.5.22 | 3 | 49 | HIGH |
| brace-expansion | 1.1.12 | 3 | 17 | HIGH |
| nanoid | 3.3.11 | 3 | 9 | HIGH |
| browserslist | 4.28.1 | 3 | 6 | HIGH |
| flatted | 3.3.3 | 3 | 6 | HIGH |
| vite | 7.3.6 | 3 | 5 | HIGH |

## Проекты по риску (critical + high)

| Проект | Экосистема | deps | устарело | уязвимых | crit | high | ошибок |
|---|---|---:|---:|---:|---:|---:|---:|
| Shubhamsaboo/awesome-llm-apps | pypi | 478 | 405 | 198 | 48 | 511 | 0 |
| oven-sh/bun | cargo | 793 | 527 | 252 | 69 | 388 | 118 |
| vercel/next.js | npm | 1097 | 865 | 133 | 57 | 166 | 18 |
| astral-sh/uv | cargo | 514 | 369 | 57 | 15 | 126 | 0 |
| AUTOMATIC1111/stable-diffusion-webui | pypi | 39 | 32 | 11 | 13 | 93 | 0 |
| ruvnet/RuView | cargo | 268 | 164 | 80 | 14 | 91 | 73 |
| shadcn-ui/ui | npm | 226 | 183 | 40 | 10 | 90 | 0 |
| nexu-io/open-design | npm | 95 | 74 | 14 | 12 | 87 | 1 |
| react/react | npm | 364 | 279 | 73 | 16 | 79 | 9 |
| supabase/supabase | npm | 518 | 414 | 29 | 11 | 83 | 0 |
| ggml-org/llama.cpp | cpp | 151 | 104 | 21 | 11 | 79 | 0 |
| ollama/ollama | go | 138 | 85 | 39 | 11 | 69 | 0 |
| nodejs/node | npm | 226 | 127 | 51 | 5 | 69 | 3 |
| open-webui/open-webui | npm | 272 | 191 | 41 | 9 | 61 | 0 |
| langchain-ai/langchain | pypi | 43 | 41 | 7 | 10 | 55 | 0 |
| deepseek-ai/deepseek-harness | npm | 222 | 135 | 30 | 3 | 58 | 1 |
| langflow-ai/langflow | pypi | 352 | 255 | 33 | 11 | 46 | 0 |
| Comfy-Org/ComfyUI | pypi | 20 | 17 | 6 | 5 | 50 | 0 |
| debpalash/VoiceStudio | pypi | 230 | 154 | 18 | 6 | 47 | 0 |
| infiniflow/ragflow | pypi | 542 | 354 | 44 | 3 | 45 | 1 |
| openclaw/openclaw | npm | 341 | 171 | 23 | 2 | 46 | 1 |
| firecrawl/firecrawl | npm | 206 | 148 | 13 | 5 | 42 | 1 |
| ccch1mneyyy/dsh-Go | pub | 91 | 49 | 21 | 1 | 44 | 2 |
| anthropics/skills | pypi | 6 | 6 | 2 | 5 | 38 | 0 |
| microsoft/markitdown | pypi | 9 | 8 | 2 | 5 | 37 | 0 |
| maybe-finance/maybe | rubygems | 14 | 13 | 35 | 6 | 35 | 0 |
| microsoft/vscode | npm | 450 | 317 | 40 | 3 | 36 | 1 |
| immich-app/immich | npm | 350 | 254 | 26 | 3 | 35 | 2 |
| paperclipai/paperclip | npm | 201 | 158 | 25 | 2 | 33 | 0 |
| blueimp/jQuery-File-Upload | composer | 9 | 9 | 22 | 3 | 25 | 0 |
| jekyll/jekyll | rubygems | 16 | 15 | 4 | 4 | 24 | 0 |
| google-gemini/gemini-cli | npm | 181 | 143 | 32 | 4 | 22 | 0 |
| spring-projects/spring-boot | maven | 60 | 20 | 16 | 5 | 21 | 15 |
| bannedbook/fanqiang | maven | 137 | 98 | 19 | 10 | 15 | 7 |
| microsoft/TypeScript | go | 73 | 38 | 3 | 1 | 24 | 2 |
| n8n-io/n8n | npm | 370 | 285 | 14 | 1 | 24 | 1 |
| pbakaus/impeccable | cargo | 81 | 70 | 13 | 6 | 19 | 0 |
| Chalarangelo/30-seconds-of-code | npm | 24 | 15 | 21 | 4 | 20 | 0 |
| react/react-native | cpp | 210 | 169 | 20 | 1 | 22 | 6 |
| excalidraw/excalidraw | npm | 116 | 92 | 6 | 5 | 17 | 0 |
| nextlevelbuilder/ui-ux-pro-max-skill | pypi | 22 | 19 | 10 | 3 | 19 | 0 |
| rails/rails | rubygems | 55 | 45 | 23 | 2 | 19 | 0 |
| anomalyco/opencode | npm | 280 | 172 | 10 | 0 | 20 | 1 |
| trekhleb/javascript-algorithms | npm | 11 | 5 | 12 | 1 | 19 | 0 |
| elastic/elasticsearch | maven | 221 | 170 | 19 | 2 | 17 | 9 |
| farion1231/cc-switch | cargo | 133 | 110 | 44 | 3 | 16 | 0 |
| symfony/symfony | composer | 149 | 141 | 22 | 0 | 18 | 1 |
| affaan-m/ECC | npm | 44 | 30 | 22 | 3 | 14 | 0 |
| fatedier/frp | go | 90 | 48 | 16 | 2 | 15 | 0 |
| laravel/framework | composer | 96 | 93 | 14 | 0 | 17 | 1 |
| AppFlowy-IO/AppFlowy | pub | 225 | 183 | 61 | 1 | 14 | 7 |
| dotnet/aspnetcore | nuget | 281 | 239 | 19 | 0 | 15 | 17 |
| thedotmack/claude-mem | npm | 154 | 104 | 14 | 2 | 13 | 1 |
| vuejs/vue | npm | 68 | 61 | 12 | 3 | 12 | 0 |
| bagisto/bagisto | composer | 70 | 40 | 3 | 0 | 14 | 0 |
| rust-lang/rust | cargo | 323 | 178 | 47 | 2 | 10 | 7 |
| langgenius/dify | pypi | 112 | 80 | 6 | 2 | 9 | 0 |
| rustdesk/rustdesk | cargo | 107 | 82 | 64 | 0 | 11 | 2 |
| iluwatar/java-design-patterns | maven | 43 | 36 | 7 | 2 | 8 | 1 |
| JetBrains/kotlin | maven | 286 | 167 | 13 | 1 | 8 | 56 |
| openai/codex | cargo | 270 | 194 | 33 | 0 | 8 | 0 |
| denoland/deno | cargo | 411 | 178 | 20 | 3 | 4 | 64 |
| NousResearch/hermes-agent | pypi | 252 | 158 | 10 | 1 | 6 | 0 |
| yt-dlp/yt-dlp | pypi | 5 | 4 | 2 | 0 | 7 | 0 |
| tauri-apps/tauri | cargo | 184 | 101 | 11 | 0 | 5 | 0 |
| clash-verge-rev/clash-verge-rev | npm | 149 | 40 | 18 | 0 | 4 | 0 |
| JuliusBrussee/caveman | go | 56 | 40 | 2 | 1 | 3 | 0 |
| concord-net/FlClash | pub | 187 | 71 | 15 | 0 | 3 | 0 |
| discourse/discourse | rubygems | 215 | 69 | 6 | 0 | 3 | 2 |
| kubernetes/kubernetes | go | 422 | 144 | 8 | 0 | 3 | 0 |
| Significant-Gravitas/AutoGPT | pypi | 253 | 146 | 5 | 0 | 3 | 0 |
| TauricResearch/TradingAgents | npm | 29 | 9 | 1 | 1 | 2 | 0 |
| huginn/huginn | rubygems | 31 | 5 | 1 | 0 | 2 | 0 |
| NationalSecurityAgency/ghidra | maven | 91 | 46 | 1 | 0 | 2 | 1 |
| termux/termux-app | maven | 17 | 12 | 2 | 0 | 2 | 0 |
| zed-industries/zed | cargo | 276 | 177 | 29 | 0 | 2 | 0 |
| earendil-works/pi | npm | 102 | 57 | 3 | 0 | 1 | 0 |
| flutter/flutter | pub | 191 | 50 | 2 | 0 | 1 | 3 |
| microsoft/playwright | npm | 134 | 73 | 1 | 0 | 1 | 0 |
| PowerShell/PowerShell | nuget | 66 | 40 | 2 | 0 | 1 | 6 |
| qier222/YesPlayMusic | pub | 26 | 14 | 2 | 0 | 1 | 0 |
| stablyai/orca | npm | 234 | 131 | 3 | 0 | 1 | 1 |
| syncthing/syncthing | go | 108 | 45 | 2 | 0 | 1 | 0 |
| 2dust/v2rayN | nuget | 26 | 5 | 0 | 0 | 0 | 0 |
| 2dust/v2rayNG | maven | 34 | 7 | 0 | 0 | 0 | 0 |
| addyosmani/agent-skills | npm | 0 | 0 | 0 | 0 | 0 | 0 |
| anthropics/claude-code | npm | 0 | 0 | 0 | 0 | 0 | 0 |
| browser-use/browser-use | pypi | 10 | 5 | 0 | 0 | 0 | 0 |
| composer/composer | composer | 27 | 12 | 0 | 0 | 0 | 0 |
| coollabsio/coolify | composer | 83 | 31 | 1 | 0 | 0 | 0 |
| DietrichGebert/ponytail | npm | 0 | 0 | 0 | 0 | 0 | 0 |
| EXTRA-QUEUE | null | 0 | 0 | 0 | 0 | 0 | 0 |
| fastlane/fastlane | rubygems | 23 | 17 | 0 | 0 | 0 | 0 |
| filamentphp/filament | composer | 151 | 71 | 0 | 0 | 0 | 2 |
| files-community/Files | nuget | 47 | 21 | 0 | 0 | 0 | 0 |
| garrytan/gstack | npm | 22 | 9 | 0 | 0 | 0 | 0 |
| gedoor/legado | maven | 0 | 0 | 0 | 0 | 0 | 0 |
| gin-gonic/gin | go | 32 | 24 | 2 | 0 | 0 | 0 |
| github/spec-kit | pypi | 9 | 8 | 0 | 0 | 0 | 0 |
| gkd-kit/gkd | maven | 87 | 42 | 0 | 0 | 0 | 3 |
| gohugoio/hugo | go | 187 | 97 | 2 | 0 | 0 | 0 |
| golang/go | go | 24 | 15 | 6 | 0 | 0 | 0 |
| Graphify-Labs/graphify | pypi | 35 | 34 | 1 | 0 | 0 | 0 |
| harry0703/MoneyPrinterTurbo | pypi | 34 | 25 | 4 | 0 | 0 | 0 |
| hiddify/hiddify-app | pub | 88 | 60 | 0 | 0 | 0 | 0 |
| Homebrew/brew | rubygems | 0 | 0 | 0 | 0 | 0 | 0 |
| huiyadanli/RevokeMsgPatcher | nuget | 0 | 0 | 0 | 0 | 0 | 0 |
| jellyfin/jellyfin | nuget | 78 | 46 | 0 | 0 | 0 | 0 |
| junegunn/fzf | go | 15 | 10 | 2 | 0 | 0 | 0 |
| kdn251/interviews | maven | 0 | 0 | 0 | 0 | 0 | 0 |
| krahets/hello-algo | pypi | 7 | 7 | 1 | 0 | 0 | 0 |
| Leonxlnx/taste-skill | npm | 0 | 0 | 0 | 0 | 0 | 0 |
| localsend/localsend | pub | 122 | 84 | 14 | 0 | 0 | 0 |
| lysine-dev/okhttp | maven | 91 | 33 | 1 | 0 | 0 | 0 |
| macrozheng/mall | maven | 1 | 1 | 0 | 0 | 0 | 0 |
| mastodon/mastodon | rubygems | 261 | 55 | 0 | 0 | 0 | 1 |
| MisterBooo/LeetCodeAnimation | maven | 0 | 0 | 0 | 0 | 0 | 0 |
| morluto/rea | npm | 89 | 25 | 2 | 0 | 0 | 1 |
| mrdoob/three.js | npm | 16 | 5 | 0 | 0 | 0 | 0 |
| nextcloud/server | composer | 78 | 22 | 4 | 0 | 0 | 0 |
| Panniantong/Agent-Reach | pypi | 4 | 4 | 1 | 0 | 0 | 0 |
| PR-CANDIDATES | null | 0 | 0 | 0 | 0 | 0 | 0 |
| Predidit/Kazumi | pub | 60 | 43 | 0 | 0 | 0 | 0 |
| shadowsocks/shadowsocks-windows | nuget | 0 | 0 | 0 | 0 | 0 | 0 |
| ShareX/ShareX | nuget | 18 | 8 | 0 | 0 | 0 | 0 |
| sherlock-project/sherlock | pypi | 0 | 0 | 0 | 0 | 0 | 0 |
| Snailclimb/JavaGuide | npm | 14 | 7 | 0 | 0 | 0 | 0 |
| team-spotube/spotube | maven | 109 | 28 | 3 | 0 | 0 | 0 |
| topjohnwu/Magisk | maven | 88 | 43 | 5 | 0 | 0 | 3 |
| twbs/bootstrap | npm | 66 | 21 | 4 | 0 | 0 | 0 |
| ultraworkers/claw-code | cargo | 36 | 30 | 17 | 0 | 0 | 0 |
| ytdl-org/youtube-dl | pypi | 0 | 0 | 0 | 0 | 0 | 0 |

## Ограничения инструмента, встреченные при сканах

| Проблема | Встретилась | Issue |
|---|---:|---|
| registry metadata > лимита (vite, 39 МБ), пакет молча пропущен | 0 | [#2](https://github.com/webxed/deps-watch/issues/2) |
| npm-алиасы → 404 и пропуск проверки | 158 | [#4](https://github.com/webxed/deps-watch/issues/4) |
| нет разделения dev/production | везде | [#3](https://github.com/webxed/deps-watch/issues/3) |

## Неудавшиеся проекты

—
