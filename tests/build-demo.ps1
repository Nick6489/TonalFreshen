# SPDX-License-Identifier: MIT
# Builds two versions of the demo product that differ in every file.
# Usage: build-demo.ps1 <output folder>. Installs nothing.
param([string]$output)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$release = "$root\target\release"
$pack = "$release\freshen-pack.exe"

& $pack "$root\crates\demo\product.toml" $output
if ($LASTEXITCODE) { throw 'Version 1.0.0 could not be built' }

$demo = New-Item -ItemType Directory -Force "$output\demo-1.1.0"
Copy-Item "$root\crates\demo\product.toml", "$root\crates\demo\presets", "$root\crates\demo\scripts" $demo -Recurse -Force
Rename-Item "$demo\presets\Two.vstpreset" 'Three.vstpreset'
Add-Content "$demo\scripts\Freshen Demo Editor.jss" '; newer'
foreach ($file in 'freshen_demo.dll', 'freshen-demo-editor.exe') {
    Copy-Item "$release\$file" $demo
    # more bytes at the end do no harm
    Add-Content "$demo\$file" 'newer'
}
(Get-Content "$demo\product.toml" -Raw).Replace('../../target/release/', '') | Set-Content "$demo\product.toml"
& $pack "$demo\product.toml" $output --version 1.1.0
if ($LASTEXITCODE) { throw 'Version 1.1.0 could not be built' }
Copy-Item "$release\freshen-user.exe", "$release\examples\fake_scompile.exe" $output
