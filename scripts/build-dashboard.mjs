#!/usr/bin/env node
/**
 * Builds the public dashboard (static HTML) from the portfolio data.
 *
 *   node scripts/build-dashboard.mjs
 *
 * Input:  portfolio/projects.json, portfolio/summaries.json, portfolio-links.json
 * Output: dashboard/site/index.html, dashboard/site/data.json
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(ROOT, 'dashboard', 'site');

const read = (p) => JSON.parse(readFileSync(join(ROOT, p), 'utf8'));
const projects = read('portfolio/projects.json').projects;
const { summaries, updatedAt, appVersion } = read('portfolio/summaries.json');
const links = JSON.parse(readFileSync(join(ROOT, 'portfolio-links.json'), 'utf8'));

const rows = projects
  .filter((p) => summaries[p.slug] && !summaries[p.slug].scanError && summaries[p.slug].deps > 0)
  .map((p) => {
    const s = summaries[p.slug];
    // small projects otherwise dominate: the denominator never drops below 30
    const risk = (s.critical * 3 + s.high) / Math.max(s.deps, 30) * 100;
    return {
      slug: p.slug,
      eco: s.eco ?? p.eco ?? '?',
      deps: s.deps,
      outdated: s.outdated ?? 0,
      vulnerable: s.vulnerable ?? 0,
      critical: s.critical ?? 0,
      high: s.high ?? 0,
      risk: Math.round(risk * 10) / 10,
      scannedAt: s.scannedAt ?? '',
      pr: links[p.slug]?.url ?? null,
      finding: links[p.slug]?.finding ?? null,
    };
  })
  .sort((a, b) => b.critical * 3 + b.high - (a.critical * 3 + a.high) || b.risk - a.risk);

const totals = rows.reduce(
  (a, r) => ({
    deps: a.deps + r.deps,
    outdated: a.outdated + r.outdated,
    vulnerable: a.vulnerable + r.vulnerable,
    critical: a.critical + r.critical,
    high: a.high + r.high,
  }),
  { deps: 0, outdated: 0, vulnerable: 0, critical: 0, high: 0 },
);

const byEco = {};
for (const r of rows) {
  const e = (byEco[r.eco] ??= { projects: 0, critical: 0, high: 0 });
  e.projects += 1;
  e.critical += r.critical;
  e.high += r.high;
}

const generated = new Date().toISOString().slice(0, 16) + 'Z';
const payload = { rows, totals, byEco, updatedAt, appVersion, generated };

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>deps-watch board — dependency risk in public repositories</title>
<meta name="description" content="Dependency scans of public GitHub repositories: outdated packages, advisories, critical and high findings, normalised per 100 dependencies.">
<style>
  :root { --bg:#0d1117; --panel:#161b22; --line:#30363d; --fg:#e6edf3; --dim:#8b949e; --accent:#ff8a4c; --blue:#58a6ff; --green:#3fb950; --red:#f85149; }
  * { box-sizing:border-box; }
  body { margin:0; background:var(--bg); color:var(--fg); font:15px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; }
  a { color:var(--blue); text-decoration:none; }
  a:hover { text-decoration:underline; }
  header { padding:40px 24px 12px; max-width:1200px; margin:0 auto; }
  h1 { font-size:30px; margin:0 0 6px; letter-spacing:-.02em; }
  h1 span { color:var(--accent); }
  .sub { color:var(--dim); max-width:760px; }
  .cards { display:grid; grid-template-columns:repeat(auto-fit,minmax(150px,1fr)); gap:12px; max-width:1200px; margin:20px auto; padding:0 24px; }
  .card { background:var(--panel); border:1px solid var(--line); border-radius:10px; padding:14px 16px; }
  .card b { display:block; font-size:24px; font-variant-numeric:tabular-nums; }
  .card small { color:var(--dim); font-size:12px; text-transform:uppercase; letter-spacing:.06em; }
  .controls { display:flex; flex-wrap:wrap; gap:10px; align-items:center; max-width:1200px; margin:8px auto 0; padding:0 24px; }
  input[type=search], select { background:var(--panel); color:var(--fg); border:1px solid var(--line); border-radius:8px; padding:8px 10px; font-size:14px; }
  input[type=search] { flex:1 1 260px; }
  label.chk { color:var(--dim); font-size:13px; display:flex; gap:6px; align-items:center; }
  .wrap { max-width:1200px; margin:16px auto 60px; padding:0 24px; }
  table { width:100%; border-collapse:collapse; font-variant-numeric:tabular-nums; }
  th, td { text-align:right; padding:8px 10px; border-bottom:1px solid var(--line); white-space:nowrap; }
  th:first-child, td:first-child, th:nth-child(2), td:nth-child(2) { text-align:left; }
  th { color:var(--dim); font-weight:500; font-size:12px; text-transform:uppercase; letter-spacing:.05em; cursor:pointer; user-select:none; position:sticky; top:0; background:var(--bg); }
  th:hover { color:var(--fg); }
  tbody tr:hover { background:#1b2130; }
  .slug { font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:13px; }
  .num-crit { color:var(--red); font-weight:600; }
  .num-high { color:var(--accent); }
  .num-ok { color:var(--dim); }
  .risk { font-weight:600; }
  .bar { height:4px; background:var(--line); border-radius:2px; overflow:hidden; margin-top:4px; min-width:70px; }
  .bar i { display:block; height:100%; background:var(--accent); }
  .tag { font-size:11px; color:var(--dim); border:1px solid var(--line); border-radius:999px; padding:1px 7px; }
  .panel { background:var(--panel); border:1px solid var(--line); border-radius:10px; padding:18px 20px; margin-top:22px; }
  .panel h2 { margin:0 0 8px; font-size:17px; }
  .panel p, .panel li { color:var(--dim); }
  .grid2 { display:grid; grid-template-columns:repeat(auto-fit,minmax(280px,1fr)); gap:18px; }
  footer { border-top:1px solid var(--line); padding:18px 24px 40px; color:var(--dim); font-size:13px; max-width:1200px; margin:0 auto; }
  #detail { position:fixed; inset:0; background:rgba(1,4,9,.72); display:none; align-items:center; justify-content:center; padding:24px; z-index:10; }
  #detail.open { display:flex; }
  #detail .box { background:var(--panel); border:1px solid var(--line); border-radius:12px; max-width:640px; width:100%; padding:22px; max-height:80vh; overflow:auto; }
  #detail h3 { margin:0 0 4px; font-family:ui-monospace,monospace; font-size:16px; }
  #detail dl { display:grid; grid-template-columns:auto 1fr; gap:6px 18px; margin:14px 0; }
  #detail dt { color:var(--dim); }
  #detail dd { margin:0; font-variant-numeric:tabular-nums; }
  .close { float:right; cursor:pointer; color:var(--dim); font-size:20px; line-height:1; }
</style>
</head>
<body>
<header>
  <h1>deps-watch <span>board</span></h1>
  <p class="sub">Dependency scans of public GitHub repositories, taken at each repository's HEAD.
  Ranked by critical + high advisories, with a size-normalised risk column for comparing projects of different scale.
  A snapshot, not a verdict — read the methodology below before quoting a row.</p>
</header>

<section class="cards">
  <div class="card"><b>${rows.length}</b><small>repositories</small></div>
  <div class="card"><b>${totals.deps.toLocaleString('en-US')}</b><small>dependencies</small></div>
  <div class="card"><b>${totals.vulnerable.toLocaleString('en-US')}</b><small>packages with advisories</small></div>
  <div class="card"><b>${totals.critical.toLocaleString('en-US')}</b><small>critical advisories</small></div>
  <div class="card"><b>${totals.high.toLocaleString('en-US')}</b><small>high advisories</small></div>
  <div class="card"><b>${Math.round(totals.outdated / totals.deps * 100)}%</b><small>outdated</small></div>
</section>

<div class="controls">
  <input type="search" id="q" placeholder="Filter by owner/repo or ecosystem…" autocomplete="off">
  <select id="eco"><option value="">all ecosystems</option></select>
  <select id="sort">
    <option value="abs" selected>sort: critical + high</option>
    <option value="risk">sort: risk per 100 deps (deps ≥ 30)</option>
    <option value="crit">sort: critical</option>
    <option value="high">sort: high</option>
    <option value="out">sort: outdated share</option>
    <option value="deps">sort: dependencies</option>
    <option value="name">sort: name</option>
  </select>
  <label class="chk"><input type="checkbox" id="only"> only with advisories</label>
</div>

<div class="wrap">
  <table>
    <thead>
      <tr>
        <th data-k="idx">#</th><th data-k="name">repository</th><th data-k="eco">eco</th>
        <th data-k="deps">deps</th><th data-k="out">outdated</th><th data-k="vuln">vulnerable</th>
        <th data-k="crit">crit</th><th data-k="high">high</th><th data-k="risk">risk/100</th>
        <th data-k="scan">scanned</th><th>PR</th>
      </tr>
    </thead>
    <tbody id="rows"></tbody>
  </table>
</div>

<div class="panel wrap" style="max-width:1200px">
  <div class="grid2">
    <div>
      <h2>How to read this</h2>
      <p><b>risk/100</b> = (critical × 3 + high) ÷ max(dependencies, 30) × 100. The floor keeps a six-dependency project from topping the board;
      it is not a vulnerability score and it does not say a project is unsafe to use.</p>
      <p><b>vulnerable</b> counts packages with at least one known advisory, including transitive and dev
      dependencies. A test runner with an advisory is not a hole in the product.</p>
      <p><b>scanned</b> is the date of the snapshot. Projects fix things daily; a row can be stale the next day.</p>
    </div>
    <div>
      <h2>What this is not</h2>
      <ul>
        <li>Not a ranking of project quality: monorepos, examples and vendored trees inflate the counts.</li>
        <li>Not complete: advisories are matched against OSV/GHSA/RustSec at scan time.</li>
        <li>Not a CVE feed: only findings present in the scanned tree appear here.</li>
      </ul>
      <p>Data: <a href="https://github.com/webxed/deps-watch/tree/main/portfolio">portfolio</a> ·
      methodology and raw numbers in <a href="https://github.com/webxed/deps-watch/blob/main/portfolio/STATS.md">STATS.md</a>.</p>
    </div>
  </div>
</div>

<div id="detail"><div class="box"><span class="close" id="close">×</span><h3 id="d-name"></h3><div id="d-body"></div></div></div>

<footer>
  Generated ${generated} · deps-watch ${esc(appVersion ?? '?')} · snapshot ${esc(updatedAt ?? '?')} ·
  <a href="https://github.com/webxed/deps-watch">source</a> · an empty scan means "no known advisory at scan time", not "safe".
</footer>

<script id="data" type="application/json">${JSON.stringify(payload).replace(/</g, '\\u003c')}</script>
<script>
const data = JSON.parse(document.getElementById('data').textContent);
const rows = data.rows;
const tbody = document.getElementById('rows');
const ecoSel = document.getElementById('eco');
const q = document.getElementById('q');
const sortSel = document.getElementById('sort');
const only = document.getElementById('only');
const detail = document.getElementById('detail');

for (const eco of [...new Set(rows.map(r => r.eco))].sort()) {
  const o = document.createElement('option');
  o.value = eco; o.textContent = eco + ' (' + rows.filter(r => r.eco === eco).length + ')';
  ecoSel.appendChild(o);
}

let state = { k: 'abs', dir: -1 };
const keyOf = (r) => ({
  risk: r.risk, abs: r.critical * 3 + r.high, crit: r.critical, high: r.high,
  out: r.deps ? r.outdated / r.deps : 0, deps: r.deps, name: r.slug, eco: r.eco, idx: 0, vuln: r.vulnerable,
}[state.k]);

function render() {
  const text = q.value.trim().toLowerCase();
  const eco = ecoSel.value;
  let list = rows.filter(r =>
    (!eco || r.eco === eco) &&
    (!only.checked || r.vulnerable > 0) &&
    (!text || r.slug.toLowerCase().includes(text) || r.eco.includes(text))
  );
  list.sort((a, b) => {
    const ka = keyOf(a), kb = keyOf(b);
    if (typeof ka === 'string') return state.dir * ka.localeCompare(kb);
    return state.dir * (ka - kb);
  });
  tbody.innerHTML = list.map((r, i) => {
    const outShare = r.deps ? Math.round(r.outdated / r.deps * 100) : 0;
    const crit = r.critical ? '<span class="num-crit">' + r.critical + '</span>' : '<span class="num-ok">0</span>';
    const high = r.high ? '<span class="num-high">' + r.high + '</span>' : '<span class="num-ok">0</span>';
    return '<tr data-slug="' + r.slug + '">' +
      '<td>' + (i + 1) + '</td>' +
      '<td><span class="slug">' + r.slug + '</span></td>' +
      '<td><span class="tag">' + r.eco + '</span></td>' +
      '<td>' + r.deps + '</td>' +
      '<td>' + outShare + '%<div class="bar"><i style="width:' + Math.min(outShare, 100) + '%"></i></div></td>' +
      '<td>' + r.vulnerable + '</td>' +
      '<td>' + crit + '</td>' +
      '<td>' + high + '</td>' +
      '<td class="risk"><span class="num-' + (r.risk >= 30 ? 'crit' : r.risk >= 10 ? 'high' : 'ok') + '">' + r.risk.toFixed(1) + '</span></td>' +
      '<td>' + (r.scannedAt ? r.scannedAt.slice(0, 10) : '—') + '</td>' +
      '<td>' + (r.pr ? '<a href="' + r.pr + '" target="_blank" rel="noopener">PR ↗</a>' : '—') + '</td>' +
      '</tr>';
  }).join('');
}

tbody.addEventListener('click', (e) => {
  const tr = e.target.closest('tr[data-slug]');
  if (!tr) return;
  const r = rows.find(x => x.slug === tr.dataset.slug);
  document.getElementById('d-name').textContent = r.slug;
  document.getElementById('d-body').innerHTML =
    '<dl>' +
    '<dt>ecosystem</dt><dd>' + r.eco + '</dd>' +
    '<dt>dependencies</dt><dd>' + r.deps + '</dd>' +
    '<dt>outdated</dt><dd>' + r.outdated + '</dd>' +
    '<dt>packages with advisories</dt><dd>' + r.vulnerable + '</dd>' +
    '<dt>critical / high</dt><dd>' + r.critical + ' / ' + r.high + '</dd>' +
    '<dt>risk per 100 deps</dt><dd>' + r.risk.toFixed(1) + '</dd>' +
    '<dt>scanned</dt><dd>' + (r.scannedAt || '—') + '</dd>' +
    '</dl>' +
    (r.finding ? '<p><b>Pull request sent:</b> ' + r.finding.replace(/</g, '&lt;') + '</p>' : '') +
    '<p><a href="https://github.com/' + r.slug + '" target="_blank" rel="noopener">open repository ↗</a> · ' +
    '<a href="https://github.com/webxed/deps-watch/tree/main/portfolio" target="_blank" rel="noopener">portfolio data ↗</a></p>';
  detail.classList.add('open');
});
document.getElementById('close').addEventListener('click', () => detail.classList.remove('open'));
detail.addEventListener('click', (e) => { if (e.target === detail) detail.classList.remove('open'); });

document.querySelectorAll('th[data-k]').forEach(th => {
  th.addEventListener('click', () => {
    const k = th.dataset.k;
    if (k === 'idx' || k === 'scan') return;
    if (state.k === k) state.dir *= -1; else state = { k, dir: k === 'name' || k === 'eco' ? 1 : -1 };
    if (k === 'name') state.dir = 1;
    render();
  });
});

q.addEventListener('input', render);
ecoSel.addEventListener('change', render);
only.addEventListener('change', render);
sortSel.addEventListener('change', () => { state = { k: sortSel.value, dir: sortSel.value === 'name' ? 1 : -1 }; render(); });
render();
</script>
</body>
</html>
`;

mkdirSync(OUT, { recursive: true });
writeFileSync(join(OUT, 'index.html'), html, 'utf8');
writeFileSync(join(OUT, 'data.json'), JSON.stringify(payload, null, 2), 'utf8');
console.log(`dashboard: ${rows.length} repositories, ${totals.deps} deps → ${OUT}`);
