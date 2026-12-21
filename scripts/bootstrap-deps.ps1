<#
.SYNOPSIS
    Bootstraps OBS 33 headers/libs and Qt 6.11.1 into obs-autoconfig\.deps\.
    Reuses sibling obs-multistream\.deps or obs-captions\.deps automatically
    (zero re-download), or accepts -CacheRoot, with official upstream Qt6 HTTPS fallback.
#>
[CmdletBinding()]
param(
    [string]$CacheRoot = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$ParentRoot = Split-Path -Parent $RepoRoot
$DepsDir = Join-Path $RepoRoot ".deps"
$ObsDir = Join-Path $DepsDir "obs"
$ObsInc = Join-Path $ObsDir "include"
$ObsLib = Join-Path $ObsDir "lib"
$QtLink = Join-Path $DepsDir "qt6"

if (-not $CacheRoot) {
    foreach ($sib in @("obs-multistream\.deps", "obs-captions\.deps")) {
        $candidate = Join-Path $ParentRoot $sib
        if (Test-Path (Join-Path $candidate "obs\include\obs.h")) {
            $CacheRoot = $candidate
            break
        }
    }
}

New-Item -ItemType Directory -Force -Path $ObsInc, $ObsLib | Out-Null

# 1. OBS 33 headers & import libs
if (-not ((Test-Path (Join-Path $ObsInc "obs.h")) -and (Test-Path (Join-Path $ObsLib "obs.lib")))) {
    if ($CacheRoot -and (Test-Path (Join-Path $CacheRoot "obs\include\obs.h")) -and (Test-Path (Join-Path $CacheRoot "obs\lib\obs.lib"))) {
        Write-Host "[bootstrap] Copying OBS 33 headers & import libs from $CacheRoot\obs..."
        Copy-Item -Path (Join-Path $CacheRoot "obs\include\*") -Destination $ObsInc -Recurse -Force
        Copy-Item -Path (Join-Path $CacheRoot "obs\lib\*") -Destination $ObsLib -Recurse -Force
    } else {
        Write-Error "OBS 33 headers/import libs not found in .deps\obs\. Pass -CacheRoot pointing at an OBS 33 deps cache containing obs\include and obs\lib."
    }
} else {
    Write-Host "[bootstrap] OBS 33 headers & import libs already present."
}

# 2. Qt 6.11.1
if (-not (Test-Path (Join-Path $QtLink "lib\cmake\Qt6\Qt6Config.cmake"))) {
    $qtSrc = if ($CacheRoot) { Join-Path $CacheRoot "qt6" } else { "" }
    if ($qtSrc -and (Test-Path (Join-Path $qtSrc "lib\cmake\Qt6\Qt6Config.cmake"))) {
        $item = Get-Item -Path $qtSrc -Force
        $targetPath = if ($item.Target) { [string]$item.Target } else { $qtSrc }
        if (Test-Path $QtLink) { Remove-Item -Recurse -Force $QtLink }
        Write-Host "[bootstrap] Creating directory junction for Qt 6.11.1 -> $targetPath"
        New-Item -ItemType Junction -Path $QtLink -Target $targetPath | Out-Null
    } else {
        $qtZip = Join-Path $DepsDir "windows-deps-qt6-2026-10-23-x64.zip"
        $qtUrl = "https://github.com/obsproject/obs-deps/releases/download/2026-10-23/windows-deps-qt6-2026-10-23-x64.zip"
        Write-Host "[bootstrap] Downloading Qt6 deps from $qtUrl ..."
        Invoke-WebRequest -Uri $qtUrl -OutFile $qtZip
        New-Item -ItemType Directory -Force -Path $QtLink | Out-Null
        Expand-Archive -Path $qtZip -DestinationPath $QtLink -Force
    }
} else {
    Write-Host "[bootstrap] Qt 6.11.1 already present."
}

Write-Host "[bootstrap] Done! Summary:"
Write-Host "  obs.h:          $(Test-Path (Join-Path $ObsInc 'obs.h'))"
Write-Host "  obsconfig.h:    $(Test-Path (Join-Path $ObsInc 'obsconfig.h'))"
Write-Host "  obs-frontend:   $(Test-Path (Join-Path $ObsInc 'obs-frontend-api.h'))"
Write-Host "  obs.lib:        $(Test-Path (Join-Path $ObsLib 'obs.lib'))"
Write-Host "  frontend.lib:   $(Test-Path (Join-Path $ObsLib 'obs-frontend-api.lib'))"
Write-Host "  Qt6Config:      $(Test-Path (Join-Path $QtLink 'lib\cmake\Qt6\Qt6Config.cmake'))"
