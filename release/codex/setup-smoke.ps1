# Exercise the packaged wizard on an isolated, disposable Windows runner.
# No install/uninstall buttons are pressed. Capture only the app's own window.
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
            if ($labels.Contains($Version) -and $labels -match $Expected) {
                Write-Host "Verified $Page page for version $Version"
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
    $fixture.SetValue('DisplayVersion','0.6.11')
    $fixture.SetValue('UninstallString','fixture-only')
    $fixture.Flush()
    Test-VoconlyPage 'upgrade' '0\.6\.11'
    $fixture.SetValue('DisplayVersion',$Version)
    $fixture.Flush()
    Test-VoconlyPage 'repair' 'Repair Voconly|修复 Voconly'
} finally {
    $fixture.Dispose()
    $hive.DeleteSubKey($key,$false)
}
