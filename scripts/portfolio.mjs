#!/usr/bin/env node
/**
 * Regenerates portfolio/README.md and portfolio/STATS.md from
 * portfolio/summaries.json (written by portfolio-scan.mjs) and the PR links.
 *
 *   node scripts/portfolio.mjs [--links portfolio-links.json]
 *
 * summaries.json holds one compact record per project: deps, outdated,
 * vulnerable, critical, high, scannedAt and the deps-watch version that produced
 * it. Scanning is done elsewhere (scripts/portfolio-scan.mjs, usually from CI),
 * so this script is deterministic and needs no network.
 */
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const arg = (name, fallback = null) => {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
};

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = resolve(HERE, '..', 'portfolio');
const SUMMARIES = join(OUT, 'summaries.json');
const LINKS = resolve(arg('--links', resolve(HERE, '..', 'portfolio-links.json')));

const summaries = existsSync(SUMMARIES) ? JSON.parse(readFileSync(SUMMARIES, 'utf8')).summaries ?? {} : {};
const links = existsSync(LINKS) ? JSON.parse(readFileSync(LINKS, 'utf8')) : {};
const rows = Object.entries(summaries)
  .filter(([, s]) => !s.scanError && (s.deps ?? 0) > 0)
  .map(([slug, s]) => ({ slug, ...s, link: links[slug] ?? null }))
  .sort((a, b) => b.critical + b.high - (a.critical + a.high));

// проект с PR, но без записи в summaries (сканировали вне портфолио) всё равно
// должен попасть в таблицу: иначе ссылка на PR теряется
for (const [slug, link] of Object.entries(links)) {
  if (rows.some((r) => r.slug === slug)) continue;
  rows.push({ slug, eco: '—', deps: 0, outdated: 0, vulnerable: 0, critical: 0, high: 0, link, unscanned: true });
}
rows.sort((a, b) => b.critical + b.high - (a.critical + a.high));

const withPr = rows.filter((r) => r.link);
const totals = rows.reduce(
  (acc, r) => ({
    deps: acc.deps + r.deps,
    outdated: acc.outdated + r.outdated,
    vulnerable: acc.vulnerable + r.vulnerable,
    critical: acc.critical + r.critical,
    high: acc.high + r.high,
  }),
  { deps: 0, outdated: 0, vulnerable: 0, critical: 0, high: 0 },
);
const generated = existsSync(SUMMARIES) ? JSON.parse(readFileSync(SUMMARIES, 'utf8')) : {};
const ecoRows = [...rows.reduce((map, r) => {
  const acc = map.get(r.eco) ?? { projects: 0, deps: 0, vulnerable: 0, critical: 0, high: 0 };
  acc.projects += 1;
  acc.deps += r.deps;
  acc.vulnerable += r.vulnerable;
  acc.critical += r.critical;
  acc.high += r.high;
  return map.set(r.eco, acc);
}, new Map()).entries()].sort((a, b) => b[1].critical + b[1].high - (a[1].critical + a[1].high));

const statusOf = (link) => (link.status === 'closed-by-policy' ? 'closed by project policy' : 'open');
const prCell = (r) => (r.link ? `[#${r.link.pr}](${r.link.url})${r.link.status === 'closed-by-policy' ? ' (policy)' : ''}` : '—');

const readme = `# Portfolio: dependency scans and the PRs they produced

Refreshed automatically by [\`.github/workflows/portfolio.yml\`](../.github/workflows/portfolio.yml):
every run installs the latest published \`deps-watch\`, scans the next batch of projects at
their current default branch, and rewrites this file. No development session is involved.

Projects: **${rows.length}** · dependencies: **${totals.deps.toLocaleString('en-US')}** ·
packages with advisories: **${totals.vulnerable}** · critical/high advisories:
**${totals.critical}/${totals.high}**.

Last refresh: ${generated.updatedAt ?? 'unknown'} · deps-watch: ${generated.appVersion ?? 'unknown'} ·
per-project \`scannedAt\` is in [\`summaries.json\`](summaries.json). Every pull request opened from these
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

${withPr.length
  ? ['| Project | Finding | Pull request | Status |', '|---|---|---|---|', ...withPr.map((r) => `| ${r.slug} | ${r.link.finding} | [#${r.link.pr}](${r.link.url}) | ${statusOf(r.link)} |`)].join('\n')
  : '_No pull requests yet._'}

## Scanned projects

| Project | Ecosystem | Dependencies | Outdated | Packages with advisories | critical | high | PR |
|---|---|---:|---:|---:|---:|---:|---|
${rows.map((r) => `| [${r.slug}](https://github.com/${r.slug}) | ${r.eco} | ${r.deps} | ${r.outdated} | ${r.vulnerable} | ${r.critical} | ${r.high} | ${prCell(r)} |`).join('\n')}

Advisory counts are per project and include transitive dependencies. The report distinguishes
production from development dependencies, but the portfolio counts both, so a high number is not
by itself a reason to open a pull request: we only send PRs where the finding is a runtime
dependency and the advisory has a \`first_patched_version\`.
`;

const stats = `# Portfolio statistics

Last refresh: ${generated.updatedAt ?? 'unknown'} · deps-watch: ${generated.appVersion ?? 'unknown'}

| Metric | Value |
|---|---:|
| Projects | ${rows.length} |
| Dependencies | ${totals.deps.toLocaleString('en-US')} |
| Outdated | ${totals.outdated.toLocaleString('en-US')} |
| Packages with advisories | ${totals.vulnerable.toLocaleString('en-US')} |
| Advisory critical | ${totals.critical.toLocaleString('en-US')} |
| Advisory high | ${totals.high.toLocaleString('en-US')} |

## By ecosystem

| Ecosystem | Projects | Dependencies | Vulnerable | critical | high |
|---|---:|---:|---:|---:|---:|
${ecoRows.map(([eco, v]) => `| ${eco} | ${v.projects} | ${v.deps} | ${v.vulnerable} | ${v.critical} | ${v.high} |`).join('\n')}

## Highest-risk projects

| Project | Ecosystem | critical | high |
|---|---|---:|---:|
${rows.slice(0, 20).map((r) => `| [${r.slug}](https://github.com/${r.slug}) | ${r.eco} | ${r.critical} | ${r.high} |`).join('\n')}
`;

writeFileSync(join(OUT, 'README.md'), readme, 'utf8');
writeFileSync(join(OUT, 'STATS.md'), stats, 'utf8');
console.log(`portfolio: ${rows.length} projects, ${withPr.length} with a PR → ${join(OUT, 'README.md')}`);
