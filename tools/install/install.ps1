<#
.SYNOPSIS
    Install or upgrade the ND Matrix 1 CLAP and VST3 plugins on Windows.
.DESCRIPTION
    Validates that all plugin bundles exist, stages each copy before replacing
    any existing installation, and removes any previous nd-matrix-1 or legacy
    nord-plugin CLAP/VST3 bundles from the target directory so stale files
    never linger across upgrades.
.PARAMETER Scope
    "User" (default) installs to %LOCALAPPDATA%\Programs\Common\{CLAP,VST3}.
    "System" installs to C:\Program Files\Common Files\{CLAP,VST3} (requires Administrator).
#>
[CmdletBinding()]
param(
    [ValidateSet("User", "System")]
    [string]$Scope = "User"
)

$ErrorActionPreference = "Stop"

if ($Scope -eq "System") {
    $baseDir = Join-Path $env:ProgramFiles "Common Files"
} else {
    $baseDir = Join-Path $env:LOCALAPPDATA "Programs\Common"
}

$plugins = @(
    @{ Name = "nd-matrix-1.clap"; LegacyNames = @("nord-plugin.clap"); Subdir = "CLAP" },
    @{ Name = "nd-matrix-1.vst3"; LegacyNames = @("nord-plugin.vst3"); Subdir = "VST3" }
)

foreach ($plugin in $plugins) {
    $src = Join-Path $PSScriptRoot $plugin.Name
    if (-not (Test-Path -LiteralPath $src)) {
        throw "Missing $($plugin.Name) next to install.ps1 ($src)"
    }
    $plugin.Source = $src
}

foreach ($plugin in $plugins) {
    $destDir = Join-Path $baseDir $plugin.Subdir
    $dest = Join-Path $destDir $plugin.Name
    $staging = Join-Path $destDir "$($plugin.Name).staging.$PID"
    $backup = Join-Path $destDir "$($plugin.Name).bak.$PID"

    New-Item -ItemType Directory -Force -Path $destDir | Out-Null
    foreach ($tmp in @($staging, $backup)) {
        if (Test-Path -LiteralPath $tmp) {
            Remove-Item -LiteralPath $tmp -Recurse -Force
        }
    }

    try {
        Copy-Item -LiteralPath $plugin.Source -Destination $staging -Recurse -Force
        if (Test-Path -LiteralPath $dest) {
            Move-Item -LiteralPath $dest -Destination $backup -Force
        }
        Write-Host "Installing $($plugin.Name) -> $dest"
        Move-Item -LiteralPath $staging -Destination $dest -Force
        if (Test-Path -LiteralPath $backup) {
            Remove-Item -LiteralPath $backup -Recurse -Force
        }
    } catch {
        if (Test-Path -LiteralPath $staging) {
            Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ((Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $dest)) {
            Move-Item -LiteralPath $backup -Destination $dest -Force -ErrorAction SilentlyContinue
        }
        throw
    }

    foreach ($oldName in $plugin.LegacyNames) {
        $oldPath = Join-Path $destDir $oldName
        if (Test-Path -LiteralPath $oldPath) {
            Write-Host "Removing legacy $oldName at $oldPath"
            Remove-Item -LiteralPath $oldPath -Recurse -Force
        }
    }
}

Write-Host "Done. Rescan plugins in your DAW."
