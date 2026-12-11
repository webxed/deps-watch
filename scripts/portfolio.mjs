#!/usr/bin/env node
/**
 * Regenerates portfolio/README.md and portfolio/STATS.md from a directory of
 * deps-watch Markdown reports.
 *
 *   node scripts/portfolio.mjs --reports <dir> [--links portfolio-links.json]
 *
 * The links file maps a project slug to the pull request opened from its scan:
 *
 *   { "owner/repo": { "pr": 3759, "url": "https://…", "finding": "short text" } }
 *
 * Projects without an entry stay in the table with an em dash, so the portfolio
 * cannot accumulate claims that no PR backs.
 */
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const arg = (name, fallback = null) => {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
};

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = resolve(HERE, '..', 'portfolio');
const REPORTS = resolve(arg('--reports', '.'));
const LINKS = resolve(arg('--links', resolve(HERE, '..', 'portfolio-links.json')));

const links = existsSync(LINKS) ? JSON.parse(readFileSync(LINKS, 'utf8')) : {};
const skip = new Set(['SUMMARY.md', 'SEND-PLAN.md', 'STATS.md', 'SENT.md', 'PR-CANDIDATES.md', 'EXTRA-QUEUE.md']);

const rows = [];
for (const name of readdirSync(REPORTS).filter((n) => n.endsWith('.md') && !skip.has(n))) {
  const text = readFileSync(join(REPORTS, name), 'utf8');
  if (/скан не удался/i.test(text)) continue;
  const num = (re) => {
    const m = re.exec(text);
    return m ? Number(m[1]) : 0;
  };
  const adv = /advisory:\s*critical\s*(\d+)\s*·\s*high\s*(\d+)\s*·\s*moderate\s*(\d+)\s*·\s*low\s*(\d+)/.exec(text);
  rows.push({
    slug: name.replace('.md', '').replace('__', '/'),
    eco: /экосистема:\s*(\S+)/.exec(text)?.[1] ?? '?',
    deps: num(/зависимости:\s*(\d+)/),
    outdated: num(/устарело:\s*(\d+)/),
    vulnerable: num(/уязвимых пакетов:\s*(\d+)/),
    critical: adv ? Number(adv[1]) : 0,
    high: adv ? Number(adv[2]) : 0,
    link: links[name.replace('.md', '').replace('__', '/')] ?? null,
  });
}

rows.sort((a, b) => b.critical + b.high - (a.critical + a.high));
mkdirSync(OUT, { recursive: true });
const withPr = rows.filter((r) => r.link);

const md = `# Portfolio: dependency scans and the PRs they produced

Generated from \`deps-watch --json --security --transitive\` runs on shallow clones.
Projects: **${rows.length}**, dependencies: **${rows.reduce((a, r) => a + r.deps, 0).toLocaleString('en-US')}**,
packages with advisories: **${rows.reduce((a, r) => a + r.vulnerable, 0)}**.

Every pull request below links back to the scan that found the problem, so the claim is
checkable: the command, the version, the advisory and the fix are in the report and in the
PR description.

## Pull requests opened from these scans

${withPr.length ? ['| Project | Finding | Pull request | Status |', '|---|---|---|---|', ...withPr.map((r) => `| ${r.slug} | ${r.link.finding} | [#${r.link.pr}](${r.link.url}) | ${r.link.status === 'closed-by-policy' ? 'closed by project policy' : 'open'} |`)].join('\n') : '_No pull requests yet._'}

## Scanned projects

| Project | Ecosystem | Dependencies | Outdated | Packages with advisories | critical | high | PR |
|---|---|---:|---:|---:|---:|---:|---|
${rows.map((r) => `| [${r.slug}](https://github.com/${r.slug}) | ${r.eco} | ${r.deps} | ${r.outdated} | ${r.vulnerable} | ${r.critical} | ${r.high} | ${r.link ? `[#${r.link.pr}](${r.link.url})${r.link.status === 'closed-by-policy' ? ' (policy)' : ''}` : '—'} |`).join('\n')}

Advisory counts are per project and include transitive dependencies. The report does not yet
distinguish production from development dependencies (deps-watch#3), so a high count alone is
not a reason to open a pull request: we only send PRs where the finding is a runtime dependency
and the advisory has a \`first_patched_version\`.
`;

writeFileSync(join(OUT, 'README.md'), md, 'utf8');
const stats = join(REPORTS, 'STATS.md');
if (existsSync(stats)) copyFileSync(stats, join(OUT, 'STATS.md'));
console.log(`portfolio: ${rows.length} projects, ${withPr.length} with a PR → ${join(OUT, 'README.md')}`);
