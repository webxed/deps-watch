# Run deps-watch against the materialized testbed corpus.
#
# Usage:
#   ./testbed/run.ps1                              # current binary, default label
#   ./testbed/run.ps1 -Label 1.x                   # explicit output label
#   ./testbed/run.ps1 -Bin .\old\deps-watch.exe -Label 0.31
#   ./testbed/run.ps1 -Only axios,ollama           # a comma-separated subset
#   ./testbed/run.ps1 -Security                    # also query OSV advisories
#
# Each project is scanned with --json into testbed/out/<label>/<slug>.json;
# stderr and a meta file land next to it. The corpus must be fetched first
# (./testbed/fetch.ps1).
[CmdletBinding()]
param(
    [string]$Bin = '',
    [string]$Label = '',
    [string]$Only = '',
    [int]$MaxTime = 120,
    [switch]$Security,
    [switch]$Strict
)

# Native programs write progress to stderr; with 'Stop' PowerShell turns those
# lines into terminating errors even when redirected. Exit codes are checked
# explicitly below instead.
# Native binaries write progress to stderr; with 'Stop' PowerShell turns those
# lines into terminating errors even when redirected. Exit codes are checked
# explicitly below instead.
$ErrorActionPreference = 'Continue'
Set-Location (Join-Path $PSScriptRoot '..')

$projects = Join-Path 'testbed' 'projects.tsv'
$corpus = Join-Path 'testbed' 'corpus'

if (-not $Bin) { $Bin = $env:DEPS_WATCH_BIN }
$crateVersion = ''
$versionLine = Get-Content -LiteralPath 'Cargo.toml' |
    Where-Object { $_ -match '^version\s*=\s*"(.*)"' } |
    Select-Object -First 1
if ($versionLine -match '"([^"]+)"') { $crateVersion = $Matches[1] }

if (-not $Bin) {
    $targetBase = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $candidates = @(
        (Join-Path $targetBase 'release/deps-watch.exe'),
        (Join-Path $targetBase 'release/deps-watch'),
        (Join-Path $targetBase 'debug/deps-watch.exe'),
        (Join-Path $targetBase 'debug/deps-watch'),
        'target/release/deps-watch.exe',
        'target/release/deps-watch',
        'target/debug/deps-watch.exe',
        'target/debug/deps-watch')
    $first = ''
    foreach ($candidate in $candidates) {
        if (-not (Test-Path -LiteralPath $candidate)) { continue }
        if (-not $first) { $first = $candidate }
        if ($crateVersion) {
            $reported = (& $candidate --version 2>$null | Select-Object -First 1)
            if ($reported -and $reported.Contains(" $crateVersion")) {
                $Bin = $candidate
                break
            }
        }
    }
    if (-not $Bin) { $Bin = $first }
}
if ($Bin -and $crateVersion) {
    $reported = (& $Bin --version 2>$null | Select-Object -First 1)
    if ($reported -and -not $reported.Contains(" $crateVersion")) {
        Write-Warning "$Bin reports '$reported', Cargo.toml says $crateVersion; pass -Bin PATH to choose a matching build"
    }
}
if (-not $Bin -or -not (Test-Path -LiteralPath $Bin)) {
    throw 'deps-watch binary not found; build it or pass -Bin PATH'
}

$version = (& $Bin --version 2>$null | Select-Object -First 1)
if (-not $Label) {
    $Label = ($version -split '\s+')[-1]
    if (-not $Label) { $Label = 'local' }
}

$out = Join-Path 'testbed/out' $Label
New-Item -ItemType Directory -Force -Path $out | Out-Null
@(
    'deps-watch testbed run'
    "version: $version"
    "binary: $Bin"
    "label: $Label"
    "date: $((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))"
) | Set-Content -LiteralPath (Join-Path $out 'meta.txt')

$wanted = @()
if ($Only) { $wanted = $Only.Split(',') | ForEach-Object { $_.Trim() } }

$failed = 0
$partial = 0
$ran = 0
Get-Content -LiteralPath $projects | ForEach-Object {
    $line = $_
    if ([string]::IsNullOrWhiteSpace($line) -or $line.StartsWith('#')) { return }
    $fields = $line.Split('|')
    if ($fields.Count -lt 7) { throw "malformed projects.tsv line: $line" }

    $slug = $fields[0]
    $subdir = $fields[4]
    if ($wanted.Count -gt 0 -and $wanted -notcontains $slug) { return }

    $root = Join-Path $corpus $slug
    if (-not (Test-Path -LiteralPath $root)) {
        Write-Host "skip $slug (not fetched)" -ForegroundColor DarkYellow
        return
    }
    if ($subdir -ne '.') { $root = Join-Path $root $subdir }

    $json = Join-Path $out "$slug.json"
    $log = Join-Path $out "$slug.stderr.log"
    $arguments = @($root, '--json', '--max-time', "$MaxTime")
    if ($Security) { $arguments += '--security' }

    & $Bin @arguments 1> $json 2> $log
    if ($LASTEXITCODE -ne 0) {
        $size = if (Test-Path -LiteralPath $json) { (Get-Item -LiteralPath $json).Length } else { 0 }
        if ($LASTEXITCODE -eq 1 -and $size -gt 0) {
            Write-Host "partial $slug exit 1, $size bytes (see $log)" -ForegroundColor DarkYellow
            $partial++
            if ($Strict) { $failed = 1 }
        }
        else {
            Write-Host "FAIL $slug exit $LASTEXITCODE (see $log)" -ForegroundColor Red
            $failed = 1
        }
    }
    else {
        $bytes = (Get-Item -LiteralPath $json).Length
        Write-Host ("ok   {0,-18} {1,8} bytes" -f $slug, $bytes)
    }
    $ran++
}

if ($ran -eq 0) {
    throw 'no corpus projects found for this selection; run ./testbed/fetch.ps1'
}

Write-Host "results in $out"
if ($partial -gt 0) {
    Write-Host "$partial project(s) finished with registry errors (partial reports)" -ForegroundColor DarkYellow
}
exit $failed
