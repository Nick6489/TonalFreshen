# SPDX-License-Identifier: MIT
# Operates the dialogs with the keyboard only, and checks what NVDA says. NVDA runs with a silent
# voice and writes everything it speaks to its log.
# Usage: windows.ps1 <folder with the packages> <NVDA installer>
param([string]$packages, [string]$nvda_installer)
. "$PSScriptRoot\common.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing

$old = (Resolve-Path "$packages\Freshen-Demo-1.0.0-x64.msi").Path
$new = (Resolve-Path "$packages\Freshen-Demo-1.1.0-x64.msi").Path
$name = 'Freshen Demo'
$vst3 = "$env:CommonProgramFiles\VST3\$name.vst3\Contents\x86_64-win\$name.vst3"
$setup = "$env:ProgramFiles\$name\$name User Setup.exe"
$compiled = "$env:APPDATA\Freedom Scientific\JAWS\2099\Settings\enu\$name Editor.jsb"
$nvda_log = "$logs\nvda.log"

function Read-Log {
    $stream = [IO.File]::Open($nvda_log, 'Open', 'Read', 'ReadWrite, Delete')
    try { [IO.StreamReader]::new($stream).ReadToEnd() } finally { $stream.Dispose() }
}

# What NVDA has said since the last call, once it has been quiet for a moment.
$script:heard = 0
function Get-Speech {
    $last = -1
    $end = (Get-Date).AddSeconds(20)
    do {
        $length = (Read-Log).Length
        $is_quiet = $length -eq $last
        $last = $length
        Start-Sleep -Milliseconds 900
    } until (($is_quiet -and (Read-Log).Length -eq $last) -or (Get-Date) -gt $end)
    $text = Read-Log
    $fresh = $text.Substring($script:heard)
    $script:heard = $text.Length
    $said = @([regex]::Matches($fresh, '(?m)^Speaking (\[.*\])\r?$') | ForEach-Object {
            $words = [regex]::Matches($_.Groups[1].Value, "'((?:[^'\\]|\\.)*)'|`"([^`"]*)`"") |
                ForEach-Object { $_.Groups[1].Value + $_.Groups[2].Value }
            ($words | Where-Object { $_ -and $_ -notmatch '^[a-z]{2}(_[A-Z]{2})?$' }) -join ' '
        })
    $said | ForEach-Object { Write-Host "    NVDA: $_" }
    $said -join "`n"
}

Add-Type -Namespace Freshen -Name User -MemberDefinition @'
[DllImport("user32", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr kind, string title);
[DllImport("user32")] public static extern bool IsWindowVisible(IntPtr window);
'@
function Find-Window([string]$title) {
    $window = [Freshen.User]::FindWindowW([IntPtr]::Zero, $title)
    if ($window -ne [IntPtr]::Zero -and [Freshen.User]::IsWindowVisible($window)) {
        [Windows.Automation.AutomationElement]::FromHandle($window)
    }
}

function Wait-Window([string]$title, [int]$seconds = 90) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        $window = Find-Window $title
        if ($window) { return $window }
        Start-Sleep -Milliseconds 150
    }
    Save-Picture "missing-$($title -replace '[^A-Za-z]', '')"
    throw "No window named $title"
}

function Save-Picture([string]$name) {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($size.Width, $size.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$logs\$name.png")
    $picture.Dispose()
}

function Show-Controls($window) {
    $all = $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
    foreach ($c in $all) {
        $c = $c.Current
        if (-not $c.IsOffscreen) {
            Write-Host "    $($c.ControlType.ProgrammaticName -replace 'ControlType.') '$($c.Name)' focusable=$($c.IsKeyboardFocusable)"
        }
    }
}

function Get-Focus { [Windows.Automation.AutomationElement]::FocusedElement.Current }
function Send([string]$keys) { Write-Host "  keys: $keys"; [Windows.Forms.SendKeys]::SendWait($keys) }

Section 'Starting NVDA'
$portable = "$env:TEMP\nvda"
Start-Process $nvda_installer -ArgumentList '--create-portable-silent', "--portable-path=$portable", '--minimal' -Wait
New-Item -ItemType Directory -Force "$env:TEMP\nvda-config" | Out-Null
Set-Content "$env:TEMP\nvda-config\nvda.ini" @'
schemaVersion = 1
[general]
	showWelcomeDialogAtStartup = False
	askToExit = False
[update]
	autoCheck = False
	askedAllowUsageStats = True
[speech]
	synth = silence
'@
Start-Process "$portable\nvda.exe" -ArgumentList '--minimal', '--log-level=12', "--log-file=$nvda_log", "--config-path=$env:TEMP\nvda-config"
$end = (Get-Date).AddSeconds(120)
while (-not (Test-Path $nvda_log) -or (Read-Log) -notmatch 'NVDA initialized') {
    if ((Get-Date) -gt $end) { throw 'NVDA did not start' }
    Start-Sleep -Milliseconds 300
}
[void](Get-Speech)

try {
    Section 'The first dialog without JAWS'
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$old`"" -PassThru
    [void](Wait-Window "$name 1.0.0 Setup")
    $said = Get-Speech
    Check 'the focus is on Install' ($said -match '(?m)^Install button')
    Check 'nothing about JAWS' ($said -notmatch 'JAWS')
    Send '{TAB}'
    Check 'next is Cancel' ((Get-Speech) -match '(?m)^Cancel.*button')
    Send '{TAB}'
    Check 'Tab goes round' ((Get-Speech) -match '(?m)^Install button')
    Send '{ESC}'
    [void](Wait-Window "$name Setup: cancelled")
    Send '{ENTER}'
    $installer.WaitForExit(30000) | Out-Null
    [void](Get-Speech)
    Install-FakeJaws "$packages\fake_scompile.exe"

    Section 'Installation'
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$old`"", '/l*v', "`"$logs\window-install.log`"" -PassThru
    $window = Wait-Window "$name 1.0.0 Setup"
    $said = Get-Speech
    Save-Picture 'install'
    Show-Controls $window
    Check 'the title is spoken' ($said -match "$name 1.0.0 Setup")
    Check 'the explanation is spoken' ($said -match 'for all users of this computer')
    Check 'the folder is spoken' ($said -match 'go to C:.*Freshen Demo')
    Check 'the focus is on the check box for JAWS' ($said -match 'Install JAWS scripts for me' -and $said -match 'check box')
    Check 'it is on' ($said -match 'check box.* checked' -and $said -notmatch 'not checked')
    Send ' '
    Check 'Space switches it off' ((Get-Speech) -match 'not checked')
    Send '%j'
    Check 'Alt+J switches it on' ((Get-Speech) -match '(?<!not )checked')
    Send '{TAB}'
    Check 'next is Install' ((Get-Speech) -match 'Install.*button')
    Send '{TAB}'
    Check 'next is Cancel' ((Get-Speech) -match 'Cancel.*button')
    Send '{TAB}'
    Check 'Tab goes round' ((Get-Speech) -match 'Install JAWS scripts for me')
    Send '%i'
    $window = Wait-Window "$name Setup: finished"
    $said = Get-Speech
    Save-Picture 'finished'
    Show-Controls $window
    Check 'the end is spoken' ($said -match 'Setup: finished')
    Check 'the result for JAWS is spoken' ($said -match 'JAWS 2099.*scripts installed')
    Check 'the script is there' (Test-Path $compiled)
    Send '{ENTER}'
    $installer.WaitForExit(30000) | Out-Null
    Check 'success' ($installer.HasExited -and $installer.ExitCode -eq 0)

    Section 'Upgrade while a host uses the plugin'
    $audio_host = Start-Host $vst3
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$new`"", '/l*v', "`"$logs\window-busy.log`"" -PassThru
    [void](Wait-Window "$name 1.1.0 Setup")
    [void](Get-Speech)
    Send '%i'
    $window = Wait-Window "$name is in use"
    $said = Get-Speech
    Save-Picture 'in-use'
    Show-Controls $window
    Check 'the message is spoken, with the program' ($said -match 'in use by' -and $said -match "process $($audio_host.Id)")
    Send '{ENTER}'
    Start-Sleep 1
    Check 'Retry asks again' ((Get-Speech) -match 'in use by')
    Send '{ESC}'
    Start-Sleep 1
    Check 'Escape goes back to the dialog' (-not (Find-Window "$name is in use") -and (Find-Window "$name 1.1.0 Setup"))
    [void](Get-Speech)
    Check 'the host still runs' (-not $audio_host.HasExited)
    Send '{ESC}'
    $window = Wait-Window "$name Setup: cancelled"
    Check 'the cancellation is spoken' ((Get-Speech) -match 'Everything is as it was before')
    Send '{ENTER}'
    $installer.WaitForExit(30000) | Out-Null
    Check 'the code says cancelled' ($installer.HasExited -and $installer.ExitCode -eq 1602)

    Section 'The message of Windows Installer itself'
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$new`"", '/qb', '/l*v', "`"$logs\window-basic.log`"" -PassThru
    $end = (Get-Date).AddSeconds(60)
    do { $said = Get-Speech } until ($said -match 'in use by' -or (Get-Date) -gt $end)
    Save-Picture 'basic'
    Check 'the message is spoken' ($said -match 'in use by')
    Stop-Own $audio_host
    Send '%r'
    $installer.WaitForExit(120000) | Out-Null
    Check 'Retry goes on after the host was closed' ($installer.HasExited -and $installer.ExitCode -eq 0)
    [void](Get-Speech)

    Section 'Setup for the user'
    $program = Start-Process $setup -PassThru
    $window = Wait-Window "$name 1.1.0"
    $said = Get-Speech
    Save-Picture 'user-setup'
    Show-Controls $window
    Check 'the explanation is spoken' ($said -match 'Set up Freshen Demo for your user account' -and $said -match 'JAWS may say wrong values')
    Send '{TAB}'
    $said = Get-Speech
    for ($i = 0; $i -lt 4 -and $said -notmatch 'Remove the scripts for JAWS 2099'; $i++) { Send '{TAB}'; $said = Get-Speech }
    Check 'the scripts can be removed' ($said -match 'Remove the scripts for JAWS 2099, English')
    Send '{ENTER}'
    Start-Sleep 1
    Check 'the result is spoken' ((Get-Speech) -match 'scripts removed')
    Check 'they are gone' (-not (Test-Path $compiled))
    Send '{ESC}'
    $program.WaitForExit(20000) | Out-Null
    Check 'Escape closes it' $program.HasExited

    Section 'Repair'
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$new`"", '/l*v', "`"$logs\window-repair.log`"" -PassThru
    $window = Wait-Window "$name 1.1.0 Setup"
    $said = Get-Speech
    Save-Picture 'maintenance'
    Show-Controls $window
    Check 'the explanation is spoken' ($said -match 'Repair installs all files again')
    Send '%r'
    [void](Wait-Window "$name Setup: finished")
    Check 'the end is spoken' ((Get-Speech) -match 'Setup: finished')
    Check 'the choice about the scripts is kept' (-not (Test-Path $compiled))
    Send '{ENTER}'
    $installer.WaitForExit(30000) | Out-Null

    Section 'Removal'
    $installer = Start-Process msiexec -ArgumentList '/i', "`"$new`"", '/l*v', "`"$logs\window-remove.log`"" -PassThru
    [void](Wait-Window "$name 1.1.0 Setup")
    [void](Get-Speech)
    Send '%m'
    [void](Wait-Window "$name Setup: finished")
    $said = Get-Speech
    Save-Picture 'removed'
    Check 'the result is spoken' ($said -match 'It is uninstalled')
    Check 'the end is spoken' ($said -match 'Setup: finished')
    Send '{ENTER}'
    $installer.WaitForExit(30000) | Out-Null
    Check 'success' ($installer.HasExited -and $installer.ExitCode -eq 0)
    Check 'the program is gone' (-not (Test-Path $setup))
}
catch {
    Write-Host $_
    Save-Picture 'error'
    [void](Get-Speech)
    $script:failures++
}
Complete-Tests
