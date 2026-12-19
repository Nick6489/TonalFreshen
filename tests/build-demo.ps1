# SPDX-License-Identifier: MIT
# Builds two versions of the demo product that differ in every file.
# Usage: build-demo.ps1 <output folder>. Installs nothing.
param([string]$output)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$release = "$root\target\release"
$demo = "$root\crates\demo"
$name = 'Freshen Demo'

foreach ($version in '1.0.0', '1.1.0') {
    $env:FRESHEN_DEMO_VERSION = $version
    cargo build --release --locked --quiet --manifest-path "$root\Cargo.toml" -p freshen-demo
    if ($LASTEXITCODE) { throw "The demo $version could not be built" }
    $dist = "$output\dist-$version"
    $bundle = "$dist\VST3\$name.vst3\Contents\x86_64-win"
    New-Item -ItemType Directory -Force $bundle, "$dist\CLAP", "$dist\JAWS", "$dist\presets" | Out-Null
    Copy-Item "$release\freshen_demo.dll" "$bundle\$name.vst3"
    Copy-Item "$release\freshen_demo.dll" "$dist\CLAP\$name.clap"
    Copy-Item "$release\freshen-demo-editor.exe" "$dist\$name Editor.exe"
    Copy-Item "$demo\scripts\$name Editor.jss" "$dist\JAWS"
    Copy-Item "$demo\presets\*" "$dist\presets"
    Copy-Item "$demo\product.toml" $dist
    Copy-Item "$root\LICENSE" "$dist\LICENSE.txt"
    if ($version -ne '1.0.0') {
        Move-Item "$dist\presets\Two.vstpreset" "$dist\presets\Three.vstpreset" -Force
        Add-Content "$dist\JAWS\$name Editor.jss" '; newer'
    }
    & "$release\freshen-pack.exe" $dist $output
    if ($LASTEXITCODE) { throw "The package $version could not be built" }
}

# an editor of another version must be refused
Copy-Item "$output\dist-1.0.0\$name Editor.exe" "$output\dist-1.1.0\$name Editor.exe"
$said = & "$release\freshen-pack.exe" "$output\dist-1.1.0" "$output\mixed" 2>&1 | Out-String
if ($LASTEXITCODE -eq 0 -or $said -notmatch 'same one') { throw "Mixed versions were packaged: $said" }
Write-Host 'Mixed versions are refused'

Copy-Item "$release\freshen-user.exe", "$release\examples\fake_scompile.exe" $output
exit 0
