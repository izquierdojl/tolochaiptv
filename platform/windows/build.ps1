# Builds the Windows installer (MSI) with libmpv inside. Run from the repository root in a
# Visual Studio developer PowerShell, with the .NET SDK installed.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

# Official libmpv build of the mpv project.
$mpvVersion = 'v0.42.0'
$mpvZip = "libmpv-$mpvVersion-x86_64-w64-mingw32-gpl.zip"
$mpvSha = 'b99e0d183024ae479d1b36a93fa262c0297dfb025b99715b98da377ffb6c2913'
$wixVersion = '5.0.2'

$root = (Get-Location).Path
$out = Join-Path $root 'target\windows'
$mpv = Join-Path $out 'libmpv'
$dist = Join-Path $out 'dist'
New-Item -ItemType Directory -Force $out, $mpv, $dist | Out-Null

$zip = Join-Path $out $mpvZip
if (-not (Test-Path $zip)) {
    Invoke-WebRequest "https://github.com/mpv-player/mpv/releases/download/$mpvVersion/$mpvZip" -OutFile $zip
}
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $mpvSha) { throw "unexpected checksum of $mpvZip" }
Expand-Archive $zip -DestinationPath $mpv -Force

# The archive has a MinGW import library: make the one the Microsoft linker expects.
$exports = dumpbin /exports "$mpv\libmpv-2.dll" |
    Select-String '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(mpv_\w+)' |
    ForEach-Object { $_.Matches[0].Groups[1].Value }
if (-not $exports) { throw 'libmpv-2.dll exports no mpv functions' }
Set-Content "$mpv\mpv.def" (@('LIBRARY libmpv-2.dll', 'EXPORTS') + $exports)
lib /nologo /def:"$mpv\mpv.def" /machine:x64 /out:"$mpv\mpv.lib"

$env:LIB = "$mpv;$env:LIB"
# The C runtime inside the executable: nothing else to install.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked -p tolocha-app

$version = (Select-String '^version = "(.+)"' Cargo.toml).Matches[0].Groups[1].Value
Copy-Item target\release\tolochaiptv.exe, "$mpv\libmpv-2.dll" $dist -Force
Copy-Item LICENSE "$dist\LICENSE.txt" -Force
Copy-Item "$mpv\LICENSE.GPL" "$dist\LICENSE-libmpv.txt" -Force
$text = (Get-Content LICENSE -Raw) -replace '([\\{}])', '\$1' -replace "`r?`n", "\par`r`n"
Set-Content "$dist\license.rtf" ('{\rtf1\ansi{\fonttbl{\f0 Consolas;}}\f0\fs16 ' + $text + '}')

dotnet tool install --global wix --version $wixVersion
$env:PATH = "$env:USERPROFILE\.dotnet\tools;$env:PATH"
wix extension add -g "WixToolset.UI.wixext/$wixVersion"
$msi = Join-Path $out "TolochaIPTV-$version-x86_64.msi"
wix build platform\windows\tolochaiptv.wxs -arch x64 -ext WixToolset.UI.wixext `
    -d "Version=$version" -d "Dist=$dist" -d "Root=$root" -o $msi
Write-Output $msi
