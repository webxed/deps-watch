#!/usr/bin/env node
/**
 * Finds new projects for portfolio/projects.json: popular, alive repositories
 * that are not in the portfolio yet. Scanning is done by CI (portfolio.yml);
 * this script only discovers candidates and appends them to the list.
 *
 *   node discover-portfolio-additions.mjs --dry-run
 *   node discover-portfolio-additions.mjs --limit 80 --apply
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '..');
const PROJECTS = join(REPO, 'portfolio', 'projects.json');
const OUT = join(REPO, 'portfolio', 'discovery-candidates.json');

const args = process.argv.slice(2);
const arg = (name, fallback = null) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const dryRun = args.includes('--dry-run');
const apply = args.includes('--apply');
const limit = Number(arg('--limit', '80'));

const ECO = {
  TypeScript: 'npm', JavaScript: 'npm', Svelte: 'npm', Vue: 'npm',
  Python: 'pypi', Rust: 'cargo', Go: 'go', Java: 'maven', Kotlin: 'maven',
  'C#': 'nuget', PHP: 'composer', Ruby: 'rubygems', Dart: 'pub',
};
// collections, courses and Awesome lists do not belong in the portfolio
const SKIP_DESC = /awesome|books|roadmap|tutorial|primer|course|interview|resources|cheatsheet|curriculum|learning|guide|examples|collection|list of|definitive list|algorithms implemented|agent skills|share interesting|template for|boilerplate/i;

const known = new Set();
if (existsSync(PROJECTS)) {
  for (const p of JSON.parse(readFileSync(PROJECTS, 'utf8')).projects ?? []) known.add(p.slug.toLowerCase());
}

const since = new Date(Date.now() - 30 * 86400000).toISOString().slice(0, 10);
const languages = Object.keys(ECO);
const queries = [];
for (const language of languages) {
  queries.push(`stars:8000..60000 archived:false fork:false language:"${language}" pushed:>${since}`);
  queries.push(`stars:2000..8000 archived:false fork:false language:"${language}" pushed:>${since}`);
}
// topic queries: what people are reading right now
for (const topic of ['mcp', 'ai-agents', 'llm', 'security', 'devops']) {
  queries.push(`topic:${topic} stars:1000..30000 archived:false fork:false pushed:>${since}`);
}

const gh = (url) => JSON.parse(execFileSync('gh', ['api', '-X', 'GET', url], { encoding: 'utf8', timeout: 120000, stdio: ['ignore', 'pipe', 'ignore'] }));

// the portfolio only makes sense for projects with a dependency manifest
const MANIFESTS = new Set(['package.json', 'pyproject.toml', 'requirements.txt', 'setup.py', 'Cargo.toml', 'go.mod', 'pom.xml', 'build.gradle', 'build.gradle.kts', 'composer.json', 'Gemfile', 'pubspec.yaml', 'Pipfile']);
const manifestCache = new Map();
const hasManifest = (slug) => {
  if (manifestCache.has(slug)) return manifestCache.get(slug);
  let ok = false;
  try {
    const listing = gh(`https://api.github.com/repos/${slug}/contents/`);
    ok = Array.isArray(listing) && listing.some((e) => MANIFESTS.has(e.name) || /\.csproj$/.test(e.name));
  } catch {
    ok = false;
  }
  manifestCache.set(slug, ok);
  return ok;
};

const found = new Map();
let requests = 0;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

for (let page = 1; page <= 3; page += 1) {
  for (const q of queries) {
    if (found.size >= limit) break;
    const url = `https://api.github.com/search/repositories?q=${encodeURIComponent(q)}&per_page=25&page=${page}&sort=updated`;
    let payload;
    try {
      payload = gh(url);
    } catch (error) {
      await sleep(15000);
      try {
        payload = gh(url);
      } catch {
        continue;
      }
    }
    requests += 1;
    for (const item of payload.items ?? []) {
      const slug = item.full_name;
      if (known.has(slug.toLowerCase()) || found.has(slug)) continue;
      if (SKIP_DESC.test(item.description ?? '')) continue;
      if (!item.language || !ECO[item.language]) continue;
      if ((item.size ?? 0) > 300000) continue;
      if (!hasManifest(slug)) continue;
      found.set(slug, {
        slug,
        eco: ECO[item.language],
        stars: item.stargazers_count,
        openIssues: item.open_issues_count,
        pushedAt: item.pushed_at,
        language: item.language,
        topics: item.topics ?? [],
        description: (item.description ?? '').slice(0, 140),
        query: q,
      });
    }
    await sleep(2200);
  }
  if (found.size >= limit) break;
}

const candidates = [...found.values()].sort((a, b) => b.stars - a.stars);

if (!dryRun) {
  writeFileSync(OUT, JSON.stringify({ generatedAt: new Date().toISOString(), requests, candidates }, null, 1) + '\n', 'utf8');
}

console.log(`queries: ${queries.length}, API calls: ${requests}, new candidates: ${candidates.length}`);
for (const c of candidates.slice(0, 25)) {
  console.log(`  ${String(c.stars).padStart(6)}★ ${c.eco.padEnd(9)} ${c.slug.padEnd(45)} ${c.description.slice(0, 60)}`);
}
console.log(`\nfile: ${OUT}`);

if (apply) {
  const db = JSON.parse(readFileSync(PROJECTS, 'utf8'));
  const have = new Set((db.projects ?? []).map((p) => p.slug.toLowerCase()));
  const added = candidates.filter((c) => !have.has(c.slug.toLowerCase())).map((c) => ({ slug: c.slug, eco: c.eco }));
  db.projects = [...(db.projects ?? []), ...added].sort((a, b) => a.slug.localeCompare(b.slug));
  db.updatedAt = new Date().toISOString().slice(0, 16) + 'Z';
  writeFileSync(PROJECTS, JSON.stringify(db, null, 1) + '\n', 'utf8');
  console.log(`added to ${PROJECTS}: ${added.length} (total ${db.projects.length})`);
}
