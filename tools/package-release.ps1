# Packages a self-contained Aetos Windows release archive (no external base zip required).
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-release.ps1 -Version 1.5
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$BinaryPath = "target\release\larp.exe",
    [string]$RuntimeBinDir = "C:\Aetos\bin",
    [string]$OutDir = "dist-release"
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

if (-not (Test-Path $BinaryPath)) {
    throw "Binary not found: $BinaryPath (run cargo build --release -p larp first)"
}
if (-not (Test-Path $RuntimeBinDir)) {
    throw "RuntimeBinDir not found: $RuntimeBinDir"
}
$declaredVersion = (Get-Content -Raw "version.txt").Trim()
if ($declaredVersion -ne $Version) {
    throw "version.txt says '$declaredVersion' but packaging was asked for '$Version'"
}
$binaryText = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($BinaryPath))
if (-not $binaryText.Contains($Version) -or $binaryText.Contains("aetos-$Version-")) {
    throw "larp.exe does not cleanly embed version '$Version' (rebuild both version build scripts after updating version.txt)"
}

$stage = Join-Path $OutDir "Aetos-$Version-win64"
$stageBin = Join-Path $stage "bin"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage, $stageBin | Out-Null

# 1. Core Aetos scripts & branding from repo
Copy-Item "tools\dist\*.cmd" $stage -Force
Copy-Item "tools\dist\controls.example.ini" $stage -Force
Copy-Item "tools\dist\bin\*.ps1" $stageBin -Force
Copy-Item "tools\launcher.ps1" (Join-Path $stageBin "launcher.ps1") -Force
Copy-Item "assets\aetos-logo.png" (Join-Path $stageBin "aetos-logo.png") -Force
Copy-Item "assets\aetos-logo.ico" (Join-Path $stageBin "aetos-logo.ico") -Force

# launcher.cmd runs Windows PowerShell 5.1, which reads BOM-less scripts using
# the system ANSI code page. Keep the UTF-8 BOM and reject a build whose UI
# strings were accidentally saved as mojibake.
$launcherPath = Join-Path $stageBin "launcher.ps1"
$launcherBytes = [IO.File]::ReadAllBytes($launcherPath)
if ($launcherBytes.Length -lt 3 -or $launcherBytes[0] -ne 0xEF -or $launcherBytes[1] -ne 0xBB -or $launcherBytes[2] -ne 0xBF) {
    throw "launcher.ps1 must be UTF-8 with BOM (required by Windows PowerShell 5.1)"
}
$launcherText = [Text.Encoding]::UTF8.GetString($launcherBytes, 3, $launcherBytes.Length - 3)
if ($launcherText.IndexOf([char]0xFFFD) -ge 0 -or -not $launcherText.Contains("Content=`"$([char]0x25B6)  Play Game`"")) {
    throw "launcher.ps1 has invalid UI text (check UTF-8 encoding)"
}
if (Test-Path "assets\achievements") {
    Copy-Item "assets\achievements" (Join-Path $stageBin "achievements") -Recurse -Force
}
Copy-Item "LICENSE" (Join-Path $stage "LICENSE") -Force
Copy-Item "README.md" (Join-Path $stage "README.md") -Force
Copy-Item $BinaryPath (Join-Path $stageBin "larp.exe") -Force

# 2. Standalone runtime dependencies (D3D12 Agility SDK, SDL3, VC++, FSR, XeSS, DLSS, shader-replace)
foreach ($dll in @("SDL3.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll")) {
    $src = Join-Path $RuntimeBinDir $dll
    if (-not (Test-Path $src)) { throw "Missing runtime DLL: $src" }
    Copy-Item $src (Join-Path $stageBin $dll) -Force
}

foreach ($dir in @("D3D12", "fsr", "xess", "dlss", "shader-replace")) {
    $srcDir = Join-Path $RuntimeBinDir $dir
    if (-not (Test-Path $srcDir)) { throw "Missing runtime folder: $srcDir" }
    Copy-Item $srcDir (Join-Path $stageBin $dir) -Recurse -Force
}

# 3. Build metadata
$commit = (git rev-parse --short HEAD).Trim()
$buildInfo = @(
    "Aetos $Version (standalone)"
    "commit: $commit"
    "built:  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss zzz')"
)
Set-Content -Path (Join-Path $stage "BUILD.txt") -Value $buildInfo -Encoding utf8

# 4. Create standalone zip + standalone binary copy + SHA256SUMS.txt
New-Item -ItemType Directory -Force $OutDir | Out-Null
$zipPath = Join-Path $OutDir "Aetos-$Version-win64.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Compress-Archive -Path "$stage\*" -DestinationPath $zipPath -CompressionLevel Optimal

$standaloneExe = Join-Path $OutDir "larp.exe"
Copy-Item $BinaryPath $standaloneExe -Force

$zipHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$exeHash = (Get-FileHash -Path $standaloneExe -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
@(
    "$zipHash  Aetos-$Version-win64.zip"
    "$exeHash  larp.exe"
) | Set-Content -Path $sumsPath -Encoding ascii

Write-Host "Packaged standalone release:"
Write-Host "  $zipPath ($('{0:N2}' -f ((Get-Item $zipPath).Length / 1MB)) MB)"
Write-Host "  $standaloneExe ($('{0:N2}' -f ((Get-Item $standaloneExe).Length / 1MB)) MB)"
Write-Host "  $sumsPath"
