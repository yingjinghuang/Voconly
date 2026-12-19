# Exercise the packaged wizard on an isolated, disposable Windows runner.
# Inspect the three entry points before testing a real install in a clean profile.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This UI test requires an isolated GitHub-hosted runner.'
}
$exe = Get-Item "src-tauri/target/release/bundle/nsis/Voconly_${Version}_x64-setup.exe"
$output = New-Item -ItemType Directory -Force -Path 'setup-preview'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text;
public static class SetupWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    delegate bool Callback(IntPtr window, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Callback cb, IntPtr param);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr count, StringBuilder text, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr parent, int id);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr hwnd, int index);
    public static void CheckNavigation(IntPtr hwnd) {
        foreach (int id in new [] { 1, 2, 3 }) {
            IntPtr button = GetDlgItem(hwnd,id);
            if (button == IntPtr.Zero || IsWindowVisible(button) || (GetWindowLongW(button,-16) & 0x10000) != 0)
                throw new InvalidOperationException("Expected hidden, non-tabbable NSIS navigation button " + id);
        }
    }
    public static bool Click(IntPtr hwnd,int id) {
        bool hit=false;
        EnumChildWindows(hwnd,(c,d)=>{if(IsWindowVisible(c)&&GetDlgCtrlID(c)==id) {hit=PostMessage(c,245,IntPtr.Zero,IntPtr.Zero);return false;}return true;},IntPtr.Zero);
        return hit;
    }
    public static string Labels(IntPtr hwnd) {
        var labels = new List<string>();
        EnumChildWindows(hwnd, (c, data) => {
            if (IsWindowVisible(c)) {
                var s = new StringBuilder(1024);
                IntPtr ignored;
                SendMessageTimeout(c, 13, (IntPtr)s.Capacity, s, 2, 500, out ignored);
                if (s.Length > 0) labels.Add(s.ToString());
            }
            return true;
        }, IntPtr.Zero);
        return String.Join("\n",labels);
    }
}
'@
function Save-VoconlyPage($window, $Page) {
    [SetupWindow]::CheckNavigation($window)
    $rect = [SetupWindow+Rect]::new()
    if ([SetupWindow]::GetWindowRect($window,[ref]$rect)) {
        $bitmap = [System.Drawing.Bitmap]::new(($rect.Right-$rect.Left),($rect.Bottom-$rect.Top))
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        $dc = $graphics.GetHdc()
        try { $rendered = [SetupWindow]::PrintWindow($window,$dc,2) }
        finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
        if ($rendered) { $bitmap.Save((Join-Path $output.FullName "$Page.png"),[System.Drawing.Imaging.ImageFormat]::Png) }
        $bitmap.Dispose()
    }
    if (!(Test-Path (Join-Path $output.FullName "$Page.png"))) { throw "No screenshot for $Page" }
}
function Test-VoconlyPage([string]$Page,[string]$Expected) {
    $proc = Start-Process -FilePath $exe.FullName -PassThru
    try {
        $limit = [DateTime]::UtcNow.AddSeconds(22)
        do {
            Start-Sleep -Milliseconds 350
            $proc.Refresh()
            if ($proc.HasExited) { throw 'Setup exited before presenting its first page.' }
            $window = $proc.MainWindowHandle
            if ($window -eq [IntPtr]::Zero) { continue }
            $labels = [SetupWindow]::Labels($window)
            if ($labels.Contains($Version) -and $labels -match $Expected -and $labels -match 'Minimize|最小化') {
                Write-Host "Verified $Page page for version $Version"
                Save-VoconlyPage $window $Page
                return
            }
        } while ([DateTime]::UtcNow -lt $limit)
        throw "Expected $Page UI was not detected. Visible labels $labels"
    } finally {
        if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
        $proc.Dispose()
    }
}
$key = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Voconly'
$hive = [Microsoft.Win32.Registry]::CurrentUser
$existing = $hive.OpenSubKey($key)
if ($null -ne $existing) {
    $existing.Dispose()
    throw 'Refusing to overwrite an existing installation.'
}
Test-VoconlyPage 'install' 'Change folder|更改安装位置'
# Fresh runners may not have an HKCU Uninstall parent. CreateSubKey builds
# the whole missing path. Only our temporary leaf is removed on exit.
$fixture = $hive.CreateSubKey($key)
try {
    $fixture.SetValue('DisplayName','Voconly')
    $fixture.SetValue('DisplayVersion','0.8.1')
    $fixture.SetValue('UninstallString','fixture-only')
    $fixture.Flush()
    Test-VoconlyPage 'upgrade' '0\.8\.1'
    $fixture.SetValue('DisplayVersion',$Version)
    $fixture.Flush()
    Test-VoconlyPage 'repair' 'Repair Voconly|修复 Voconly'
} finally {
    $fixture.Dispose()
    $hive.DeleteSubKey($key,$false)
}

# The previous fixture is gone. Check the real folder, completion button and
# installed version. Never start the installed voice app or interact with a
# pre-existing user's installation. The entire hosted VM is disposable.
$folder = Join-Path $env:LOCALAPPDATA 'Voconly'
if ((Test-Path $folder) -or $hive.OpenSubKey($key)) { throw 'Expected a clean runner profile.' }
function Wait-VoconlyLabels($proc, $expected) {
    $deadline = [DateTime]::UtcNow.AddSeconds(35)
    do {
        Start-Sleep -Milliseconds 200
        $proc.Refresh()
        if ($proc.HasExited) { throw "Premature setup exit $($proc.ExitCode)" }
        $window=$proc.MainWindowHandle
        if ($window -eq [IntPtr]::Zero) {continue}
        $labels=[SetupWindow]::Labels($window)
        if ($labels -match $expected -and $labels -match 'Minimize|最小化') {
            [SetupWindow]::CheckNavigation($window)
            return $labels
        }
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timeout waiting for $expected. Visible labels $labels"
}
function Invoke-VoconlyControl($proc, $id) {
    if (![SetupWindow]::Click($proc.MainWindowHandle,$id)) {throw "Missing installer control $id"}
}

$proc = Start-Process -FilePath $exe.FullName -PassThru
try {
    $labels = Wait-VoconlyLabels $proc 'Change folder|更改安装位置'
    if (!$labels.Contains($folder)) { throw "Unexpected target folder $labels" }
    Invoke-VoconlyControl $proc 8101
    $null = Wait-VoconlyLabels $proc 'Open Voconly|打开 Voconly'
    Start-Sleep -Milliseconds 350
    Save-VoconlyPage $proc.MainWindowHandle 'finish'
    Invoke-VoconlyControl $proc 8106
    if (!$proc.WaitForExit(8000) -or $proc.ExitCode -ne 0) {throw "Unexpected installer exit $($proc.ExitCode)"}
} finally {
    if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
    $proc.Dispose()
}
$installed = $hive.OpenSubKey($key)
if (!$installed -or $installed.GetValue('DisplayVersion') -ne $Version) {throw "Incorrect installed version"}
$binary = $installed.GetValue('MainBinaryName')
$installed.Dispose()
if (!(Test-Path (Join-Path $folder $binary))) {throw 'App missing'}
Write-Host "Verified Windows installation and finish page for $Version"

# Walk the in-place update and repair paths with a sentinel in the same data
# folder that is kept by default on removal. No real app data is present.
$sentinel = Join-Path $folder 'User Data\setup-retention-fixture.txt'
'keep-this' | Set-Content -LiteralPath $sentinel
function Assert-VoconlyRetained {
    if ((Get-Content -LiteralPath $sentinel -ErrorAction Stop) -ne 'keep-this') {
        throw 'User data did not survive the operation'
    }
}
foreach ($mode in @('update','repair')) {
    if ($mode -eq 'update') {
        $current=$hive.OpenSubKey($key,$true)
        $current.SetValue('DisplayVersion','0.8.1')
        $current.Dispose()
        $expected='Update Voconly|更新 Voconly'
    } else { $expected='Repair Voconly|修复 Voconly' }
    $proc = Start-Process -FilePath $exe.FullName -PassThru
    try {
        $labels = Wait-VoconlyLabels $proc $expected
        if (!$labels.Contains($folder)) { throw "Unexpected location during $mode" }
        Invoke-VoconlyControl $proc 8101
        $null = Wait-VoconlyLabels $proc 'Open Voconly|打开 Voconly'
        Invoke-VoconlyControl $proc 8106
        if (!$proc.WaitForExit(8000) -or $proc.ExitCode -ne 0) { throw "Error during $mode" }
    } finally {
        if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
        $proc.Dispose()
    }
    $current=$hive.OpenSubKey($key)
    if (!$current -or $current.GetValue('DisplayVersion') -ne $Version) {throw "Version not restored after $mode"}
    $current.Dispose()
    Assert-VoconlyRetained
    Write-Host "Verified data retention on $mode"
}
# Running a copy with the NSIS _?= parameter keeps the window on the
# process we started, so the test cannot click any other application's UI.
$copy = Join-Path $env:RUNNER_TEMP 'voconly-remove-fixture.exe'
Copy-Item -LiteralPath (Join-Path $folder 'uninstall.exe') -Destination $copy
$proc=Start-Process -FilePath $copy -ArgumentList "_?=$folder" -PassThru
try {
    $null=Wait-VoconlyLabels $proc 'Remove Voconly|卸载 Voconly'
    Invoke-VoconlyControl $proc 8101
    $null=Wait-VoconlyLabels $proc 'Voconly removed|已卸载 Voconly'
    Invoke-VoconlyControl $proc 8101
    if (!$proc.WaitForExit(8000) -or $proc.ExitCode -ne 0) {throw 'Uninstaller did not exit cleanly'}
} finally {
    if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
    $proc.Dispose()
}
if (Test-Path -LiteralPath (Join-Path $folder $binary)) {throw 'App was not removed'}
Assert-VoconlyRetained
Write-Host 'Verified uninstall and default data retention'
