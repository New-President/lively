<#
.SYNOPSIS
INST-06, INST-07 and INST-16: Setup's wizard and the question after uninstalling; ICONS: the installed programs' icons.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). The original's Setup runs beside the
candidate's, so that languages, pages and texts are compared with the real thing.
Inputs: lively_installer.exe, upstream.exe, Script_x64.iss (the original's Setup script),
appicon.ico (crates/lively-shell/assets).
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Core = $script:Cli = ''
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Wizard {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] static extern IntPtr Send(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
    static string ClassOf(IntPtr h) { var s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
    public static string TextOf(IntPtr h) { int n = (int)Send(h, 0xE, IntPtr.Zero, IntPtr.Zero); var s = new StringBuilder(n + 2); SendMessageW(h, 0xD, (IntPtr)(n + 1), s); return s.ToString(); }
    /// Visible controls: class, whether enabled, text.
    public static string[][] Controls(IntPtr h) {
        var l = new List<string[]>();
        EnumChildWindows(h, (c, x) => { if (IsWindowVisible(c)) l.Add(new[] { ClassOf(c), IsWindowEnabled(c) ? "1" : "0", TextOf(c), c.ToString() }); return true; }, IntPtr.Zero);
        return l.ToArray();
    }
    public static void Click(string handle) { PostMessageW((IntPtr)long.Parse(handle), 0x00F5, IntPtr.Zero, IntPtr.Zero); }
    /// The entries of a list box or a combo box.
    public static string[] Items(string handle) {
        var h = (IntPtr)long.Parse(handle); int n = (int)Send(h, 0x146, IntPtr.Zero, IntPtr.Zero); var l = new List<string>();
        for (int i = 0; i < n; i++) { var s = new StringBuilder(512); SendMessageW(h, 0x148, (IntPtr)i, s); l.Add(s.ToString()); }
        return l.ToArray();
    }
    public static void Choose(string handle, int index) {
        var h = (IntPtr)long.Parse(handle); Send(h, 0x14E, (IntPtr)index, IntPtr.Zero);
        Send(GetParent(h), 0x111, (IntPtr)(GetDlgCtrlID(h) & 0xffff | 1 << 16), h);
    }
    /// The icon Explorer shows for a file, with the arrow of a shortcut.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct FileInfo { public IntPtr Icon; public int Index; public uint Attributes; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string Type; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SHGetFileInfoW(string p, uint a, ref FileInfo i, int n, uint f);
    public static IntPtr IconOf(string path) { var i = new FileInfo(); SHGetFileInfoW(path, 0, ref i, Marshal.SizeOf(typeof(FileInfo)), 0x100); return i.Icon; }
    /// Windows' own reader: .NET draws the PNG pictures of an icon file differently.
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadImageW(IntPtr module, string name, uint type, int width, int height, uint flags);
    public static IntPtr IconIn(string file) { return LoadImageW(IntPtr.Zero, file, 1, 32, 32, 0x10); }
    /// The button that Enter presses in a message box (DM_GETDEFID).
    public static int DefaultButton(IntPtr h) { return (int)Send(h, 0x400, IntPtr.Zero, IntPtr.Zero) & 0xffff; }
}
"@

function Find-Window {
    param([string]$Class, [int]$Seconds = 60)
    Wait-Cond "a window of class $Class" { @([Guest]::TopLevel(0, $Class) | Where-Object { [Guest]::IsWindowVisible($_) })[0] } -Seconds $Seconds -PollMs 200
}
function Stop-Setup {
    Get-Process | Where-Object { $_.ProcessName -match '^(lively_installer|upstream|_unins|unins\d{3}|_iu14D2N)' } | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800
}
function Get-Controls { param([IntPtr]$Window) @([Wizard]::Controls($Window) | ForEach-Object { [pscustomobject]@{ Class = $_[0]; Enabled = $_[1] -eq '1'; Text = $_[2]; Handle = $_[3] } }) }
function Save-Window {
    param([IntPtr]$Window, [string]$Name)
    $null = [Wizard]::SetForegroundWindow($Window); Start-Sleep -Milliseconds 400
    $r = [Guest]::RectOf($Window); $b = Get-Screen $r.Left $r.Top ($r.Right - $r.Left) ($r.Bottom - $r.Top)
    $b.Save((Join-Path $OutputDirectory "$Name.png")); return $b
}
# Started without a word about it, Setup first asks for whom to install. Gives the dialog's texts and
# answers "for me only" with a click; the wizard has to follow. Everything else here uses /CURRENTUSER.
function Get-ModeDialog {
    param([string]$Setup)
    Stop-Setup
    $null = Start-Process -FilePath (Join-Path $InputDirectory $Setup) -ArgumentList '/LANG=english' -PassThru
    $dialog = Find-Window '#32770'
    $link = Wait-Cond "the choice of the install mode in $Setup" { Get-LivelyUiaNodes -Hwnd $dialog | Where-Object { $_.Name -like 'Install for me only*' -and $_.Rect.Width -gt 100 } | Select-Object -First 1 }
    $texts = @(Get-LivelyUiaTexts -Hwnd $dialog)
    $null = Save-Window $dialog "mode-$Setup"
    [Guest]::ClickAt([int]($link.Rect.X + $link.Rect.Width / 2), [int]($link.Rect.Y + $link.Rect.Height / 2))
    $null = Find-Window 'TWizardForm'
    Stop-Setup
    return ($texts -join ' | ')
}
# Walk from Welcome to the page before copying, with Next. Gives each page's texts.
function Get-Pages {
    param([string]$Setup, [string]$Language, [string]$Label)
    Stop-Setup
    $null = Start-Process -FilePath (Join-Path $InputDirectory $Setup) -ArgumentList "/CURRENTUSER /LANG=$Language" -PassThru
    $window = Find-Window 'TWizardForm'
    $pages = [Collections.Generic.List[object]]::new(); $next = $null
    foreach ($step in 0..9) {
        Start-Sleep -Milliseconds 700
        $controls = @(Get-Controls $window)
        $image = Save-Window $window "$Label-$Language-$step"
        $buttons = @($controls | Where-Object { $_.Class -eq 'TNewButton' -and $_.Text })
        $pages.Add([pscustomobject]@{
            Texts = @($controls | Where-Object { $_.Text -and $_.Class -ne 'TNewButton' } | ForEach-Object Text)
            Classes = @($controls | ForEach-Object Class | Sort-Object -Unique)
            Buttons = @($buttons | ForEach-Object Text); Image = $image; Title = [Wizard]::TextOf($window)
        })
        $accept = @($controls | Where-Object { $_.Class -eq 'TNewRadioButton' })
        # The licence page: accept, which enables Next.
        if ($accept.Count -eq 2) { [Wizard]::Click($accept[0].Handle); Start-Sleep -Milliseconds 400; $controls = @(Get-Controls $window) }
        # Newer versions of Inno Setup write "Next" without a ">". On the first page it is the left one of the
        # two buttons; on the last page the button installs and has another name.
        if (-not $next) { $next = @($controls | Where-Object { $_.Class -eq 'TNewButton' -and $_.Enabled -and $_.Text } | Sort-Object { [Guest]::RectOf([IntPtr][long]$_.Handle).Left })[0].Text }
        $forward = @($controls | Where-Object { $_.Class -eq 'TNewButton' -and $_.Enabled -and $_.Text -eq $next })
        if (-not $forward.Count) { break }
        [Wizard]::Click($forward[0].Handle)
    }
    Stop-Setup
    return , $pages.ToArray()
}
# The original's words with this app's name, which is what this Setup must say.
function Get-OwnName { param([string]$Text) $Text.Replace('Lively Wallpaper', 'Rustly Wallpaper') }
# A page's texts without the version numbers.
function Get-Text { param($Page) (($Page.Texts -join ' | ') -replace '\d+(\.\d+)+(-[A-Za-z0-9.]+)?', '#' -replace '\s+', ' ').Trim() }
function Compare-Pages {
    param([string]$Language)
    $ours = Get-Pages 'lively_installer.exe' $Language 'candidate'
    $theirs = Get-Pages 'upstream.exe' $Language 'original'
    $a = @($ours | ForEach-Object { Get-Text $_ }); $b = @($theirs | ForEach-Object { Get-OwnName (Get-Text $_) })
    "== $Language, candidate ==", $a, "== $Language, original ==", $b | Out-File -Append -Encoding UTF8 (Join-Path $OutputDirectory 'pages.txt')
    return [pscustomobject]@{ Ours = $ours; Theirs = $theirs; OurText = $a; TheirText = $b }
}
# How different two pictures of the same size are: the average difference of a channel.
function Get-Difference {
    param($A, $B, [int]$Left, [int]$Top, [int]$Width, [int]$Height)
    $sum = 0; $n = 0
    for ($x = $Left; $x -lt $Left + $Width; $x += 3) { for ($y = $Top; $y -lt $Top + $Height; $y += 3) {
        $p = $A.GetPixel($x, $y); $q = $B.GetPixel($x, $y); $sum += [Math]::Abs($p.R - $q.R) + [Math]::Abs($p.G - $q.G) + [Math]::Abs($p.B - $q.B); $n += 3
    } }
    return [Math]::Round($sum / $n, 2)
}

try {
    Invoke-Check 'INST-06' {
        $mode = Get-ModeDialog 'lively_installer.exe'; $theirMode = Get-OwnName (Get-ModeDialog 'upstream.exe')
        if ($mode -ne $theirMode) { throw "The install mode dialog says '$mode', the original's '$theirMode'" }
        $c = Compare-Pages 'english'
        $first = $c.OurText[0]
        if ($first -notmatch 'Welcome') { throw "The first page is: $first" }
        $licence = @($c.Ours | Where-Object { @($_.Classes | Where-Object { $_ -match 'RichEdit' }).Count })
        if (-not $licence.Count) { throw "No licence page among: $($c.OurText -join ' // ')" }
        if (@($c.OurText | Where-Object { $_ -match 'Start Menu Folder' }).Count) { throw 'There is a program-group page' }
        if ($c.Ours.Count -ne $c.Theirs.Count) { throw "$($c.Ours.Count) pages, the original has $($c.Theirs.Count): $($c.OurText -join ' // ')" }
        # The large picture at the left of the Welcome page and the small one at the top right of the others.
        $a = $c.Ours[0].Image; $b = $c.Theirs[0].Image
        if ($a.Width -ne $b.Width -or $a.Height -ne $b.Height) { throw "The wizard is $($a.Width)x$($a.Height), the original's $($b.Width)x$($b.Height)" }
        $large = Get-Difference $a $b 20 60 120 200
        if ($large -gt 3) { throw "The large picture differs from the original's by $large of 255" }
        # The small one is the logo: the original's has blue and green, this app's only the colours of rust.
        $warm = 0; $cold = 0; $logo = $c.Ours[2].Image
        for ($x = $a.Width - 60; $x -lt $a.Width - 20; $x += 3) { for ($y = 36; $y -lt 76; $y += 3) {
            $p = $logo.GetPixel($x, $y); if ($p.R -gt $p.B + 60) { $warm++ } elseif ($p.B -gt $p.R + 30 -or $p.G -gt $p.R + 30) { $cold++ }
        } }
        if ($warm -lt 120 -or $cold) { throw "The small picture is not the rust-coloured logo: $warm warm and $cold cold points of 196" }
        "English: first the original's question for whom to install, then $($c.Ours.Count) pages as in the original, Welcome first, a licence page, no program-group page; the large picture matches the original's (difference $large of 255) and the small one is the rust-coloured logo ($warm of 196 points)"
    }
    Invoke-Check 'INST-07' {
        $lists = foreach ($setup in 'lively_installer.exe', 'upstream.exe') {
            Stop-Setup
            $null = Start-Process -FilePath (Join-Path $InputDirectory $setup) -ArgumentList '/CURRENTUSER' -PassThru
            $dialog = Find-Window 'TSelectLanguageForm'
            $combo = @(Get-Controls $dialog | Where-Object Class -EQ 'TNewComboBox')[0]
            $null = Save-Window $dialog "languages-$setup"
            , @([Wizard]::Items($combo.Handle))
        }
        # Inno Setup's own list writes the Hebrew name with vowel points since a newer version.
        $names = @($lists | ForEach-Object { ($_ -join '|') -replace '[\u0591-\u05C7]', '' })
        if ($names[0] -ne $names[1]) { throw "Offered: $($lists[0] -join ', '). The original: $($lists[1] -join ', ')" }
        # Pick two in the dialog, as a user does.
        $picked = foreach ($index in @([Array]::IndexOf($lists[0], 'Deutsch'), ($lists[0].Count - 4))) {
            Stop-Setup
            $null = Start-Process -FilePath (Join-Path $InputDirectory 'lively_installer.exe') -ArgumentList '/CURRENTUSER' -PassThru
            $dialog = Find-Window 'TSelectLanguageForm'
            $controls = @(Get-Controls $dialog)
            [Wizard]::Choose(@($controls | Where-Object Class -EQ 'TNewComboBox')[0].Handle, $index)
            [Wizard]::Click(@($controls | Where-Object Class -EQ 'TNewButton')[0].Handle)
            $wizard = Find-Window 'TWizardForm'
            Start-Sleep -Seconds 1
            $null = Save-Window $wizard "picked-$index"
            "$($lists[0][$index]): $([Wizard]::TextOf($wizard))"
        }
        Stop-Setup
        # Every page of two languages has the original's words; only English has the licence.
        foreach ($language in 'german', 'korean') {
            $c = Compare-Pages $language
            if ($c.Ours.Count -ne $c.Theirs.Count) { throw "$language`: $($c.Ours.Count) pages, the original has $($c.Theirs.Count)" }
            if ($c.OurText[0] -ne $c.TheirText[0]) { throw "$language`: '$($c.OurText[0])', the original '$($c.TheirText[0])'" }
            if (@($c.Ours | Where-Object { @($_.Classes | Where-Object { $_ -match 'RichEdit' }).Count }).Count) { throw "$language shows the licence page, only English should" }
        }
        "The dialog offers the original's $($lists[0].Count) languages in the same order. Picked: $($picked -join '; '). German and Korean show the original's texts and no licence page"
    }
    Invoke-Check 'ICONS' {
        Install-Candidate $InputDirectory
        $app = Split-Path $script:Core
        # On white, so that see-through parts count alike.
        function Get-Look {
            param([Drawing.Icon]$Icon)
            $b = [Drawing.Bitmap]::new(32, 32); $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::White)
            $g.DrawIcon($Icon, [Drawing.Rectangle]::new(0, 0, 32, 32)); $g.Dispose(); return $b
        }
        function Get-FileLook { param([string]$Path) $h = [Wizard]::IconOf($Path); if ($h -eq [IntPtr]::Zero) { throw "Windows has no icon for $Path" }; return Get-Look ([Drawing.Icon]::FromHandle($h)) }
        $file = [Wizard]::IconIn((Join-Path $InputDirectory 'appicon.ico'))
        if ($file -eq [IntPtr]::Zero) { throw 'Windows cannot read appicon.ico' }
        $want = Get-Look ([Drawing.Icon]::FromHandle($file))
        # A program without an icon shows what Windows puts in its place.
        $bare = Join-Path $env:TEMP 'bare.exe'; Add-Type -OutputAssembly $bare -OutputType ConsoleApplication -TypeDefinition 'static class Bare { static void Main() { } }'
        $none = Get-Difference (Get-FileLook $bare) $want 0 0 32 32
        if ($none -lt 15) { throw "Windows' stand-in icon cannot be told from Lively's ($none)" }
        $link = @(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'Rustly*.lnk')[0]
        if (-not $link) { throw 'Setup made no Start menu shortcut' }
        $wrong = [Collections.Generic.List[string]]::new()
        $text = foreach ($path in @('Lively.exe', 'Lively.UI.exe', 'Lively.Player.Media.exe', 'Lively.Player.Web.exe' | ForEach-Object { Join-Path $app $_ }) + $link.FullName) {
            $look = Get-FileLook $path; $leaf = Split-Path -Leaf $path; $look.Save((Join-Path $OutputDirectory "icon-$leaf.png"))
            # The arrow of a shortcut covers the lower left.
            $off = Get-Difference $look $want 0 0 32 $(if ($leaf -like '*.lnk') { 18 } else { 32 })
            if ($off -gt 6) { $wrong.Add($leaf) }
            "$leaf $off"
        }
        if ($wrong.Count) { throw "Not Lively's icon: $($wrong -join ', '). Difference of 255: $($text -join ', '), a program without an icon $none" }
        "Lively's icon in Explorer (difference of 255): $($text -join ', '); a program without an icon $none"
    }
    Invoke-Check 'INST-16' {
        $script = Get-Content -LiteralPath (Join-Path $InputDirectory 'Script_x64.iss') -Encoding UTF8
        $text = [Collections.Generic.List[string]]::new()
        $sample = Join-Path $script:Data 'Library\wallpapers\mine\note.txt'
        function Install-In {
            param([string]$Language)
            Stop-Setup; Stop-EdgeUpdate; Install-WebViewOffline $InputDirectory
            $setup = Start-Process -FilePath (Join-Path $InputDirectory 'lively_installer.exe') -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH /LANG=$Language" -PassThru -Wait
            if ($setup.ExitCode -ne 0) { throw "Setup in $Language exited with $($setup.ExitCode)" }
            $null = New-Item -ItemType Directory -Path (Split-Path $sample) -Force
            Set-Content -LiteralPath $sample -Value 'keep me'
            $entry = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' | Where-Object { $_.GetValue('Inno Setup: App Path') -and $_.PSChildName -match 'E3E43E1B' } | Select-Object -First 1
            return $entry.GetValue('UninstallString').Trim('"')
        }
        function Wait-Gone { param([string]$Program) $null = Wait-Cond 'the uninstaller to end' { -not (Test-Path -LiteralPath $Program) -and -not (Get-Process | Where-Object ProcessName -Match '^(_unins|unins\d{3}|_iu14D2N)') } -Seconds 60 }
        foreach ($language in 'english', 'russian', 'spanish', 'chinese', 'korean') {
            $program = Install-In $language
            $null = Start-Process -FilePath $program -PassThru
            $box = Find-Window '#32770'
            $null = Save-Window $box "uninstall-$language-1"
            # "Are you sure" is answered with Yes.
            [Wizard]::Click(@(Get-Controls $box | Where-Object Class -EQ 'Button')[0].Handle)
            $line = @($script | Where-Object { $_ -like "$language.DeleteEverythigMsgBox=*" })[0]
            $want = "$($line.Substring($line.IndexOf('=') + 1)) $script:Data ?"
            $question = Wait-Cond "the question in $language" {
                foreach ($w in [Guest]::TopLevel(0, '#32770')) { if ([Guest]::IsWindowVisible($w) -and @(Get-Controls $w | Where-Object { $_.Text -like "*$script:Data*" }).Count) { return $w } }
            } -Seconds 90
            $null = Save-Window $question "uninstall-$language-2"
            $asked = @(Get-Controls $question | Where-Object { $_.Text -like "*$script:Data*" })[0].Text
            if ($asked -ne $want) { throw "$language asks '$asked', expected '$want'" }
            # 7 is No.
            if ([Wizard]::DefaultButton($question) -ne 7) { throw "$language`: the default button is $([Wizard]::DefaultButton($question)), not No" }
            # A click on its title puts the question in front, so that Enter goes there.
            $r = [Guest]::RectOf($question); [Guest]::ClickAt([int](($r.Left + $r.Right) / 2), $r.Top + 14); Start-Sleep -Milliseconds 300
            if ([Guest]::GetForegroundWindow() -ne $question) { throw "$language`: the question is not in front" }
            [Guest]::Press(0x0D, $false, $false); [Guest]::Press(0x0D, $false, $true)
            # Then "was removed": any button.
            $done = Wait-Cond 'the last message' { @([Guest]::TopLevel(0, '#32770') | Where-Object { $_ -ne $question -and [Guest]::IsWindowVisible($_) })[0] } -Seconds 60
            [Wizard]::Click(@(Get-Controls $done | Where-Object Class -EQ 'Button')[0].Handle)
            Wait-Gone $program
            if (-not (Test-Path -LiteralPath $sample)) { throw "$language`: the data is gone after Enter" }
            $text.Add($language)
        }
        $program = Install-In 'english'
        $null = Start-Process -FilePath $program -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru
        Wait-Gone $program
        if (-not (Test-Path -LiteralPath $sample)) { throw 'The silent uninstall deleted the data' }
        # And Yes deletes.
        $program = Install-In 'english'
        $null = Start-Process -FilePath $program -PassThru
        [Wizard]::Click(@(Get-Controls (Find-Window '#32770') | Where-Object Class -EQ 'Button')[0].Handle)
        $question = Wait-Cond 'the question' { foreach ($w in [Guest]::TopLevel(0, '#32770')) { if ([Guest]::IsWindowVisible($w) -and @(Get-Controls $w | Where-Object { $_.Text -like "*$script:Data*" }).Count) { return $w } } } -Seconds 90
        [Wizard]::Click(@(Get-Controls $question | Where-Object Class -EQ 'Button')[0].Handle)
        $null = Wait-Cond 'the data to be deleted' { -not (Test-Path -LiteralPath $script:Data) } -Seconds 30
        "The question had the original's words in $($text -join ', '), with No as default; Enter kept the data each time, so did a silent uninstall, and Yes deleted it"
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Setup
    Write-GuestResults
}
