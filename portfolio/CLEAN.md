# Clean repositories (whitelist)

Projects from the [deps-watch portfolio](README.md) where the scan found **no package with a known
advisory** at HEAD.

**Whitelist rule:** a repository is added to the whitelist (this catalog) when its scan is error-free:
the scan completed without errors (no scan failure, errors == 0), dependencies > 0, and zero packages with known advisories (OSV/GHSA/RustSec) in the scanned tree, transitive and dev dependencies included, at the scan date. "Clean" is a snapshot statement, not a safety verdict —
it says the scan completed without errors and no *known* advisory matched the scanned tree on the scan date. Outdated packages are shown
next to each entry and are not counted as problems; dev and transitive dependencies are included.
A project can turn up here one day and leave the catalog the next.

- Snapshot: 2027-01-02T10:32Z · deps-watch 1.131.0 · catalog generated 2027-01-02T10:32Z
- **210** of 1014 scanned repositories have no known advisories
- 15 of them are also fully up to date (no outdated dependencies)
- By ecosystem: npm 91 · maven 39 · pypi 23 · composer 13 · rubygems 11 · pub 11 · go 10 · nuget 6 · cargo 6

Filter, sort and inspect: [the board · clean page](https://webxed.github.io/deps-watch/clean.html).
The machine-readable form is [clean.json](clean.json). Corrections:
[open a data-correction issue](https://github.com/webxed/deps-watch/issues/new?template=data-correction.yml&labels=data-correction).

## No advisories at scan time

| Repository | Eco | Deps | Outdated | Stars | Scanned |
|---|---|---:|---:|---:|---|
| [Snailclimb/JavaGuide](https://github.com/Snailclimb/JavaGuide) | npm | 13 | 4 | 160,082 | 2026-12-17 |
| [github/spec-kit](https://github.com/github/spec-kit) | pypi | 9 | 8 | 157,666 | 2026-12-12 |
| [garrytan/gstack](https://github.com/garrytan/gstack) | npm | 23 | 9 | 146,559 | 2026-12-12 |
| [browser-use/browser-use](https://github.com/browser-use/browser-use) | pypi | 10 | 5 | 124,714 | 2026-12-17 |
| [2dust/v2rayN](https://github.com/2dust/v2rayN) | nuget | 26 | 4 | 124,157 | 2026-12-19 |
| [macrozheng/mall](https://github.com/macrozheng/mall) | maven | 1 | 1 | 85,136 | 2026-12-18 |
| [2dust/v2rayNG](https://github.com/2dust/v2rayNG) | maven | 34 | 9 | 68,859 | 2026-12-19 |
| [coollabsio/coolify](https://github.com/coollabsio/coolify) | composer | 57 | 23 | 68,857 | 2026-12-18 |
| [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | nuget | 78 | 46 | 61,143 | 2026-12-20 |
| [BaaRai/ARTEX](https://github.com/BaaRai/ARTEX) | go | 108 | 51 | 59,619 | 2026-12-13 |
| [prettier/prettier](https://github.com/prettier/prettier) | npm | 183 | 16 | 52,872 | 2026-12-14 |
| [MHSanaei/3x-ui](https://github.com/MHSanaei/3x-ui) | go | 182 | 33 | 52,436 | 2026-12-13 |
| [justjavac/wechat-miniapp-radar](https://github.com/justjavac/wechat-miniapp-radar) | npm | 25 | 4 | 51,110 | 2026-12-13 |
| [mastodon/mastodon](https://github.com/mastodon/mastodon) | rubygems | 199 | 27 | 50,977 | 2026-12-19 |
| [huginn/huginn](https://github.com/huginn/huginn) | rubygems | 31 | 4 | 50,952 | 2026-12-19 |
| [slidevjs/slidev](https://github.com/slidevjs/slidev) | npm | 4 | 1 | 50,002 | 2026-12-13 |
| [files-community/Files](https://github.com/files-community/Files) | nuget | 47 | 22 | 47,627 | 2026-12-20 |
| [Predidit/Kazumi](https://github.com/Predidit/Kazumi) | pub | 61 | 44 | 47,332 | 2026-12-20 |
| [ShareX/ShareX](https://github.com/ShareX/ShareX) | nuget | 18 | 11 | 42,858 | 2026-12-20 |
| [fastlane/fastlane](https://github.com/fastlane/fastlane) | rubygems | 23 | 18 | 42,731 | 2026-12-19 |
| [soxoj/maigret](https://github.com/soxoj/maigret) | pypi | 4 | 1 | 42,517 | 2026-12-16 |
| [gofiber/fiber](https://github.com/gofiber/fiber) | go | 20 | 0 ✓ | 41,244 | 2026-12-13 |
| [YunaiV/ruoyi-vue-pro](https://github.com/YunaiV/ruoyi-vue-pro) | maven | 5 | 5 | 41,235 | 2026-12-15 |
| [vuetifyjs/vuetify](https://github.com/vuetifyjs/vuetify) | npm | 1 | 1 | 41,063 | 2026-12-17 |
| [freeCodeCamp/devdocs](https://github.com/freeCodeCamp/devdocs) | rubygems | 5 | 2 | 39,764 | 2026-12-13 |
| [kovidgoyal/kitty](https://github.com/kovidgoyal/kitty) | pypi | 34 | 7 | 36,270 | 2026-12-16 |
| [lovell/sharp](https://github.com/lovell/sharp) | npm | 14 | 3 | 32,974 | 2026-12-16 |
| [521xueweihan/GitHub520](https://github.com/521xueweihan/GitHub520) | pypi | 4 | 1 | 30,914 | 2026-12-16 |
| [composer/composer](https://github.com/composer/composer) | composer | 21 | 9 | 29,606 | 2026-12-18 |
| [postcss/postcss](https://github.com/postcss/postcss) | npm | 20 | 6 | 29,004 | 2026-12-14 |
| [onlook-dev/onlook](https://github.com/onlook-dev/onlook) | npm | 4 | 3 | 28,824 | 2026-12-30 |
| [bagisto/bagisto](https://github.com/bagisto/bagisto) | composer | 49 | 29 | 28,719 | 2026-12-18 |
| [Automattic/mongoose](https://github.com/Automattic/mongoose) | npm | 8 | 2 | 27,440 | 2026-12-16 |
| [mihonapp/mihon](https://github.com/mihonapp/mihon) | maven | 121 | 11 | 26,665 | 2026-12-13 |
| [monicahq/monica](https://github.com/monicahq/monica) | composer | 64 | 8 | 26,178 | 2026-12-13 |
| [timqian/chinese-independent-blogs](https://github.com/timqian/chinese-independent-blogs) | npm | 1 | 1 | 24,885 | 2026-12-31 |
| [processing/p5.js](https://github.com/processing/p5.js) | npm | 13 | 5 | 24,660 | 2026-12-16 |
| [Vonng/ddia](https://github.com/Vonng/ddia) | pypi | 2 | 1 | 24,112 | 2026-12-12 |
| [guzzle/guzzle](https://github.com/guzzle/guzzle) | composer | 13 | 8 | 23,444 | 2026-12-13 |
| [ImranR98/Obtainium](https://github.com/ImranR98/Obtainium) | pub | 45 | 17 | 23,302 | 2026-12-13 |
| [FreeTubeApp/FreeTube](https://github.com/FreeTubeApp/FreeTube) | npm | 21 | 3 | 22,837 | 2026-12-28 |
| [react-grid-layout/react-grid-layout](https://github.com/react-grid-layout/react-grid-layout) | npm | 2 | 0 ✓ | 22,525 | 2026-12-16 |
| [avajs/ava](https://github.com/avajs/ava) | npm | 41 | 12 | 20,820 | 2026-12-16 |
| [amir1376/ab-download-manager](https://github.com/amir1376/ab-download-manager) | maven | 79 | 10 | 20,154 | 2026-12-14 |
| [11ty/buildawesome](https://github.com/11ty/buildawesome) | npm | 26 | 0 ✓ | 20,113 | 2026-12-16 |
| [APIJSON/APIJSON](https://github.com/APIJSON/APIJSON) | maven | 2 | 1 | 18,381 | 2026-12-13 |
| [commitizen/cz-cli](https://github.com/commitizen/cz-cli) | npm | 26 | 3 | 17,503 | 2026-12-13 |
| [meta/fresco](https://github.com/meta/fresco) | maven | 3 | 3 | 17,175 | 2026-12-14 |
| [MetrolistGroup/Metrolist](https://github.com/MetrolistGroup/Metrolist) | maven | 95 | 17 | 16,935 | 2026-12-13 |
| [KaringX/karing](https://github.com/KaringX/karing) | pub | 97 | 37 | 16,892 | 2026-12-13 |
| [cryptomator/cryptomator](https://github.com/cryptomator/cryptomator) | maven | 2 | 1 | 16,797 | 2026-12-13 |
| [bagisto/opensource-ecommerce-mobile-app](https://github.com/bagisto/opensource-ecommerce-mobile-app) | pub | 46 | 41 | 16,282 | 2026-12-13 |
| [kalil0321/reverse-api-engineer](https://github.com/kalil0321/reverse-api-engineer) | pypi | 38 | 27 | 16,021 | 2026-12-28 |
| [electerm/electerm](https://github.com/electerm/electerm) | npm | 37 | 13 | 16,016 | 2026-12-27 |
| [duplicati/duplicati](https://github.com/duplicati/duplicati) | nuget | 117 | 58 | 15,383 | 2026-12-14 |
| [scipy/scipy](https://github.com/scipy/scipy) | pypi | 1 | 1 | 15,378 | 2026-12-13 |
| [paperjs/paper.js](https://github.com/paperjs/paper.js) | npm | 1 | 1 | 15,282 | 2026-12-16 |
| [wanghongenpin/proxypin](https://github.com/wanghongenpin/proxypin) | pub | 37 | 14 | 14,790 | 2026-12-15 |
| [thunderbird/thunderbird-android](https://github.com/thunderbird/thunderbird-android) | maven | 148 | 37 | 14,486 | 2026-12-14 |
| [rolldown/rolldown](https://github.com/rolldown/rolldown) | cargo | 134 | 30 | 14,202 | 2026-12-13 |
| [python-pillow/Pillow](https://github.com/python-pillow/Pillow) | pypi | 4 | 3 | 14,169 | 2026-12-30 |
| [JoeanAmier/XHS-Downloader](https://github.com/JoeanAmier/XHS-Downloader) | npm | 19 | 10 | 13,819 | 2026-12-12 |
| [PHP-CS-Fixer/PHP-CS-Fixer](https://github.com/PHP-CS-Fixer/PHP-CS-Fixer) | composer | 32 | 20 | 13,588 | 2026-12-13 |
| [cfug/dio](https://github.com/cfug/dio) | pub | 31 | 30 | 12,835 | 2026-12-13 |
| [open-gsd/gsd-core](https://github.com/open-gsd/gsd-core) | npm | 27 | 19 | 12,736 | 2026-12-13 |
| [openfilm/openfilm](https://github.com/openfilm/openfilm) | npm | 13 | 11 | 12,528 | 2026-12-16 |
| [MorpheApp/morphe-manager](https://github.com/MorpheApp/morphe-manager) | maven | 59 | 11 | 12,251 | 2026-12-13 |
| [cloudflare/cloudflare-os](https://github.com/cloudflare/cloudflare-os) | npm | 81 | 27 | 12,249 | 2026-12-16 |
| [spencermountain/compromise](https://github.com/spencermountain/compromise) | npm | 10 | 7 | 12,178 | 2026-12-16 |
| [Shopify/liquid](https://github.com/Shopify/liquid) | rubygems | 2 | 2 | 11,989 | 2026-12-13 |
| [shirou/gopsutil](https://github.com/shirou/gopsutil) | go | 11 | 3 | 11,949 | 2026-12-12 |
| [pressly/goose](https://github.com/pressly/goose) | go | 122 | 2 | 11,914 | 2026-12-13 |
| [statsmodels/statsmodels](https://github.com/statsmodels/statsmodels) | pypi | 6 | 6 | 11,855 | 2026-12-14 |
| [CYQawa/YunX](https://github.com/CYQawa/YunX) | maven | 27 | 25 | 11,822 | 2026-12-13 |
| [homer-dashboard/homer](https://github.com/homer-dashboard/homer) | npm | 6 | 1 | 11,817 | 2026-12-28 |
| [Eynnzerr/TelemetryCleaner](https://github.com/Eynnzerr/TelemetryCleaner) | maven | 23 | 18 | 11,714 | 2026-12-13 |
| [KaringX/clashmi](https://github.com/KaringX/clashmi) | pub | 74 | 28 | 11,543 | 2026-12-13 |
| [HMCL-dev/HMCL](https://github.com/HMCL-dev/HMCL) | maven | 36 | 4 | 11,345 | 2026-12-14 |
| [ollama/ollama-python](https://github.com/ollama/ollama-python) | pypi | 13 | 8 | 10,854 | 2026-12-16 |
| [flame-engine/flame](https://github.com/flame-engine/flame) | pub | 125 | 64 | 10,853 | 2026-12-13 |
| [nvdriver/nvdriver](https://github.com/nvdriver/nvdriver) | cargo | 3 | 0 ✓ | 10,788 | 2026-12-14 |
| [foliojs/pdfkit](https://github.com/foliojs/pdfkit) | npm | 14 | 7 | 10,751 | 2026-12-27 |
| [AppIntro/AppIntro](https://github.com/AppIntro/AppIntro) | maven | 12 | 1 | 10,562 | 2026-12-13 |
| [py-pdf/pypdf](https://github.com/py-pdf/pypdf) | pypi | 1 | 1 | 10,353 | 2026-12-14 |
| [ruby-grape/grape](https://github.com/ruby-grape/grape) | rubygems | 7 | 5 | 10,007 | 2026-12-13 |
| [saadkamal/opensky](https://github.com/saadkamal/opensky) | npm | 5 | 2 | 9,937 | 2026-12-23 |
| [dellacmatt/WOW](https://github.com/dellacmatt/WOW) | npm | 4 | 1 | 9,881 | 2026-12-16 |
| [OpenFeign/feign](https://github.com/OpenFeign/feign) | maven | 26 | 10 | 9,797 | 2026-12-14 |
| [Sle2p/AniCh](https://github.com/Sle2p/AniCh) | pub | 31 | 23 | 9,754 | 2026-12-13 |
| [mattpocock/sandcastle](https://github.com/mattpocock/sandcastle) | npm | 3 | 1 | 9,694 | 2026-12-16 |
| [WebGoat/WebGoat](https://github.com/WebGoat/WebGoat) | maven | 4 | 0 ✓ | 9,551 | 2026-12-15 |
| [RSS-Bridge/rss-bridge](https://github.com/RSS-Bridge/rss-bridge) | composer | 3 | 1 | 9,426 | 2026-12-13 |
| [vercel-labs/ui](https://github.com/vercel-labs/ui) | npm | 26 | 21 | 9,367 | 2026-12-17 |
| [karatelabs/karate](https://github.com/karatelabs/karate) | maven | 20 | 4 | 9,037 | 2026-12-14 |
| [kelektiv/node-cron](https://github.com/kelektiv/node-cron) | npm | 2 | 0 ✓ | 8,962 | 2026-12-16 |
| [florisboard/florisboard](https://github.com/florisboard/florisboard) | maven | 61 | 40 | 8,882 | 2026-12-13 |
| [toly1994328/FlutterUnit](https://github.com/toly1994328/FlutterUnit) | pub | 73 | 54 | 8,844 | 2026-12-14 |
| [NomaDamas/k-skill](https://github.com/NomaDamas/k-skill) | npm | 7 | 4 | 8,787 | 2026-12-27 |
| [rorkai/App-Store-Connect-CLI](https://github.com/rorkai/App-Store-Connect-CLI) | go | 76 | 38 | 8,736 | 2026-12-12 |
| [JetBrains/thinkrail](https://github.com/JetBrains/thinkrail) | npm | 41 | 21 | 8,662 | 2026-12-16 |
| [simplezhli/flutter_deer](https://github.com/simplezhli/flutter_deer) | pub | 33 | 10 | 8,633 | 2026-12-13 |
| [bilalgursen/liquid-glass](https://github.com/bilalgursen/liquid-glass) | npm | 10 | 8 | 8,447 | 2026-12-26 |
| [symfony/finder](https://github.com/symfony/finder) | composer | 1 | 1 | 8,423 | 2026-12-14 |
| [shaka-project/shaka-player](https://github.com/shaka-project/shaka-player) | npm | 1 | 0 ✓ | 8,317 | 2026-12-16 |
| [GUI-for-Cores/GUI.for.SingBox](https://github.com/GUI-for-Cores/GUI.for.SingBox) | npm | 45 | 6 | 8,244 | 2026-12-28 |
| [n8n-io/nod](https://github.com/n8n-io/nod) | npm | 55 | 38 | 8,202 | 2026-12-29 |
| [firecrawl/firecrawl-mcp-server](https://github.com/firecrawl/firecrawl-mcp-server) | npm | 5 | 2 | 8,178 | 2026-12-27 |
| [webpack/webpack-dev-server](https://github.com/webpack/webpack-dev-server) | npm | 20 | 2 | 7,850 | 2026-12-17 |
| [awslabs/aidlc-workflows](https://github.com/awslabs/aidlc-workflows) | npm | 2 | 2 | 7,646 | 2026-12-16 |
| [WhiteBr1ck/agy-powertools](https://github.com/WhiteBr1ck/agy-powertools) | npm | 1 | 1 | 7,585 | 2026-12-15 |
| [nicotsx/zerobyte](https://github.com/nicotsx/zerobyte) | npm | 131 | 8 | 7,581 | 2026-12-12 |
| [github-changelog-generator/github-changelog-generator](https://github.com/github-changelog-generator/github-changelog-generator) | rubygems | 6 | 5 | 7,532 | 2026-12-13 |
| [internetarchive/openlibrary](https://github.com/internetarchive/openlibrary) | pypi | 56 | 39 | 7,059 | 2026-12-16 |
| [cowrie/cowrie](https://github.com/cowrie/cowrie) | pypi | 30 | 5 | 7,019 | 2027-01-02 |
| [Choices-js/Choices](https://github.com/Choices-js/Choices) | npm | 1 | 1 | 6,817 | 2026-12-16 |
| [melonjs/melonJS](https://github.com/melonjs/melonJS) | npm | 33 | 8 | 6,591 | 2026-12-29 |
| [pixlcore/xyops](https://github.com/pixlcore/xyops) | npm | 46 | 14 | 6,417 | 2026-12-16 |
| [newton-physics/newton](https://github.com/newton-physics/newton) | pypi | 1 | 1 | 6,310 | 2026-12-16 |
| [brookhong/Surfingkeys](https://github.com/brookhong/Surfingkeys) | npm | 8 | 5 | 6,238 | 2026-12-25 |
| [scenario-labs/skills](https://github.com/scenario-labs/skills) | pypi | 60 | 13 | 6,225 | 2026-12-14 |
| [css-doodle/css-doodle](https://github.com/css-doodle/css-doodle) | npm | 4 | 4 | 6,176 | 2026-12-12 |
| [totec448-spec/chat-on-steroids](https://github.com/totec448-spec/chat-on-steroids) | npm | 26 | 3 | 5,983 | 2026-12-14 |
| [VPN-Subcription-Links/ClashX-V2Ray-TopFreeProxy](https://github.com/VPN-Subcription-Links/ClashX-V2Ray-TopFreeProxy) | pypi | 2 | 1 | 5,981 | 2027-01-01 |
| [michael-denyer/pstack-claude](https://github.com/michael-denyer/pstack-claude) | npm | 1 | 1 | 5,955 | 2026-12-16 |
| [mscdex/ssh2](https://github.com/mscdex/ssh2) | npm | 2 | 0 ✓ | 5,839 | 2026-12-16 |
| [physicsdolphin/nv-uefi-unlocker](https://github.com/physicsdolphin/nv-uefi-unlocker) | cargo | 9 | 7 | 5,706 | 2026-12-25 |
| [phpseclib/phpseclib](https://github.com/phpseclib/phpseclib) | composer | 8 | 4 | 5,612 | 2026-12-13 |
| [Docile-Alligator/Infinity-For-Reddit](https://github.com/Docile-Alligator/Infinity-For-Reddit) | maven | 51 | 34 | 5,556 | 2026-12-13 |
| [dubzzz/fast-check](https://github.com/dubzzz/fast-check) | npm | 19 | 6 | 5,512 | 2026-12-16 |
| [Minglink/dsh-infinite-gen-5](https://github.com/Minglink/dsh-infinite-gen-5) | npm | 11 | 6 | 5,467 | 2026-12-16 |
| [erkamyaman/unslop-anything](https://github.com/erkamyaman/unslop-anything) | npm | 2 | 1 | 5,421 | 2026-12-16 |
| [Javis603/token-monitor](https://github.com/Javis603/token-monitor) | npm | 14 | 8 | 5,179 | 2026-12-29 |
| [rack/rack](https://github.com/rack/rack) | rubygems | 1 | 1 | 5,138 | 2026-12-13 |
| [cssnano/cssnano](https://github.com/cssnano/cssnano) | npm | 5 | 2 | 4,981 | 2026-12-16 |
| [autobrr/qui](https://github.com/autobrr/qui) | go | 188 | 64 | 4,980 | 2027-01-02 |
| [hafrey1/LunaTV-config](https://github.com/hafrey1/LunaTV-config) | npm | 1 | 1 | 4,771 | 2026-12-16 |
| [TheOdinProject/theodinproject](https://github.com/TheOdinProject/theodinproject) | rubygems | 93 | 44 | 4,724 | 2026-12-14 |
| [HolyArrs/HolyArrs](https://github.com/HolyArrs/HolyArrs) | go | 52 | 41 | 4,506 | 2026-12-12 |
| [octobox/octobox](https://github.com/octobox/octobox) | rubygems | 10 | 5 | 4,503 | 2026-12-13 |
| [cloudflare/kumo](https://github.com/cloudflare/kumo) | npm | 25 | 19 | 4,434 | 2026-12-16 |
| [LibrePDF/OpenPDF](https://github.com/LibrePDF/OpenPDF) | maven | 3 | 0 ✓ | 4,411 | 2026-12-13 |
| [elviscjn-cjn/antigravity-context-viewer](https://github.com/elviscjn-cjn/antigravity-context-viewer) | npm | 11 | 6 | 4,393 | 2026-12-27 |
| [sindresorhus/file-type](https://github.com/sindresorhus/file-type) | npm | 4 | 3 | 4,348 | 2026-12-16 |
| [euvl/vue-js-modal](https://github.com/euvl/vue-js-modal) | npm | 4 | 0 ✓ | 4,296 | 2026-12-14 |
| [pydata/xarray](https://github.com/pydata/xarray) | pypi | 3 | 3 | 4,271 | 2026-12-16 |
| [xmanrui/dsh-im](https://github.com/xmanrui/dsh-im) | npm | 19 | 15 | 4,260 | 2026-12-12 |
| [timgit/pg-boss](https://github.com/timgit/pg-boss) | npm | 17 | 5 | 4,252 | 2026-12-17 |
| [stumpy-dev/stumpy](https://github.com/stumpy-dev/stumpy) | pypi | 4 | 4 | 4,203 | 2026-12-17 |
| [home-assistant/android](https://github.com/home-assistant/android) | maven | 89 | 10 | 4,163 | 2026-12-14 |
| [acacode/swagger-typescript-api](https://github.com/acacode/swagger-typescript-api) | npm | 17 | 7 | 4,128 | 2027-01-01 |
| [spencermountain/spacetime](https://github.com/spencermountain/spacetime) | npm | 2 | 2 | 4,102 | 2026-12-16 |
| [MeteorDevelopment/meteor-client](https://github.com/MeteorDevelopment/meteor-client) | maven | 16 | 5 | 4,098 | 2026-12-14 |
| [Mangi-11/Eta](https://github.com/Mangi-11/Eta) | maven | 41 | 4 | 3,998 | 2026-12-13 |
| [ethereum/consensus-specs](https://github.com/ethereum/consensus-specs) | pypi | 9 | 0 ✓ | 3,984 | 2026-12-16 |
| [EhViewer-NekoInverter/EhViewer](https://github.com/EhViewer-NekoInverter/EhViewer) | maven | 6 | 6 | 3,920 | 2026-12-13 |
| [oxc-project/tsrs](https://github.com/oxc-project/tsrs) | cargo | 40 | 13 | 3,877 | 2026-12-16 |
| [symfony/yaml](https://github.com/symfony/yaml) | composer | 3 | 3 | 3,835 | 2026-12-14 |
| [jin-yufeng/mp-html](https://github.com/jin-yufeng/mp-html) | npm | 19 | 14 | 3,755 | 2026-12-12 |
| [laravel/boost](https://github.com/laravel/boost) | composer | 16 | 15 | 3,717 | 2026-12-14 |
| [openclaw/acpx](https://github.com/openclaw/acpx) | npm | 6 | 2 | 3,591 | 2026-12-16 |
| [liyupi/sql-generator](https://github.com/liyupi/sql-generator) | npm | 5 | 5 | 3,411 | 2026-12-16 |
| [coreui/coreui-free-vue-admin-template](https://github.com/coreui/coreui-free-vue-admin-template) | npm | 14 | 4 | 3,405 | 2026-12-27 |
| [zcreativelabs/react-simple-maps](https://github.com/zcreativelabs/react-simple-maps) | npm | 8 | 4 | 3,397 | 2026-12-17 |
| [zephir-lang/zephir](https://github.com/zephir-lang/zephir) | composer | 3 | 2 | 3,378 | 2026-12-16 |
| [ClickHouse/clickhouse-go](https://github.com/ClickHouse/clickhouse-go) | go | 59 | 24 | 3,370 | 2027-01-02 |
| [Legrandin/pycryptodome](https://github.com/Legrandin/pycryptodome) | pypi | 6 | 2 | 3,309 | 2026-12-13 |
| [vuejs/docs](https://github.com/vuejs/docs) | npm | 6 | 3 | 3,246 | 2027-01-01 |
| [PimpinPumpkin/Vela](https://github.com/PimpinPumpkin/Vela) | maven | 53 | 37 | 3,223 | 2026-12-13 |
| [DDDMUC/dsh-free-search](https://github.com/DDDMUC/dsh-free-search) | npm | 5 | 3 | 3,158 | 2026-12-12 |
| [sebhildebrandt/systeminformation](https://github.com/sebhildebrandt/systeminformation) | npm | 4 | 4 | 3,155 | 2026-12-13 |
| [apache/pdfbox](https://github.com/apache/pdfbox) | maven | 13 | 0 ✓ | 3,151 | 2026-12-13 |
| [bitfireAT/davx5-ose](https://github.com/bitfireAT/davx5-ose) | maven | 85 | 16 | 3,137 | 2026-12-14 |
| [googlemaps/google-maps-services-js](https://github.com/googlemaps/google-maps-services-js) | npm | 5 | 2 | 3,062 | 2026-12-16 |
| [snownico0722/PaperTodo](https://github.com/snownico0722/PaperTodo) | nuget | 8 | 2 | 3,023 | 2026-12-13 |
| [lklynet/aurral](https://github.com/lklynet/aurral) | npm | 45 | 8 | 3,001 | 2026-12-22 |
| [mc1arke/sonarqube-community-branch-plugin](https://github.com/mc1arke/sonarqube-community-branch-plugin) | maven | 8 | 3 | 2,938 | 2026-12-14 |
| [DP-Hridayan/aShellYou](https://github.com/DP-Hridayan/aShellYou) | maven | 96 | 10 | 2,906 | 2026-12-13 |
| [wickenico/WailBrew](https://github.com/wickenico/WailBrew) | npm | 17 | 4 | 2,899 | 2026-12-24 |
| [jesec/flood](https://github.com/jesec/flood) | npm | 132 | 75 | 2,879 | 2026-12-12 |
| [SabakiHQ/Sabaki](https://github.com/SabakiHQ/Sabaki) | npm | 24 | 3 | 2,813 | 2026-12-23 |
| [apache/fineract](https://github.com/apache/fineract) | maven | 30 | 11 | 2,787 | 2026-12-14 |
| [billchurch/webssh2](https://github.com/billchurch/webssh2) | npm | 12 | 7 | 2,784 | 2026-12-21 |
| [solana-foundation/solana-web3.js](https://github.com/solana-foundation/solana-web3.js) | npm | 14 | 8 | 2,783 | 2026-12-23 |
| [jo-duchan/tapflow](https://github.com/jo-duchan/tapflow) | npm | 60 | 33 | 2,750 | 2026-12-29 |
| [beercss/beercss](https://github.com/beercss/beercss) | npm | 1 | 1 | 2,665 | 2026-12-21 |
| [thednp/kute.js](https://github.com/thednp/kute.js) | npm | 8 | 0 ✓ | 2,660 | 2026-12-12 |
| [terryyin/lizard](https://github.com/terryyin/lizard) | npm | 10 | 4 | 2,640 | 2026-12-12 |
| [symfony/intl](https://github.com/symfony/intl) | composer | 2 | 2 | 2,623 | 2026-12-14 |
| [element-hq/element-x-android](https://github.com/element-hq/element-x-android) | maven | 110 | 29 | 2,599 | 2026-12-13 |
| [ta4j/ta4j](https://github.com/ta4j/ta4j) | maven | 3 | 2 | 2,559 | 2026-12-14 |
| [pac4j/pac4j](https://github.com/pac4j/pac4j) | maven | 38 | 5 | 2,542 | 2026-12-14 |
| [kubai087/kubai-icons](https://github.com/kubai087/kubai-icons) | npm | 34 | 12 | 2,503 | 2026-12-22 |
| [open-telemetry/opentelemetry-java](https://github.com/open-telemetry/opentelemetry-java) | maven | 59 | 17 | 2,497 | 2026-12-14 |
| [msasikanth/twine](https://github.com/msasikanth/twine) | maven | 112 | 15 | 2,492 | 2026-12-13 |
| [keepassxreboot/keepassxc-browser](https://github.com/keepassxreboot/keepassxc-browser) | npm | 1 | 1 | 2,476 | 2026-12-22 |
| [graphieros/vue-data-ui](https://github.com/graphieros/vue-data-ui) | npm | 2 | 1 | 2,458 | 2026-12-28 |
| [fastlane/Xcodeproj](https://github.com/fastlane/Xcodeproj) | rubygems | 5 | 4 | 2,442 | 2026-12-13 |
| [chhoumann/quickadd](https://github.com/chhoumann/quickadd) | npm | 9 | 4 | 2,436 | 2026-12-21 |
| [wasmi-labs/wasmi](https://github.com/wasmi-labs/wasmi) | cargo | 20 | 8 | 2,377 | 2026-12-24 |
| [cantools/cantools](https://github.com/cantools/cantools) | pypi | 4 | 4 | 2,360 | 2026-12-14 |
| [sandeco/reversa](https://github.com/sandeco/reversa) | npm | 5 | 3 | 2,360 | 2026-12-31 |
| [lusingander/serie](https://github.com/lusingander/serie) | cargo | 22 | 0 ✓ | 2,250 | 2026-12-13 |
| [kernalix7/winpodx](https://github.com/kernalix7/winpodx) | pypi | 3 | 1 | 2,234 | 2026-12-14 |
| [ActivityLauncher/ActivityLauncher](https://github.com/ActivityLauncher/ActivityLauncher) | maven | 37 | 25 | 2,225 | 2026-12-14 |
| [LawnchairLauncher/lawnicons](https://github.com/LawnchairLauncher/lawnicons) | maven | 36 | 1 | 2,218 | 2026-12-13 |
| [Aliothmoon/MAA-Meow](https://github.com/Aliothmoon/MAA-Meow) | maven | 53 | 12 | 2,085 | 2026-12-13 |
| [Sync-in/server](https://github.com/Sync-in/server) | npm | 88 | 37 | 2,074 | 2026-12-23 |
| [Yurii0307/yurikey](https://github.com/Yurii0307/yurikey) | npm | 1 | 1 | 2,017 | 2026-12-24 |
| [Niek/chatgpt-web](https://github.com/Niek/chatgpt-web) | npm | 2 | 0 ✓ | 2,005 | 2026-12-30 |
| [xpresstoparadise/coop-cli](https://github.com/xpresstoparadise/coop-cli) | go | 24 | 13 | 2 | 2026-12-17 |

## Also fully up to date

- [gofiber/fiber](https://github.com/gofiber/fiber) — go, 20 deps
- [react-grid-layout/react-grid-layout](https://github.com/react-grid-layout/react-grid-layout) — npm, 2 deps
- [11ty/buildawesome](https://github.com/11ty/buildawesome) — npm, 26 deps
- [nvdriver/nvdriver](https://github.com/nvdriver/nvdriver) — cargo, 3 deps
- [WebGoat/WebGoat](https://github.com/WebGoat/WebGoat) — maven, 4 deps
- [kelektiv/node-cron](https://github.com/kelektiv/node-cron) — npm, 2 deps
- [shaka-project/shaka-player](https://github.com/shaka-project/shaka-player) — npm, 1 deps
- [mscdex/ssh2](https://github.com/mscdex/ssh2) — npm, 2 deps
- [LibrePDF/OpenPDF](https://github.com/LibrePDF/OpenPDF) — maven, 3 deps
- [euvl/vue-js-modal](https://github.com/euvl/vue-js-modal) — npm, 4 deps
- [ethereum/consensus-specs](https://github.com/ethereum/consensus-specs) — pypi, 9 deps
- [apache/pdfbox](https://github.com/apache/pdfbox) — maven, 13 deps
- [thednp/kute.js](https://github.com/thednp/kute.js) — npm, 8 deps
- [lusingander/serie](https://github.com/lusingander/serie) — cargo, 22 deps
- [Niek/chatgpt-web](https://github.com/Niek/chatgpt-web) — npm, 2 deps
