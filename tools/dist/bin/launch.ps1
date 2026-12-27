# Starts the game with the program in this folder, in its window, and waits for it to end. Started by
# series-x.cmd (the game sees an Xbox Series X) and series-s.cmd (which passes -SeriesS); both hand on
# -Intro, which keeps the game's intro video.
#
# The game's folder is read from game-dir.txt (configure.cmd writes it), the frame-rate cap and the
# stream budget from options.ini, both in the package's folder, at each launch. The shader cache, the
# game's saves and settings, and the log stay there too: cache\, data\, logs\play.log (written anew at
# each launch).
param([switch]$Intro, [switch]$SeriesS)
$ErrorActionPreference = 'Stop'
$bin = $PSScriptRoot
$here = Split-Path -Parent $bin

$gameFile = Join-Path $here 'game-dir.txt'
if (-not (Test-Path $gameFile)) { throw 'no game-dir.txt: run configure.cmd first' }
$gameDir = (Get-Content $gameFile -TotalCount 1).Trim()
$title = Join-Path $gameDir 'game_scarlett_master.exe'
if (-not (Test-Path $title)) { throw "no game at ${title}: run configure.cmd again" }

# options.ini: `key = value` lines, `;` starts a comment. A key left out keeps the value below.
$ini = Join-Path $here 'options.ini'
$opt = @{ frame_rate = 'default'; stream_budget = 'default'; wave_lanes = 'default'; darner_mouse = 'default'; fsr_fg_version = 'default'; gpu_debug = 'on'; mesh_counts = 'default'; heap_first_lane = 'default'; audio_gain = 'default'; audio_reverb = 'off'; byte_views = 'default'; shader_replace = 'on' ; pipeline_wait = 'full'; cpu_cores = 'fast'; compile_threads = 'max'; leave_out = 'none'; fg_hudless = 'on'; heap_nonuniform = 'default'; no_live_quads = 'default'; amd_leave_out = 'default'; defer_discards = 'off'; pipeline_hold = 'all'; fg_proxy = 'off'; antilag2 = 'menu'; xess_fg = 'off'; game_taa = 'auto'; prompts = 'auto'; bindings_only = 'off'; frame_latency_wait = 'off'; frame_spin_us = '0'; pipeline_heavy_cap = 'off'; pipeline_heavy_bytes = 'default'; async_compute = 'off'; engine = 'classic' }
if (Test-Path $ini) {
    foreach ($line in Get-Content $ini) {
        $t = ($line -replace '[;#].*$', '').Trim()
        if (-not $t) { continue }
        $k, $v = $t -split '=', 2 | ForEach-Object { $_.Trim().ToLowerInvariant() }
        if ($null -eq $v -or -not $opt.ContainsKey($k)) { throw "${ini}: not an option: $line" }
        $opt[$k] = $v
    }
}
if ($opt['frame_rate'] -notin 'default', '30', '40', '60') {
    throw "${ini}: frame_rate is default, 30, 40 or 60, not $($opt['frame_rate'])"
}
if ($opt['stream_budget'] -notmatch '^(default|[1-9][0-9]{0,6})$') {
    throw "${ini}: stream_budget is default or a number of MB (as 2000), not $($opt['stream_budget'])"
}
if ($opt['wave_lanes'] -notin 'default', '32', '64') {
    throw "${ini}: wave_lanes is default, 32 or 64, not $($opt['wave_lanes'])"
}
if ($opt['darner_mouse'] -notin 'default', 'off', 'on') {
    throw "${ini}: darner_mouse is default, off or on, not $($opt['darner_mouse'])"
}
if ($opt['fsr_fg_version'] -notin 'default', '3.1', '4.0') {
    throw "${ini}: fsr_fg_version is default, 3.1 or 4.0, not $($opt['fsr_fg_version'])"
}
if ($opt['gpu_debug'] -notin 'off', 'on') {
    throw "${ini}: gpu_debug is off or on, not $($opt['gpu_debug'])"
}
if ($opt['pipeline_wait'] -notmatch '^(full|[1-9][0-9]?)$') {
    throw "${ini}: pipeline_wait is full or a number of milliseconds (as 8), not $($opt['pipeline_wait'])"
}
if ($opt['cpu_cores'] -notin 'fast', 'free', 'title') {
    throw "${ini}: cpu_cores is fast, free or title, not $($opt['cpu_cores'])"
}
if ($opt['compile_threads'] -notmatch '^(default|low|medium|high|max|[1-9]|[12][0-9]|3[0-2])$') {
    throw "${ini}: compile_threads is default, max or a number from 1 to 32, not $($opt['compile_threads'])"
}
if ($opt['leave_out'] -notmatch '^(none|[0-9a-f]{16}(,[0-9a-f]{16})*)$') {
    throw "${ini}: leave_out is none or shader hashes of 16 hex digits separated by commas, not $($opt['leave_out'])"
}
if ($opt['fg_hudless'] -notin 'off', 'on') {
    throw "${ini}: fg_hudless is off or on, not $($opt['fg_hudless'])"
}
if ($opt['heap_nonuniform'] -notmatch '^(default|off|on|(default,)?[0-9a-f]{16}(,[0-9a-f]{16})*)$') {
    throw "${ini}: heap_nonuniform is default, on, off or shader hashes of 16 hex digits separated by commas, not $($opt['heap_nonuniform'])"
}
if ($opt['no_live_quads'] -notmatch '^(default|off|all|[0-9a-f]{16}(,[0-9a-f]{16})*)$') {
    throw "${ini}: no_live_quads is default, off, all or shader hashes of 16 hex digits separated by commas, not $($opt['no_live_quads'])"
}
if ($opt['amd_leave_out'] -notmatch '^(default|off|on|((default|on),)?[0-9a-f]{16}(,[0-9a-f]{16})*)$') {
    throw "${ini}: amd_leave_out is default, off, on or shader hashes of 16 hex digits separated by commas, not $($opt['amd_leave_out'])"
}
if ($opt['pipeline_hold'] -notin 'all', 'drawn') {
    throw "${ini}: pipeline_hold is all or drawn, not $($opt['pipeline_hold'])"
}
if ($opt['fg_proxy'] -notin 'off', 'on') {
    throw "${ini}: fg_proxy is off or on, not $($opt['fg_proxy'])"
}
if ($opt['prompts'] -notin 'auto', 'keys', 'playstation', 'xbox') {
    throw "${ini}: prompts is auto, keys, playstation or xbox, not $($opt['prompts'])"
}
if ($opt['bindings_only'] -notin 'off', 'on') {
    throw "${ini}: bindings_only is off or on, not $($opt['bindings_only'])"
}
if ($opt['frame_latency_wait'] -notmatch '^(off|on|[1-3])$') {
    throw "${ini}: frame_latency_wait is off, on or a number from 1 to 3, not $($opt['frame_latency_wait'])"
}
if ($opt['frame_spin_us'] -notmatch '^(0|[1-9][0-9]{0,2}|1[0-9]{3}|2000)$') {
    throw "${ini}: frame_spin_us is a number from 0 to 2000, not $($opt['frame_spin_us'])"
}
if ($opt['pipeline_heavy_cap'] -notmatch '^(off|[1-9]|[12][0-9]|3[0-2])$') {
    throw "${ini}: pipeline_heavy_cap is off or a number from 1 to 32, not $($opt['pipeline_heavy_cap'])"
}
if ($opt['pipeline_heavy_bytes'] -notmatch '^(default|[1-9][0-9]{0,8})$') {
    throw "${ini}: pipeline_heavy_bytes is default or a number of emitted DXIL bytes (as 262144), not $($opt['pipeline_heavy_bytes'])"
}
if ($opt['game_taa'] -notin 'auto', 'keep') {
    throw "${ini}: game_taa is auto or keep, not $($opt['game_taa'])"
}
if ($opt['xess_fg'] -notin 'off', '2', '3', '4', '5', '6') {
    throw "${ini}: xess_fg is off, 2, 3, 4, 5 or 6, not $($opt['xess_fg'])"
}
if ($opt['antilag2'] -notin 'menu', 'off', 'on') {
    throw "${ini}: antilag2 is menu, off or on, not $($opt['antilag2'])"
}
if ($opt['defer_discards'] -notin 'off', 'on') {
    throw "${ini}: defer_discards is off or on, not $($opt['defer_discards'])"
}
if ($opt['mesh_counts'] -notin 'default', 'exact') {
    throw "${ini}: mesh_counts is default or exact, not $($opt['mesh_counts'])"
}
if ($opt['heap_first_lane'] -notin 'default', 'on', 'off') {
    throw "${ini}: heap_first_lane is default, on or off, not $($opt['heap_first_lane'])"
}
if ($opt['audio_gain'] -notmatch '^(default|[0-4](\.[0-9]+)?)$') {
    throw "${ini}: audio_gain is default or a number from 0 to 4 (as 0.5), not $($opt['audio_gain'])"
}
if ($opt['audio_reverb'] -notin 'on', 'off') {
    throw "${ini}: audio_reverb is on or off, not $($opt['audio_reverb'])"
}
if ($opt['byte_views'] -notin 'default', 'off') {
    throw "${ini}: byte_views is default or off, not $($opt['byte_views'])"
}
if ($opt['shader_replace'] -notin 'on', 'off', 'pr1029') {
    throw "${ini}: shader_replace is on, off or pr1029, not $($opt['shader_replace'])"
}
if ($opt['async_compute'] -notin 'on', 'off', 'direct') {
    throw "${ini}: async_compute is on, off or direct, not $($opt['async_compute'])"
}
if ($opt['engine'] -notin 'classic', 'native') {
    throw "${ini}: engine is classic or native, not $($opt['engine'])"
}

# --- Native PC (System 3): the Tequila D3D12 native host bundled in bin\ ---
# engine = native selects the native renderer; engine = classic (default) stays on the Aetos larp.exe path below.
# The native host uses this package's game folder, saves/data and logs. If it cannot start here (files missing,
# or its adapter check refuses the card), this same launch continues on the classic path. Its first run also
# builds native\render.pack from the game (about 1.3 GB, once); progress shows in a "Tequila" window.
if ($opt['engine'] -eq 'native') {
    $logs = Join-Path $here 'logs'
    New-Item -ItemType Directory -Force $logs | Out-Null
    $nativeExe = Join-Path $bin 'tequila.exe'
    $missing = [System.Collections.Generic.List[string]]::new()
    if (-not (Test-Path -LiteralPath $nativeExe -PathType Leaf)) { $missing.Add('bin\tequila.exe') }
    foreach ($need in 'D3D12\D3D12Core.dll', 'native\tequila_native.dll', 'native\tequila-native.exe', 'native\D3D12\D3D12Core.dll') {
        if (-not (Test-Path -LiteralPath (Join-Path $bin $need) -PathType Leaf)) { $missing.Add("bin\$need") }
    }
    $cardProbe = ''
    if ($missing.Count -eq 0) {
        $oldEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        Push-Location $bin
        try { $cardProbe = (& $nativeExe native-card 2>&1 | Out-String).Trim(); $cardCode = $LASTEXITCODE }
        finally { Pop-Location; $ErrorActionPreference = $oldEap }
        if ($cardCode -ne 0 -or $cardProbe -notmatch '(?m)^\s*card:\s') {
            $missing.Add('native-card: ' + (($cardProbe -replace '\s+', ' ')).Trim())
        }
    }
    if ($missing.Count -gt 0) {
        Write-Host ("native: cannot start on this PC ({0}); using the Aetos classic renderer for this launch." -f ($missing -join '; '))
    } else {
        Get-ChildItem env:LARP_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "env:$($_.Name)" }
        Get-ChildItem env:AETOS_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "env:$($_.Name)" }
        $env:LARP_ENGINE = 'native'
        $env:LARP_GAME_DIR = $gameDir
        $env:LARP_DATA_DIR = Join-Path $here 'data'
        $env:LARP_CACHE_DIR = Join-Path $here 'cache'
        $env:LARP_FSR_PATH = Join-Path $bin 'fsr'
        $env:LARP_DLSS_PATH = Join-Path $bin 'dlss'
        if (Test-Path -LiteralPath (Join-Path $bin 'xess')) { $env:LARP_XESS_PATH = Join-Path $bin 'xess' }
        $env:LARP_LOG_FILE = Join-Path $logs 'tequila.log'
        New-Item -ItemType Directory -Force $env:LARP_DATA_DIR, $env:LARP_CACHE_DIR, $logs | Out-Null
        if ($opt['frame_rate'] -ne 'default') { $env:LARP_FRAME_RATE = $opt['frame_rate'] }
        if ($opt['darner_mouse'] -eq 'on') { $env:LARP_MNK = '1' }
        elseif ($opt['darner_mouse'] -eq 'off') { $env:LARP_MNK = '0' }
        # The launcher owns bindings.ini. Native reads its own file beside tequila-native.exe; bring the
        # shared pad-control keys over so a rebind in the Aetos launcher (or F10 Controls) applies here too.
        try {
            $srcBind = Join-Path $here 'bindings.ini'
            $dstBind = Join-Path $bin 'native\bindings.ini'
            if ((Test-Path -LiteralPath $srcBind -PathType Leaf) -and (Test-Path -LiteralPath $dstBind -PathType Leaf)) {
                $sharedBind = @('MoveUp','MoveDown','MoveLeft','MoveRight','RT','LT','A','B','X','Y','LB','RB','LS','RS','Menu','View','DpadUp','DpadDown','DpadLeft','DpadRight')
                $fromLauncher = @{}
                foreach ($line in Get-Content -LiteralPath $srcBind) {
                    $t = ($line -replace '#.*$', '').Trim(); if (-not $t) { continue }
                    $kv = $t -split '=', 2
                    if ($kv.Count -eq 2) { $k = $kv[0].Trim(); if ($sharedBind -contains $k) { $fromLauncher[$k] = $kv[1].Trim() } }
                }
                if ($fromLauncher.Count -gt 0) {
                    $outBind = [System.Collections.Generic.List[string]]::new()
                    foreach ($line in Get-Content -LiteralPath $dstBind) {
                        if ($line -match '^\s*([A-Za-z0-9_]+)\s*=' -and $fromLauncher.ContainsKey($Matches[1])) {
                            $outBind.Add("$($Matches[1]) = $($fromLauncher[$Matches[1]])")
                        } else { $outBind.Add($line) }
                    }
                    [IO.File]::WriteAllLines($dstBind, $outBind, (New-Object System.Text.UTF8Encoding($false)))
                }
            }
        } catch { Write-Host "native: bindings.ini not synced ($($_.Exception.Message))" }
        $nargs = @('run', "`"$title`"", '--execute')
        if ($SeriesS) { $nargs += @('--console', 'series-s') }
        if ($opt['stream_budget'] -ne 'default') { $nargs += @('--stream-budget', $opt['stream_budget']) }
        $nargs += '--'
        if (-not $Intro) { $nargs += '-skipToIIS' }
        $nlog = Join-Path $logs 'native.log'
        Write-Host ("engine: Native PC (Tequila System 3, D3D12) - {0}" -f $cardProbe)
        Write-Host "game: $title, as an Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
        Write-Host "log:  $nlog (game log: $(Join-Path $logs 'tequila-native.log'))"
        Set-Location $here
        # Aetos companion: keeps the real Aetos control centre available on F10 and paints the Aetos F9 HUD over native.
        $companion = Join-Path $bin 'launcher.ps1'
        $compProc = $null
        if (Test-Path -LiteralPath $companion -PathType Leaf) {
            try {
                $compProc = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-STA','-WindowStyle','Hidden','-File',$companion,'-Companion') -WorkingDirectory $bin -WindowStyle Hidden -RedirectStandardError (Join-Path $logs 'companion.err') -PassThru
                Write-Host "overlay: Aetos companion (F10 = settings, F9 = telemetry)"
            } catch { Write-Host "overlay: Aetos companion did not start ($($_.Exception.Message))" }
        }
        $np = Start-Process -FilePath $nativeExe -ArgumentList $nargs -WorkingDirectory $bin -NoNewWindow -PassThru -RedirectStandardOutput $nlog -RedirectStandardError "$nlog.err"
        $null = $np.Handle
        $np.WaitForExit()
        if (Test-Path -LiteralPath "$nlog.err") { Get-Content -LiteralPath "$nlog.err" | Add-Content -LiteralPath $nlog; Remove-Item -LiteralPath "$nlog.err" -ErrorAction SilentlyContinue }
        if ($compProc -and -not $compProc.HasExited) {
            Start-Sleep -Milliseconds 1800
            if (-not $compProc.HasExited) { try { $compProc.Kill() } catch { } }
        }
        Write-Host "exit $($np.ExitCode)"
        exit $np.ExitCode
    }
}

# Intel XeSS frame generation: Intel's own SDK release, fetched once into bin\xess when xess_fg asks for it
# (pinned and checked against its SHA-256; not shipped: Intel's licence, and 77 MB). Only its two DLLs and the licence.
$XessUrl = 'https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip'
$XessSha = '88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990'
function Get-Xess {
    $dir = Join-Path $bin 'xess'
    if ((Test-Path (Join-Path $dir 'libxess_fg.dll')) -and (Test-Path (Join-Path $dir 'libxell.dll'))) { return $true }
    $tmp = Join-Path $env:TEMP "larp-xess-$(Get-Random)"
    try {
        New-Item -ItemType Directory -Force $tmp, $dir | Out-Null
        $zip = Join-Path $tmp 'xess.zip'
        Write-Host "Intel XeSS: downloading Intel's SDK once (77 MB) from github.com/intel/xess ..."
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest $XessUrl -OutFile $zip -UseBasicParsing -TimeoutSec 900
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $XessSha) { throw 'the download is not Intel''s file (hash mismatch)' }
        Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $tmp 'x')
        foreach ($f in 'libxess_fg.dll', 'libxell.dll') { Copy-Item -LiteralPath (Join-Path $tmp "x\bin\$f") $dir -Force }
        Copy-Item -LiteralPath (Join-Path $tmp 'x\LICENSE.txt') (Join-Path $dir 'LICENSE-XeSS.txt') -Force
        $true
    } catch {
        Write-Host "Intel XeSS: not downloaded ($($_.Exception.Message)); this run uses the frame generation of F10."
        $false
    } finally { if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue } }
}
$xess = $opt['xess_fg'] -ne 'off' -and (Get-Xess)

# Only these switches: none taken over from the shell this is started in.
Get-ChildItem env:LARP_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
Get-ChildItem env:AETOS_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "env:$($_.Name)" }
# Host hardware Async Compute queue (D3D12_COMMAND_LIST_TYPE_COMPUTE) stays ON
# by default as in Aetos 1.9.9/1.9.10 so the title's compute queues run on RDNA
# ACEs even while title-side subrender async compute is off (8 safe workers).
# - off (default): 8 workers + host D3D12 COMPUTE queue ON (1.9.9/1.9.10 validated baseline)
# - on:            5 workers (title async compute ON) + host D3D12 COMPUTE queue ON
# - direct:        8 workers + host COMPUTE queue forced back to DIRECT (diagnostic fallback)
if ($opt['async_compute'] -eq 'on') {
    $env:LARP_SUBRENDER_WORKERS = '5'
    $env:AETOS_ASYNC_COMPUTE = '1'
} elseif ($opt['async_compute'] -eq 'direct') {
    $env:LARP_SUBRENDER_WORKERS = '8'
    $env:AETOS_ASYNC_COMPUTE = '0'
} else {
    $env:LARP_SUBRENDER_WORKERS = '8'
    $env:AETOS_ASYNC_COMPUTE = '1'
}
# Heavy per-pass and per-call timing is a diagnostic, not a default: on this
# GPU it measured thousands of timestamp queries and CPU trace records a frame.
# Keep the normal aetos-perf frame line, but leave both diagnostics off so a
# validation run measures the delivery path (opt in by setting them to 1).
$env:AETOS_GPU_PASSES = '0'
# Validated passes + DOM_LOADS + EXTRA (no WIDE, no DEAD_VGPR).
$env:LARP_SHADER_OPT = '0x1FF'
$env:LARP_CACHE_DIR = Join-Path $here 'cache'
$env:LARP_DATA_DIR = Join-Path $here 'data'
if ($opt['frame_rate'] -ne 'default') { $env:LARP_FRAME_RATE = $opt['frame_rate'] }
$env:LARP_DLSS_PATH = Join-Path $bin 'dlss'
$env:LARP_FSR_PATH = Join-Path $bin 'fsr'
if ($opt['wave_lanes'] -ne 'default') { $env:LARP_HOST_MAX_WAVE = $opt['wave_lanes'] }
if ($opt['darner_mouse'] -eq 'on') { $env:LARP_MNK = '1' }
if ($opt['fsr_fg_version'] -ne 'default') { $env:LARP_FSR_FG_VERSION = $opt['fsr_fg_version'] }
if ($opt['gpu_debug'] -eq 'on') { $env:LARP_D3D12_DRED = '1' }
if ($opt['pipeline_wait'] -ne 'full') { $env:LARP_PIPELINE_WAIT_MS = $opt['pipeline_wait'] }
if ($opt['cpu_cores'] -ne 'fast') { $env:LARP_CORES = $opt['cpu_cores'] }
if ($opt['compile_threads'] -ne 'default') {
    $ct = $opt['compile_threads']
    if ($ct -eq 'max') {
        try {
            $ramGb = (Get-CimInstance Win32_OperatingSystem).TotalVisibleMemorySize / 1MB
            if ($ramGb -le 17.0) { $ct = '4' }
        } catch { }
    }
    $env:LARP_PRELOAD_THREADS = $ct
}
if ($opt['leave_out'] -ne 'none') { $env:LARP_LEAVE_OUT = $opt['leave_out'] }
if ($opt['fg_hudless'] -eq 'off') { $env:LARP_FG_HUDLESS = '0' }
if ($opt['heap_nonuniform'] -ne 'default') { $env:LARP_HEAP_NONUNIFORM = $opt['heap_nonuniform'] }
if ($opt['mesh_counts'] -eq 'exact') { $env:LARP_MESH_COUNTS = 'exact' }
if ($opt['no_live_quads'] -eq 'off') { $env:LARP_NO_LIVE_QUADS = '0' }
elseif ($opt['no_live_quads'] -ne 'default') { $env:LARP_NO_LIVE_QUADS = $opt['no_live_quads'] }
if ($opt['amd_leave_out'] -ne 'default') { $env:LARP_AMD_LEAVE_OUT = $opt['amd_leave_out'] }
if ($opt['defer_discards'] -eq 'on') { $env:LARP_DEFER_DISCARDS = '1' }
if ($opt['pipeline_hold'] -eq 'drawn') { $env:LARP_PIPELINE_HOLD = 'drawn' }
if ($opt['fg_proxy'] -eq 'on') { $env:LARP_FSR_FG_PROXY = '1' }
if ($xess) { $env:LARP_XESS_FG = $opt['xess_fg']; $env:LARP_XESS_PATH = Join-Path $bin 'xess' }
if ($opt['game_taa'] -eq 'keep') { $env:LARP_KEEP_GAME_TAA = '1' }
if ($opt['bindings_only'] -eq 'on') { $env:LARP_BINDINGS_ONLY = '1' }
if ($opt['prompts'] -ne 'auto') { $env:LARP_PROMPTS = $opt['prompts'] }
if ($opt['antilag2'] -eq 'on') { $env:LARP_ANTILAG2 = '1' }
if ($opt['antilag2'] -eq 'off') { $env:LARP_ANTILAG2 = '0' }
if ($opt['heap_first_lane'] -eq 'on') { $env:LARP_HEAP_FIRST_LANE = '1' }
if ($opt['heap_first_lane'] -eq 'off') { $env:LARP_HEAP_FIRST_LANE = '0' }
if ($opt['audio_gain'] -ne 'default') { $env:LARP_DSP_GAIN = $opt['audio_gain'] }
if ($opt['audio_reverb'] -eq 'off') { $env:LARP_DSP_CONVOLVE = '0' }
elseif ($opt['audio_reverb'] -eq 'on') { Remove-Item Env:LARP_DSP_CONVOLVE -ErrorAction SilentlyContinue }
if ($opt['byte_views'] -eq 'off') { $env:LARP_BYTE_VIEWS = '0' }
if ($opt['frame_latency_wait'] -ne 'off') { $env:LARP_FRAME_LATENCY_WAIT = $opt['frame_latency_wait'] }
if ($opt['frame_spin_us'] -ne '0') { $env:LARP_FRAME_SPIN_US = $opt['frame_spin_us'] }
if ($opt['pipeline_heavy_cap'] -ne 'off') { $env:LARP_PIPELINE_HEAVY_CAP = $opt['pipeline_heavy_cap'] }
if ($opt['pipeline_heavy_bytes'] -ne 'default') { $env:LARP_PIPELINE_HEAVY_BYTES = $opt['pipeline_heavy_bytes'] }
# No replacement shaders: an empty folder of them (LARP_SHADER_REPLACE names a folder; '0' was read as one and larp quit).
if ($opt['shader_replace'] -eq 'off') { $none = Join-Path $bin 'shader-replace-none'; New-Item -ItemType Directory -Force $none | Out-Null; $env:LARP_SHADER_REPLACE = $none }
elseif ($opt['shader_replace'] -eq 'pr1029') { $env:LARP_SHADER_REPLACE = Join-Path $bin 'shader-replace-pr1029' }

$logs = Join-Path $here 'logs'
New-Item -ItemType Directory -Force $env:LARP_CACHE_DIR, $env:LARP_DATA_DIR, $logs | Out-Null
$log = Join-Path $logs 'play.log'

# logs\system.log: the hardware and Windows of this PC, for bug reports (no user or machine names).
try {
    $gpu = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -notmatch 'Basic|Virtual|Remote' }
    $cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
    $os = Get-CimInstance Win32_OperatingSystem
    $sys = @(
        "graphics: " + (($gpu | ForEach-Object { "$($_.Name) (driver $($_.DriverVersion))" }) -join '; ')
        "cpu:      $cpu"
        ("ram:      {0:N1} GB, commit limit (RAM + page file) {1:N1} GB" -f ($os.TotalVisibleMemorySize / 1MB), ($os.TotalVirtualMemorySize / 1MB))
        "windows:  $($os.Caption) $($os.Version) (build $($os.BuildNumber))"
        "console:  Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
        "options:  " + (($opt.Keys | Sort-Object | ForEach-Object { "$_=$($opt[$_])" }) -join ' ')
    )
    Set-Content -Path (Join-Path $logs 'system.log') -Value $sys -Encoding utf8
} catch { }
# Series S: the game's global illumination is "low" there, whose bounce lighting flickers in dark patches
# (larp-amd issue 414; MrEikka/jaxe's testers too); "medium" does not and costs about 1 fps. Put in once
# when settings.ini names none: a value picked in F10 or the launcher stays.
if ($SeriesS) {
    try {
        $gameSettings = Join-Path (Join-Path (Join-Path $here 'data') '7952987A') 'settings.ini'
        $text = if (Test-Path $gameSettings) { [IO.File]::ReadAllText($gameSettings) } else { "[picture]`r`n" }
        if ($text -notmatch '(?m)^\s*global_illumination_quality\s*=') {
            New-Item -ItemType Directory -Force (Split-Path -Parent $gameSettings) | Out-Null
            $text = $text.TrimEnd() + "`r`nglobal_illumination_quality = medium`r`n"
            [IO.File]::WriteAllText($gameSettings, $text, (New-Object System.Text.UTF8Encoding($false)))
        }
    } catch { }
}
Set-Location $here
$args_ = @('run', "`"$title`"", '--execute')
if ($SeriesS) { $args_ += @('--console', 'series-s') }
if ($opt['stream_budget'] -ne 'default') { $args_ += @('--stream-budget', $opt['stream_budget']) }
$args_ += '--'
if (-not $Intro) { $args_ += '-skipToIIS' }
Write-Host "game: $title, as an Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
Write-Host "options.ini: frame rate $($opt['frame_rate']) (default: the game's settings, F10 or the launcher), stream budget $($opt['stream_budget'])"
Write-Host "log:  $log"
$env:RUST_HEAP_DEDUP = '1'
$env:LARP_KEEP_COMPUTE = 'all'
$p = Start-Process -FilePath (Join-Path $bin 'larp.exe') -ArgumentList $args_ -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError "$log.err"
$null = $p.Handle
$p.WaitForExit()
Get-Content "$log.err" | Add-Content $log
Remove-Item -LiteralPath "$log.err"
Write-Host "exit $($p.ExitCode)"
exit $p.ExitCode
