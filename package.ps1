<#
.SYNOPSIS
    Packages OBS Auto-Config Pro into dist\ (portable ZIP + Inno Setup installer + SHA256SUMS.txt).
#>
[CmdletBinding()]
param(
    [string]$Version = "1.0.0",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = $PSScriptRoot
$BuildDll = Join-Path $RepoRoot ".build\msvc\obs-autoconfig.dll"
$DistDir = Join-Path $RepoRoot "dist"
$StageRoot = Join-Path $DistDir "stage"
$PluginStage = Join-Path $StageRoot "obs-autoconfig"

if (-not $SkipBuild) {
    & (Join-Path $RepoRoot "scripts\build.ps1")
}
if (-not (Test-Path $BuildDll)) {
    throw "Missing built DLL at $BuildDll"
}

if (Test-Path $DistDir) {
    Get-ChildItem -Path (Join-Path $DistDir "*") -Force | Remove-Item -Recurse -Force
} else {
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
}

New-Item -ItemType Directory -Force -Path (Join-Path $PluginStage "bin\64bit") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PluginStage "data\locale") | Out-Null

Copy-Item -Path $BuildDll -Destination (Join-Path $PluginStage "bin\64bit\obs-autoconfig.dll") -Force
Copy-Item -Path (Join-Path $RepoRoot "data\locale\en-US.ini") -Destination (Join-Path $PluginStage "data\locale\en-US.ini") -Force
Copy-Item -Path (Join-Path $RepoRoot "LICENSE") -Destination (Join-Path $PluginStage "LICENSE") -Force
Copy-Item -Path (Join-Path $RepoRoot "LICENSE") -Destination (Join-Path $StageRoot "LICENSE") -Force

$ZipPath = Join-Path $DistDir "obs-autoconfig-$Version-windows-x64.zip"
Compress-Archive -Path $PluginStage -DestinationPath $ZipPath -Force
Write-Host "[package] Created $ZipPath"

$Iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if ($Iscc) {
    $Iss = Join-Path $RepoRoot "installer\obs-autoconfig.iss"
    & $Iscc "/DAppVersion=$Version" "/DStageRoot=$StageRoot" "/DOutputDir=$DistDir" $Iss
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
} else {
    Write-Warning "Inno Setup 6 not found; skipped .exe installer compilation."
}

if (Test-Path $StageRoot) { Remove-Item -Recurse -Force $StageRoot }

$Artifacts = Get-ChildItem -Path $DistDir -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | Sort-Object Name
$SumLines = foreach ($f in $Artifacts) {
    $hash = (Get-FileHash -Path $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($f.Name)"
}
$SumPath = Join-Path $DistDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText($SumPath, (($SumLines -join "`n") + "`n"), [System.Text.UTF8Encoding]::new($false))
Write-Host "[package] Wrote $SumPath"
Get-ChildItem -Path $DistDir -File | Select-Object Name,Length
