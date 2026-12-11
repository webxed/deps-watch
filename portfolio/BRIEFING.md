# deps-watch: где мы и что можно делать прямо сейчас

Брифинг для соседа. Дата: 2026-12-11. Всё проверяемо по ссылкам.

## Что за проект

**[deps-watch](https://github.com/webxed/deps-watch)** — сканер зависимостей: один бинарник,
9 экосистем (npm, pypi, cargo, go, maven, rubygems, nuget, composer, pub), CLI + MCP-сервер.
Смотрит устаревшие версии, advisory через OSV.dev, лицензии, usage, транзитивный граф,
умеет SARIF / CycloneDX / OpenVEX / JUnit / markdown / GitHub-аннотации.

Текущая версия — **1.100.1** (локально установлена через `cargo install --path`).

## Чем занимаемся

Проверяем инструмент на реальных популярных репозиториях: находим проблемы в зависимостях,
открываем PR с маленьким фиксом и **обязательно** указываем, что скан сделан deps-watch.
Цель — чтобы у каждой находки была проверяемая цепочка: отчёт → advisory → PR.

## Что уже сделано

| Что | Сколько |
|---|---|
| Просканировано проектов | **132** |
| Зависимостей в них | 18 084 |
| Устаревших | 11 615 |
| Пакетов с advisory | 2 221 |
| Advisory critical / high | 450 / 3 226 |
| Открыто PR | 1 ([codegraph#3759](https://github.com/colbymchenry/codegraph/pull/3759)) |
| Заведено issue в deps-watch | 5 (#2 закрыт, #3–#6 открыты) |

Сводные данные — рядом: [`README.md`](README.md) (таблица всех проектов и ссылки на PR) и [`STATS.md`](STATS.md).

В самом репозитории уже лежит **`portfolio/README.md`**, сгенерированный из отчётов:
таблица всех проектов и колонка PR. Правило: скан, по которому открыт PR, обязан там
появиться (`portfolio-links.json` + `node scripts/portfolio.mjs`).

## Готовые issue — можно брать в работу

### [#3](https://github.com/webxed/deps-watch/issues/3) — нет разделения dev/production

Отчёт различает прямые и транзитивные зависимости (`indirect`), но не dev/prod. Из-за этого
в вале по популярным репозиториям половина находок — тестовый тулинг (Storybook, Vitest,
Playwright), и отчёт нельзя использовать как CI-гейт.

Что нужно: поле `dev: true|false|null` в каждой записи, разделение счётчиков в сводке,
флаг `--production-only`, фактор в `risk.factors`. Где данные: `package-lock` v2/v3 (`dev`),
`pnpm-lock` (`dev:` по импортёру), `cargo metadata` (`kind`), PEP 621 extras.

### [#4](https://github.com/webxed/deps-watch/issues/4) — npm-алиасы дают 404

```json
{ "typescript6": "npm:typescript@6.0.3" }
```

Инструмент запрашивает реестр по имени алиаса и получает 404, а настоящий пакет вообще не
проверяется. Воспроизведение: `morluto/rea` (89 deps, `typescript6`), `openclaw/openclaw`
(`@openclaw/fs-safe-captured-0.27.1`). Нужно резолвить из `npm:<name>@<range>` и из
`packages["node_modules/<alias>"].name` в lockfile.

### [#5](https://github.com/webxed/deps-watch/issues/5) — «no latest» и локальные спеки

На `vercel/next.js` три имени (`react-dom-builtin`, `react-is-builtin`,
`react-dom-experimental-builtin`) отдают packument без `versions`/`dist-tags` — это
засчитывается как ошибка скана. Плюс `file:`/`link:`/`workspace:` вообще не должны ходить
в публичный реестр. Нужны три статуса: `skipped (local)`, `unknown (no published versions)`,
`error (lookup failed)`.

### [#6](https://github.com/webxed/deps-watch/issues/6) — не читает `.github/dependabot.yml`

Проекты кодируют политику обновлений в `ignore`/`allow`/`directories`, а deps-watch её
игнорирует и показывает то, что намеренно отложено. Пример: `react/react` игнорирует мажоры
`react`/`next`/`eslint`. Нужен флаг `--respect-dependabot` и применение правил; плюс
`directories`, чтобы не обходить все `examples/` (у next.js это 1097 «зависимостей» вместо
корневых).

Закрыт: [#2](https://github.com/webxed/deps-watch/issues/2) — большой packument
(39 МБ у `vite`); исправлено в 1.100.1 через запрос `/latest`, проверено.

## Планы по PR

Коротко:

**Уровень A — реальный рантайм, фикс в одну строку:**

| Проект | Пакет | Файл |
|---|---|---|
| langchain-ai/langchain | `PyYAML` (critical) | `libs/langchain/pyproject.toml` — **требует issue-first**: шаблон PR ждёт `Fixes #<issue>` |
| Comfy-Org/ComfyUI | `Pillow` | `requirements.txt` |
| AUTOMATIC1111/stable-diffusion-webui | `Pillow`, `GitPython` | `requirements_versions.txt` |

**Снят с очереди:** `open-webui/open-webui` — PR [#36168](https://github.com/open-webui/open-webui/pull/36168)
закрыт ботом через минуту: проект принимает только приглашённые контрибьюции, требует ветку
`dev`, ссылку на issue и текст CLA. По правилам проекта не переоткрываем.

**Уровень B** (проверить манифесты перед отправкой): next.js (40 critical, но из `examples/`),
supabase (монорепо), astral-sh/uv (Python-зависимости тестовых окружений), markitdown
(optional-конвертеры), excalidraw (next в примерах).

**Уровень C — не отправлять:** vue, ollama, cc-switch (dev-тулинг), jekyll (nokogiri в
test-группе Gemfile).

Правила: 2–3 проекта в день, один проект — одно касание,
перед отправкой подтвердить `first_patched_version`, внешние отправки только с согласия
владельца репозитория.

## Как помочь

1. Взять одну из открытых issue (#3–#6) — они независимы, каждая воспроизводится.
2. Или прогнать сканы по проектам уровня B и подтвердить, dev это или prod: нужна сверка
   `dependencies` против `devDependencies`/extras, без неё PR отправлять нельзя.
3. Или проверить свежие фиксы на реальных репозиториях: `vite` (должен проходить без ошибок),
   алиасы (`morluto/rea`), «no latest» (`vercel/next.js`).

## Полезные команды

```powershell
# полный скан проекта
deps-watch <путь или клон> --json --security --transitive --timeout 20 --max-time 900

# проверка телеметрии/обновления
deps-watch --update

# пересобрать портфолио после нового PR
node scripts/portfolio.mjs --reports <каталог с MD-отчётами>
```

Ничего во внешние репозитории без явного согласия владельца не отправляем.
