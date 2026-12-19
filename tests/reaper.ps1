# SPDX-License-Identifier: MIT
# Installs Tonal Alloy, loads it in REAPER, and finds out which preset folders REAPER reads.
# Usage: reaper.ps1 <folder with the package> <installer of REAPER>
param([string]$packages, [string]$reaper_installer)
. "$PSScriptRoot\common.ps1"
$msi = (Resolve-Path "$packages\Tonal-Alloy-*.msi").Path
$name = 'Tonal Alloy'
$below = 'VST3 Presets\Nick Giannak III and contributors\Tonal Alloy'
$user = "$([Environment]::GetFolderPath('MyDocuments'))\$below"

Section 'Tonal Alloy'
Check 'installs' ((Invoke-Msi 'alloy' '/i', "`"$msi`"") -eq 0)
$vst3 = "$env:CommonProgramFiles\VST3\$name.vst3\Contents\x86_64-win\$name.vst3"
foreach ($file in $vst3, "$env:CommonProgramFiles\CLAP\$name.clap", "$env:ProgramFiles\$name\$name Editor.exe") {
    Check (Split-Path $file -Leaf) (Test-Path $file)
    $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($file))
    Check '  needs no Visual C++ runtime' ($text -notmatch '(?i)(vcruntime|msvcp)140')
    Write-Host "    version: '$((Get-Item $file).VersionInfo.ProductVersion)'"
}
$presets = @(Get-ChildItem $user -Filter *.vstpreset)
Check "presets: $($presets.Count)" ($presets.Count -eq 10)
$source = New-Item -ItemType Directory -Force "$env:TEMP\presets"
$presets | Move-Item -Destination $source

Start-Process $reaper_installer -ArgumentList '/S' -Wait
$reaper = "$env:ProgramFiles\REAPER (x64)\reaper.exe"

function Get-Presets([string]$step) {
    $env:FRESHEN_RESULT = "$logs\reaper-$step.txt"
    $config = New-Item -ItemType Directory -Force "$env:TEMP\reaper-$step"
    Set-Content "$config\reaper.ini" "[REAPER]`nverchk=0`nsplash=0"
    $p = Start-Process $reaper -ArgumentList '-newinst', '-nosplash', '-cfgfile', "$config\reaper.ini", "`"$PSScriptRoot\reaper.lua`"" -PassThru
    $end = (Get-Date).AddSeconds(120)
    while (-not ((Test-Path $env:FRESHEN_RESULT) -and (Get-Content $env:FRESHEN_RESULT -Raw) -match 'done') -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 300 }
    if (-not $p.HasExited) { Stop-Own $p }
    $text = if (Test-Path $env:FRESHEN_RESULT) { Get-Content $env:FRESHEN_RESULT -Raw } else { 'no result' }
    Write-Host $text
    $text
}

Section 'REAPER without preset files'
$none = Get-Presets 'none'
Check 'VST3 loads' ($none -match 'VST3 loaded=true')
Check 'CLAP loads' ($none -match 'CLAP loaded=true')
foreach ($place in @('user', $user), @('program-data', "$env:ProgramData\$below"), @('public-documents', "$env:PUBLIC\Documents\$below"), @('program-files', "$env:ProgramFiles\$below"), @('common-files', "$env:CommonProgramFiles\$below")) {
    Section "REAPER with presets in $($place[1])"
    New-Item -ItemType Directory -Force $place[1] | Out-Null
    Copy-Item "$source\*" $place[1]
    $text = Get-Presets $place[0]
    $count = { param($t) [int]([regex]::Match($t, 'VST3 loaded=\w+ presets=(-?\d+)').Groups[1].Value) }
    $read = (& $count $text) -gt (& $count $none)
    Write-Host "  REAPER reads this folder: $read"
    if ($place[0] -eq 'user') { Check 'the folder of the user is read' $read }
    Remove-Item $place[1] -Recurse -Force
}
Section 'Removal'
Check 'succeeds' ((Invoke-Msi 'alloy-remove' '/x', "`"$msi`"") -eq 0)
Check 'nothing is left' (-not (Test-Path "$env:ProgramFiles\$name") -and -not (Test-Path (Split-Path $vst3)) -and -not (Test-Path 'HKLM:\SOFTWARE\Tonal Alloy'))
Complete-Tests
