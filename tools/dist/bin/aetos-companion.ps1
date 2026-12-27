# Aetos Native Companion (F9 HUD + F10 control centre over the Tequila System 3 renderer).
# Dot-sourced by launcher.ps1 when started with -Companion (launch.ps1 starts it alongside the native host).
# The companion keeps the real Aetos launcher window alive as the F10 overlay and adds an Aetos-branded F9 HUD.

Add-Type -AssemblyName System.Windows.Forms
Add-Type -Language CSharp -ReferencedAssemblies @('System.Windows.Forms','System.Drawing') -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace AetosNativeCompanion
{
    public static class Native
    {
        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
        [DllImport("user32.dll")]
        public static extern bool SetForegroundWindow(IntPtr hWnd);
        [DllImport("user32.dll")]
        public static extern bool BringWindowToTop(IntPtr hWnd);
        [DllImport("user32.dll")]
        public static extern bool IsWindowVisible(IntPtr hWnd);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern bool SetWindowText(IntPtr hWnd, string text);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr LoadImage(IntPtr hInst, string name, uint type, int cx, int cy, uint flags);
        [DllImport("user32.dll")]
        public static extern bool DestroyIcon(IntPtr hIcon);

        public const uint WM_SETICON = 0x0080;
        public static readonly IntPtr ICON_SMALL = IntPtr.Zero;
        public static readonly IntPtr ICON_BIG = new IntPtr(1);
        private static IntPtr _small, _big;
        private static string _icoPath;

        public static bool Brand(IntPtr hwnd, string title, string icoPath)
        {
            if (hwnd == IntPtr.Zero) return false;
            SetWindowText(hwnd, title);
            if (!string.IsNullOrEmpty(icoPath) && System.IO.File.Exists(icoPath))
            {
                if (_small == IntPtr.Zero || _icoPath != icoPath)
                {
                    _icoPath = icoPath;
                    _small = LoadImage(IntPtr.Zero, icoPath, 1, 16, 16, 0x10);
                    _big = LoadImage(IntPtr.Zero, icoPath, 1, 48, 48, 0x10);
                }
                if (_small != IntPtr.Zero) SendMessage(hwnd, WM_SETICON, ICON_SMALL, _small);
                if (_big != IntPtr.Zero) SendMessage(hwnd, WM_SETICON, ICON_BIG, _big);
            }
            return true;
        }
    }

    // Owns the global hotkeys on a hidden WinForms window; the WPF window itself can stay hidden.
    public class HotkeyWindow : Form
    {
        public const int ID_F10 = 0xAEF0;
        public const int ID_F9 = 0xAEF9;
        public event Action<int> Hotkey;

        public HotkeyWindow()
        {
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.Manual;
            Location = new Point(-32000, -32000);
            ShowInTaskbar = false;
            Opacity = 0;
            Size = new Size(1, 1);
            Show();
            Hide();
        }

        public bool Register(uint vk, int id)
        {
            return RegisterHotKey(Handle, id, 0, vk);
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == 0x0312)
            {
                int id = m.WParam.ToInt32();
                var h = Hotkey;
                if (h != null) { try { h(id); } catch { } }
                m.Result = IntPtr.Zero;
                return;
            }
            base.WndProc(ref m);
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hWnd, int id, uint fsModifiers, uint vk);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool UnregisterHotKey(IntPtr hWnd, int id);
        protected override void Dispose(bool disposing)
        {
            if (IsHandleCreated)
            {
                UnregisterHotKey(Handle, ID_F10);
                UnregisterHotKey(Handle, ID_F9);
            }
            base.Dispose(disposing);
        }
    }
}
'@

$script:companionMode = $false
$script:comp = $null

$script:hudXaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="AETOS F9" WindowStyle="None" AllowsTransparency="True" Background="Transparent"
        Topmost="True" ShowInTaskbar="False" ShowActivated="False" ResizeMode="NoResize"
        SizeToContent="WidthAndHeight" WindowStartupLocation="Manual" Left="20" Top="20">
  <Border Background="#F20A0C14" CornerRadius="12" BorderBrush="#664D6BFF" BorderThickness="1" Padding="16,12,16,12">
    <StackPanel Width="318">
      <DockPanel LastChildFill="True">
        <TextBlock x:Name="Brand" Text="AETOS" Foreground="#7FA2FF" FontWeight="Bold" FontSize="14" FontFamily="Segoe UI Semibold"/>
        <TextBlock x:Name="Mode" Text="F9 · COMPACT" Foreground="#8A93AD" FontSize="10" HorizontalAlignment="Right" VerticalAlignment="Center" FontFamily="Segoe UI Semibold"/>
      </DockPanel>
      <Rectangle Height="1" Fill="#2E4D6BFF" Margin="0,6,0,8"/>
      <StackPanel Orientation="Horizontal">
        <TextBlock x:Name="Fps" Text="--" Foreground="#EAF0FF" FontWeight="Bold" FontSize="36" FontFamily="Segoe UI Semibold"/>
        <TextBlock Text=" fps" Foreground="#8A93AD" FontSize="12" VerticalAlignment="Bottom" Margin="2,0,0,8"/>
        <StackPanel Margin="20,7,0,0">
          <TextBlock x:Name="Frame" Text="-- ms" Foreground="#A7B7E6" FontSize="12" FontFamily="Consolas"/>
          <TextBlock x:Name="Draws" Text="-- draws/frame" Foreground="#6F7B98" FontSize="11" Margin="0,2,0,0" FontFamily="Consolas"/>
        </StackPanel>
      </StackPanel>
      <Border Background="#2412162A" CornerRadius="8" Padding="10,8" Margin="0,8,0,0">
        <StackPanel>
          <DockPanel LastChildFill="False"><TextBlock Text="RAM · game" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="Ram" DockPanel.Dock="Right" Text="--" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
          <DockPanel LastChildFill="False" Margin="0,4,0,0"><TextBlock Text="VRAM · card" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="Vram" DockPanel.Dock="Right" Text="--" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
        </StackPanel>
      </Border>
      <StackPanel x:Name="Extra" Visibility="Collapsed" Margin="0,8,0,0">
        <DockPanel LastChildFill="False"><TextBlock Text="longest frame" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="Longest" DockPanel.Dock="Right" Text="--" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
        <DockPanel LastChildFill="False" Margin="0,4,0,0"><TextBlock Text="process" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="Proc" DockPanel.Dock="Right" Text="tequila · native" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
        <DockPanel LastChildFill="False" Margin="0,4,0,0"><TextBlock Text="renderer" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="Renderer" DockPanel.Dock="Right" Text="Native PC · System 3" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
        <DockPanel LastChildFill="False" Margin="0,4,0,0"><TextBlock Text="log" Foreground="#7C88A8" FontSize="11"/><TextBlock x:Name="LogAge" DockPanel.Dock="Right" Text="--" Foreground="#C6D4FF" FontSize="11" FontFamily="Consolas"/></DockPanel>
      </StackPanel>
      <DockPanel Margin="0,9,0,0">
        <TextBlock Text="NATIVE PC · SYSTEM 3" Foreground="#4F5A78" FontSize="9.5" FontFamily="Segoe UI Semibold"/>
        <TextBlock x:Name="Stamp" DockPanel.Dock="Right" Text="AETOS 1.9.26" Foreground="#4F5A78" FontSize="9.5" HorizontalAlignment="Right" FontFamily="Segoe UI Semibold"/>
      </DockPanel>
    </StackPanel>
  </Border>
</Window>
'@

function Write-AetosCompanionLog([string]$Message) {
    try {
        $dir = Join-Path $Root 'logs'
        if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
        Add-Content -LiteralPath (Join-Path $dir 'companion.log') -Value ("{0} {1}" -f (Get-Date -Format 'HH:mm:ss'), $Message) -Encoding UTF8
    } catch { }
}

function Show-AetosOverlay {
    if ($null -eq $script:comp -or $script:comp.hwnd -eq [IntPtr]::Zero) { return }
    $script:comp.forceHide = $false
    [void][AetosNativeCompanion.Native]::ShowWindow($script:comp.hwnd, 5)
    [void][AetosNativeCompanion.Native]::BringWindowToTop($script:comp.hwnd)
    [void][AetosNativeCompanion.Native]::SetForegroundWindow($script:comp.hwnd)
    try { $win.Activate() | Out-Null } catch { }
    Write-AetosCompanionLog 'F10 overlay shown'
}

function Hide-AetosOverlay {
    if ($null -eq $script:comp -or $script:comp.hwnd -eq [IntPtr]::Zero) { return }
    [void][AetosNativeCompanion.Native]::ShowWindow($script:comp.hwnd, 0)
    Write-AetosCompanionLog 'F10 overlay hidden'
}

function Toggle-AetosOverlay {
    if ($null -eq $script:comp -or $script:comp.hwnd -eq [IntPtr]::Zero) { return }
    if ([AetosNativeCompanion.Native]::IsWindowVisible($script:comp.hwnd)) { Hide-AetosOverlay } else { Show-AetosOverlay }
}

function Get-AetosNativeTelemetry {
    $t = @{ fps = $null; frame = $null; longest = $null; draws = $null; vram = $null; vramTotal = $null; age = $null }
    $log = Join-Path $Root 'logs\tequila-native.log'
    if (Test-Path -LiteralPath $log) {
        try {
            $fs = New-Object System.IO.FileStream($log, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
            try {
                $len = $fs.Length
                $want = [int][Math]::Min(98304, $len)
                if ($want -gt 0) {
                    [void]$fs.Seek($len - $want, [System.IO.SeekOrigin]::Begin)
                    $buf = New-Object byte[] $want
                    $read = 0
                    while ($read -lt $want) { $n = $fs.Read($buf, $read, $want - $read); if ($n -le 0) { break }; $read += $n }
                    $txt = [Text.Encoding]::UTF8.GetString($buf, 0, $read)
                    $txt = $txt -replace "`0", ''
                    $m = [regex]::Matches($txt, '(\d+(?:\.\d+)?) fps, (\d+(?:\.\d+)?) ms a frame, the longest (\d+(?:\.\d+)?) ms[^\r\n]*?(\d+) of (\d+) MiB on the card')
                    if ($m.Count -gt 0) {
                        $x = $m[$m.Count - 1]
                        $t.fps = $x.Groups[1].Value; $t.frame = $x.Groups[2].Value; $t.longest = $x.Groups[3].Value + ' ms'
                        $t.vram = $x.Groups[4].Value + ' MiB'; $t.vramTotal = $x.Groups[5].Value + ' MiB'
                    } else {
                        $h = [regex]::Matches($txt, 'larp_gpu::host: (\d+(?:\.\d+)?) fps, (\d+(?:\.\d+)?) ms/frame, (\d+) draws/frame')
                        if ($h.Count -gt 0) {
                            $x = $h[$h.Count - 1]
                            $t.fps = $x.Groups[1].Value; $t.frame = $x.Groups[2].Value; $t.draws = $x.Groups[3].Value
                        }
                    }
                    $d = [regex]::Matches($txt, 'larp_gpu::host: (\d+(?:\.\d+)?) fps, (\d+(?:\.\d+)?) ms/frame, (\d+) draws/frame')
                    if ($d.Count -gt 0) { $t.draws = $d[$d.Count - 1].Groups[3].Value }
                }
            } finally { $fs.Close() }
            $t.age = [string][int]((Get-Date) - (Get-Item -LiteralPath $log).LastWriteTime).TotalSeconds + ' s ago'
        } catch { }
    }
    return $t
}

function Update-AetosHud {
    if ($null -eq $script:comp -or $null -eq $script:comp.hud -or $script:comp.hudState -eq 0) { return }
    $hud = $script:comp.hud
    $t = Get-AetosNativeTelemetry
    $hud.FindName('Fps').Text = if ($t.fps) { $t.fps } else { '--' }
    $hud.FindName('Frame').Text = if ($t.frame) { "$($t.frame) ms" } else { '-- ms' }
    $hud.FindName('Draws').Text = if ($t.draws) { "$($t.draws) draws/frame" } else { '-- draws/frame' }
    if ($t.vram -and $t.vramTotal) { $hud.FindName('Vram').Text = "$($t.vram) / $($t.vramTotal)" }
    if ($t.longest) { $hud.FindName('Longest').Text = $t.longest }
    if ($t.age) { $hud.FindName('LogAge').Text = $t.age }
    $p = $script:comp.gameProc
    if ($p) { $hud.FindName('Ram').Text = ('{0:N1} GB' -f ($p.WorkingSet64 / 1GB)) }
    $hud.FindName('Stamp').Text = "AETOS $AetosVersion"
}

function Switch-AetosHud {
    if ($null -eq $script:comp -or $null -eq $script:comp.hud) { return }
    $hud = $script:comp.hud
    if ($script:comp.hudState -eq 0) {
        $script:comp.hudState = 1
        $hud.FindName('Mode').Text = 'F9 · COMPACT'
        $hud.FindName('Extra').Visibility = [System.Windows.Visibility]::Collapsed
        $hud.Show()
        $hud.Topmost = $true
        $hud.Left = 20; $hud.Top = 20
        Update-AetosHud
    } elseif ($script:comp.hudState -eq 1) {
        $script:comp.hudState = 2
        $hud.FindName('Mode').Text = 'F9 · EXPANDED'
        $hud.FindName('Extra').Visibility = [System.Windows.Visibility]::Visible
        $hud.Topmost = $true
        Update-AetosHud
    } else {
        $script:comp.hudState = 0
        $hud.Hide()
    }
    Write-AetosCompanionLog ("F9 HUD state {0}" -f $script:comp.hudState)
}

function Update-AetosCompanion {
    if ($null -eq $script:comp) { return }
    $game = Get-Process -Name 'tequila' -ErrorAction SilentlyContinue | Sort-Object WorkingSet64 -Descending | Select-Object -First 1
    if ($null -eq $game) {
        $script:comp.missing++
        if ($script:comp.missing -ge 3 -and -not $script:comp.exiting) {
            $script:comp.exiting = $true
            Write-AetosCompanionLog 'native host ended; closing companion'
            try { if ($script:comp.timer) { $script:comp.timer.Stop() } } catch { }
            try { if ($script:comp.hud) { $script:comp.hud.Close() } } catch { }
            try { if ($script:comp.hk) { $script:comp.hk.Dispose() } } catch { }
            try { $win.Close() } catch { }
        }
        return
    }
    $script:comp.missing = 0
    $script:comp.gameProc = $game
    if ($game.MainWindowHandle -ne [IntPtr]::Zero) {
        $want = 'Americas  ·  AETOS Native PC — System 3'
        if ($game.MainWindowTitle -ne $want) {
            try { [void][AetosNativeCompanion.Native]::Brand($game.MainWindowHandle, $want, (Join-Path $PSScriptRoot 'aetos-logo.ico')) } catch { }
        }
    }
    Update-AetosHud
}

function Initialize-AetosCompanion {
    $script:companionMode = $true
    $script:comp = @{ hwnd = [IntPtr]::Zero; hk = $null; hud = $null; hudState = 0; timer = $null; missing = 0; exiting = $false; gameProc = $null; hookSink = $null }
    Write-AetosCompanionLog ("companion starting (pid {0})" -f $PID)

    # The in-launcher Start button becomes "back to game" while the companion is attached.
    try {
        $btn = $win.FindName('BtnStart'); if ($btn) { $btn.Content = 'Voltar ao jogo (F10)' }
        $hero = $win.FindName('BtnHeroPlay'); if ($hero) { $hero.Content = 'Voltar ao jogo (F10)' }
    } catch { }

    $win.Add_Closing({
        param($s, $e)
        if ($script:companionMode -and $script:comp -and -not $script:comp.exiting) {
            $e.Cancel = $true
            Hide-AetosOverlay
        }
    })

    $win.Add_SourceInitialized({
        try {
            $script:comp.hwnd = (New-Object System.Windows.Interop.WindowInteropHelper($win)).Handle
            $hk = New-Object AetosNativeCompanion.HotkeyWindow
            $script:comp.hk = $hk
            $hk.add_Hotkey([Action[int]]{
                param([int]$id)
                if ($id -eq 0xAEF0) { Toggle-AetosOverlay }
                elseif ($id -eq 0xAEF9) { Switch-AetosHud }
            })
            $ok10 = $hk.Register(0x79, 0xAEF0)
            $ok9 = $hk.Register(0x78, 0xAEF9)
            Write-AetosCompanionLog ("hotkeys F10={0} F9={1} hwnd={2}" -f $ok10, $ok9, $script:comp.hwnd)
        } catch { Write-AetosCompanionLog ("hotkey setup failed: " + $_.Exception.Message) }
    })

    $win.Add_ContentRendered({
        try {
            $hud = [Windows.Markup.XamlReader]::Parse($script:hudXaml)
            $script:comp.hud = $hud
            $hud.Left = 20; $hud.Top = 20
            $hud.Add_Closing({
                param($s, $e)
                if ($script:companionMode -and $script:comp -and -not $script:comp.exiting) { $e.Cancel = $true; $s.Hide(); $script:comp.hudState = 0 }
            })
            try { $hud.FindName('Stamp').Text = "AETOS $AetosVersion" } catch { }
            $timer = New-Object System.Windows.Threading.DispatcherTimer
            $timer.Interval = [TimeSpan]::FromMilliseconds(500)
            $timer.Add_Tick({ Update-AetosCompanion })
            $script:comp.timer = $timer
            $timer.Start()
            Hide-AetosOverlay
            Write-AetosCompanionLog 'companion ready (hidden; F10 = control centre, F9 = telemetry)'
        } catch { Write-AetosCompanionLog ("companion runtime failed: " + $_.Exception.Message) }
    })
}
