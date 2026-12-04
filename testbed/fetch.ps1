# Materialize the pinned coverage corpus into testbed/corpus/.
#
# Usage:
#   ./testbed/fetch.ps1                    # every project
#   ./testbed/fetch.ps1 -Only axios        # a comma-separated subset
#   ./testbed/fetch.ps1 -Force             # re-download even if the ref matches
#
# Downloads a source tarball for the exact commit pinned in projects.tsv
# (codeload.github.com), so no git history is needed and a fetch is
# reproducible. Existing checkouts are reused unless -Force is given.
[CmdletBinding()]
param(
    [string]$Only = '',
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$corpus = Join-Path $PSScriptRoot 'corpus'
$refs = Join-Path $corpus '.refs'
$projects = Join-Path $PSScriptRoot 'projects.tsv'

New-Item -ItemType Directory -Force -Path $corpus, $refs | Out-Null
$script:fetchFailed = $false

$wanted = @()
if ($Only) {
    $wanted = $Only.Split(',') | ForEach-Object { $_.Trim() }
}

function Test-Wanted([string]$Slug) {
    if ($wanted.Count -eq 0) { return $true }
    return $wanted -contains $Slug
}

Get-Content -LiteralPath $projects | ForEach-Object {
    $line = $_
    if ([string]::IsNullOrWhiteSpace($line) -or $line.StartsWith('#')) { return }

    $fields = $line.Split('|')
    if ($fields.Count -lt 8) {
        throw "malformed projects.tsv line: $line"
    }
    $slug = $fields[0]
    $repo = $fields[1]
    $ref = $fields[2]
    $subdir = $fields[4]

    if (-not (Test-Wanted $slug)) { return }

    $dest = Join-Path $corpus $slug
    $marker = Join-Path $refs $slug
    if (-not $Force -and (Test-Path -LiteralPath $marker) -and
        ((Get-Content -LiteralPath $marker -Raw).Trim() -eq $ref)) {
        Write-Host "cached   $slug ($ref)"
        return
    }

    Write-Host "fetching $slug ($repo @ $($ref.Substring(0, 12)))"
    $tmp = Join-Path $corpus ".$slug.tar.gz"
    $url = "https://codeload.github.com/$repo/tar.gz/$ref"
    $downloaded = $false
    for ($attempt = 1; $attempt -le 3 -and -not $downloaded; $attempt++) {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $tmp
            $downloaded = $true
        }
        catch {
            if ($attempt -eq 3) {
                Write-Warning "FAILED to download $slug"
                Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
                $script:fetchFailed = $true
                return
            }
            Start-Sleep -Seconds 2
        }
    }

    if (Test-Path -LiteralPath $dest) {
        Remove-Item -LiteralPath $dest -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    tar -xzf $tmp -C $dest --strip-components=1
    if ($LASTEXITCODE -ne 0) {
        # Symlinks into submodule paths are absent from GitHub tarballs; the
        # manifests we scan are regular files, so keep going.
        Write-Warning "tar reported errors for $slug; continuing"
    }
    Remove-Item -LiteralPath $tmp -Force
    Set-Content -LiteralPath $marker -Value $ref
    Write-Host "unpacked $slug -> $dest"
}

if ($script:fetchFailed) {
    Write-Warning 'some projects failed to download; re-run to retry'
    exit 1
}
Write-Host "corpus ready in $corpus"
