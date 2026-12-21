# SPDX-License-Identifier: MIT
# Installs Tonal Alloy, loads it in REAPER, opens the editor from both plugins, tries to upgrade
# meanwhile, and finds out which preset folders REAPER reads.
# Usage: reaper.ps1 <folder with the package> <installer of REAPER>
param([string]$packages, [string]$reaper_installer)
. "$PSScriptRoot\common.ps1"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Windows {
    delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32")] static extern bool EnumChildWindows(IntPtr parent, Each each, IntPtr data);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
    [DllImport("user32")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
    static string Text(IntPtr window) { var t = new StringBuilder(500); GetWindowTextW(window, t, 500); return t.ToString(); }
    // All windows of a program, with what is in them.
    public static List<KeyValuePair<IntPtr, string>> Of(uint wanted) {
        var all = new List<KeyValuePair<IntPtr, string>>();
        EnumWindows((top, d) => {
            uint process; GetWindowThreadProcessId(top, out process);
            if (process == wanted) {
                all.Add(new KeyValuePair<IntPtr, string>(top, Text(top)));
                EnumChildWindows(top, (child, e) => { all.Add(new KeyValuePair<IntPtr, string>(child, Text(child))); return true; }, IntPtr.Zero);
            }
            return true;
        }, IntPtr.Zero);
        return all;
    }
}
'@
$msi = (Resolve-Path "$packages\Tonal-Alloy-*.msi").Path
$name = 'Tonal Alloy'
$below = 'VST3 Presets\Nick Giannak III and contributors\Tonal Alloy'
$user = "$([Environment]::GetFolderPath('MyDocuments'))\$below"
$editor = "$env:ProgramFiles\$name\$name Editor.exe"
$vst3 = "$env:CommonProgramFiles\VST3\$name.vst3\Contents\x86_64-win\$name.vst3"
$clap = "$env:CommonProgramFiles\CLAP\$name.clap"

Section 'Tonal Alloy'
Install-FakeJaws "$packages\fake_scompile.exe"
Check 'installs' ((Invoke-Msi 'alloy' '/i', "`"$msi`"") -eq 0)
$version = (Get-Installed $name).DisplayVersion
foreach ($file in $vst3, $clap, $editor) {
    Check "$(Split-Path $file -Leaf) is version $version" ((Test-Path $file) -and (Get-Item $file).VersionInfo.ProductVersion -eq $version)
}
foreach ($each in "$name Editor", "$name User Setup") {
    Check "the shortcut $each opens $(Get-Target $each)" ((Get-Target $each) -eq "$env:ProgramFiles\$name\$each.exe")
}
Check 'the script is compiled' (Test-Path "$env:APPDATA\Freedom Scientific\JAWS\2099\Settings\enu\$name Editor.jsb")
$presets = @(Get-ChildItem $user -Filter *.vstpreset -ErrorAction Ignore)
Check "presets: $($presets.Count)" ($presets.Count -eq 10)

Start-Process $reaper_installer -ArgumentList '/S' -Wait
$reaper = "$env:ProgramFiles\REAPER (x64)\reaper.exe"

function Start-Reaper([string]$step, [string]$formats) {
    $env:FRESHEN_RESULT = "$logs\reaper-$step.txt"
    $env:FRESHEN_FORMATS = $formats
    $config = New-Item -ItemType Directory -Force "$env:TEMP\reaper-$step"
    Set-Content "$config\reaper.ini" "[REAPER]`nverchk=0`nsplash=0"
    $p = Start-Process $reaper -ArgumentList '-newinst', '-nosplash', '-cfgfile', "$config\reaper.ini", "`"$PSScriptRoot\reaper.lua`"" -PassThru
    $end = (Get-Date).AddSeconds(60)
    $answered = @{}
    while (-not ((Test-Path $env:FRESHEN_RESULT) -and (Get-Content $env:FRESHEN_RESULT -Raw) -match 'done')) {
        # REAPER asks for an audio device when it starts for the first time
        foreach ($window in [Windows]::Of($p.Id)) {
            if ($window.Value.Replace('&', '') -eq 'No' -and -not $answered[$window.Key]) {
                Write-Host '  a question of REAPER is answered with No'
                $answered[$window.Key] = $true
                [void][Windows]::PostMessageW($window.Key, 0xF5, 0, 0)
            }
        }
        if ($p.HasExited -or (Get-Date) -gt $end) {
            Write-Host "  REAPER did not run the script. Ended: $($p.HasExited). Its windows:"
            [Windows]::Of($p.Id) | Where-Object Value | Select-Object -First 60 | ForEach-Object { Write-Host "    $($_.Value)" }
            $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
            $picture = [Drawing.Bitmap]::new($size.Width, $size.Height)
            [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
            $picture.Save("$logs\reaper-$step.png")
            if (-not $p.HasExited) { Stop-Own $p }
            # everything that follows would fail in the same way
            Check 'REAPER runs the script' $false
            Complete-Tests
        }
        Start-Sleep -Milliseconds 200
    }
    $script:result = if (Test-Path $env:FRESHEN_RESULT) { Get-Content $env:FRESHEN_RESULT -Raw } else { 'no result' }
    Write-Host "  $($script:result.Trim() -replace "`r?`n", '; ')"
    $p
}

foreach ($format in 'VST3', 'CLAP') {
    Section "The editor, opened from the $format plugin in REAPER"
    $p = Start-Reaper "editor-$format" $format
    Check 'the plugin loads' ($result -match 'loaded=true')
    $button = $null
    $end = (Get-Date).AddSeconds(30)
    while (-not $button -and (Get-Date) -lt $end) {
        Start-Sleep -Milliseconds 300
        $button = [Windows]::Of($p.Id) | Where-Object { $_.Value.Replace('&', '') -like "Edit in $name*" } | Select-Object -First 1
    }
    Check 'its window has the button' $button
    if (-not $button) { [Windows]::Of($p.Id) | Where-Object Value | ForEach-Object { Write-Host "    $($_.Value)" } }
    else { [void][Windows]::PostMessageW($button.Key, 0xF5, 0, 0) } # BM_CLICK
    $end = (Get-Date).AddSeconds(30)
    do { Start-Sleep -Milliseconds 300; $running = Get-Process "$name Editor" -ErrorAction Ignore } while (-not $running -and (Get-Date) -lt $end)
    Check "the installed editor starts: $($running.Path)" ($running.Path -eq $editor)
    $texts = @()
    if ($running) {
        Start-Sleep 5
        $texts = [Windows]::Of($running.Id) | ForEach-Object Value | Where-Object { $_ }
        Write-Host "    in its window: $(($texts | Select-Object -First 12) -join ' | ')"
        Check 'the editor still runs' (-not $running.HasExited)
    }
    Check 'an upgrade is refused' ((Invoke-Msi "alloy-busy-$format" '/i', "`"$msi`"") -eq 1603)
    Check 'the log names REAPER' ($last_log -match "REAPER.*\(process $($p.Id)\)")
    Check 'REAPER still runs' (-not $p.HasExited)
    Stop-Own $p
    if ($running) {
        Check 'the editor alone is enough to refuse' ((Invoke-Msi "alloy-editor-$format" '/i', "`"$msi`"") -eq 1603)
        Stop-Own $running
    }
}

Section 'Presets'
$source = New-Item -ItemType Directory -Force "$env:TEMP\presets"
$presets | Copy-Item -Destination $source
function Get-Count([string]$step) {
    $p = Start-Reaper $step 'VST3'
    if (-not $p.HasExited) { Stop-Own $p }
    [int]([regex]::Match($result, 'VST3 loaded=true presets=(-?\d+)').Groups[1].Value)
}
$installed = Get-Count 'installed'
Remove-Item $user -Recurse -Force
$none = Get-Count 'none'
Check "REAPER lists the presets that were installed: $installed, and $none without them" ($installed -ge $none + 10)
foreach ($place in "$env:ProgramData\$below", "$env:PUBLIC\Documents\$below", "$env:ProgramFiles\$below", "$env:CommonProgramFiles\$below", "$(Split-Path $reaper)\$below") {
    New-Item -ItemType Directory -Force $place | Out-Null
    Copy-Item "$source\*" $place
    Write-Host "  REAPER reads $($place): $((Get-Count "place-$(Get-Random)") -gt $none)"
    Remove-Item $place -Recurse -Force
}

Section 'Removal'
Check 'the repair brings the presets back' ((Invoke-Msi 'alloy-repair' '/fa', "`"$msi`"") -eq 0 -and @(Get-ChildItem $user).Count -eq 10)
Check 'succeeds' ((Invoke-Msi 'alloy-remove' '/x', "`"$msi`"") -eq 0)
Check 'nothing is left' (-not (Test-Path "$env:ProgramFiles\$name") -and -not (Test-Path $vst3) -and -not (Test-Path $clap) -and -not (Test-Path 'HKLM:\SOFTWARE\Tonal Alloy') -and -not (Test-Path $user))
Complete-Tests
