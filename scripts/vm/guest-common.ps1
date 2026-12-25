# Shared by the checks that run inside the disposable test VM (Windows PowerShell 5.1).
$ErrorActionPreference = 'Stop'
# Not Latest: that also refuses @(...)[0] of nothing, which the checks wait on.
Set-StrictMode -Version 2.0

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public struct Rect {
    public int Left, Top, Right, Bottom;
    public override string ToString() { return Left + "," + Top + " " + (Right - Left) + "x" + (Bottom - Top); }
}
public class Display { public string Name; public bool Primary; public Rect Bounds, Work; }
public static class Guest {
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    delegate bool MonitorProc(IntPtr m, IntPtr dc, ref Rect r, IntPtr l);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Device {
        public int Size; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Text; public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Mode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device; public short Spec, Driver, Size, Extra;
        public uint Fields; public int X, Y; public uint Orientation, Output; public short Color, Duplex, YRes, TT, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form; public short LogPixels; public uint Bits, Width, Height, Flags, Frequency;
        public uint a, b, c, d, e, f, g, h; }
    [StructLayout(LayoutKind.Sequential)] struct Input { public uint Type; public Key K; }
    [StructLayout(LayoutKind.Sequential)] struct Key { public ushort Vk, Scan; public uint Flags, Time; public IntPtr Extra; public uint Pad1, Pad2; }
    [StructLayout(LayoutKind.Sequential)] struct Accent { public uint State, Flags, Gradient, Animation; }
    [StructLayout(LayoutKind.Sequential)] struct Composition { public uint Attribute; public IntPtr Data; public IntPtr Size; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorProc p, IntPtr l);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MonitorInfo { public int Size; public Rect Bounds, Work; public uint Flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr m, ref MonitorInfo i);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string d, uint i, ref Device o, uint f);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int m, ref Mode o);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, ref Mode m, IntPtr h, uint f, IntPtr p);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "ChangeDisplaySettingsExW")] static extern int ApplyDisplays(IntPtr d, IntPtr m, IntPtr h, uint f, IntPtr p);
    [DllImport("user32.dll")] static extern uint SendInput(uint n, Input[] i, int size);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
    [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
    [DllImport("user32.dll")] static extern int SetWindowCompositionAttribute(IntPtr h, ref Composition c);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint i, StringBuilder s, int n, uint f);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr h, IntPtr m, uint i, out Rect r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")] static extern IntPtr FindWindowRaw(string c, string t);
    /// PowerShell hands over $null as an empty text, which would find only windows without a title.
    public static IntPtr FindWindowW(string c, string t) { return FindWindowRaw(c, String.IsNullOrEmpty(t) ? null : t); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    /// The real parent; GetParent gives the owner for the players' popup-style windows.
    public static IntPtr ParentOf(IntPtr h) { return GetAncestor(h, 1); }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint a, uint n, string s, uint f);
    public static void RefreshDesktop() { SystemParametersInfoW(20, 0, null, 1); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
    public static bool SendSettingChange(string what) { IntPtr r; return SendMessageTimeoutW((IntPtr)0xffff, 0x1A, IntPtr.Zero, what, 2, 2000, out r) != IntPtr.Zero; }
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static string ClassOf(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
    public static uint PidOf(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }
    public static IntPtr[] TopLevel(uint pid, string cls) {
        var l = new List<IntPtr>();
        EnumWindows((h, x) => { if ((pid == 0 || PidOf(h) == pid) && (String.IsNullOrEmpty(cls) || ClassOf(h) == cls)) l.Add(h); return true; }, IntPtr.Zero);
        return l.ToArray();
    }
    /// Direct children of a window that belong to other processes than the window itself.
    public static IntPtr[] ForeignChildren(IntPtr parent) {
        var l = new List<IntPtr>(); uint owner = PidOf(parent);
        EnumChildWindows(parent, (h, x) => { if (ParentOf(h) == parent && PidOf(h) != owner) l.Add(h); return true; }, IntPtr.Zero);
        return l.ToArray();
    }
    /// The WorkerW that follows the top-level window holding SHELLDLL_DefView (classic desktop).
    public static IntPtr WallpaperWorker(out string holder) {
        IntPtr worker = IntPtr.Zero; string name = null;
        EnumWindows((h, x) => {
            if (FindWindowExW(h, IntPtr.Zero, "SHELLDLL_DefView", null) == IntPtr.Zero) return true;
            name = ClassOf(h); worker = FindWindowExW(IntPtr.Zero, h, "WorkerW", null); return false;
        }, IntPtr.Zero);
        holder = name; return worker;
    }
    public static Rect RectOf(IntPtr h) { Rect r; GetWindowRect(h, out r); return r; }
    public static Rect[] Monitors() {
        var l = new List<Rect>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr m, IntPtr dc, ref Rect r, IntPtr x) => { l.Add(r); return true; }, IntPtr.Zero);
        return l.ToArray();
    }
    /// The displays as they are now. Windows Forms' Screen keeps an old list until its thread reads messages.
    public static Display[] Displays() {
        var l = new List<Display>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr m, IntPtr dc, ref Rect r, IntPtr x) => {
            var i = new MonitorInfo(); i.Size = Marshal.SizeOf(typeof(MonitorInfo));
            if (GetMonitorInfoW(m, ref i)) l.Add(new Display { Name = i.Name, Primary = (i.Flags & 1) != 0, Bounds = i.Bounds, Work = i.Work });
            return true;
        }, IntPtr.Zero);
        return l.ToArray();
    }
    /// Places the named displays; null when Windows accepted it.
    public static string MoveDisplays(string[] names, int[] x, int[] y) {
        for (int i = 0; i < names.Length; i++) {
            var m = new Mode(); m.Size = (short)Marshal.SizeOf(typeof(Mode));
            if (!EnumDisplaySettingsW(names[i], -1, ref m)) return "no mode for " + names[i];
            m.X = x[i]; m.Y = y[i]; m.Fields = 0x20;
            int a = ChangeDisplaySettingsExW(names[i], ref m, IntPtr.Zero, 0x10000001, IntPtr.Zero);
            if (a != 0) return names[i] + ": ChangeDisplaySettingsEx " + a;
        }
        int b = ApplyDisplays(IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
        return b == 0 ? null : "applying the displays: " + b;
    }
    public static string MoveSecondary(int x, int y) {
        var d = new Device(); d.Size = Marshal.SizeOf(typeof(Device));
        for (uint i = 0; EnumDisplayDevicesW(null, i, ref d, 0); i++) {
            if ((d.Flags & 1) == 0 || (d.Flags & 4) != 0) continue;
            var m = new Mode(); m.Size = (short)Marshal.SizeOf(typeof(Mode));
            if (!EnumDisplaySettingsW(d.Name, -1, ref m)) return "no mode for " + d.Name;
            m.X = x; m.Y = y; m.Fields = 0x20;
            int a = ChangeDisplaySettingsExW(d.Name, ref m, IntPtr.Zero, 0x10000001, IntPtr.Zero);
            int b = ApplyDisplays(IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
            return a == 0 && b == 0 ? null : "ChangeDisplaySettingsEx " + a + "/" + b;
        }
        return "no secondary display";
    }
    public static void Press(ushort vk, bool extended, bool up) {
        var i = new Input[1]; i[0].Type = 1; i[0].K.Vk = vk; i[0].K.Scan = (ushort)MapVirtualKeyW(vk, 0);
        i[0].K.Flags = (extended ? 1u : 0) | (up ? 2u : 0);
        if (SendInput(1, i, Marshal.SizeOf(typeof(Input))) != 1) throw new Exception("SendInput failed");
    }
    /// SetCursorPos alone does not reach programs that follow the mouse itself.
    public static void MoveTo(int x, int y) {
        SetCursorPos(x, y); mouse_event(1, 1, 0, 0, IntPtr.Zero); mouse_event(1, -1, 0, 0, IntPtr.Zero); SetCursorPos(x, y);
    }
    public static void ClickAt(int x, int y) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(80);
        mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero);
    }
    public static void RightClickAt(int x, int y) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(80);
        mouse_event(8, 0, 0, 0, IntPtr.Zero); mouse_event(16, 0, 0, 0, IntPtr.Zero);
    }
    /// Another program paints the taskbar solid (the state Explorer's own redraws interfere with).
    public static void Overpaint(IntPtr taskbar, uint aabbggrr) {
        var a = new Accent { State = 1, Flags = 2, Gradient = aabbggrr };
        IntPtr p = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(Accent)));
        try {
            Marshal.StructureToPtr(a, p, false);
            var c = new Composition { Attribute = 19, Data = p, Size = (IntPtr)Marshal.SizeOf(typeof(Accent)) };
            if (SetWindowCompositionAttribute(taskbar, ref c) == 0) throw new Exception("SetWindowCompositionAttribute failed");
        } finally { Marshal.FreeHGlobal(p); }
    }
    public static string MenuText(IntPtr menu, uint i) { var s = new StringBuilder(256); GetMenuStringW(menu, i, s, 256, 0x400); return s.ToString(); }
    public static int MenuCount(IntPtr menu) { return GetMenuItemCount(menu); }
    public static Rect MenuRect(IntPtr menu, uint i) { Rect r; GetMenuItemRect(IntPtr.Zero, menu, i, out r); return r; }
}
"@
[Guest]::SetProcessDPIAware() | Out-Null
# Messages of Windows and OneDrive take the clicks that are meant for Lively, even around what is seen of them.
if ($env:COMPUTERNAME -eq 'LIVELYTEST') {
    $toasts = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
    $center = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
    foreach ($key in $toasts, $center) { if (-not (Test-Path $key)) { $null = New-Item $key -Force } }
    Set-ItemProperty $toasts ToastEnabled 0
    Set-ItemProperty $center NOC_GLOBAL_SETTING_TOASTS_ENABLED 0
    # OneDrive comes back by itself while its programs are there, and its messages ignore the settings.
    $drive = Join-Path $env:LOCALAPPDATA 'Microsoft\OneDrive'
    foreach ($i in 1..5) {
        Get-Process -Name OneDrive, OneDriveStandaloneUpdater, OneDriveSetup, FileCoAuth -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        $left = @(Get-ChildItem $drive -Filter *.exe -Recurse -ErrorAction SilentlyContinue)
        if (-not $left) { break }
        $left | Remove-Item -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500
    }
    if ($left) { Write-Host "OneDrive is still there: $($left.Name -join ', ')" }
    # This one shows the messages. Windows starts it again without those that are there already.
    Get-Process -Name ShellExperienceHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

$script:Results = [Collections.Generic.List[object]]::new()
$script:Events = $null
function Invoke-Check {
    param([string]$Row, [scriptblock]$Body)
    if ($script:Only.Count -gt 0 -and $script:Only -notcontains $Row) { return }
    $status = 'PASS'
    try { $detail = [string](& $Body) } catch {
        $status = 'FAIL'
        $detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
        Save-Screen "fail-$Row"
    }
    $script:Results.Add([ordered]@{ row = $Row; status = $status; detail = $detail })
    Write-Host "[$status] $Row - $detail"
}
function Wait-Cond {
    param([string]$Desc, [scriptblock]$Cond, [int]$Seconds = 20, [int]$PollMs = 250)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $v = & $Cond
        if ($v) { return $v }
        Start-Sleep -Milliseconds $PollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Desc"
}
function Get-Screen {
    param([int]$X, [int]$Y, [int]$Width, [int]$Height)
    $bmp = [Drawing.Bitmap]::new($Width, $Height)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
    $g.Dispose()
    return $bmp
}
function Save-Screen {
    param([string]$Name)
    $bmp = Get-Screen ([Guest]::GetSystemMetrics(76)) ([Guest]::GetSystemMetrics(77)) ([Guest]::GetSystemMetrics(78)) ([Guest]::GetSystemMetrics(79))
    $bmp.Save((Join-Path $script:OutputDirectory "$Name.png"))
    $bmp.Dispose()
}
# Ask run-guest.ps1 on the host for something and wait until it is done: 'unlock' or 'picture <name>'.
$script:RpcTool = 'C:\Program Files\VMware\VMware Tools\rpctool.exe'
function Request-Host {
    param([string]$What, [int]$Seconds = 60)
    $ErrorActionPreference = 'Continue'
    # Unique, because the script may run again after signing out.
    $number = [string][DateTime]::UtcNow.Ticks
    $null = & $script:RpcTool "info-set guestinfo.lively.request $number $What" 2>&1
    $null = Wait-Cond "the host to answer '$What'" { "$(& $script:RpcTool 'info-get guestinfo.lively.reply' 2>&1)" -eq $number } -Seconds $Seconds -PollMs 200
}
# Windows updates its Edge at the first start, and any WebView2 setup waits minutes for that. Only the
# update of what is there is switched off; installing stays possible.
function Stop-EdgeUpdate {
    Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '/c reg add HKLM\SOFTWARE\Policies\Microsoft\EdgeUpdate /v UpdateDefault /t REG_DWORD /d 0 /f & taskkill /f /im MicrosoftEdgeUpdate.exe /im MicrosoftEdge_X64*'
}
# Run the script again as administrator, which the test VM grants without a question.
# True: that was done, and the caller is finished.
function Restart-Elevated {
    param([string]$Path, [string]$InputDirectory, [string]$OutputDirectory, [string[]]$Only)
    if (([Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { return $false }
    $code = "& '$Path' -InputDirectory '$InputDirectory' -OutputDirectory '$OutputDirectory'"
    if ($Only) { $code += " -Only $($Only -join ',')" }
    Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "-NoProfile -ExecutionPolicy Bypass -Command $code *>> '$OutputDirectory\elevated.log'"
    return $true
}
# Setup downloads the WebView2 runtime when it is missing, which can take ten minutes. With
# webview-offline.exe among the inputs it is there already; verify-clean-setup.ps1 never does this.
function Install-WebViewOffline {
    param([string]$InputDirectory)
    $file = Join-Path $InputDirectory 'webview-offline.exe'
    $places = "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe", "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe"
    if (-not (Test-Path -LiteralPath $file) -or (Test-Path -Path $places) -contains $true) { return }
    # Microsoft's setup sometimes gives up (0x80040902) and works at once when it is started again.
    foreach ($try in 1..3) {
        Stop-EdgeUpdate
        $setup = Start-Process -FilePath $file -ArgumentList '/silent /install' -PassThru -Wait
        if ($setup.ExitCode -eq 0) { break }
    }
    $null = Wait-Cond "the WebView2 runtime (its setup ended with $($setup.ExitCode))" { (Test-Path -Path $places) -contains $true } -Seconds 240 -PollMs 1000
}
# Install the candidate if it is not there yet, and find its programs.
function Install-Candidate {
    param([string]$InputDirectory)
    $find = {
        Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
            ForEach-Object { $_.GetValue('Inno Setup: App Path') } | Where-Object { $_ -and (Test-Path (Join-Path $_ 'Lively.exe')) } | Select-Object -First 1
    }
    $app = & $find
    if (-not $app) {
        Stop-EdgeUpdate
        Install-WebViewOffline $InputDirectory
        $setup = Start-Process -FilePath (Join-Path $InputDirectory 'lively_installer.exe') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
        if ($setup.ExitCode -ne 0) { throw "Setup exited with $($setup.ExitCode)" }
        $app = & $find
    }
    if (-not $app) { throw 'Setup left no installed app' }
    $script:Core = Join-Path $app 'Lively.exe'
    # A core built after the candidate, to try a fix before the next one; the results name its hash.
    $newer = Join-Path $InputDirectory 'Lively.exe'
    if (Test-Path -LiteralPath $newer) {
        Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "/c copy /y `"$newer`" `"$script:Core`""
        if ((Get-FileHash -LiteralPath $newer).Hash -ne (Get-FileHash -LiteralPath $script:Core).Hash) { throw 'The newer core was not put in place' }
        Write-Host 'The installed core was replaced by a newer one'
    }
    $script:Cli = Join-Path $app 'Livelycu.exe'
}
# Lay out the virtual displays: each is 'x y width height', the primary one at 0 0 first.
function Set-Displays {
    param([string[]]$Layout)
    $words = @('0', [string]$Layout.Count)
    foreach ($one in $Layout) { $words += ','; $words += $one -split ' ' }
    & "$env:ProgramFiles\VMware\VMware Tools\VMwareResolutionSet.exe" @words | Out-Null
    $null = Wait-Cond "$($Layout.Count) display(s)" { [Guest]::GetSystemMetrics(80) -eq $Layout.Count } -Seconds 20
    Start-Sleep -Seconds 2
}
# Average colour of a small area as r,g,b.
function Get-Color {
    param([int]$X, [int]$Y, [int]$Size = 6)
    $bmp = Get-Screen $X $Y $Size $Size
    $sum = 0, 0, 0
    foreach ($i in 0..($Size - 1)) { foreach ($j in 0..($Size - 1)) {
        $p = $bmp.GetPixel($i, $j); $sum[0] += $p.R; $sum[1] += $p.G; $sum[2] += $p.B
    } }
    $bmp.Dispose()
    return , @($sum | ForEach-Object { [int]($_ / ($Size * $Size)) })
}
function Test-Near {
    param([int[]]$A, [int[]]$B, [int]$Tolerance = 12)
    foreach ($i in 0..2) { if ([Math]::Abs($A[$i] - $B[$i]) -gt $Tolerance) { return $false } }
    return $true
}

# A page reports to the test through this loopback server.
$script:Port = 48741
function Start-EventServer {
    $script:Listener = [Net.HttpListener]::new()
    $script:Listener.Prefixes.Add("http://127.0.0.1:$script:Port/")
    $script:Listener.Start()
    $script:Events = [Collections.Concurrent.ConcurrentQueue[string]]::new()
    $job = [PowerShell]::Create().AddScript({
        param($l, $q)
        while ($l.IsListening) {
            try {
                $ctx = $l.GetContext()
                $q.Enqueue([Uri]::UnescapeDataString($ctx.Request.Url.Query.TrimStart('?')))
                $ctx.Response.Headers.Add('Access-Control-Allow-Origin', '*')
                $ctx.Response.Close()
            } catch { break }
        }
    }).AddArgument($script:Listener).AddArgument($script:Events)
    $null = $job.BeginInvoke()
}
function Get-Events { return @($script:Events.ToArray()) }
function Clear-Events { $x = $null; while ($script:Events.TryDequeue([ref]$x)) { } }

# A web wallpaper filled with one colour that reports its name, size and keys.
function New-PageWallpaper {
    param([string]$Name, [string]$Color)
    $dir = Join-Path $script:Library "wallpapers\$Name"
    $null = New-Item -ItemType Directory -Path $dir -Force
    [IO.File]::WriteAllText((Join-Path $dir 'LivelyInfo.json'), (@{
        AppVersion = '1.0.0.0'; Title = $Name; Thumbnail = ''; Preview = ''; Desc = ''; Author = ''
        License = ''; Contact = ''; Type = 1; FileName = 'index.html'; IsAbsolutePath = $false; Arguments = ''
    } | ConvertTo-Json))
    [IO.File]::WriteAllText((Join-Path $dir 'index.html'), @"
<!doctype html><meta charset="utf-8"><body style="margin:0;background:$Color"><script>
const send = q => { const x = new XMLHttpRequest(); x.open('GET', 'http://127.0.0.1:$script:Port/?' + encodeURIComponent('$Name ' + q), false); x.send(); };
send('loaded ' + innerWidth * devicePixelRatio + 'x' + innerHeight * devicePixelRatio + ' dpr ' + devicePixelRatio);
for (const type of ['keydown', 'keyup']) addEventListener(type, e => send(type + ' ' + e.code + (e.repeat ? ' repeat' : '')));
addEventListener('mousedown', e => send('mousedown ' + e.clientX + ',' + e.clientY));
</script>
"@)
    return $dir
}

# A video of plain pictures (uncompressed AVI, 10 per second), whose colour and position tell the time.
function New-Clip {
    param([string]$Path, [int]$Seconds = 60)
    $w = 64; $h = 36; $size = $w * $h * 3; $n = $Seconds * 10; $ascii = [Text.Encoding]::ASCII
    $m = [IO.MemoryStream]::new(); $o = [IO.BinaryWriter]::new($m)
    $tag = { param($t) $o.Write($ascii.GetBytes($t)) }
    & $tag 'RIFF'; $o.Write([int](4 + 8 + 192 + 12 + $n * ($size + 8) + 8 + $n * 16)); & $tag 'AVI '
    & $tag 'LIST'; $o.Write(192); & $tag 'hdrl'; & $tag 'avih'; $o.Write(56)
    foreach ($v in 100000, ($size * 10), 0, 0x10, $n, 0, 1, $size, $w, $h, 0, 0, 0, 0) { $o.Write([int]$v) }
    & $tag 'LIST'; $o.Write(116); & $tag 'strl'; & $tag 'strh'; $o.Write(56); & $tag 'vids'; & $tag 'DIB '
    foreach ($v in 0, 0, 0, 1, 10, 0, $n, $size, -1, 0) { $o.Write([int]$v) }
    foreach ($v in 0, 0, $w, $h) { $o.Write([int16]$v) }
    & $tag 'strf'; $o.Write(40); foreach ($v in 40, $w, $h) { $o.Write([int]$v) }; $o.Write([int16]1); $o.Write([int16]24)
    foreach ($v in 0, $size, 0, 0, 0, 0) { $o.Write([int]$v) }
    & $tag 'LIST'; $o.Write([int](4 + $n * ($size + 8))); & $tag 'movi'
    $frame = [byte[]]::new($size)
    foreach ($i in 0..($n - 1)) {
        if ($i % 10 -eq 0) { $v = [byte](40 + ($i / 10 * 37) % 200); for ($k = 0; $k -lt $size; $k += 3) { $frame[$k] = 200; $frame[$k + 1] = $v; $frame[$k + 2] = 60 } }
        & $tag '00db'; $o.Write($size); $o.Write($frame)
    }
    & $tag 'idx1'; $o.Write([int]($n * 16))
    foreach ($i in 0..($n - 1)) { & $tag '00db'; $o.Write(0x10); $o.Write([int](4 + $i * ($size + 8))); $o.Write($size) }
    [IO.File]::WriteAllBytes($Path, $m.ToArray())
}
function Stop-Lively {
    # The original's programs have other names, such as Lively.UI.WinUI, and would keep their files busy.
    Get-Process -Name 'Lively', 'Lively.*', 'mpv' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    [Guest]::RefreshDesktop() # a killed app cannot clear its last picture
    Start-Sleep -Milliseconds 800
}
function Invoke-Cli {
    param([string[]]$Words)
    $ErrorActionPreference = 'Continue'
    $out = & $script:Cli @Words 2>&1
    if ($LASTEXITCODE -ne 0) { throw "Livelycu $($Words -join ' ') failed ($LASTEXITCODE): $out" }
}
# The picture a video wallpaper shows now. The player itself writes it, so this works while the
# session is locked or shown elsewhere.
function Get-Frame {
    $file = Join-Path $env:TEMP "frame-$([Guid]::NewGuid().ToString('N')).jpg"
    try {
        Invoke-Cli @('screenshot', '--file', $file)
        return (Get-FileHash -LiteralPath $file).Hash
    } finally { Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue }
}
function Test-Playing {
    # Clips that change once a second and ones that change ten times a second: many pictures over
    # more than a second, at uneven distances so that none keeps step with a short clip.
    $first = Get-Frame
    $clock = [Diagnostics.Stopwatch]::StartNew(); $same = 0
    while ($same -lt 10 -or $clock.ElapsedMilliseconds -lt 1300) {
        Start-Sleep -Milliseconds (Get-Random -Minimum 20 -Maximum 180)
        if ($first -ne (Get-Frame)) { return $true }
        $same++
    }
    return $false
}
function Set-Number {
    param([string]$Name, [int]$Value)
    $ErrorActionPreference = 'Continue'
    $out = & $script:Rpc set-number $Name $Value 2>&1
    if ($LASTEXITCODE -ne 0) { throw "set-number $Name failed: $out" }
}
function Start-Lively {
    param([hashtable]$Settings = @{})
    $all = @{
        IsFirstRun = $false; WallpaperDir = $script:Library; SysTrayIcon = $true; Startup = $false
        AppFocusPause = 1; AppFullscreenPause = 1; RemoteDesktopPause = 1; DesktopAutoWallpaper = $false
        # As if every built-in wallpaper had been there: none is offered among the tiles.
        WallpaperBundleVersion = 1000
    }
    foreach ($k in $Settings.Keys) { $all[$k] = $Settings[$k] }
    # The settings are read at the start only.
    if (Get-Process -Name Lively -ErrorAction SilentlyContinue) { Stop-Lively }
    [IO.File]::WriteAllText((Join-Path $script:Data 'Settings.json'), ($all | ConvertTo-Json))
    [IO.File]::WriteAllText((Join-Path $script:Data 'WallpaperLayout.json'), '[]')
    foreach ($attempt in 1..3) {
        $core = Start-Process -FilePath $script:Core -PassThru
        $null = Wait-Cond 'the core' {
            if ($core.HasExited) { throw "Lively.exe exited with $($core.ExitCode)" }
            $ErrorActionPreference = 'Continue'
            $null = & $script:Cli app 2>&1
            return ($LASTEXITCODE -eq 0)
        } -Seconds 30
        # On a busy PC Explorer can take longer than the second the app gives it; such a core shows no wallpaper.
        $log = Get-ChildItem (Join-Path $script:Data 'logs\*.txt') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
        if (-not $log -or -not (Select-String -LiteralPath $log.FullName -Pattern 'WorkerW setup failed' -Quiet)) { return $core }
        Write-Host "Start $attempt`: the core found no desktop layer"
        Stop-Lively; Start-Sleep -Seconds 5
    }
    throw 'The core found no desktop layer in three starts'
}
# Start a .scr with exactly these arguments. Start-Process goes through the shell, whose 'open' verb
# for this type always passes /S.
function Start-Stub {
    param([string]$Path, [string]$Arguments, [int]$Seconds = 8)
    $info = [Diagnostics.ProcessStartInfo]::new($Path, $Arguments)
    $info.UseShellExecute = $false
    $p = [Diagnostics.Process]::Start($info)
    if (-not $p.WaitForExit($Seconds * 1000)) { $p.Kill(); throw "'$Arguments' did not end; an error box may be open" }
    if ($p.ExitCode -ne 0) { throw "'$Arguments' ended with 0x$('{0:X8}' -f $p.ExitCode)" }
}
function Get-Players { return , @(Get-Process -Name 'Lively.Player.*', 'mpv' -ErrorAction SilentlyContinue) }

function Write-GuestResults {
    [ordered]@{
        completed_at = [DateTimeOffset]::UtcNow.ToString('o')
        os           = [string](Get-CimInstance Win32_OperatingSystem).Version
        core_sha256  = $(if ($script:Core -and (Test-Path -LiteralPath $script:Core)) { (Get-FileHash -LiteralPath $script:Core).Hash.ToLowerInvariant() })
        results      = @($script:Results)
    } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $script:OutputDirectory 'results.json') -Encoding UTF8
}
