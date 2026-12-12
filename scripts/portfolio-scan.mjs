#!/usr/bin/env node
/**
 * Refreshes portfolio/summaries.json from the latest version of every project
 * in portfolio/projects.json, one rotating batch per run.
 *
 *   node scripts/portfolio-scan.mjs --limit 20        # next 20 stale projects
 *   node scripts/portfolio-scan.mjs --all             # everything (slow)
 *   node scripts/portfolio-scan.mjs --slug owner/repo # one project
 *   node scripts/portfolio-scan.mjs --seed-from DIR   # bootstrap from Markdown reports
 *
 * Uses `deps-watch` from PATH (CI installs the latest published crate) and the
 * project's current default branch (codeload tarball, no git history).
 * Never writes outside portfolio/.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const PORTFOLIO = resolve(HERE, '..', 'portfolio');
const PROJECTS = join(PORTFOLIO, 'projects.json');
const SUMMARIES = join(PORTFOLIO, 'summaries.json');
const TEMP = join(process.env.RUNNER_TEMP ?? process.env.TEMP ?? '/tmp', 'portfolio-scan');
const BIN = process.env.DEPS_WATCH_BIN ?? 'deps-watch';

const args = process.argv.slice(2);
const arg = (name, fallback = null) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const limit = Number(arg('--limit', '20'));
const all = args.includes('--all');
const onlySlug = arg('--slug');
const seedFrom = arg('--seed-from');

const now = () => new Date().toISOString().slice(0, 16) + 'Z';

const parseReport = (report) => ({
  deps: report.total ?? 0,
  outdated: (report.outdated ?? []).filter((o) => o.dev !== true).length,
  vulnerable: report.security_summary?.vulnerable ?? 0,
  critical: (report.security ?? [])
    .flatMap((e) => e.vulns ?? [])
    .filter((v) => /crit/i.test(String(v.severity))).length,
  high: (report.security ?? [])
    .flatMap((e) => e.vulns ?? [])
    .filter((v) => /high/i.test(String(v.severity))).length,
  errors: report.errors ?? 0,
});

const readJson = (path, fallback) => (existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : fallback);

// ---------- seed mode: bootstrap from local Markdown reports ----------
if (seedFrom) {
  const dir = resolve(seedFrom);
  const skip = new Set(['SUMMARY.md', 'STATS.md', 'SEND-PLAN.md', 'SENT.md', 'PR-CANDIDATES.md', 'EXTRA-QUEUE.md', 'README.md', 'BRIEFING.md', 'STARS-PLAN.md', 'STARS-CHANNELS.md']);
  const skipPrefix = /^STARS-/;
  const projects = [];
  const summaries = {};
  for (const name of readdirSync(dir).filter((n) => n.endsWith('.md') && !skip.has(n) && !skipPrefix.test(n))) {
    const text = readFileSync(join(dir, name), 'utf8');
    if (/скан не удался/i.test(text)) continue;
    const slug = name.replace(/\.md$/, '').replace('__', '/');
    const eco = /экосистема:\s*(\S+)/.exec(text)?.[1] ?? '?';
    const adv = /advisory:\s*critical\s*(\d+)\s*·\s*high\s*(\d+)\s*·\s*moderate\s*(\d+)\s*·\s*low\s*(\d+)/.exec(text);
    const scanned = /скан:\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2})/.exec(text)?.[1];
    projects.push({ slug, eco });
    summaries[slug] = {
      eco,
      deps: Number(/зависимости:\s*(\d+)/.exec(text)?.[1] ?? 0),
      outdated: Number(/устарело:\s*(\d+)/.exec(text)?.[1] ?? 0),
      vulnerable: Number(/уязвимых пакетов:\s*(\d+)/.exec(text)?.[1] ?? 0),
      critical: adv ? Number(adv[1]) : 0,
      high: adv ? Number(adv[2]) : 0,
      errors: Number(/ошибок скана:\s*(\d+)/.exec(text)?.[1] ?? 0),
      scannedAt: scanned ? `${scanned}Z` : null,
    };
  }
  projects.sort((a, b) => a.slug.localeCompare(b.slug));
  mkdirSync(PORTFOLIO, { recursive: true });
  writeFileSync(PROJECTS, JSON.stringify({ updatedAt: now(), projects }, null, 1) + '\n', 'utf8');
  writeFileSync(SUMMARIES, JSON.stringify({ updatedAt: now(), summaries }, null, 1) + '\n', 'utf8');
  console.log(`seeded ${projects.length} projects → ${PROJECTS}`);
  process.exit(0);
}

// ---------- refresh mode ----------
const database = readJson(PROJECTS, null);
if (!database) {
  console.error(`missing ${PROJECTS}: run --seed-from <reports-dir> first`);
  process.exit(1);
}
const summaryDb = readJson(SUMMARIES, { summaries: {} });
const summaries = summaryDb.summaries ?? {};

let queue;
if (onlySlug) {
  queue = database.projects.filter((p) => p.slug === onlySlug);
} else if (all) {
  queue = [...database.projects];
} else {
  // stalest first: never scanned before anything else, then oldest timestamp
  queue = [...database.projects].sort((a, b) => {
    const ta = summaries[a.slug]?.scannedAt ?? '';
    const tb = summaries[b.slug]?.scannedAt ?? '';
    return ta.localeCompare(tb);
  }).slice(0, limit);
}

const rawVersion = execFileSync(BIN, ['--version'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const version = /(\d+\.\d+\.\d+)/.exec(rawVersion)?.[1] ?? rawVersion;

function scanProject({ slug, eco }) {
  const dir = join(TEMP, slug.replace('/', '__'));
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const archive = `${dir}.tar.gz`;
  execFileSync('curl', ['-sSL', '--max-time', '900', '-o', archive, `https://codeload.github.com/${slug}/tar.gz/HEAD`], { stdio: 'ignore', timeout: 900000 });
  execFileSync('tar', ['-xzf', archive, '-C', dir, '--strip-components=1'], { stdio: 'ignore', timeout: 900000 });
  rmSync(archive, { force: true });

  let report = {};
  try {
    const out = execFileSync(BIN, [dir, '--json', '--security', '--transitive', '--timeout', '20', '--max-time', '900'], {
      encoding: 'utf8', timeout: 1500000, maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'ignore'],
    });
    report = JSON.parse(out);
  } catch (error) {
    try {
      report = JSON.parse(String(error.stdout || '{}'));
    } catch {
      report = {};
    }
  }
  rmSync(dir, { recursive: true, force: true });
  return { eco, ...parseReport(report), scannedAt: now(), appVersion: version, commit: null };
}

for (const project of queue) {
  process.stdout.write(`${project.slug} (${project.eco}) ... `);
  try {
    summaries[project.slug] = scanProject(project);
    const s = summaries[project.slug];
    console.log(`deps ${s.deps}, outdated ${s.outdated}, vulnerable ${s.vulnerable}, crit ${s.critical}, high ${s.high}`);
  } catch (error) {
    summaries[project.slug] = { ...(summaries[project.slug] ?? { eco: project.eco }), scanError: String(error.message).slice(0, 200), scannedAt: now() };
    console.log(`failed: ${String(error.message).slice(0, 120)}`);
  }
}

mkdirSync(PORTFOLIO, { recursive: true });
writeFileSync(SUMMARIES, JSON.stringify({ updatedAt: now(), appVersion: version, summaries }, null, 1) + '\n', 'utf8');
console.log(`\nupdated ${queue.length} project(s) with ${version} → ${SUMMARIES}`);
