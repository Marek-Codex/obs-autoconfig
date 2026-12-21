<#
.SYNOPSIS
    Installs OBS Auto-Config Pro into C:\ProgramData\obs-studio\plugins\obs-autoconfig\.
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$RepoRoot = $PSScriptRoot
$DllPath = Join-Path $RepoRoot ".build\msvc\obs-autoconfig.dll"
$InstallRoot = "C:\ProgramData\obs-studio\plugins\obs-autoconfig"

function Copy-IfChanged {
    param(
        [Parameter(Mandatory)][string]$Source,
        [Parameter(Mandatory)][string]$Destination
    )
    if (Test-Path $Destination) {
        if ((Get-FileHash $Source -Algorithm SHA256).Hash -eq (Get-FileHash $Destination -Algorithm SHA256).Hash) {
            return
        }
    }
    Copy-Item -Path $Source -Destination $Destination -Force
}

if (-not $SkipBuild) {
    & (Join-Path $RepoRoot "scripts\build.ps1")
}
if (-not (Test-Path $DllPath)) {
    throw "Plugin DLL not found at $DllPath. Run scripts\build.ps1 first."
}

$obsProc = Get-Process obs64 -ErrorAction SilentlyContinue
if ($obsProc -and (Test-Path (Join-Path $InstallRoot "bin\64bit\obs-autoconfig.dll")) -and -not $Force) {
    throw "OBS Studio (obs64) is running and an existing obs-autoconfig.dll is installed. Close OBS first."
}

New-Item -ItemType Directory -Force -Path (Join-Path $InstallRoot "bin\64bit") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $InstallRoot "data\locale") | Out-Null

Copy-IfChanged -Source $DllPath -Destination (Join-Path $InstallRoot "bin\64bit\obs-autoconfig.dll")
Copy-IfChanged -Source (Join-Path $RepoRoot "data\locale\en-US.ini") -Destination (Join-Path $InstallRoot "data\locale\en-US.ini")

Write-Host "[install] Installed OBS Auto-Config Pro to $InstallRoot"
if ($obsProc) {
    Write-Host "[install] NOTE: Restart OBS Studio to load the plugin."
}
