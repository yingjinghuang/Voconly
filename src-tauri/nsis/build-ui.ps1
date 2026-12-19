# NSIS runs its Unicode plug-ins as x86 even when the application is x64.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\target\setup-ui'))
$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$root = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$root) { throw 'Visual Studio C++ x86 build tools are required for the Windows setup UI.' }
$dev = Join-Path $root 'Common7\Tools\VsDevCmd.bat'
$dir = (New-Item -ItemType Directory -Force $OutDir).FullName
Push-Location $dir
try {
    $source = Join-Path $PSScriptRoot 'VoconlyUI.cpp'
    $build = 'call "{0}" -arch=x86 -host_arch=x64 -no_logo && cl /nologo /std:c++17 /EHsc /utf-8 /O2 /MT /W4 /LD "{1}" /link /out:VoconlyUI.dll /DYNAMICBASE /NXCOMPAT' -f $dev, $source
    & cmd.exe /d /c $build
    if ($LASTEXITCODE -ne 0) { throw 'Failed to build the installer UI.' }
} finally { Pop-Location }
$env:VOCONLY_NSIS_UI = $dir
if ($env:GITHUB_ENV) { "VOCONLY_NSIS_UI=$dir" >> $env:GITHUB_ENV }
