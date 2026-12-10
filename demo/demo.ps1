<#
.SYNOPSIS
    deps-watch demo: shallow-clone a handful of top-starred projects and run
    every mode against them, writing sanitized reports into demo/reports/.

.DESCRIPTION
    Companion to demo.sh; both produce the same report layout.

    Two deliberate design points:

    * Modes run as separate invocations. `--usage` walks the whole source tree
      and, on a large repository, would spend the entire --max-time budget and
      starve the registry/OSV stages. (The first dry run did exactly that and
      produced reports claiming "0 outdated" with no lookups.)

    * Reports are sanitized. deps-watch records the project by the path you hand
      it, so a raw report leaks the clone directory. Every report is rewritten so
      that directory becomes `owner/repo@<commit>`: the reader sees *which* project
      at *which* commit was measured, not where this demo unpacked it. Per-step
      timings land in each project's timings.txt.

.PARAMETER NoClone
    Reuse clones already in the work dir instead of re-cloning.

.PARAMETER Only
    Run only these slugs (e.g. -Only rust-codex). When exactly one slug is
    given, the portfolio pass targets that clone alone.

.ENVIRONMENT
    DEPS_WATCH_BIN          explicit binary (default: newest of target\release, target\debug)
    DEMO_WORK               clone directory (default: <repo>\.demo-work)
    DEMO_TIMEOUT            per-run --max-time seconds (default: 90)
    DEMO_PORTFOLIO_TIMEOUT  portfolio pass --max-time seconds (default: 300)
    DEMO_COOLDOWN           pause before the portfolio pass, seconds (default: 60)

.EXAMPLE
    pwsh -File demo\demo.ps1
    pwsh -File demo\demo.ps1 -NoClone
    pwsh -File demo\demo.ps1 -Only rust-codex -NoClone
#>
[CmdletBinding()]
param(
    [switch]$NoClone,
    [string[]]$Only
)

$ErrorActionPreference = 'Continue'

$demoDir   = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot  = Split-Path -Parent $demoDir
$reports   = Join-Path $demoDir 'reports'
$work      = if ($env:DEMO_WORK)    { $env:DEMO_WORK }    else { Join-Path $repoRoot '.demo-work' }
$maxTime   = if ($env:DEMO_TIMEOUT) { $env:DEMO_TIMEOUT } else { '90' }

function Find-DepsWatch {
    if ($env:DEPS_WATCH_BIN -and (Test-Path $env:DEPS_WATCH_BIN)) { return $env:DEPS_WATCH_BIN }
    # Newest build wins: a stale release binary would silently demo an older tool
    # (that is how the first attempt reported a version that didn't exist yet).
    $found = @(
        (Join-Path $repoRoot 'target\release\deps-watch.exe'),
        (Join-Path $repoRoot 'target\debug\deps-watch.exe')
    ) | Where-Object { Test-Path $_ } |
        Sort-Object { (Get-Item $_).LastWriteTime } -Descending
    if ($found.Count -gt 0) { return $found[0] }
    $cmd = Get-Command deps-watch -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

$Bin = Find-DepsWatch
if (-not $Bin) {
    Write-Error 'deps-watch binary not found. Build it first: cargo build --release'
    exit 1
}

New-Item -ItemType Directory -Force -Path $reports | Out-Null
New-Item -ItemType Directory -Force -Path $work    | Out-Null

$versionLine  = ((& $Bin --version 2>&1) | Out-String).Trim()
$versionShort = ($versionLine -split '\s+')[-1]
Write-Host "binary: $Bin"
Write-Host $versionLine

# One project per ecosystem, taken from the Top-100-by-stars ranking;
# Signal-Android adds Gradle version-catalog coverage.
$projects = @(
    [pscustomobject]@{ Slug='rust-codex';            Name='openai/codex';          Ecosystem='Rust';       Url='https://github.com/openai/codex' }
    [pscustomobject]@{ Slug='python-yt-dlp';         Name='yt-dlp/yt-dlp';         Ecosystem='Python';     Url='https://github.com/yt-dlp/yt-dlp' }
    [pscustomobject]@{ Slug='javascript-react';      Name='react/react';           Ecosystem='JavaScript'; Url='https://github.com/react/react' }
    [pscustomobject]@{ Slug='typescript-excalidraw'; Name='excalidraw/excalidraw'; Ecosystem='TypeScript'; Url='https://github.com/excalidraw/excalidraw' }
    [pscustomobject]@{ Slug='go-ollama';             Name='ollama/ollama';         Ecosystem='Go';         Url='https://github.com/ollama/ollama' }
    [pscustomobject]@{ Slug='dart-flutter';          Name='flutter/flutter';       Ecosystem='Dart';       Url='https://github.com/flutter/flutter' }
    [pscustomobject]@{ Slug='csharp-powertoys';      Name='microsoft/PowerToys';   Ecosystem='C#';         Url='https://github.com/microsoft/PowerToys' }
    [pscustomobject]@{ Slug='java-hello-algo';       Name='krahets/hello-algo';    Ecosystem='Java';       Url='https://github.com/krahets/hello-algo' }
    [pscustomobject]@{ Slug='kotlin-signal-android'; Name='signalapp/Signal-Android'; Ecosystem='Kotlin';    Url='https://github.com/signalapp/Signal-Android' }
    [pscustomobject]@{ Slug='php-composer';          Name='composer/composer';     Ecosystem='PHP';        Url='https://github.com/composer/composer' }
    [pscustomobject]@{ Slug='ruby-sinatra';          Name='sinatra/sinatra';       Ecosystem='Ruby';       Url='https://github.com/sinatra/sinatra' }
    [pscustomobject]@{ Slug='javascript-omniroute';  Name='cheaper-inference/OmniRoute'; Ecosystem='JavaScript'; Url='https://github.com/cheaper-inference/OmniRoute'; Features='full' }
)

if ($Only) {
    $selected = @($projects | Where-Object { $Only -contains $_.Slug })
    if ($selected.Count -eq 0) {
        Write-Error "no demo project matches: $($Only -join ', ') (slugs: $($projects.Slug -join ', '))"
        exit 1
    }
    $projects = $selected
    Write-Host "running only: $($projects.Slug -join ', ')"
}

# A full run rebuilds every report from scratch. An -Only run must keep the
# other projects' reports, so it clears just the slugs it will rewrite.
if ($Only) {
    foreach ($p in $projects) {
        $stale = Join-Path $reports $p.Slug
        if (Test-Path $stale) { Remove-Item -Recurse -Force $stale }
    }
} else {
    Get-ChildItem -Path $reports -Force | Remove-Item -Recurse -Force
}

# ---- helpers --------------------------------------------------------------

# Strip the clone directory from a report, replacing it with `owner/repo@commit`.
# Path segments stay literal, but any run of separators matches any run: JSON
# escapes backslashes (`C:\\Users`), text reports use one backslash, POSIX paths
# use `/`. Matching stops right after the slug so a relative tail survives
# (`.../<slug>/Cargo.lock` -> `owner/repo@commit/Cargo.lock`). Case-insensitive:
# case-insensitive filesystems mean the same path can be spelled any way.
function Clear-PathLeak {
    param([string]$Path, [string]$Work, [string]$Slug, [string]$Label)
    if (-not (Test-Path $Path)) { return }
    $text = Get-Content -Path $Path -Raw -ErrorAction SilentlyContinue
    if ([string]::IsNullOrEmpty($text)) { return }
    $wkRx = (([regex]::Split($Work, '[\\/]+') | Where-Object { $_ }) |
        ForEach-Object { [regex]::Escape($_) }) -join '[\\/]+'
    $slRx = [regex]::Escape($Slug)
    $rx = '(?i)[^\n"]*?' + $wkRx + '[\\/]+' + $slRx
    $new = [regex]::Replace($text, $rx, $Label)
    if ($new -ne $text) { Set-Content -Path $Path -Value $new -NoNewline -Encoding utf8 }
    # HTML export escapes paths through esc() (& -> &amp;, < -> &lt;, ...), so
    # the raw-work regex above misses them. Repeat with the escaped spelling.
    if ($Path -like '*.html') {
        $text = Get-Content -Path $Path -Raw -ErrorAction SilentlyContinue
        if ([string]::IsNullOrEmpty($text)) { return }
        $hWork = $Work.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace('"', '&quot;').Replace("'", '&#39;')
        $hSlug = $Slug.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace('"', '&quot;').Replace("'", '&#39;')
        $wkRx = (([regex]::Split($hWork, '[\\/]+') | Where-Object { $_ }) |
            ForEach-Object { [regex]::Escape($_) }) -join '[\\/]+'
        $rx = '(?i)[^\n"]*?' + $wkRx + '[\\/]+' + [regex]::Escape($hSlug)
        $new = [regex]::Replace($text, $rx, $Label)
        if ($new -ne $text) { Set-Content -Path $Path -Value $new -NoNewline -Encoding utf8 }
    }
}

function Get-Num {
    param([string]$Path, [string]$Key)
    $text = Get-Content -Path $Path -Raw -ErrorAction SilentlyContinue
    if (-not $text) { return '-' }
    $m = [regex]::Match($text, ('"{0}":\s*(\d+)' -f [regex]::Escape($Key)))
    if ($m.Success) { return $m.Groups[1].Value }
    return '0'
}

# Count array elements of a top-level JSON key ("outdated": [ {...}, ... ]) with
# a regex over the sanitized text: track string/escape state so braces inside
# string values (URLs like `https://github.com/...`) never affect depth. Depth 1
# openings belong to this array only until the key changes at depth 0.
function Get-ArrLen {
    param([string]$Path, [string]$Key)
    $text = Get-Content -Path $Path -Raw -ErrorAction SilentlyContinue
    if (-not $text) { return '-' }
    $km = [regex]::Match($text, ('"{0}"\s*:\s*\[' -f [regex]::Escape($Key)))
    if (-not $km.Success) {
        # scalar form (portfolio.json stores counts, not arrays)
        $sm = [regex]::Match($text, ('"{0}":\s*(\d+)' -f [regex]::Escape($Key)))
        if ($sm.Success) { return $sm.Groups[1].Value }
        return '0'
    }
    $i = $km.Index + $km.Length
    $depth = 0; $count = 0; $inStr = $false; $esc = $false
    while ($i -lt $text.Length) {
        $c = $text[$i]
        if ($inStr) {
            if ($esc)     { $esc = $false }
            elseif ($c -eq '\') { $esc = $true }
            elseif ($c -eq '"') { $inStr = $false }
        }
        elseif ($c -eq '"') { $inStr = $true }
        elseif ($c -eq '{') { if ($depth -eq 0) { $count++ }; $depth++ }
        elseif ($c -eq '}') { $depth-- }
        elseif ($c -eq '[') { $depth++ }
        elseif ($c -eq ']') { $depth--; if ($depth -lt 0) { break } }
        elseif ($c -eq ':' -and $depth -le 0) { break }  # key changed; not ours
        $i++
    }
    return $count
}

function Get-Count {
    param([string]$Path, [string]$Pattern)
    $text = Get-Content -Path $Path -Raw -ErrorAction SilentlyContinue
    if (-not $text) { return '0' }
    return ([regex]::Matches($text, [regex]::Escape($Pattern))).Count
}

function Get-Truncated {
    # Truncation is per-stage: usage/transitive/incremental passes can hit the
    # budget while report.json stays complete. Any artifact carrying
    # `"timed_out": true` (JSON) or the text `TIMED OUT` marker counts.
    param([string]$Dir)
    foreach ($file in 'report.json','usage.json','transitive.txt','incremental-cold.txt','incremental-warm.txt') {
        $text = Get-Content -Path (Join-Path $Dir $file) -Raw -ErrorAction SilentlyContinue
        if ($text -match '"timed_out":\s*true|TIMED OUT') { return 'yes' }
    }
    return 'no'
}

# Run one deps-watch step: time it, capture stdout to a file, append stderr to a
# per-project log, record the timing; returns elapsed seconds. Never throws.
function Invoke-Step {
    param(
        [string]$Label,
        [string[]]$Arguments,
        [string]$Stdout,
        [string]$StderrLog,
        [System.Collections.Generic.List[string]]$Timings
    )
    Add-Content -Path $StderrLog -Value "### $Label" -Encoding utf8
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    & $Bin @Arguments 1> $Stdout 2>> $StderrLog
    $code = $LASTEXITCODE
    $watch.Stop()
    $secs = [math]::Round($watch.Elapsed.TotalSeconds, 2)
    $Timings.Add(('{0,-20} {1,8:N2} s   exit {2}' -f $Label, $secs, $code))
    Write-Host ('  {0,-20} {1,7:N2} s' -f $Label, $secs)
    return $secs
}

# ---- main loop ------------------------------------------------------------

$summary = New-Object System.Collections.Generic.List[string]
$summary.Add("deps-watch demo - $((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))")
$summary.Add($versionLine)
$summary.Add('')
$summary.Add(('{0,-22} {1,-11} {2,10} {3,5} {4,9} {5,7} {6,7} {7,7} {8,8} {9,8}' -f
    'project', 'ecosystem', 'commit', 'deps', 'outdated', 'vulns', 'unused', 'errors', 'truncated', 'secs'))

foreach ($p in $projects) {
    $slug = $p.Slug
    $name = $p.Name
    $eco  = $p.Ecosystem
    $url  = $p.Url
    $dest = Join-Path $work $slug
    $out  = Join-Path $reports $slug
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    $stderrLog = Join-Path $out 'stderr.log'
    $timings   = New-Object System.Collections.Generic.List[string]
    Set-Content -Path $stderrLog -Value "project: $name" -Encoding utf8

    Write-Host "== $slug ($eco) [$name]"
    $totalSecs = 0.0

    # ---- clone (shallow, no history) ----
    if (-not $NoClone -and -not (Test-Path (Join-Path $dest '.git'))) {
        if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        # http.sslBackend=openssl: Git for Windows otherwise wants a credential
        # store, unavailable in locked-down CI/sandboxes. Ignored on Linux/macOS.
        # core.longpaths=true: flutter's tree has file names past Windows
        # MAX_PATH, checkout fails without it. Ignored on Linux/macOS.
        & git -c http.sslBackend=openssl -c core.longpaths=true clone --depth 1 --single-branch --quiet $url $dest `
            2> (Join-Path $out 'clone.log')
        $watch.Stop()
        $secs = [math]::Round($watch.Elapsed.TotalSeconds, 2)
        $totalSecs += $secs
        $timings.Add(('{0,-20} {1,8:N2} s   exit {2}' -f 'clone (depth 1)', $secs, $LASTEXITCODE))
        Write-Host ('  {0,-20} {1,7:N2} s' -f 'clone (depth 1)', $secs)
        if ($LASTEXITCODE -ne 0) {
            Write-Host '  clone failed (see clone.log)'
            $summary.Add(('{0,-22} {1,-11} {2,10}' -f $slug, $eco, 'clone-failed'))
            Set-Content -Path (Join-Path $out 'timings.txt') -Value $timings -Encoding utf8
            continue
        }
    }
    if (-not (Test-Path $dest)) {
        Write-Host '  not present; skipping'
        $summary.Add(('{0,-22} {1,-11} {2,10}' -f $slug, $eco, 'missing'))
        Set-Content -Path (Join-Path $out 'timings.txt') -Value $timings -Encoding utf8
        continue
    }

    # ---- identify the exact snapshot ----
    $commit     = ((git -C $dest rev-parse HEAD 2>$null) | Out-String).Trim()
    $short      = if ($commit.Length -ge 8) { $commit.Substring(0, 8) } else { $commit }
    $commitDate = ((git -C $dest log -1 --format=%cs 2>$null) | Out-String).Trim()
    $label      = "$name@$short"

    # ---- the modes (each its own budget) ----
    $totalSecs += Invoke-Step 'report-json' @($dest, '--json', '--security', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'report.json') $stderrLog $timings
    $totalSecs += Invoke-Step 'report-text' @($dest, '--security', '--max-time', $maxTime, '--timeout', '15')              (Join-Path $out 'report.txt')  $stderrLog $timings
    $totalSecs += Invoke-Step 'report-html' @($dest, '--security', '--format', 'html', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'report.html') $stderrLog $timings
    $totalSecs += Invoke-Step 'usage-json'  @($dest, '--json', '--usage', '--max-time', $maxTime, '--timeout', '15')      (Join-Path $out 'usage.json')  $stderrLog $timings

    # transitive graph, only when a lockfile is under the demo's 300 KB cap
    $lockBytes = 0
    foreach ($lf in 'Cargo.lock','package-lock.json','yarn.lock','pnpm-lock.yaml','go.sum','composer.lock','Gemfile.lock','pubspec.lock') {
        $lp = Join-Path $dest $lf
        if (Test-Path $lp) { $lockBytes += (Get-Item $lp).Length }
    }
    if ($lockBytes -gt 0 -and $lockBytes -lt 300000) {
        $totalSecs += Invoke-Step 'transitive' @($dest, '--security', '--transitive', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'transitive.txt') $stderrLog $timings
    }
    elseif ($lockBytes -ge 300000) {
        Set-Content -Path (Join-Path $out 'transitive.skipped.txt') `
            -Value "skipped: lockfile is $lockBytes bytes (over the 300 KB demo limit)" -Encoding utf8
        $timings.Add(('{0,-20} {1,8}      skipped (lockfile {2} B)' -f 'transitive', '-', $lockBytes))
        Write-Host '  transitive            skipped'
    }
    else {
        Set-Content -Path (Join-Path $out 'transitive.skipped.txt') `
            -Value 'skipped: no lockfile the demo recognises in this clone' -Encoding utf8
        $timings.Add(('{0,-20} {1,8}      skipped (no recognised lockfile)' -f 'transitive', '-'))
        Write-Host '  transitive            skipped'
    }

    # incremental: cold run stores state, warm run must reuse it
    $stateFile = Join-Path $out 'incremental-state.json'
    $totalSecs += Invoke-Step 'incremental-cold' @($dest, '--state', $stateFile, '--security', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'incremental-cold.txt') $stderrLog $timings
    $totalSecs += Invoke-Step 'incremental-warm' @($dest, '--state', $stateFile, '--security', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'incremental-warm.txt') $stderrLog $timings
    Remove-Item $stateFile -ErrorAction SilentlyContinue

    # ---- latest-feature showcase (project entries marked `full`) ----------
    # One --audit pass drives the newest report formats and the metrics sink;
    # the changelog fetcher builds on the standard JSON report.
    if ($p.Features -eq 'full') {
        $changed = Join-Path $out 'changed-files.txt'
        Set-Content -Path $changed -Value @('package.json', 'package-lock.json') -Encoding utf8

        $totalSecs += Invoke-Step 'audit-json' @($dest, '--audit', '--json', '--metrics-file', (Join-Path $out 'metrics.prom'), '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.json') $stderrLog $timings
        $totalSecs += Invoke-Step 'audit-openvex' @($dest, '--audit', '--format', 'openvex', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.openvex.json') $stderrLog $timings
        $totalSecs += Invoke-Step 'audit-cyclonedx' @($dest, '--audit', '--format', 'cyclonedx', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.cyclonedx.json') $stderrLog $timings
        $totalSecs += Invoke-Step 'audit-junit' @($dest, '--audit', '--format', 'junit', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.junit.xml') $stderrLog $timings
        $totalSecs += Invoke-Step 'audit-markdown' @($dest, '--audit', '--format', 'markdown', '--changed-files', $changed, '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.md') $stderrLog $timings
        $totalSecs += Invoke-Step 'audit-github' @($dest, '--audit', '--format', 'github', '--changed-files', $changed, '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'audit.github.txt') $stderrLog $timings
        $totalSecs += Invoke-Step 'changelogs-json' @($dest, '--json', '--changelogs', '--max-time', $maxTime, '--timeout', '15') (Join-Path $out 'changelogs.json') $stderrLog $timings
    }

    # ---- sanitize: strip the clone directory from every report ----
    foreach ($file in 'report.json','report.txt','report.html','usage.json','transitive.txt',
                      'incremental-cold.txt','incremental-warm.txt','audit.json',
                      'audit.openvex.json','audit.cyclonedx.json','audit.junit.xml',
                      'audit.md','audit.github.txt','changelogs.json','metrics.prom','stderr.log') {
        Clear-PathLeak -Path (Join-Path $out $file) -Work $work -Slug $slug -Label $label
    }

    # The metrics sink echoes its own absolute path; neutralize the reports prefix.
    $stderrPath = Join-Path $out 'stderr.log'
    if (Test-Path $stderrPath) {
        $text = Get-Content -Path $stderrPath -Raw
        $clean = $text.Replace($reports, '<workspace>').Replace($reports.Replace('\', '\\'), '<workspace>')
        if ($clean -ne $text) { Set-Content -Path $stderrPath -Value $clean -NoNewline -Encoding utf8 }
    }

    # ---- metadata + timings ----
    $meta = [ordered]@{
        project     = $label
        repository  = $url
        ecosystem   = $eco
        commit      = $commit
        commit_date = $commitDate
        deps_watch  = $versionShort
    }
    $meta | ConvertTo-Json | Set-Content -Path (Join-Path $out 'meta.json') -Encoding utf8

    $timings.Add(('{0,-20} {1,8:N2} s   total' -f 'total', $totalSecs))
    Set-Content -Path (Join-Path $out 'timings.txt') -Value $timings -Encoding utf8

    $summary.Add(('{0,-22} {1,-11} {2,10} {3,5} {4,9} {5,7} {6,7} {7,7} {8,8} {9,8:N1}' -f
        $slug, $eco, $short,
        (Get-Num (Join-Path $out 'report.json') 'total'),
        (Get-ArrLen (Join-Path $out 'report.json') 'outdated'),
        (Get-ArrLen (Join-Path $out 'report.json') 'security'),
        (Get-ArrLen (Join-Path $out 'usage.json') 'unused'),
        (Get-Num (Join-Path $out 'report.json') 'errors'),
        (Get-Truncated $out),
        $totalSecs))
}

# ---- portfolio --------------------------------------------------------------
# With a single -Only slug, scope the portfolio to that clone; otherwise it
# scans every clone in the work dir.
Write-Host '== portfolio'
# Registry rate limits: crates.io answers 429 under a burst fired right
# after the per-project passes. Cool down before the portfolio pass;
# DEMO_COOLDOWN seconds (default 60, 0 disables).
# A bad DEMO_COOLDOWN must not abort the demo: fall back to 60 s and say so,
# exactly like demo.sh.
$cooldown = 60.0
if ($env:DEMO_COOLDOWN) {
    $parsed = $env:DEMO_COOLDOWN -as [double]
    if ($null -ne $parsed -and $parsed -ge 0) {
        $cooldown = $parsed
    } else {
        Write-Host '   DEMO_COOLDOWN is not a non-negative number; using default 60s'
    }
}
# Portfolio aggregates every clone, so it needs a larger budget than a
# single-project run; DEMO_PORTFOLIO_TIMEOUT overrides it.
$portfolioTime = if ($env:DEMO_PORTFOLIO_TIMEOUT) { $env:DEMO_PORTFOLIO_TIMEOUT } else { '300' }
if ($cooldown -gt 0) {
    Write-Host ("   cooling down {0:N0}s before portfolio pass" -f $cooldown)
    Start-Sleep -Seconds $cooldown
}
$portfolioRoot = if ($Only -and $projects.Count -eq 1) { (Join-Path $work $projects[0].Slug) } else { $work }
$portfolioTimings = New-Object System.Collections.Generic.List[string]
$portfolioStderr  = Join-Path $reports 'portfolio.stderr.log'
Set-Content -Path $portfolioStderr -Value '## portfolio + extras' -Encoding utf8
$totalSecs = 0.0

$totalSecs += Invoke-Step 'portfolio-json' @('--portfolio', $portfolioRoot, '--json', '--security', '--max-time', $portfolioTime, '--timeout', '15') (Join-Path $reports 'portfolio.json') $portfolioStderr $portfolioTimings
$totalSecs += Invoke-Step 'portfolio-text' @('--portfolio', $portfolioRoot, '--security', '--max-time', $portfolioTime, '--timeout', '15')           (Join-Path $reports 'portfolio.txt')  $portfolioStderr $portfolioTimings

# Portfolio rows reference each clone dir; relabel to owner/repo@commit.
foreach ($p in $projects) {
    $dest = Join-Path $work $p.Slug
    if (-not (Test-Path $dest)) { continue }
    $commit = ((git -C $dest rev-parse --short=8 HEAD 2>$null) | Out-String).Trim()
    $label  = "$($p.Name)@$commit"
    foreach ($file in 'portfolio.json', 'portfolio.txt') {
        Clear-PathLeak -Path (Join-Path $reports $file) -Work $work -Slug $p.Slug -Label $label
    }
}
# Any leftover clone-dir path becomes a neutral placeholder.
foreach ($file in 'portfolio.json', 'portfolio.txt', 'portfolio.stderr.log') {
    $fp = Join-Path $reports $file
    if (Test-Path $fp) {
        $text = Get-Content -Path $fp -Raw
        $clean = $text.Replace($work, '<workspace>').Replace($work.Replace('\', '\\'), '<workspace>')
        if ($clean -ne $text) { Set-Content -Path $fp -Value $clean -NoNewline -Encoding utf8 }
    }
}

# ---- extras: integration config, schema, help ----------------------------
$extras = @(
    [pscustomobject]@{ Label='mcp-config-zed';   Args=@('mcp-config','--target','zed');   File='mcp-config-zed.json' }
    [pscustomobject]@{ Label='mcp-config-codex'; Args=@('mcp-config','--target','codex'); File='mcp-config-codex.toml' }
    [pscustomobject]@{ Label='schema';           Args=@('schema');                        File='report.schema.json' }
    [pscustomobject]@{ Label='help';             Args=@('--help');                        File='help.txt' }
    [pscustomobject]@{ Label='version';          Args=@('--version');                     File='version.txt' }
    [pscustomobject]@{ Label='update-json';      Args=@('--update','--json');             File='update.json' }
)
foreach ($e in $extras) {
    $totalSecs += Invoke-Step $e.Label $e.Args (Join-Path $reports $e.File) $portfolioStderr $portfolioTimings
}

# mcp-config echoes this binary's absolute path — machine-specific noise in a
# shared report, so replace any path ending in the binary name with the bare
# command. The optional drive prefix and separator run handle `C:\...`,
# JSON/TOML-doubled `C:\\...`, and POSIX `/usr/local/bin/...` alike; the
# negative lookahead stops at a real end of path so `deps-watch-rs` mid-path
# is not mistaken for the leaf.
foreach ($file in 'mcp-config-zed.json', 'mcp-config-codex.toml', 'portfolio.stderr.log') {
    $fp = Join-Path $reports $file
    if (-not (Test-Path $fp)) { continue }
    $text = Get-Content -Path $fp -Raw
    $rx = '(?:[A-Za-z]:)?[\\/]+[^\n"]*?deps-watch(?:\.exe)?(?![A-Za-z0-9._/-])'
    $clean = [regex]::Replace($text, $rx, 'deps-watch')
    if ($clean -ne $text) { Set-Content -Path $fp -Value $clean -NoNewline -Encoding utf8 }
}

$portfolioTimings.Add(('{0,-20} {1,8:N2} s   total' -f 'total', $totalSecs))
Set-Content -Path (Join-Path $reports 'timings.txt') -Value $portfolioTimings -Encoding utf8

$summary | Set-Content -Path (Join-Path $reports 'summary.txt') -Encoding utf8
Write-Host ''
Write-Host "done - reports in $reports"
$summary | ForEach-Object { Write-Host $_ }
