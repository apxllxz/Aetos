@echo off
setlocal
title Aetos Launcher
set "AETOS_LAUNCHER=%~dp0bin\launcher.ps1"

rem Windows PowerShell 5.1 reads BOM-less .ps1 files with the system ANSI code
rem page, corrupting accents and Unicode glyphs in the launcher UI. Ensure the
rem UTF-8 BOM is present before starting the UI; this also self-heals installs
rem whose launcher was rewritten without a BOM.
powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$p=$env:AETOS_LAUNCHER; if(Test-Path -LiteralPath $p){$b=[IO.File]::ReadAllBytes($p); if($b.Length -gt 0 -and -not($b.Length -ge 3 -and $b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF)){$o=New-Object byte[] ($b.Length+3); $o[0]=0xEF; $o[1]=0xBB; $o[2]=0xBF; [Array]::Copy($b,0,$o,3,$b.Length); [IO.File]::WriteAllBytes($p,$o)}}"

start "" powershell -NoProfile -ExecutionPolicy Bypass -STA -File "%AETOS_LAUNCHER%"
endlocal
