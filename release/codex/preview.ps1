# Exercise the packaged wizard on an isolated, disposable Windows runner.
# No install/uninstall buttons are pressed. Capture only the app's own window.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This UI test requires an isolated GitHub-hosted runner.'
}
$exe = Get-Item 'src-tauri/nsis/Preview.exe'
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

function Shot($proc, $name) {
    $proc.Refresh()
    if ($proc.HasExited) { throw "Early exit code $($proc.ExitCode)" }
    $window = $proc.MainWindowHandle
    $rect = [SetupWindow+Rect]::new()
    if (![SetupWindow]::GetWindowRect($window,[ref]$rect)) { throw "No window" }
    $bitmap = [System.Drawing.Bitmap]::new(($rect.Right-$rect.Left),($rect.Bottom-$rect.Top))
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { $rendered = [SetupWindow]::PrintWindow($window,$dc,2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    if ($rendered) { $bitmap.Save((Join-Path $output.FullName "$name.png"),[System.Drawing.Imaging.ImageFormat]::Png) }
    $bitmap.Dispose()
    $labels = [SetupWindow]::Labels($window)
    Write-Host "$name labels $labels"
    $labels | Out-File (Join-Path $output.FullName "$name.txt")
}
foreach ($s in "install-1033","upgrade-2052","repair-1033","remove-2052","install-2052","upgrade-1033","finish-2052"){
    $mode,$lang=$s.Split("-")
    $proc=Start-Process -FilePath $exe.FullName -ArgumentList "/mode=$mode /lang=$lang" -PassThru
    try {
        $limit=[DateTime]::UtcNow.AddSeconds(12)
        do {
            Start-Sleep -Milliseconds 250
            $proc.Refresh()
            if ($proc.HasExited) {throw "Early exit code $($proc.ExitCode)"}
        } while($proc.MainWindowHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $limit)
        Start-Sleep -Milliseconds 400
        Shot $proc $s
        if ($s -eq 'install-1033') {
            if (![SetupWindow]::Click($proc.MainWindowHandle,8101)) {throw "No primary button"}
            Start-Sleep -Milliseconds 450
            Shot $proc 'progress'
            Start-Sleep -Milliseconds 2050
            Shot $proc 'final'
            if (![SetupWindow]::Click($proc.MainWindowHandle,8106)) {throw "No close button"}
            if (!$proc.WaitForExit(3500)) {throw "No exit"}
            Write-Host "Exit code $($proc.ExitCode)"
        }
    } finally { if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
}
