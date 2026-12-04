#Requires -Version 5.1
<#
.SYNOPSIS
    Cross-platform check runner for Windows (mirrors scripts/test.sh).

.DESCRIPTION
    Runs formatting, lints (warnings denied), tests, rustdoc and an optional
    release build. Honors CARGO_TARGET_DIR, so a shared target directory with a
    prebuilt `ring` can be reused on Windows/MSVC (see AGENTS.md).

.PARAMETER Release
    Also build the release binary.

.EXAMPLE
    ./scripts/test.ps1

.EXAMPLE
    ./scripts/test.ps1 -Release
#>
[CmdletBinding()]
param(
    [switch]$Release
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Invoke-Cargo {
    param([string[]]$Arguments)

    Write-Host ''
    Write-Host ("==> cargo " + ($Arguments -join ' ')) -ForegroundColor Cyan
    & cargo @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $($Arguments[0]) failed with exit code $LASTEXITCODE"
    }
}

Invoke-Cargo @('fmt', '--all', '--check')
Invoke-Cargo @('clippy', '--all-targets', '--all-features', '--locked', '--', '-D', 'warnings')
Invoke-Cargo @('test', '--all-targets', '--all-features', '--locked')

Write-Host ''
Write-Host '==> cargo doc --no-deps --locked (warnings denied)' -ForegroundColor Cyan
$env:RUSTDOCFLAGS = '-D warnings'
& cargo doc --no-deps --locked
if ($LASTEXITCODE -ne 0) {
    throw "cargo doc failed with exit code $LASTEXITCODE"
}

if ($Release) {
    Invoke-Cargo @('build', '--release', '--locked')
}

Write-Host ''
Write-Host 'All checks passed.' -ForegroundColor Green
