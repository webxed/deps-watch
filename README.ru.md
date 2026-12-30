<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-lockup-horizontal-dark.svg">
    <img src="assets/logo-lockup-horizontal.svg" alt="deps-watch" width="320">
  </picture>
</p>

# deps-watch (Rust)

[![crates.io](https://img.shields.io/crates/v/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![downloads](https://img.shields.io/crates/d/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![license](https://img.shields.io/crates/l/deps-watch.svg)](LICENSE)
![binary size](https://img.shields.io/badge/binary-%3C10%20MB-informational)
![MCP](https://img.shields.io/badge/MCP-server-blueviolet)
![ecosystems](https://img.shields.io/badge/ecosystems-9-brightgreen)
[![npm](https://img.shields.io/npm/v/deps-watch-mcp.svg)](https://www.npmjs.com/package/deps-watch-mcp)

[![Deps Watch MCP server](https://mcprush.com/badge/deps-watch-mcp/card.svg)](https://mcprush.com/to/deps-watch-mcp?ref=badge)

[![deps-watch MCP server](https://glama.ai/mcp/servers/webxed/deps-watch/badges/score.svg)](https://glama.ai/mcp/servers/webxed/deps-watch)

Гигиена зависимостей для девяти экосистем — устаревшие версии, advisories из OSV, политика
лицензий и готовность проекта к PR — в одном статическом бинарнике. CLI **и** MCP-сервер,
git не требуется.

Опубликован на crates.io как [`deps-watch`](https://crates.io/crates/deps-watch):
`cargo install deps-watch --locked`.

- MCP Registry name: `mcp-name: io.github.webxed/deps-watch`
- npm-пакет: [`deps-watch-mcp`](https://www.npmjs.com/package/deps-watch-mcp) — `npx -y deps-watch-mcp` (npm-дистрибутив для браузеров MCP Registry вроде Zed)
- mcprush: [Deps Watch MCP](https://mcprush.com/webxed/deps-watch-mcp) — оценка и инструменты в каталоге

### Что он находит — замер на 1015 публичных репозиториях

Живая доска: **<https://webxed.github.io/deps-watch/>** — те же числа в виде фильтруемой таблицы.

**deps-watch world:** десять планет-экосистем и все 1015 проектов с доски — клик по планете останавливает орбиты и показывает все её проекты на «нитях качества» (зелёные — ≥50% свежих, янтарные — 25–49%, красные — <25%). Размер планеты — число зависимостей, цвет — экосистема; каждая точка — проект (размер точки = зависимости). При увеличении появляются подписи; клик по проекту приближает звезду зависимостей первого уровня (назад — на уровень выше); перетаскивание левой кнопкой двигает вид влево/вправо и вверх/вниз; кнопки «назад/вперёд» браузера ходят по уровням. На каждом уровне есть досье: у планеты — проекты, зависимости, outdated/vulnerable, звёзды и fresh share; у проекта — зависимости, fresh/vulnerable/critical/high, риск и список прямых зависимостей. Где свежесть пакетов известна (demo CycloneDX), звезда сохраняет индивидуальные зелёный/янтарный/красный цвета; иначе её узлы, нити, кольцо центра и плашки наследуют цвет уровня свежести проекта. Каждая планета также носит небольшую статичную снежную шапку и одну золотую звезду к Новому году; декор не анимирован и не перехватывает клики. **<https://webxed.github.io/deps-watch/world.html>**

- **Мобильные:** карта подстраивается под экран телефона; кнопки `−` / `+`, сенсорная панорама и сенсорный D-pad в ТЕТРИСЕ позволяют играть без мыши и клавиатуры.
- **ТЕТРИС:** открывается из верхнего баннера или кнопкой **ТЕТРИС** под кнопкой «Назад» — она видна после входа в планету или проект. Голубые блоки — свежие пакеты, красные — протухшие; дырявый срез (`vulnerable > 0`) делает все блоки красными. Каждая фигура названа пакетом из текущего среза (прямые зависимости в проекте, объединение по экосистеме на планете); каждая сгоревшая линия двигает полосу **ПРОГРЕСС СБОРКИ** на 10% к 100%. Тема привязана к выбранному срезу — доля свежих/протухших, правило «все красные» и счётчики critical/high в HUD; при выборе другого репозитория начинается новая игра с его палитрой и пакетами, а не продолжение старого сейва. На уровне планеты TETRIS, наоборот, подхватывает последнюю сохранёнку; RESTART там начинает новую игру с темой планеты. На 100% экран **ПАКЕТ СОБРАН!** останавливает игру и показывает **ПРОВЕРИТЬ !** — она открывает GitHub-ишью с результатами (самозаявленная, с меткой scan-request — workflow заодно сканирует этот репозиторий), а также **ПРОДОЛЖИТЬ** — она начинает новую сборку с 0% для следующего пакета той же экосистемы и сохраняет общий счёт и LEVEL (суммарно сгоревшие линии). На GAME OVER кнопка SCREENSHOT + ISSUE копирует PNG поля в буфер обмена и открывает заполненную loss-ишью — скан зависимостей не запускается. Поле, текущая и следующая фигура, счёт, уровень и AUTO автосохраняются в браузере; **АВТО** отдаёт игру машине: выбранная фигура видимо падает по одной клетке, а автопилот держит стакан чуть выше половины и при опасности очищает верхние ряды, так что не проигрывает. В шапке доски и clean-страницы есть маленькое превью настоящей игры со ссылкой сразу в ТЕТРИС — это анимированный WebP на 42 КБ, поэтому JS игры на этих страницах не загружается.
- **Языки:** на всех трёх страницах есть переключатель **EN / RU / 中文** в шапке; выбор запоминается. Ещё у страниц общие `favicon.ico` на несколько размеров и `favicon.svg`.


<p align="center">
  <a href="https://webxed.github.io/deps-watch/world.html"><img src="assets/world-collage.png" alt="коллаж deps-watch world: солнечная карта десяти планет-экосистем → планета npm с 342 проектами на нитях качества → звезда зависимостей первого уровня react/react (348 прямых зависимостей, 78 vulnerable, 17 critical)" width="1200"></a>
</p>

Интерактивные тесты сайта: `node scripts/test-site.mjs` (Chrome/Chromium через CDP, после двух скриптов сборки).
**Check your repository:** вставьте публичный GitHub URL в [форму на доске](https://webxed.github.io/deps-watch/#check) — откроется issue `scan-request`, а workflow опубликует отчёт deps-watch в этом issue. Бот `/scan` доступен владельцам, участникам и коллабораторам репозитория: напишите `/scan owner/repo` в любом issue или pull request этого репозитория или добавьте того же бота в свой репозиторий ([`templates/deps-watch-bot.yml`](templates/deps-watch-bot.yml), см. [CI-RECIPES.md](CI-RECIPES.md#add-the-bot-to-your-repository)). Код репозитория не выполняется — читаются только манифесты и локи.

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-overview.png" alt="доска deps-watch — 8 advisory исправлено нашими PR, 952 репозитория в рейтинге, 100 951 зависимостей, 11 328 пакетов с advisory" width="900"></a>
</p>

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-table.png" alt="таблица доски deps-watch — репозитории по critical/high advisory, со звёздами, % устаревших, риском и verified PR" width="900"></a>
</p>

**1015 репозиториев на доске · 102 987 зависимостей · 11 778 пакетов с advisory · 2 007 critical и 15 053 high · 57% устаревших.**
Снимок обновляется из CI опубликованным бинарём, и у каждой записи в
[`portfolio/`](portfolio/README.md) стоит дата скана.

Отдельный каталог репозиториев, где на момент скана не нашлось известных advisory: [`portfolio/CLEAN.md`](portfolio/CLEAN.md) · [страница «clean» на доске](https://webxed.github.io/deps-watch/clean.html).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rust-logo-dark.svg">
    <img src="assets/rust-logo.svg" alt="Rust" height="26">
  </picture>
  <a href="https://rustacean.net"><img src="assets/ferris-orig.svg" alt="Феррис, краб" height="26"></a>
</p>

## Зачем

Renovate/Dependabot ищут и обновляют зависимости через git (клон, ветка, PR) и
живут в CI. `deps-watch` — наоборот: маленький локальный инструмент, который
читает манифесты проекта, спрашивает публичные реестры о последних версиях и
отдаёт JSON. Дальше JSON скармливается агенту для дайджеста.

## Демо

![Демо deps-watch MCP: агент сканирует fastify/fast-json-stringify, предлагает fast-uri 4.2.4 и ajv 8.20.0, пользователь отвечает y, повторный скан показывает 0 уязвимых](assets/demo-mcp.gif)

Скриптованный терминальный ролик на реальном выводе `deps-watch mcp` по
[fastify/fast-json-stringify](https://github.com/fastify/fast-json-stringify): агент вызывает
MCP-инструмент `scan_dependencies`, видит 2 уязвимые прямые зависимости из 16, предлагает
`fast-uri` 4.0.0 → 4.2.4 (11 advisory) и `ajv` 8.12.0 → 8.20.0 (1), пользователь вводит `y`, и
повторный скан показывает `0 vulnerable`.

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

## Куда он вписывается

| | Нужен git | Экосистемы | Устаревшие + advisories вместе | Машиночитаемость | Agent-native | Один бинарник |
|---|---|---|---|---|---|---|
| **deps-watch** | нет | 9 | да | JSON, SARIF, CycloneDX, OpenVEX, JUnit | MCP-сервер + `skill` | **<10 MB** |
| Dependabot | да (PR) | поддерживаемые GitHub | только в своих PR обновлений | через GitHub API | нет | нет |
| Renovate | да (PR) | много | только в своих PR обновлений | через свой конфиг | нет | нет |
| OSV-Scanner | опционально | много lock-файлов | только advisories | JSON, SARIF | нет | да |
| Trivy | нет | контейнеры + ФС | только advisories | JSON, SARIF, SBOM | нет | да |
| `cargo audit` / `pip-audit` / `npm audit` | нет | по одной | только advisories | у каждого своё | нет | у каждого своё |

Ниша выбрана осознанно: это не «ещё один обновлятор», а быстрый первый взгляд,
который работает по всем экосистемам, не требует доступа к репозиторию и может
управляться агентом через MCP — включая языковые миграции, где
`deps-watch upgrade` рендерит knowledge-пакет (release notes, breaking-изменения,
пошаговый план), а не список версий.

## Установка

```bash
cargo install deps-watch --locked      # crates.io — нужен Rust-тулчейн
```

Готовые бинарники для Linux, macOS и Windows — на
[странице релизов](https://github.com/webxed/deps-watch/releases); Rust-тулчейн не нужен.
Сборка из исходников, self-checks и pre-commit-хук: [README/ru/install.md](README/ru/install.md).

```bash
deps-watch --version           # ●→ deps-watch 1.131.0
deps-watch --help              # все флаги, коды выхода и цели интеграции
```

Подключение к агенту: `deps-watch mcp-config --target zed` (или `claude`, `vscode`, `codex`, `opencode`, `dsh`).

## Быстрый старт

```bash
deps-watch . --security --transitive               # advisories в манифесте и по всему графу лока
deps-watch . --audit --transitive                  # + yanked/deprecated пакеты и лицензии
deps-watch . --security --fail-on-severity high    # exit 4 на high/critical advisory — то, что ставят в CI-гейт
deps-watch . --format sarif > deps-watch.sarif     # отчёты для code scanning; ещё markdown, junit, github, html
```

- Рецепты для CI (GitHub Actions, GitLab, Jenkins, Bitbucket, CircleCI, Azure) и бот `/scan`, которого можно добавить в любой репозиторий: [CI-RECIPES.md](CI-RECIPES.md).
- Все режимы и флаги: [README/ru/usage.md](README/ru/usage.md) и [README/ru/options.md](README/ru/options.md).
- MCP-сервер для агентов: [README/ru/mcp.md](README/ru/mcp.md).

## Документация

Этот README — точка входа: что это, чем он отличается и первые команды. Справочник лежит в
каталоге [`README/ru/`](README/ru/); англоязычная версия — в [`README/`](README/) и [README.md](README.md). Китайская версия — [README.zh.md](README.zh.md) и [`README/zh/`](README/zh/).

| Гайд | На какой вопрос отвечает |
|---|---|
| [Установка](README/ru/install.md) | crates.io, готовый бинарник, сборка из исходников, self-checks, pre-commit |
| [Использование](README/ru/usage.md) | готовые рецепты для всех режимов |
| [Готовность к pull request](README/ru/usage.md#готовность-к-pull-request) | `pr-check`: примут ли PR |
| [Параметры](README/ru/options.md) | все флаги, сгруппированные, с зависимостями |
| [Матрица политик](README/ru/options.md#матрица-политик) | файл правил: info / warn / fail по severity, CVSS, глобам пакетов |
| [Коды выхода](README/ru/options.md#коды-выхода) | 0/1/2/3/4 и на что ставить гейт в CI |
| [CI и pull request](README/ru/ci.md) | baseline, waivers, SARIF, аннотации; рецепты в [CI-RECIPES.md](CI-RECIPES.md) |
| [MCP](README/ru/mcp.md) | инструменты, ресурсы, промпты, конфиг клиента, agent skill |
| [Экосистемы](README/ru/scanning.md#экосистемы) | какие манифесты и локи читаются |
| [Безопасность](README/ru/scanning.md#безопасность) | OSV, транзитивный граф, гейты |
| [Карта использования](README/ru/scanning.md#карта-использования) | `--usage`: ссылки, неиспользуемые зависимости, влияние |
| [Портфель проектов](README/ru/scanning.md#портфель-проектов) | много проектов за один прогон |
| [Инкрементальные прогоны](README/ru/operations.md#инкрементальные-прогоны) | `--state`, фингерпринты, переиспользование |
| [Прокси и мироры](README/ru/operations.md#прокси-и-мироры) | прокси, DNS, Nexus, корпоративные CA |
| [JSON-схема и кэш](README/ru/operations.md#json-схема-и-кэш) | схема отчёта и бандлы кэша |
| [Upgrade-знания](README/ru/upgrade.md) | пакеты `upgrade` для агентов |
| [Архитектура](README/ru/architecture.md) | модули, пайплайн, сетевой стек, принципы устройства |
| [История и демо](README/ru/history.md) | что добавил 1.x, двенадцать демо-репозиториев, снимок их advisory |
| [Авторы и благодарности](README/ru/credits.md) | авторы, благодарности, оформление |
| [Машинная навигация](#машинная-навигация) | указатель по этому файлу и гайдам |

## Машинная навигация

Людям — [документация](#документация), агентам — машинный индекс в
`README.md` → [machine navigation](README.md#machine-navigation): это фенс-блок
YAML между `<!-- nav:start -->` и `<!-- nav:end -->` со стабильными якорями
корневого README и картой `documents:` по всем гайдам (включая русские в `README/ru/`).

У CLI четыре машинных входа, которые не расходятся с кодом:
`deps-watch --help` (все флаги), `deps-watch schema` (схема отчёта),
`deps-watch pr-check --schema` (схема вердикта) и `deps-watch skill`
(инструкции агенту). MCP-клиент получает тот же инвентарь через `tools/list`,
`resources/list` и `prompts/list`.

## Лицензия

MIT · © 2026 markovskiy.pavel.
