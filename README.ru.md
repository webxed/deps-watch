<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-lockup-horizontal-dark.svg">
    <img src="assets/logo-lockup-horizontal.svg" alt="deps-watch" width="320">
  </picture>
</p>

# deps-watch (Rust)

Гигиена зависимостей для девяти экосистем — устаревшие версии, advisories из OSV, политика
лицензий и готовность проекта к PR — в одном статическом бинарнике. CLI **и** MCP-сервер,
git не требуется.

Опубликован на crates.io как [`deps-watch`](https://crates.io/crates/deps-watch):
`cargo install deps-watch --locked`.

- MCP Registry name: `mcp-name: io.github.webxed/deps-watch`

### Что он находит — замер на 330+ публичных репозиториях

Живая доска: **<https://webxed.github.io/deps-watch/>** — те же числа в виде фильтруемой таблицы.

<p align="center">
  <a href="portfolio/STATS.md"><img src="assets/portfolio-overview.png" alt="Портфолио в цифрах: пакеты, уязвимые пакеты и advisory" width="820"></a>
</p>

<p align="center">
  <a href="portfolio/README.md"><img src="assets/portfolio-top-projects.png" alt="Топ публичных проектов по advisory в зависимостях" width="820"></a>
</p>

<p align="center">
  <a href="portfolio/STATS.md"><img src="assets/portfolio-ecosystems.png" alt="Advisory по экосистемам в просканированном портфолио" width="820"></a>
</p>

**340 репозиториев · 42 677 зависимостей · 5 259 пакетов с advisory · 880 critical и 7 285 high.**
Снимок обновляется из CI опубликованным бинарём, и у каждой записи в
[`portfolio/`](portfolio/README.md) стоит дата скана.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rust-logo-dark.svg">
    <img src="assets/rust-logo.svg" alt="Rust" height="26">
  </picture>
  <a href="https://rustacean.net"><img src="assets/ferris-orig.svg" alt="Феррис, краб" height="26"></a>
</p>

## Содержание и глоссарий

Каждый раздел и вопрос, на который он отвечает. Людям удобно прыгать отсюда,
агентам — читать [машинную навигацию](README.md#machine-navigation). Флаги CLI —
в разделе [Параметры](#параметры); подкоманды перечислены в машинном индексе.

| Раздел | На какой вопрос отвечает |
|---|---|
| [Зачем](#зачем) | Зачем это нужно и чем отличается от Renovate/Dependabot |
| [Малый и быстрый](#малый-и-быстрый) | Размер, runtime и измеренная скорость |
| [Новое по сравнению с 0.x](#новое-по-сравнению-с-0x) | Что добавила линия 1.x |
| [Архитектура](#архитектура) | Модули, конвейер скана, сетевой слой |
| [Установка](#установка) | crates.io, архив, сборка из исходников |
| [Демо](#демо) | Воспроизводимые сканы шести публичных репозиториев |
| [Снимок безопасности по демо-портфелю](#снимок-безопасности-по-демо-портфелю-2026-12-11) | Находки по демо-проектам |
| [Использование](#использование) | Готовые команды для каждого режима |
| [Готовность к pull request](#готовность-к-pull-request) | `pr-check`: примут ли PR |
| [Параметры](#параметры) | Все флаги по группам и их зависимости |
| [Коды выхода](#коды-выхода) | 0/1/2/3/4 и что гейтить в CI |
| [CI и pull request](#ci-и-pull-request) | Baseline, waivers, SARIF, аннотации |
| [MCP](#mcp) | Инструменты, ресурсы, промпты, конфиг клиента |
| [Экосистемы](#экосистемы) | Какие манифесты и lock-файлы читаются |
| [Безопасность](#безопасность) | OSV, транзитивный граф, гейты |
| [Карта использования](#карта-использования) | `--usage`: ссылки, неиспользуемые, impact |
| [Портфель проектов](#портфель-проектов) | Много проектов за один прогон |
| [Инкрементальные прогоны](#инкрементальные-прогоны) | `--state`, отпечатки, переиспользование |
| [Прокси и мироры](#прокси-и-мироры) | Прокси, DNS, Nexus, корпоративные CA |
| [JSON-схема и кэш](#json-схема-и-кэш) | Схема отчёта и кэш-бандлы |
| [Upgrade-знания](#upgrade-знания) | `upgrade`-пакеты для агентов |
| [Устройство](#устройство) | Принципы, которые инструмент не нарушает |
| [Машинная навигация](#машинная-навигация) | Якоря и индекс для агентов |
| [Авторы](#авторы) / [Благодарности](#благодарности) | Кто сделал и на чём стоит |
| [Оформление](#оформление) / [Лицензия](#лицензия) | Логотип, цвета, MIT |

## Зачем

Renovate/Dependabot ищут и обновляют зависимости через git (клон, ветка, PR) и
живут в CI. `deps-watch` — наоборот: маленький локальный инструмент, который
читает манифесты проекта, спрашивает публичные реестры о последних версиях и
отдаёт JSON. Дальше JSON скармливается агенту для дайджеста.

## Малый и быстрый

| Параметр | Факт |
|---|---|
| Бинарник | Меньше 10 МБ на всех платформах: ≈6–7 МБ несжатого, самый крупный (x86_64 Linux) — 7,3 МБ |
| Runtime | нет — JVM, Node, Python, демон и БД не нужны |
| Параллелизм | без `tokio` и `reqwest`: свой HTTP на `rustls`, keep-alive на хост, single-flight, батч-планирование |
| Безопасность | `#![forbid(unsafe_code)]` |
| Вход | только манифесты и lock-файлы; git не запускается |
| Тела ответов | одно ограниченное тело за раз (`DEPS_WATCH_MAX_BODY_BYTES`, 1–512 MiB) |

Замеры на клоне `microsoft/PowerToys` (102 прямые зависимости, 2026-12-11):

| Прогон | Время |
|---|---|
| только локальный парсинг (`--offline`, пустой кэш) | 0.13 с |
| тёплый HTTP-кэш | 0.13 с |
| холодный кэш, сеть | 4.3 с |

На дереве из 1 639 зависимостей (дерево, где рядом лежат демо-клоны): 0.9 с
на парсинг, 2.0 с с тёплым кэшем, 87 с с холодным. Нижняя граница — задержка
реестров, а не инструмент; `--cache-ttl`, `--state` и `--incremental` убирают
её из повторных прогонов.

## Новое по сравнению с 0.x

> **🆕 линия v1.x** — всё ниже новое по сравнению с последним релизом `0.x`
> (`v0.31.0`). В `0.x` уже были: CLI + MCP `scan_dependencies`, скан
> манифестов/реестров по девяти экосистемам, `--security` / `--transitive`,
> `--changelogs`, egress-прокси, зеркала Nexus, кэш на диске, карта
> использования, портфельный режим, анализ влияния и инкрементальные прогоны.

- 🆕 **Идентичность находок и CI-гейты** — каждая security-находка несёт стабильный,
  не зависящий от версии `fingerprint`; `--baseline` сверяет текущий отчёт и
  раскладывает на `new` / `fixed` / `still_open`; `--fail-on-new`,
  `--fail-on-severity` и `--fail-on-audit` блокируют CI (код выхода `4`) и
  учитывают `--waivers`.
- 🆕 **Сводный аудит** — `--audit` объединяет OSV-адвизории, неподдерживаемые /
  yanked / deprecated пакеты и проверки лицензий в один проход (подразумевает
  `--security`; `--transitive` расширяет его на граф lock-файла); его находки
  также попадают в экспорты SARIF / HTML / JUnit.
- 🆕 **Новые форматы отчётов** — в `--format` добавлены `html` (inline SVG-графики),
  `markdown` (комментарии к PR), `github` (аннотации Actions), `junit`
  (CI-дашборды) и `cyclonedx` (SBOM), плюс версия-зависимый SBOM-diff.
- 🆕 **Метрики и aging** — Prometheus-экспозиция через `--metrics-file`, пуш в
  Pushgateway / VictoriaMetrics через `--metrics-push`; адаптивный aging по
  severity (`--adaptive-aging`) с выученным time-to-fix и бюджетами мажорных
  обновлений на экосистему.
- 🆕 **Подсказки зависимостей опций** — флаги, которые работают только вместе с
  другим флагом, сообщают об этом до скана (`--changelogs` нужен JSON,
  `--transitive`/`--baseline`/`--waivers`/`--fail-on-*` — `--security` или
  `--audit`, aging — `--state` и т. д.); отсутствующий аргумент команды печатает
  справку.
- 🆕 **Проверка обновлений** — `deps-watch --update` спрашивает crates.io и GitHub
  о последнем релизе и печатает шаги обновления через Cargo и Git (`--json` для
  скриптов, `--offline` — без сети).
- 🆕 **Пакеты upgrade-знаний** — `deps-watch upgrade` рендерит нейтральный,
  читаемый агентом пакет из спеки (шаги по релизам, breaking-изменения, ссылки),
  с адаптерами для Rust, Python, Node, Go, OpenJDK, .NET, PHP и Ruby; авто-пин к
  манифесту проекта, проверка целостности/дрейфа пакета и выдача агентам через
  MCP-ресурсы.
- 🆕 **Сетевая модель** — локальные ресурсы (Nexus, Go-proxy, Pushgateway,
  loopback / private / `.local`-хосты) идут **мимо** egress-прокси через
  авто-детекцию (`--proxy-all` гонит всё через прокси); direct-путь добавляет
  переопределения `--resolve`, кастомный резолвер `--dns-server`, `--hosts-file`,
  DNS-over-TLS и per-server транспорт; `deps-watch mcp` теперь учитывает всё это
  (`HTTPS_PROXY` / `NO_PROXY` / `DEPS_WATCH_*` / ближайший `.deps-watch.toml`).
  Docker Compose стенд в [`demo/stand/`](demo/stand/) прогоняет всю модель.
- 🆕 **Ширина MCP** — три инструмента (`scan_dependencies`, `upgrade_package`,
  `upgrade_plan`) плюс ресурсы пакетов/спеков, с паритетом policy, экспортов и
  aging относительно CLI.

## Архитектура

```mermaid
flowchart TD
    CLI["CLI<br/>deps-watch &lt;project&gt; [флаги]"] --> SCAN
    MCP["MCP-сервер<br/>deps-watch mcp · JSON-RPC по stdio"] --> SCAN

    SCAN["<b>scan.rs</b> — оркестратор<br/>прогресс → stderr · --timeout / --max-time · параллельные воркеры"]

    SCAN --> M["<b>1 · manifest.rs</b><br/>парсинг манифестов 9 экосистем<br/>lock-файлы → транзитивный граф<br/><b>usage.rs</b> (--usage) → ссылки в коде"]
    M --> R["<b>2 · registry.rs</b><br/>последняя версия каждой зависимости"]
    R --> S["<b>3 · security.rs</b> (--security)<br/>адвайзори OSV.dev · --transitive"]
    S --> C["<b>4 · changelog.rs</b> (--changelogs)<br/>CHANGELOG из GitHub-репозитория зависимости"]

    CACHE[("cache.rs<br/>дисковый TTL-кэш")] <-.-> R
    NEX["nexus.rs<br/>--nexus / --cargo-registry<br/>поиск мироров"] -.-> R

    R ==> H
    S ==> H
    C ==> H
    H["<b>http.rs</b><br/>rustls · пул HTTP/1.1 keep-alive<br/>прокси: socks5 / socks4a / http / https<br/>--ca-cert · редиректы · лимит тела 32 MiB"]
    H ==> NET[("crates.io · PyPI · npm · pub.dev · Go proxy<br/>Packagist · NuGet · RubyGems · Maven Central<br/>OSV.dev · GitHub · мироры Nexus")]

    C --> OUT["<b>Отчёт</b><br/>stdout: текст / --json (JSON Schema)<br/>stderr: прогресс<br/>exit: 0 ок · 1 ошибки · 2 аргументы · 3 таймаут"]
```

Та же схема в ASCII (рисуется везде):

```text
 ВХОД         CLI  deps-watch <project> [флаги]
              MCP  deps-watch mcp          (JSON-RPC 2.0 по stdio)
                              │
                              ▼
 ОРКЕСТРАТОР  scan.rs
              прогресс → stderr · --timeout/--max-time · параллельные воркеры
                              │
                              ▼
 1 · МАНИФЕСТЫ  manifest.rs
                парсинг Cargo.toml / package.json / pom.xml / Gemfile / …
                → прямые зависимости;  lock-файлы → транзитивный граф
                usage.rs (--usage) → ссылки на зависимость в исходниках
                              │
                              ▼
 2 · РЕЕСТРЫ    registry.rs ◄── cache.rs (дисковый TTL-кэш)
                последняя версия    nexus.rs (--nexus / --cargo-registry
                каждой зависимости            поиск мироров)
                              │
                              ▼
 3 · SECURITY   security.rs  (--security)
                адвайзори OSV.dev · --transitive → весь граф lock-файлов
                              │
                              ▼
 4 · ЧЕНДЖЛОГИ  changelog.rs (--changelogs)
                фрагмент CHANGELOG из GitHub-репозитория зависимости
                              │
        стадии 2–4 идут через ▼
 СЕТЬ          http.rs
               rustls · пул HTTP/1.1 keep-alive · редиректы · лимит 32 MiB
               прокси: socks5 / socks4a / http / https · --ca-cert
                              │
                              ▼
               crates.io · PyPI · npm · pub.dev · proxy.golang.org
               Packagist · NuGet · RubyGems · Maven Central
               OSV.dev · raw.githubusercontent.com · мироры Nexus
                              │
                              ▼
 ОТЧЁТ         stdout: текст | --json (валидируется JSON Schema)
               stderr: прогресс
               exit:   0 ок · 1 ошибки запросов · 2 аргументы · 3 таймаут
                       · 4 нарушение политики
```

`--update` идёт в обход этого конвейера: он только спрашивает crates.io и GitHub
releases о последней версии и печатает шаги обновления через Cargo и Git.

## Установка

Крейт опубликован на crates.io: [`deps-watch`](https://crates.io/crates/deps-watch).

### Cargo (нужен Rust-тулчейн)

Нужен Rust 1.100.1+. Бинарник ставится в `~/.cargo/bin`, который Cargo держит в
`PATH`:

```bash
cargo install deps-watch --locked
deps-watch --version
```

Обновить уже установленную версию — та же команда с `--force`.
`deps-watch --update` проверяет crates.io и GitHub на наличие новой версии и печатает
шаги обновления через Cargo и Git, ничего не меняя самостоятельно.

### Готовый бинарник (Rust-тулчейн не нужен)

Скачайте архив под свою платформу со страницы
[последнего релиза](https://github.com/webxed/deps-watch/releases/latest):

| Платформа | Ассет |
|---|---|
| Linux x86_64 | `deps-watch-<ver>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64 | `deps-watch-<ver>-aarch64-unknown-linux-gnu.tar.gz` |
| Linux static (musl) | `deps-watch-<ver>-x86_64-unknown-linux-musl.tar.gz` |
| Windows x86_64 | `deps-watch-<ver>-x86_64-pc-windows-msvc.zip` |
| macOS Intel | `deps-watch-<ver>-x86_64-apple-darwin.tar.gz` |
| macOS Apple Silicon | `deps-watch-<ver>-aarch64-apple-darwin.tar.gz` |

**Linux / macOS**

```bash
tar xzf deps-watch-v1.99.0-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin
install -m 755 deps-watch-v1.99.0-x86_64-unknown-linux-gnu/deps-watch ~/.local/bin/
export PATH="$HOME/.local/bin:$PATH"        # допишите в ~/.profile, чтобы закрепить
deps-watch --version
```

**Windows (PowerShell)**

```powershell
Expand-Archive deps-watch-v1.99.0-x86_64-pc-windows-msvc.zip -DestinationPath $env:USERPROFILE\bin\deps-watch
$env:PATH = "$env:USERPROFILE\bin\deps-watch;$env:PATH"
setx PATH "$env:USERPROFILE\bin\deps-watch;$env:PATH"   # закрепить для новых оболочек
deps-watch.exe --version
```

Каждый архив собирает GitHub Actions из помеченного коммита; внутри также
`README.md`, `README.ru.md` и `LICENSE`. Ничего не ставится в систему, права
администратора и реестр не затрагиваются — это один статический бинарник.

### Из исходников

Нужен Rust 1.100.1+. Код без `unsafe` (`#![forbid(unsafe_code)]`).

```bash
git clone https://github.com/webxed/deps-watch
cd deps-watch
cargo build --release          #  -> target/release/deps-watch
cargo install --path .         # по желанию: в ~/.cargo/bin
```

### Запуск проверок

Те же гейты, что и в CI: форматирование, линты с запретом предупреждений,
тесты, rustdoc с `-D warnings` и опциональная release-сборка.

```bash
scripts/test.sh                # Linux/macOS (и Git Bash на Windows)
scripts/test.sh --release      # плюс сборка release-бинаря
```

```powershell
./scripts/test.ps1             # Windows PowerShell 5.1+ / PowerShell 7
./scripts/test.ps1 -Release
```

На Windows `scripts\test.cmd` берёт `pwsh`, если он есть, иначе откатывается
на Windows PowerShell. CI гоняет те же проверки на Ubuntu, macOS и Windows,
отдельную PowerShell-джобу и проверку MSRV (`1.100.1`).

### Проверка

```bash
deps-watch --version           # ●→ deps-watch 1.23.0
deps-watch --help              # все флаги, коды выхода и цели интеграции
```

Дальше подключите к своему агенту, например
`deps-watch mcp-config --target zed` (или `claude`, `vscode`, `codex`,
`opencode`, `dsh`).

## Демо

[`demo/`](demo/) прогоняет инструмент по двенадцати популярным open-source проектам,
покрывающим все девять экосистем, склонированным мелко (`--depth 1`, без истории)
— большинство из списка
[Top-100 по звёздам](https://github.com/EvanLi/Github-Ranking/blob/master/Top100/Top-100-stars.md),
и складывает вывод всех режимов в [`demo/reports/`](demo/reports/):
openai/codex (Rust), yt-dlp/yt-dlp (Python), react/react и
cheaper-inference/OmniRoute (JavaScript), excalidraw/excalidraw (TypeScript),
ollama/ollama (Go), flutter/flutter (Dart), microsoft/PowerToys (C#),
krahets/hello-algo (Java), signalapp/Signal-Android (Kotlin), composer/composer
(PHP) и sinatra/sinatra (Ruby).

```bash
./demo/demo.sh              # Linux / macOS
./demo/demo.sh --no-clone   # переиспользовать клоны
pwsh -File demo\demo.ps1       # Windows
pwsh -File demo\demo.ps1 -NoClone
pwsh -File demo\demo.ps1 -Only rust-codex   # один проект
```

По каждому проекту запускаются `--json` + `--security`, такой же отчёт текстом,
отдельный проход `--usage`, `--transitive` там, где есть lock-файл, и пара
холодный/тёплый прогоны `--state`. OmniRoute добавляет профиль `full`: `--audit`
с `--metrics-file`, экспорты `openvex`, `cyclonedx`, `junit`, `markdown` и
`github`, а также `--changelogs`. Сверху — агрегат по портфелю, `schema`,
`--help`, `--version`, примеры `mcp-config` и `--update --json`. Отчёты
обезличены: вместо локального пути проект указан как `owner/repo@<commit>`, а
рядом лежит `timings.txt` с секундами на каждый шаг. `summary.txt` — строка на
проект (коммит, зависимости, устаревшие, уязвимости, неиспользуемые, ошибки,
усечение, всего секунд). Подробности — в [`demo/README.md`](demo/README.md).

## Снимок безопасности по демо-портфелю (2026-12-11)

Один прогон по семи проектам из демо: каждый склонирован мелко на актуальном на
тот день коммите и просканирован `--security --transitive` (весь граф lockfile, а
не только прямые зависимости). Один и тот же бинарник (`1.99.0`), одни и те же
данные OSV.dev, один день:

| Проект | завис. | устарело | пакетов с advisory | critical | high | moderate | low | прямых crit/high |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| react/react | 364 | 279 | 73 | 16 | 79 | 60 | 30 | 23 |
| ollama/ollama | 138 | 84 | 38 | 11 | 69 | 55 | 15 | 6 |
| excalidraw/excalidraw | 116 | 91 | 6 | 5 | 17 | 25 | 5 | 4 |
| openai/codex | 270 | 194 | 33 | 0 | 8 | 13 | 0 | 2 |
| sinatra/sinatra | 11 | 11 | 1 | 4 | 23 | 14 | 12 | 1 |
| yt-dlp/yt-dlp | 5 | 4 | 2 | 0 | 7 | 5 | 0 | 1 |
| composer/composer | 36 | 13 | 1 | 0 | 1 | 0 | 0 | 1 |
| *cheaper-inference/OmniRoute* | 176 | 109 | **1** | 0 | 0 | 1 | 0 | 0 |

Несколько находок, которые выходят за пределы списка зависимостей и попадают в
поставляемый код:

- `excalidraw/excalidraw` — `next@14.1`, **critical**:
  [GHSA-2464-fhr4-w9xw](https://github.com/advisories/GHSA-2464-fhr4-w9xw),
  неаутентифицированный RCE в Image Optimization API.
- `yt-dlp/yt-dlp` — `urllib3@2.0.2`, **high**:
  [GHSA-2xpw-w6gg-jr37](https://github.com/advisories/GHSA-2xpw-w6gg-jr37),
  обход защиты от decompression-bomb при редиректах (плюс ещё пять advisory на
  той же версии, включая утечку `.netrc` через `requests`).
- `sinatra/sinatra` — `nokogiri@1.5.0`, **critical**: вендоренный `libxml2` с
  пачкой CVE, XXE и use-after-free; 53 advisory на 11 зависимостей.
- `openai/codex` — `@modelcontextprotocol/sdk@1.24.0`, **high**: утечка данных
  между клиентами через общий transport, среди прочих MCP-advisory.

`cheaper-inference/OmniRoute` — контрольный пример: 176 прямых зависимостей, ни
одного critical или high, единственная moderate-находка
(`glob@7.2.3`, `GHSA-c6wh-w8c3-cv3g`) лежит в `electron/package-lock.json`, то
есть в тулинге сборки десктопа, а не в рантайме роутера.

**К цифрам стоит относиться осторожно.** Отчёт различает прямые и транзитивные
зависимости (`indirect`), но не различает production и development, поэтому
большая часть чисел у react и ollama — это фикстуры, тулинг Babel и тестовые
раннеры (Storybook, Vitest browser, Playwright). Три примера выше — рантайм
зависимости, поэтому они вынесены отдельно.

### Сканы, из которых вышли pull request'ы

Скан имеет смысл, только если находку можно проверить. Каждый проект, по
которому мы открыли PR, перечислен в [`portfolio/README.md`](portfolio/README.md)
вместе с цифрами скана и ссылкой на PR — чтобы утверждение проверялось от начала
до конца: отчёт, advisory, фикс:

| Проект | Находка | Pull request |
|---|---|---|
| [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) | нет автоматизации зависимостей, при 39 из 53 устаревших прямых зависимостей (одна critical: `astro@6.3.7`) | [#3759](https://github.com/colbymchenry/codegraph/pull/3759) |

`portfolio/README.md` генерируется из отчётов сканов, а не пишется руками:
проекты со ссылкой на PR и без неё — в одной таблице, поэтому список не может
тихо обрасти утверждениями, за которыми нет PR.

## Использование

```bash
# текстовый отчёт
deps-watch /path/to/project

# машиночитаемый JSON (для агента)
deps-watch /path/to/project --json

# + ченджлоги для устаревших зависимостей (только JSON-вывод)
deps-watch /path/to/project --json --changelogs

# + уязвимости (OSV.dev / RustSec) для текущих версий
deps-watch /path/to/project --security

# + уязвимости по всему графу lockfile (включая транзитивные)
deps-watch /path/to/project --security --transitive

# сводный аудит: advisories, yanked/deprecated, лицензии (включает --security)
# метаданные сетевые: один запрос на зависимость (--transitive тяжелее)
deps-watch /path/to/project --audit
deps-watch /path/to/project --audit --transitive
deps-watch /path/to/project --audit --deny-license GPL-3.0,AGPL-3.0 --fail-on-audit

# waivers со сроком (исключаются из дельты и fail-гейтов)
deps-watch /path/to/project --security --baseline last.json --waivers waivers.toml

# экспорт: SARIF для code scanning, CycloneDX SBOM, статичный HTML
deps-watch /path/to/project --format sarif > deps-watch.sarif
deps-watch /path/to/project --format cyclonedx > sbom.json
deps-watch /path/to/project --format html > report.html
# HTML-отчёт содержит инлайновые SVG-графики (bump, severity, аудит, лицензии)

# находки аудита также попадают в SARIF/HTML
deps-watch /path/to/project --audit --format sarif > audit.sarif

# метрики: Prometheus-exposition файл или push в Pushgateway / VictoriaMetrics
deps-watch /path/to/project --metrics-file /var/lib/node_exporter/deps.prom
deps-watch /path/to/project --metrics-push http://pushgateway:9091/metrics/job/deps-watch

# aging: нужен --state; находки старше 30 дней
deps-watch /path/to/project --security --state state.json --max-age-days 30

# вежливая сеть и управление мирорами
deps-watch /path/to/project --host-gap-ms 50 --no-discover-mirrors

# исходящий прокси (SOCKS5/SOCKS4a/HTTP/HTTPS) — или HTTPS_PROXY / ALL_PROXY
deps-watch /path/to/project --proxy socks5://user:pass@host:1080

# корпоративный CA для TLS (например, Nexus-мирор за внутренним CA)
deps-watch /path/to/project --ca-cert /etc/ssl/corp-ca.pem

# cargo sparse-мирор (например, Nexus Cargo proxy)
deps-watch /path/to/project --cargo-registry https://nexus.example.com/repository/cargo-proxy/

# автоподхват мироров из инстанса Nexus
deps-watch /path/to/project --nexus https://nexus.example.com

# управление кэшем (включён по умолчанию, TTL 1 час)
deps-watch /path/to/project --cache-ttl 600 --cache-dir /tmp/dw
deps-watch /path/to/project --no-cache

# вывести JSON Schema отчёта
deps-watch schema

# собрать upgrade-пакет из нейтрального JSON spec
deps-watch upgrade upgrade-spec.json --out ./upgrade-skill

# полная справка / версия
deps-watch --help
deps-watch --version

# проверить новую версию и вывести шаги обновления
deps-watch --update

# MCP-сервер по stdio (инструмент scan_dependencies)
deps-watch mcp

# готовый конфиг MCP-клиента (абсолютный путь к бинарнику)
deps-watch mcp-config                 # Zed (context_servers)
deps-watch mcp-config --target claude # клиенты в стиле Claude (mcpServers)
```

Для каждого обновления отчёт содержит `ecosystem`, `name`, `current`, `latest`,
`bump` (`major`/`minor`/`patch`, с учётом правил `0.x`), `repo` и (опционально)
`changelog`.

## Параметры

`--waivers` читает:

```toml
[[waiver]]
fingerprint = "cargo:lodash:GHSA-xxxx"
reason = "not reachable in our build"
owner = "platform"
expires = "2026-12-31"  # дата ISO, UTC; опустите, если срок не нужен
```

`.deps-watch.toml` (в корне проекта, в рабочем каталоге или через
`--config FILE`) задаёт значения по умолчанию; флаги CLI всегда главнее:

```toml
waivers = "security-waivers.toml"
format = "sarif"
max_age_days = 30
adaptive_aging = false
max_major = 10
deny_license = "GPL-3.0, AGPL-3.0"
host_gap_ms = 50
no_discover_mirrors = true
no_proxy = "nexus.corp,10.0.0.0/8,.local"
resolve = ["nexus.corp:443:10.0.0.5"]
dns_servers = ["10.0.0.53", "[fd00::53]:5353"]
dns_search = ["corp.local"]

[ecosystem_max_major]
cargo = 2
npm = 5
```

| Параметр | Описание |
|---|---|
| `<project>` | Корень проекта (обязателен) |
| `--json` | Машиночитаемый отчёт в stdout; прогресс — в stderr |
| `--changelogs` | Подтянуть ченджлоги для устаревших зависимостей (только JSON-вывод) |
| `--security` | Проверить уязвимости OSV.dev для текущих версий |
| `--audit` | Сводный аудит: advisories, unmaintained/yanked/deprecated, лицензии (включает `--security`; `--transitive` — по всему графу) |
| `--deny-license LIST` | С `--audit`: помечать лицензии по списку SPDX-идентификаторов через запятую (лицензия в любой ветви `OR` считается запрещённой) |
| `--allow-license LIST` | С `--audit`: помечать лицензии, НЕ входящие в список (SPDX-ids или группы `permissive`, `weak-copyleft`, `copyleft`). SPDX-выражения разбираются (`AND` требует все операнды, `OR` — одну ветвь), а неизвестная или неопубликованная лицензия помечается при allow-списке |
| `--fail-on-audit` | Выход 4, если `--audit` нашёл хоть что-то |
| `--metrics-file FILE` | Записать Prometheus-exposition файл (textfile collector) |
| `--metrics-push URL` | POST exposition в Pushgateway / VictoriaMetrics |
| `--metrics-label NAME` | Значение метки `project` (по умолчанию — basename проекта) |
| `--metrics-format FMT` | Кодировка метрик для `--metrics-file`/`--metrics-push`: `prometheus` (по умолчанию) или `otel` (OTLP/JSON) |
| `--baseline FILE` | Дельта находок относительно прошлого `--json` отчёта |
| `--waivers FILE` | Исключить waiver-находки из дельты и fail-гейтов; показать просроченные |
| `--format FMT` | `text` (по умолчанию), `json`, `sarif`, `cyclonedx`, `html`, `markdown`, `github`, `junit`, `openvex` |
| `--max-age-days N` | Находки старше N дней (нужен `--state`) |
| `--trend` | Тренды из истории `--state`: сколько открыто, старше 30/90 дней, медианный возраст, сколько закрыто и медиана времени до закрытия (нужен `--state` и `--security`/`--audit`); выводится как `trend{}` |
| `--sla SPEC` | SLA по severity в днях, например `critical=7,high=30,moderate=90,low=180` (нужен `--state`) |
| `--sbom-diff FILE` | Сравнить зависимости с прошлым CycloneDX |
| `--changed-files FILE` | Манифесты, изменённые в PR (список из `git diff --name-only`, через перевод строки или NUL); показываются в `markdown`, `github` и `json`. `-` — stdin |
| `--fail-on-new` | Выход 4, если `--baseline` даёт новые находки |
| `--fail-on-severity L` | Выход 4, если находка не ниже `low`/`moderate`/`high`/`critical` |
| `--fail-on-unknown` | Выход 4, если `--security` оставил проверку unknown или skipped (сбой, таймаут, усечение) |
| `--fail-on-sla` | Выход 4, если находка просрочила свой SLA (нужен `--sla`) |
| `--min-cvss N` | Выход 4, если CVSS v3.1 base score находки `>= N` (0–10; нужен `--security`/`--audit`) |
| `--epss` | Добавить оценки FIRST.org EPSS: `security[].vulns[].epss` с вероятностью эксплуатации за 30 дней и процентилем; нужен `--security`/`--audit` |
| `--min-epss N` | Выход 4, если вероятность EPSS находки `>= N` (0–1; включает `--epss`) |
| `--policy FILE` | Матрица policy: правила INFO/WARN/FAIL по severity, CVSS и glob'ам package/advisory, агрегация ANY/ALL и exit-код на состояние (нужен `--security`/`--audit`) |
| `--max-major N` | Выход 4, если ожидается больше N major-обновлений (по экосистемам — `[ecosystem_max_major]`) |
| `--config FILE` | Значения по умолчанию из `.deps-watch.toml` |
| `--host-gap-ms N` | Минимальный интервал между запросами к одному хосту (20; 0 — выкл.) |
| `--no-discover-mirrors` | Игнорировать редиректы реестров из `.cargo/config.toml` |
| `--transitive` | Проверить весь граф lockfile (медленнее) |
| `--production-only` | Только production-зависимости (алиас `--exclude-dev`): подтверждённые `dev: true` пакеты исключаются из отчёта и гейтов `--fail-on-*`; пакеты с неизвестной ролью остаются |
| `--usage` | Карта использования: где каждая зависимость импортируется; без ссылок → `unused` |
| `--portfolio DIR` | Просканировать все проекты под DIR и агрегировать (общие deps, union устаревших) |
| `--state FILE` | Инкрементальный режим: пропускать проекты, чей хэш не изменился |
| `--incremental` | То же, файл состояния в каталоге кэша по умолчанию |
| `--state-ttl SECS` | Окно переиспользования отчётов (по умолчанию 3600; `0` — не переиспользовать) |
| `--timeout SECS` | Таймаут одного запроса, connect+read+write (по умолчанию 20) |
| `--max-time SECS` | Мягкий общий дедлайн (проверяется между задачами); остаток работы обрезается (exit 3) |
| `--proxy URL` | Прокси: `socks5://`, `socks4a://`, `http://`, `https://`; логин/пароль в URL |
| `--no-proxy LIST` | Хосты/CIDR напрямую, мимо прокси (`nexus.corp,10.0.0.0/8,.local`) |
| `--proxy-all` | Проксировать всё; отключить авто-детект локальной сети |
| `--resolve HOST:PORT:IP` | Статический IP для direct-соединения (как `curl --resolve`); повторяемо |
| `--dns-server IP[:PORT]` | Свой DNS для direct-соединений; повторяемо или через запятую; префикс `tls://` включает DoT для конкретного сервера (IPv6 в скобках, порт по умолчанию 53) |
| `--dns-search DOMAIN` | Суффикс поиска для коротких имён на direct-пути; через запятую |
| `--dns-tls` | Резолвить по DNS-over-TLS на порту 853; сервер можно записать как `tls://1.1.1.1` |
| `--no-dns-tls` | Принудительно обычный DNS, даже если в конфиге `dns_tls = true` |
| `--hosts-file PATH` | Hosts-файл для direct-пути (по умолчанию — системный) |
| `--ca-cert PEM` | Доп. CA-бандл для TLS (корпоративный CA) |
| `--cargo-registry URL` | Cargo sparse-реестр (например, Nexus Cargo proxy) |
| `--nexus URL` | Автоподхват мироров из Nexus |
| `--no-cache` | Отключить дисковый кэш реестров и ченджлогов |
| `--cache-ttl SECS` | TTL кэша в секундах, 0 — выключить (по умолчанию 3600) |
| `--cache-dir DIR` | Каталог кэша (по умолчанию — системный) |
| `--quiet`, `-q` | Не печатать прогресс |
| `--help`, `-h` | Полная справка |
| `--version`, `-V` | Версия |
| `--update [--json]` | Проверить crates.io и GitHub на новую версию и вывести шаги обновления через Cargo/Git; `--offline` — без сети |

## Готовность к pull request

Скан говорит, что менять; `pr-check` — захочет ли проект это изменение вообще.
Проверка только читает файлы: ничего не пишет и не обращается к реестрам.

```bash
deps-watch pr-check /path/to/project
deps-watch pr-check open-webui/open-webui --json
deps-watch pr-check hardhat --offline --json
```

Читает `.github/PULL_REQUEST_TEMPLATE*`, `CONTRIBUTING*`, `CLA*` и workflow-файлы,
затем выносит один из трёх вердиктов:

| Вердикт | Значение |
|---|---|
| `open` | Блокировок не найдено; требования шаблона перечислены |
| `gated` | Требуются приглашение, CLA, конкретная базовая ветка или ссылка на issue |
| `unknown` | Файлы ничего не говорят — без догадок |

`--json` выдаёт `target`, `source`, `verdict`, `reasons[]`, `requirements[]`
и `files[]`; `deps-watch pr-check --schema` печатает схему. Для `owner/repo`
используется публичный GitHub API; `--offline` пропускает его и даёт `unknown`.

Существующий путь всегда читается локально, даже если он выглядит как
`owner/repo`. Наличие файла `CLA*` само по себе — гейт; для `owner/repo`
читаются корневые и `docs/`-шаблоны, а не только `.github/`.

`deps-watch` без аргументов печатает справку; неизвестный флаг печатает подсказку
и выходит с кодом 2, а пропущенное значение флага — подсказку и оставляет
значение по умолчанию, поэтому остальная команда всё равно выполняется.

## Коды выхода

| Код | Значение |
|---|---|
| 0 | успех |
| 1 | часть запросов не удалась (реестр или OSV) |
| 2 | неверные аргументы |
| 3 | сработал дедлайн `--max-time` |
| 4 | нарушение политики (`--fail-on-new` / `--fail-on-severity` / `--fail-on-audit` / `--max-major` / `--min-cvss`), либо `upgrade check` нашёл drift/подмену. `--policy` берёт код из своего `[exit]` (`fail` = 4 по умолчанию) |

## CI и pull request

`--format markdown` печатает компактный отчёт для комментария в PR или CI step
summary: таблица метрик плюс сворачиваемые секции — устаревшие зависимости,
security advisories, audit, delta по baseline и aging. `--format md` — то же.

```yaml
# .github/workflows/deps-watch.yml
name: deps-watch
on:
  pull_request:
  schedule: [{ cron: "0 6 * * 1" }]
permissions:
  contents: read
  pull-requests: write
jobs:
  scan:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo install deps-watch --locked
      - name: Scan
        run: |
          deps-watch . --security --format markdown \
            --fail-on-severity high | tee deps-watch.md
      - name: Step summary
        if: always()
        run: cat deps-watch.md >> "$GITHUB_STEP_SUMMARY"
      - name: PR comment
        if: always() && github.event_name == 'pull_request'
        run: gh pr comment "$PR" --body-file deps-watch.md
        env:
          PR: ${{ github.event.pull_request.number }}
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

```yaml
# .gitlab-ci.yml
deps-watch:
  image: rust:latest
  script:
    - cargo install deps-watch --locked
    - deps-watch . --security --format markdown > deps-watch.md
  artifacts:
    when: always
    paths: [deps-watch.md]
```

`--format github` печатает команды workflow GitHub Actions вместо документа,
поэтому runner показывает каждую находку inline-аннотацией: critical/high
advisories и запреты лицензий — ошибки, остальные advisories и audit-находки —
предупреждения, доступные обновления — уведомления. Ошибки lookup — тоже ошибки.
Waiver'ы пропускаются, так что исключение гасит и аннотацию, и запись в отчёте.

```yaml
      - name: Scan
        run: deps-watch . --security --audit --format github
```

`--format junit` пишет JUnit XML отчёт для CI-дашбордов: advisory или
аудит-находка — это `<failure>`, waived advisory — `<skipped>`, неудачный lookup —
`<error>`, а доступное обновление — проходящий test case, в `<system-out>`
которого записан bump. Публикуйте его шагом test-results вашего CI.

```yaml
      - name: JUnit report
        if: always()
        run: deps-watch . --security --audit --format junit > deps-watch.xml
```

Скан завершается с кодом 4 при нарушении политики, поэтому job падает, а отчёт
всё равно создаётся — публикуйте его через `if: always()`. `upgrade check
--format markdown` даёт такой же блок для upgrade-пакета.

Доставка остаётся вне бинаря: deps-watch не запускает git и не читает токены.
Публикация комментария (`gh pr comment`, GitLab API) — тонкая обёртка над
отчётом, токен берётся из секретов CI.

## MCP

`deps-watch mcp` говорит на JSON-RPC 2.0 по stdio.

### Zed и любой MCP-клиент, которому достаточно команды

Бинарь ставится один раз, дальше клиент просто запускает его — фоновый процесс держать не нужно:

```bash
cargo install deps-watch --locked
deps-watch mcp-config --target zed   # печатает JSON ниже с абсолютным путём
```

```json
{
  "context_servers": {
    "deps-watch": { "command": "deps-watch", "args": ["mcp"] }
  }
}
```

В Zed: **Settings → AI → MCP Servers → Add Local Server**, вставить блок, индикатор станет
зелёным. В MCP-реестре сервер зарегистрирован как `io.github.webxed/deps-watch`.

Экспортирует инструменты:

- `scan_dependencies` — аргументы `project`, `include_changelogs`,
  `include_security`, `include_transitive`, `include_usage`, `include_audit`,
  `deny_license`, `timeout_secs`, `max_time_secs`, `waivers`, `baseline`,
  `max_age_days`, `adaptive_aging`, `state`, `format`.
- `upgrade_package` — аргументы `dir`, `document`, `plan`, `verify`, `drift`,
  `offline`: манифест готового upgrade-пакета, опционально текст одного
  документа (`SKILL.md`, `references/availability.md`, …), упорядоченный план
  апгрейда (`plan: true`) и локальная проверка целостности, чтобы агент мог
  получить всё одним вызовом. План полный, если пакет держит `<dir>/spec.json`,
  иначе — скелет из манифеста; форма та же, что у `upgrade_plan`.
- `upgrade_plan` — аргументы `spec` (нейтральный spec JSON), `dir` (каталог
  пакета) и необязательный `project`: превращает апгрейд в упорядоченный
  машиночитаемый план — по шагу на релиз с `actions` (highlights),
  `breaking`-изменениями, новыми `available` элементами и ссылками на
  `references/*`. `dir` берёт `<dir>/spec.json`, если он есть, иначе деградирует
  до скелета из манифеста. `project` показывает, где проект закрепляет версию:
  тулчейн/язык для таких планов или найденную зависимость из манифеста для
  плана `library`. Локально, без сети.

  JSON плана — **стабильный контракт**: поле `schema` (сейчас `1`) версионирует
  форму, ключи верхнего уровня — `schema`, `detail` (`spec` или `manifest`),
  `package`, `range`, `latest`, `generated_at`, `steps`, `references`, `sources`
  и опционально `note`. Шаг несёт `order`, `version`, `date`, `channel`,
  `actions`, `breaking`, `available` и `notes`. Отсутствующие опциональные поля
  опускаются, а не приходят как `null`; перечисления в нижнем регистре;
  незнакомые ключи потребитель игнорирует.

Готовые upgrade-пакеты отдаются и как **MCP-ресурсы**: каждый документ —
`deps-watch://upgrade/<package>/<path>`, читается через `resources/read`, так что
клиент видит `SKILL.md` и `references/*` нативно. Если пакет держит свой
`spec.json` рядом с `manifest.json`, он тоже попадает в список
(`deps-watch://upgrade/<package>/spec.json`, `application/json`), так что агент
может прочитать его и сразу передать в `upgrade_plan` через `dir`.
Каталоги пакетов берутся из
`DEPS_WATCH_UPGRADE_DIRS` (список путей ОС), а если переменная не задана — из
`./upgrade-skill`, если он есть.
Запросы обрабатываются пулом воркеров; `ping`, `initialize` и `tools/list`
отвечаются прямо в потоке чтения, поэтому отзывчивы даже когда все воркеры
заняты сканом. Очередь ограничена 64 ожидающими запросами, после чего сервер
отвечает `-32000` («server busy») вместо роста памяти. Неизвестные методы
получают корректную ошибку `-32601`.

MCP-сервер использует тот же дисковый кэш реестров, что и CLI — **включён по
умолчанию, TTL 1 час**. Флагов у `deps-watch mcp` нет, поэтому кэш управляется
переменными окружения: `DEPS_WATCH_CACHE_TTL` (секунды, `0` — выключить),
`DEPS_WATCH_CACHE_DIR` (по умолчанию — системный каталог кэша),
`DEPS_WATCH_NO_CACHE=1` (отключить).

MCP-сервер применяет те же сетевые настройки, что и скан из CLI: читает
`HTTPS_PROXY`/`ALL_PROXY`/`HTTP_PROXY`, список bypass из `NO_PROXY`
(`DEPS_WATCH_PROXY_ALL=1` отключает bypass), `DEPS_WATCH_DNS`,
`DEPS_WATCH_DNS_SEARCH`, `DEPS_WATCH_DNS_TLS` и `DEPS_WATCH_HOSTS`, а также
находит ближайший `.deps-watch.toml` от рабочего каталога для `no_proxy`,
`resolve`, `dns_servers`, `dns_search`, `dns_tls` и `hosts_file`. Приоритет
тот же, что и в командной строке: флаги, затем окружение, затем конфиг
(у MCP флагов нет, поэтому окружение важнее конфига).

Быстрая установка: `deps-watch mcp-config --target T` печатает готовый конфиг с
абсолютным путём к текущему бинарнику:

| Цель | Документация |
|---|---|
| `zed` (по умолчанию) | [zed.dev/docs/ai/mcp](https://zed.dev/docs/ai/mcp) |
| `claude` | [modelcontextprotocol.io/quickstart/user](https://modelcontextprotocol.io/quickstart/user) |
| `opencode` | [opencode.ai/docs/mcp-servers](https://opencode.ai/docs/mcp-servers) |
| `vscode` | [code.visualstudio.com/docs/agent-customization/mcp-servers](https://code.visualstudio.com/docs/agent-customization/mcp-servers) |
| `codex` | [developers.openai.com/codex/mcp](https://developers.openai.com/codex/mcp) |
| `dsh` | [github.com/deepseek-ai/deepseek-harness](https://github.com/deepseek-ai/deepseek-harness) |

Zed (`settings.json`):

```json
{
  "context_servers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

Клиенты в стиле Claude (`mcpServers`):

```json
{
  "mcpServers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

OpenCode V2 (`opencode.jsonc`):

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "deps-watch": { "type": "local", "command": ["/abs/path/to/deps-watch", "mcp"] }
    }
  }
}
```

VS Code (`.vscode/mcp.json`):

```json
{
  "servers": {
    "deps-watch": { "type": "stdio", "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

Codex (`~/.codex/config.toml`, либо `.codex/config.toml` в доверенном проекте):

```toml
[mcp_servers.deps-watch]
command = "/abs/path/to/deps-watch"
args = ["mcp"]
```

или одной командой: `codex mcp add deps-watch -- /abs/path/to/deps-watch mcp`

DSH принимает Cordis-патч (YAML), а не JSON — `--target dsh` печатает его:

```yaml
- insert:
    - id: deps-watch-mcp
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: deps-watch
        transport: stdio
        command: '/abs/path/to/deps-watch'
        args: ['mcp']
        failOnStartupError: true
```

Применить: `dsh web --patch FILE` или влить в `$DSH_HOME/cordis.patch.yml`.

### Agent skill

`deps-watch skill` печатает встроенный `SKILL.md`: когда использовать
инструмент, готовые команды, контракт JSON и коды выхода. Отдайте агенту этот
вывод, если MCP-клиент не используется — документ вкомпилирован в бинарь и
всегда совпадает с версией, которая его напечатала.

## Экосистемы

| Экосистема | Манифесты | Реестр |
|---|---|---|
| Rust | `Cargo.toml` (+ `Cargo.lock`) | crates.io |
| Python | `requirements*.txt`, `pyproject.toml` | PyPI |
| Dart | `pubspec.yaml` | pub.dev |
| Node | `package.json` (+ `package-lock.json`) | npm |
| Go | `go.mod` | proxy.golang.org |
| PHP | `composer.json` (+ `composer.lock`) | Packagist |
| C# / .NET | `*.csproj` (+ `Directory.Packages.props`, `packages.lock.json`) | NuGet |
| Ruby | `Gemfile` (+ `Gemfile.lock`) | RubyGems |
| Java / Kotlin | `pom.xml`, `build.gradle` / `build.gradle.kts`, `gradle/*.versions.toml` (имена из `settings.gradle(.kts)`) | Maven Central, Google Maven, Gradle Plugin Portal |

## Безопасность

`--security` опрашивает API [OSV.dev](https://osv.dev) по текущей версии каждой
зависимости. OSV агрегирует RustSec (`RUSTSEC-*`), GitHub-адвайзори (`GHSA-*`),
CVE и родные фиды остальных экосистем — один эндпоинт покрывает все девять
реестров. Найденное попадает в JSON в раздел `security` (`id`, `summary`,
`aliases`, `severity`, `severity_normalized`, `cvss`, `fingerprint`) с
дедупликацией по источникам; отозванные (`withdrawn`) адвайзори
отбрасываются. `severity_normalized` — канонический бакет
(`critical`/`high`/`moderate`/`low`/`none`) из текста адвайзори, иначе из полосы
CVSS v3.1.
`fingerprint` — стабильный id находки (`cargo:lodash:CVE-2020-8203`), не
зависящий от версии; его же используют `--baseline`, waivers и SARIF. С `--transitive`
проверяется весь граф lockfile; такие находки помечаются `"indirect": true` и
`(transitive)` в тексте. Ошибки OSV считаются в `security_errors` — сбой OSV
никогда не выглядит как «уязвимостей нет».

## Карта использования

`--usage` отвечает на вопрос «затронет ли апгрейд мой код вообще?». Каждая
зависимость ищется по исходникам (импорты / `use` / `require` / строковые
спецификаторы — лексический разбор, без парсеров и regex-крейтов):

```console
$ deps-watch . --usage
      usage: 6 referenced, 1 not referenced (0.01s)
  [cargo] rand: 0.9 -> 0.10.4 [major] (unused)
  [cargo] serde: 1 -> 1.0.229 [patch] (used in 1 file(s))
  NOT REFERENCED [cargo] rand 0.9
```

- JSON: у каждой записи `outdated` появляется `usage: {references, files,
  unused}`, а в корне — список `unused[]` зависимостей без найденных ссылок.
  Без `--usage` — `null`/пусто.
- **`unused` — подсказка, а не приговор.** Сопоставление лексическое: алиас,
  реэкспорт или пакет, чьё имя импорта не совпадает с именем пакета, найдены не
  будут. Если дерево прочитано не полностью (лимит файлов, нечитаемый или
  слишком большой файл), отчёт это сообщает — `usage_complete: false` в JSON и
  строка `WARNING` в тексте — и доверять `unused` нельзя.
- `impact: {files, modules, risk}` оценивает радиус апгрейда: `high` — ломающий
  bump, задевающий 3+ файла; `medium` — ломающий bump (или 5+ файлов); иначе
  `low`. В текстовом отчёте помечается только `high`.
- Имена крейтов ищутся в обоих написаниях (`webpki-roots` → `webpki_roots`), а
  сгенерированные каталоги (`target/`, `node_modules/`, `vendor/`, …)
  пропускаются — артефакты сборки не считаются использованием.
- Java/Maven **не** проверяется (нет надёжного сопоставления импортов) и
  отдаётся как `null`, но никогда как `unused`.
- Ограничения держат большие репозитории под контролем: 20 000 файлов,
  1 MiB на файл, 64 MiB суммарно.

## Портфель проектов

`--portfolio DIR` сканирует все проекты под `DIR` (до 5 уровней вглубь, максимум
200 проектов, служебные каталоги сборки и VCS пропускаются) и агрегирует
результат — ответ на вопрос «кто ещё сидит на старой версии?»:

```console
$ deps-watch --portfolio ~/work
portfolio: 12 project(s) | deps 61 | outdated 54 | errors 1
  ~/work/api — deps 7 | outdated 2 | security 0 | errors 0
  ~/work/web — deps 31 | outdated 12 | security 1 | errors 0 | HAS-UNUSED

outdated across the portfolio:
  [cargo] toml: 3 project(s) behind, latest 1.2.3+spec-1.1.0
  [npm] lodash: 2 project(s) behind, latest 4.18.1

shared dependencies (same dep in 2+ projects):
  [cargo] serde: 1.0.229 ×2, 1.0.210 ×1
```

`--json` отдаёт `{projects[], shared[], outdated[]}`: счётчики по проектам,
версии зависимостей с перечнем использующих проектов и union устаревших с
разбивкой по проектам. Коды выхода как в обычном режиме (`1` при ошибках, `3`
при дедлайне, `2` — если корень не читается как каталог).
- Найденный проект — граница: `manifest::scan` уже рекурсивно обходит его, так
что вложенные проекты считаются дважды. Каталог с собственным `.git`
тоже граница, когда на верхнем уровне манифеста нет (обёртки решений,
монорепо-чекауты): иначе один большой клон вложенными манифестами
выбирает весь бюджет поиска, и соседние проекты не попадают в отчёт.
- `shared` учитывает **все** прямые зависимости, включая актуальные.

## Инкрементальные прогоны

`--state FILE` запоминает последний отчёт по каждому проекту вместе с отпечатком
прочитанных входов и опций скана. Неизменившиеся проекты переиспользуют
сохранённый отчёт, поэтому повторный прогон по большому портфелю почти
мгновенный:

```console
$ deps-watch --portfolio ~/work --state ~/.cache/deps-watch/state.json
$ deps-watch --portfolio ~/work --state ~/.cache/deps-watch/state.json
incremental: 12 reused, 0 scanned
```

- Холодный прогон занял 2.83 с, тёплый — 0.01 с на том же проекте.
- Отпечаток покрывает то, что реально читает сканер: все манифесты, lock-файлы
  и props-файлы (`Directory.Packages.props`, `requirements*.txt`, …) в любом
  месте дерева хешируются по содержимому, как и все файлы исходников — правка
  где угодно инвалидирует запись. `--security`/`--transitive`/`--usage`/
  `--changelogs` тоже входят в ключ.
- **Устаревание ограничено.** Последние версии в реестрах и OSV-адвайзори
  меняются сами, поэтому запись живёт не дольше `--state-ttl` секунд
  (по умолчанию час). `--state-ttl 0` полностью отключает переиспользование.
- **Сохраняются только чистые отчёты.** Отчёт с ошибками реестров, ошибками OSV
  или обрезанным (`timed_out`) сканом не кэшируется: один сбойный момент не
  должен становиться постоянным ответом.
- `--no-cache` обходит и состояние, и кэш реестров с ченджлогами
  (печатается подсказка):
  «спросить сеть» и «взять сохранённый ответ» противоречат друг другу.
- Отсутствующий или битый файл состояния игнорируется (просто идёт полный
  скан); файл заменяется атомарно, а неудачные сохранения сообщаются, а не
  теряются молча.
- `--incremental` — то же самое, файл состояния в каталоге кэша по умолчанию.

## Прокси и мироры

- `--proxy URL` — исходящий прокси SOCKS5 / SOCKS4a / HTTP / HTTPS (CONNECT) для
  всех HTTPS-запросов; логин/пароль в URL (`socks5://user:pass@host:1080`). Без
  `--proxy` берутся `HTTPS_PROXY`, `ALL_PROXY`, `HTTP_PROXY`.
- Локальные ресурсы идут **мимо** прокси. Авто-детект оставляет напрямую
  односегментные хосты (`nexus`, `goproxy`), имена с суффиксами
  `.local`/`.internal`/`.intranet`/`.lan`/`.corp`/`.home` и loopback/частные/
  link-local адреса. База `--cargo-registry`, все мироры из `--nexus` и приёмник
  `--metrics-push` регистрируются автоматически.
- `--no-proxy LIST` — явные правила bypass (`nexus.corp`, `10.0.0.0/8`, `.local`,
  `*.example.com`, `registry.local:8443` или `*` для всего). Если `--no-proxy` нет,
  берутся `NO_PROXY`/`no_proxy`, затем ключ `no_proxy` из `.deps-watch.toml`;
  список из CLI побеждает оба.
- `--proxy-all` — проксировать всё, отключив авто-детект локальной сети; явные
  правила `--no-proxy` продолжают  действовать.
- `--resolve HOST:PORT:IP` — жестко задаёт адрес для имени на direct-пути (как
  `curl --resolve`), например `--resolve nexus.corp:443:10.0.0.5`; повторяемо.
  Для цели-IP-литерала не применяется. Оверрайд действует и когда именем задан
  сам прокси-эндпоинт. IPv6-литералы можно брать в скобки (`[fd00::1]:443:…`).
- `--dns-server IP[:PORT]` (повторяемо или через запятую, IPv6 в скобках, порт по
  умолчанию 53) отправляет запросы для direct-целей в свой resolver;
  `--dns-search DOMAIN` добавляет суффиксы к коротким именам (`goproxy` →
  `goproxy.corp.local`, затем bare-имя). Если флагов нет — те же списки берутся
  из `DEPS_WATCH_DNS`/`DEPS_WATCH_DNS_SEARCH`, затем из `dns_servers`/`dns_search`
  в `.deps-watch.toml`; CLI важнее всего.
  - Свой resolver действует только на direct-путь. Цель за прокси резолвит сам
    прокси (SOCKS5 domain / CONNECT), а адрес прокси-эндпоинта всегда ищется
    системным resolver — сломанный DNS не может отрезать egress.
  - `NXDOMAIN` терминален: фолбэка на системный resolver нет. Фолбэк включается
    только если ни один из заданных серверов вообще не ответил
    (transport/таймаут).
  - Протокол — обычный DNS поверх UDP (две попытки на сервер, затем следующий),
    при truncated-ответе повтор по TCP; CNAME разворачиваются, ответы кэшируются
    по TTL.
- Direct-путь читает системный `hosts` **между** `--resolve` и своим resolver:
  IP-литерал → `--resolve` → hosts → свой DNS → система. Поэтому локальное имя
  из `hosts` (Nexus, goproxy, Pushgateway) продолжает работать даже со своим DNS.
  `--hosts-file PATH`, `DEPS_WATCH_HOSTS` или `hosts_file` в `.deps-watch.toml`
  укажут другой файл; CLI важнее всего.
- `--dns-tls` (или префикс `tls://`, например `tls://1.1.1.1:853`) включает
  DNS-over-TLS на порту 853. Сервер валидируется по IP, поэтому сертификат
  должен содержать IP SAN (у публичных resolver'ов есть); `DEPS_WATCH_DNS_TLS=1`
  или `dns_tls = true` включают его для CI и конфига. DNS-over-HTTPS намеренно
  не реализован: нужен бинарный HTTP-ответ, которого ручной клиент не отдаёт.
- Каждый сервер хранит свой транспорт, поэтому plain- и TLS-сервер можно
  смешивать: `--dns-server 10.0.0.53,tls://1.1.1.1`. `--no-dns-tls`
  принудительно включает обычный DNS, даже если задан `dns_tls = true`;
  `DEPS_WATCH_DNS_TLS` принимает `1/true/yes/on` и `0/false/no/off`, а CLI
  важнее обоих.
- `--cargo-registry URL` — cargo-**sparse**-мирор (например, Sonatype Nexus Cargo
  proxy, `sparse+https://…/repository/cargo-proxy/`) вместо API crates.io.
- `--nexus URL` — читает REST API Nexus (`GET /service/rest/v1/repositories`) и
  подхватывает proxy-репозитории как мироры по форматам (npm, PyPI, NuGet,
  RubyGems, Cargo, Go); PyPI — через simple index, Cargo — через sparse index.

- Зеркало отключается на 5 минут только при *транспортной* ошибке
  (connect/DNS/TLS/read/write). Ответ по HTTP — 404 для пакета, которого там
  нет, 401 или 503 — означает, что зеркало живо, и оно остаётся в работе.

## JSON-схема и кэш

- `deps-watch schema` печатает JSON Schema отчёта (`--json`); она же вшита в
  `src/report.schema.json`.
- Ответы реестров кэшируются на диске (по умолчанию `LOCALAPPDATA` / `XDG_CACHE_HOME`,
  либо `--cache-dir DIR`) с TTL 1 час (`--cache-ttl SECS`); `--no-cache` отключает.
  Попадания в кэш помечаются `[cached]` в прогрессе. В том же каталоге и с тем же
  TTL живёт кэш ченджлогов (`changelog-cache.json`).

Что кэшируется, а что нет:

| Данные | Кэш | Свежесть |
|---|---|---|
| Манифесты и lock-файлы проекта | нет | перечитываются с диска **каждый** запуск |
| «Последние версии» из реестров | да — ключ `eco:source:name`, TTL по умолчанию 1 ч | могут отставать до TTL; `--no-cache` / `--cache-ttl 0` для абсолютной свежести |
| Адвайзори OSV (`--security`) | нет | каждый запрос живой |
| Ченджлоги (`--changelogs`) | да — `changelog-cache.json`, тот же TTL; кэшируются и промахи | переиспользуются до TTL; репозиторий опрашивается не чаще раза за окно |
| Сам отчёт | нет | всегда пересобирается |

Локальные файлы не кэшируются, поэтому правка зависимости в проекте видна сразу,
даже с тёплым кэшем — кэш влияет только на свежесть стороны `latest` в сравнении.
Ключ кэша включает источник (`public` / `mirror:<url>` / `cargo-registry:<url>`),
так что смена реестра/мирора никогда не выдаёт устаревшие версии.

## Upgrade-знания

`deps-watch upgrade <spec.json>` превращает release notes в офлайн-пакет, по
которому агент проводит обновление по одному диапазону версий. Spec не зависит
от экосистемы: адаптер заполняет его для Rust, Python, Node, Go, JDK, .NET, PHP,
Ruby или внутренней платформы, а общий рендерер выдаёт:

| Путь | Содержимое |
|---|---|
| `SKILL.md` | точка входа: сводка релизов, действия, чеклист |
| `references/versions/<version>.md` | полные заметки одного релиза |
| `references/availability.md` | с какой версии существует каждый элемент |
| `references/compatibility.md` | изменения, ломающие существующую сборку |
| `manifest.json` | происхождение, URL источников, SHA-256 каждого файла |

`--out DIR` по умолчанию `./upgrade-skill`; `--json` печатает manifest вместо
строки итога. Повторный запуск удаляет файлы версий, вышедших из диапазона.

Spec — обычный JSON; `kind` — `language`, `runtime`, `toolchain` или `library`,
`channel` — `stable` (по умолчанию), `beta` или `nightly`. Неизвестные ключи
отклоняются, поэтому опечатка в адаптере падает громко. Рабочий пример —
`tests/fixtures/upgrade-spec.json`.

```json
{
  "schema": 1,
  "ecosystem": "rust",
  "name": "rust",
  "kind": "language",
  "from": "1.99.0",
  "to": "1.100.0",
  "sources": [{ "label": "releases.rs", "url": "https://releases.rs/" }],
  "releases": [
    {
      "version": "1.100.0",
      "date": "2026-11-12",
      "channel": "stable",
      "notes": "## Language\n\n- ...\n",
      "highlights": ["Raise the toolchain pin"]
    }
  ],
  "availability": [{ "item": "std::example", "since": "1.100.0" }],
  "compatibility": [{ "version": "1.100.0", "note": "..." }]
}
```

### Адаптер Rust

```bash
# пакет для текущего пина тулчейна проекта
deps-watch upgrade rust --cargo-toml Cargo.toml --out ./upgrade-skill

# или пусть --project прочитает любой пин проекта (rust-toolchain*,
# rust-version) и остановится на текущем stable
deps-watch upgrade rust --project . --out ./upgrade-skill

# или явный диапазон; --to по умолчанию — текущий stable
deps-watch upgrade rust --from 1.99 --to 1.100.0 --out ./upgrade-skill

# офлайн: пересборка из уже скачанных страниц
deps-watch upgrade rust --from 1.99 --offline --out ./upgrade-skill
```

| Флаг | Значение |
|---|---|
| `--from V` | первая версия, которая **не** входит в диапазон (текущий пин) |
| `--to V\|latest` | последняя включённая версия; `latest` (по умолчанию) — stable |
| `--cargo-toml FILE` | взять `rust-version`, если `--from` не задан |
| `--project DIR` | взять `--from` из пина самого проекта (`rust-toolchain*`, `rust-version`) |
| `--cache-dir DIR` | каталог кэша (по умолчанию: OS cache dir + `upgrade-notes`) |
| `--offline` | только из кэша; промах — ошибка с именем URL |
| `--refresh` | игнорировать кэш (30 дней) и скачать заново |
| `--spec-out FILE` | дополнительно записать промежуточный нейтральный spec |

Адаптер читает `releases.rs`: сохраняет дату релиза, заметки по секциям, до
четырёх highlights, все новые стабильные API (в индекс availability) и все
compatibility notes. Секции Stabilized APIs, Compiler и Platform Support не идут
в текст: стабильные элементы и так ищутся в индексе availability.

Все адаптеры принимают и `--project DIR`: тогда `--from` берётся из пина
самого проекта — `rust-toolchain*`/`rust-version` для Rust, `.python-version`
для Python, `.nvmrc` для Node.js, директива `go` в `go.mod` для Go и `pom.xml`
для JDK — так пакет покрывает *текущий пин → latest* без ручного указания
версий. `--to` по-прежнему по умолчанию равен текущему stable.

### Адаптер Python

```bash
# минорные версии CPython: 3.12 — текущий пин проекта
deps-watch upgrade python --from 3.12 --to 3.13 --out ./py-upgrade

# или следить за текущим stable-минором
deps-watch upgrade python --from 3.12 --to latest --out ./py-upgrade
```

Версии — минорные (`3.13`): именно на таком уровне Python ведёт документацию.
Список релизов и даты берутся из release API python.org; заметки — из
`docs.python.org/3/whatsnew/<minor>.html`:

| Раздел | Куда попадает |
|---|---|
| Summary – Release Highlights | highlights релиза |
| New Modules | индекс availability |
| Porting to Python 3.X | список compatibility |
| остальное | notes |

Флаги `--offline`, `--refresh`, `--cache-dir` и `--spec-out` работают так же.

### Адаптер Node.js

```bash
# мажорные версии Node.js: 20 — текущая линия проекта
deps-watch upgrade node --from 20 --to 22 --out ./node-upgrade

# или следить за текущим stable-мажором
deps-watch upgrade node --from 20 --to latest --out ./node-upgrade
```

Версии — мажорные (`22`). Список версий, даты и имена LTS берутся из
`nodejs.org/dist/index.json`; заметки — из Markdown-changelog
`CHANGELOG_V<major>.md`:

| Часть changelog | Куда попадает |
|---|---|
| релизы с «Notable Changes» | notes |
| notable changes релиза `x.0.0` | highlights |
| «Semver-Major Commits» релиза `x.0.0` | compatibility |

Ссылки на коммиты и маркеры `(SEMVER-MAJOR)` снимаются, markdown-эскейпы
разворачиваются, pre-release линии не предлагаются. В changelog Node нет
индекса «с какой версии доступно», поэтому availability остаётся пустым — без
догадок.

### Адаптер Go

```bash
# минорные версии Go: 1.22 — версия, на которой собирается проект
deps-watch upgrade go --from 1.22 --to 1.23 --out ./go-upgrade

# или следить за текущим stable-минором
deps-watch upgrade go --from 1.22 --to latest --out ./go-upgrade
```

Версии — минорные (`1.23`). Версии и даты берутся из `go.dev/doc/devel/release`,
заметки — из `go.dev/doc/go1.NN`:

| Часть заметок | Куда попадает |
|---|---|
| абзацы «Changes to the language» | highlights релиза |
| секции «New … package» | индекс availability |
| остальное | notes (вступление и ports отбрасываются) |

Список compatibility остаётся пустым: Go держит обещание совместимости, а в
release notes нет пометок о breaking changes — сгенерированный список был бы
выдумкой. Код-блоки в highlights не попадают.

### Адаптер OpenJDK

```bash
# фича-релизы JDK: 21 — JDK, на котором собирается проект
deps-watch upgrade jdk --from 21 --to 25 --out ./jdk-upgrade

# или следить за текущим выпущенным JDK
deps-watch upgrade jdk --from 21 --to latest --out ./jdk-upgrade
```

Версии — фича-релизы JDK (`25`). Список выпущенных мажоров берётся из ссылок
reference implementation на `jdk.java.net/archive/`; страница каждого мажора
`openjdk.org/projects/jdk/<major>/` содержит таблицу JEP и дату GA.

| Часть страницы | Куда попадает |
|---|---|
| список JEP | notes |
| первые JEP | highlights релиза |
| JEP с remove/deprecate | compatibility |

Availability остаётся пустым: JEP — не запись «API с версии». JDK 8–10
отклоняются — их страницы старше этой разметки.

### Адаптер .NET

```bash
# каналы .NET: переход с 8.0 на 10.0
deps-watch upgrade dotnet --from 8.0 --to 10.0 --out ./dotnet-upgrade

# или стартовать с канала, который уже закреплён в проекте
# (global.json sdk.version или TargetFramework в .csproj)
deps-watch upgrade dotnet --project . --to latest --out ./dotnet-upgrade
```

.NET обновляется по *каналам* (`8.0` → `10.0`), поэтому каждый канал диапазона
становится отдельным релизом. Всё берётся из структурного
`releases-index.json` — HTML не парсится:

| Часть индекса | Куда попадает |
|---|---|
| `channel-version`, `latest-release-date` | версия и дата релиза |
| `release-type`, `support-phase`, `eol-date` | notes (LTS/STS, срок поддержки) |
| `latest-sdk`, `latest-runtime` | notes и пункты чеклиста |
| `security`, `support-phase: eol` | предупреждения в чеклисте |

В метаданных релиза нет текста changelog, поэтому notes синтезируются из этих
полей, а `--to` по умолчанию — последний канал, всё ещё в активной поддержке.
`--from` может браться из `global.json` или `TargetFramework` в `.csproj` с
`--project`. Страница кэшируется; `--offline` пересобирает из кэша.

### Адаптер PHP

```bash
# миноры PHP: переход с 8.2 на 8.4
deps-watch upgrade php --from 8.2 --to 8.4 --out ./php-upgrade

# или стартовать с минора, закреплённого в проекте
# (.php-version или require.php в composer.json)
deps-watch upgrade php --project . --to latest --out ./php-upgrade
```

PHP обновляется по *минорам* (`8.2` → `8.4`), поэтому каждый минор диапазона
становится отдельным релизом с последним патчем этого минора. Всё берётся из
двух структурных JSON-документов — HTML не парсится:

| Часть JSON | Куда попадает |
|---|---|
| `index.php?json` (последний релиз мажора, `supported_versions`) | stable-минор и статус поддержки |
| `index.php?json&version=8&max=1000` (все релизы 8.x) | версия, дата и тег `security` |
| последний патч каждого минора | notes и пункты чеклиста |

В JSON релиза нет текста changelog, поэтому notes синтезируются из патча
(версия, дата, тег security, статус поддержки) и ссылаются на страницу релиза.
`--from` может браться из `.php-version` или `composer.json`
(`config.platform.php`, затем `require.php`) с `--project`. Страницы
кэшируются; `--offline` пересобирает из кэша.

### Адаптер Ruby

```bash
# миноры Ruby: переход с 3.3 на 4.0
deps-watch upgrade ruby --from 3.3 --to 4.0 --out ./ruby-upgrade

# или стартовать с минора, закреплённого в проекте
# (.ruby-version, строка ruby в Gemfile или .tool-versions)
deps-watch upgrade ruby --project . --to latest --out ./ruby-upgrade
```

Ruby обновляется по *минорам* (`3.3` → `4.0`), поэтому каждый минор диапазона
становится отдельным релизом с датой последнего патча этого минора. Всё берётся
из двух источников:

| Источник | Куда попадает |
|---|---|
| таблица `ruby-lang.org/en/downloads/releases/` | последний патч и дата каждого минора, stable-минор |
| `NEWS.md` ветки `ruby_<major>_<minor>` в `ruby/ruby` — «Language changes» | highlights релиза |
| тот же `NEWS.md` — «Compatibility issues» | список compatibility |
| весь `NEWS.md` | notes |

Preview-релизы (`4.1.0-preview1`) пропускаются. `--from` может браться из
`.ruby-version`, строки `ruby` в `Gemfile` или `.tool-versions` с `--project`;
`--to` по умолчанию — текущий stable-минор. Страницы кэшируются; `--offline`
пересобирает из кэша.

### Проверка пакета

```bash
# только целостность: пересчитать хэши против manifest.json
deps-watch upgrade check --dir ./upgrade-skill --local

# + поиск drift относительно текущего stable
deps-watch upgrade check --dir ./upgrade-skill
```

`check` пересчитывает SHA-256 для `SKILL.md` и всех файлов `references/...`,
сообщает о пропавших и изменённых. Без `--local` дополнительно спрашивает
реестр самой экосистемы пакета (releases.rs для Rust, python.org для Python)
о текущем stable и сравнивает с `range.to` — последним релизом, который реально
покрыт заметками, — поэтому пакет, собранный под старую цель, корректно
считается устаревшим. Код выхода 4 означает и drift, и подмену — это готовая
однострочная CI-проверка; `--json` печатает машиночитаемый отчёт с `known`,
`current`, `drift` и результатами по файлам.

## Устройство

- **Без git.** Инструмент никогда не запускает git — только локальные файлы и
  публичные API.
- **Только прямые зависимости**, версии резолвятся из lock-файлов, когда они есть.
- **Малый набор крейтов**: `serde`, `serde_json`, `toml`, `serde_yaml`, `semver`,
  `rustls`, `webpki-roots`, `ring` (SHA-256 для upgrade-манифестов). HTTPS —
  `rustls` + ручной HTTP/1.1, без reqwest/hyper/tokio.
- **Параллельные запросы** к реестрам.
- **`#![forbid(unsafe_code)]`**.

## Авторы

- markovskiy.pavel <webxed@gmail.com>
- DeepSeek Harness & Brothers

## Благодарности

- **[CodeGraph](https://github.com/colbymchenry/codegraph)** — спасибо за идею
  графа зависимостей: транзитивный обход lockfile (`--transitive`) и карта
  использования (`--usage`) выросли из его подхода «references». Отдельное
  спасибо за открытый код и понятную архитектуру — было чему поучиться, не
  копируя ни строки.

## Оформление

| Файл | Назначение |
|---|---|
| `assets/logo-lockup-horizontal.svg` | шапка README (светлая тема) |
| `assets/logo-lockup-horizontal-dark.svg` | шапка README (тёмная, через `<picture>`) |
| `assets/logo-lockup-vertical.svg` | квадратные/стековые контексты |
| `assets/logo-mark.svg` / `logo-mark-dark.svg` | только знак, 64×64 |
| `assets/favicon.svg` | упрощение 16×16 (точка → стрелка) |
| `assets/social-preview.png` | GitHub *Settings → Social preview* (1280×640) |
| `assets/rust-logo.svg` / `rust-logo-dark.svg` | логотип Rust, ряд под заголовком (свет/тьма) |
| `assets/ferris-orig.svg` | Феррис, краб, ряд под заголовком |

Знак живёт и внутри бинарника: `deps-watch --version` и `--help` начинаются с

```console
$ deps-watch --version
●→ deps-watch 1.21.4
   9 ecosystems · no git · one binary · CLI + MCP server
```

Акцентным цветом знак окрашивается только когда stdout — настоящий терминал;
в пайпе вывод остаётся простым, поэтому логи, grep и snapshot-тесты не видят
ANSI-коды (`NO_COLOR` тоже отключает цвет).

Сторонние знаки в `assets/` нам не принадлежат: логотип Rust — Rust Foundation
(товарный знак, используется как «написано на Rust»), Феррис — Karen Rustad
Tölva ([rustacean.net](https://rustacean.net), CC0). Оба показаны маленькими и
не являются частью собственного знака проекта.

Смысл знака — «9 экосистем → один выход»: три точки-источника сходятся в
акцентный `>` (отчёт). Чернила `#2b2b2b`, акцент `#e8890c`.

## Машинная навигация

Людям — [содержание](#содержание-и-глоссарий), агентам — индекс в
`README.md` → [machine navigation](README.md#machine-navigation): это фенс-блок
YAML между `<!-- nav:start -->` и `<!-- nav:end -->` со стабильными якорями.

У CLI четыре машинных входа, которые не расходятся с кодом:
`deps-watch --help` (все флаги), `deps-watch schema` (схема отчёта),
`deps-watch pr-check --schema` (схема вердикта) и `deps-watch skill`
(инструкции агенту). MCP-клиент получает тот же инвентарь через `tools/list`,
`resources/list` и `prompts/list`.

## Лицензия

MIT.
