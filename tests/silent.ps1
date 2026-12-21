# SPDX-License-Identifier: MIT
# Installs, upgrades, repairs and removes the demo product without windows.
# Usage: silent.ps1 <folder with the packages and fake_scompile.exe>
param([string]$packages)
. "$PSScriptRoot\common.ps1"

$old = (Resolve-Path "$packages\Freshen-Demo-1.0.0-x64.msi").Path
$new = (Resolve-Path "$packages\Freshen-Demo-1.1.0-x64.msi").Path
$name = 'Freshen Demo'
$program = "$env:ProgramFiles\$name"
$vst3 = "$env:CommonProgramFiles\VST3\$name.vst3\Contents\x86_64-win\$name.vst3"
$clap = "$env:CommonProgramFiles\CLAP\$name.clap"
$editor = "$program\$name Editor.exe"
$binaries = $vst3, $clap, $editor
$key = 'HKLM:\SOFTWARE\Freshen Demo'
$presets = "$([Environment]::GetFolderPath('MyDocuments'))\VST3 Presets\Tonal Freshen\$name"
$settings = "$env:APPDATA\Freedom Scientific\JAWS\2099\Settings\enu"
$script = "$settings\$name Editor.jss"
$compiled = "$settings\$name Editor.jsb"
$record = 'HKCU:\Software\Tonal Freshen\Freshen Demo'
$shortcut = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\$name User Setup.lnk"

function Get-Hashes { ($binaries | ForEach-Object { if (Test-Path $_) { (Get-FileHash $_).Hash } else { 'missing' } }) -join ' ' }
function Get-Version { (Get-Installed $name).DisplayVersion -join ', ' }
function Check-Gone {
    Check 'no program files' (-not (Test-Path $program))
    Check 'no plugins' (-not (Test-Path "$env:CommonProgramFiles\VST3\$name.vst3") -and -not (Test-Path $clap))
    Check 'no registry key' (-not (Test-Path $key))
    Check 'no shortcut' (-not (Test-Path $shortcut))
    Check 'not in the list of programs' ((Get-Version) -eq '')
}

Install-FakeJaws "$packages\fake_scompile.exe"
Write-Host "Session $((Get-Process -Id $PID).SessionId), user $(whoami)"
Write-Host (& "$packages\freshen-user.exe" status | Out-String)
$pending = Get-Pending

Section 'Fresh installation'
Check 'succeeds' ((Invoke-Msi 'fresh' '/i', "`"$old`"") -eq 0)
Check 'plugins and editor are there' ((Get-Hashes) -notmatch 'missing')
Check 'the registry names the folder' ((Get-ItemProperty $key).InstallFolder.TrimEnd('\') -eq $program)
Check 'listed as 1.0.0' ((Get-Version) -eq '1.0.0')
foreach ($each in "$name Editor", "$name User Setup") {
    Check "the shortcut $each opens $(Get-Target $each)" ((Get-Target $each) -eq "$program\$each.exe")
}
Check 'presets' ((Test-Path "$presets\One.vstpreset") -and (Test-Path "$presets\Two.vstpreset"))
Check 'script is compiled, without administrator rights' ((Test-Path $script) -and (Test-Path $compiled))
if (Test-Path $script) {
    $owner = (Get-Acl $script).Owner
    Check "script belongs to the user ($owner)" ($owner -eq (whoami))
}
Check 'a JAWS that was never started is left alone' (-not (Test-Path "$env:APPDATA\Freedom Scientific\JAWS\2098"))
Check 'a leftover of JAWS is ignored' ($last_log -notmatch 'JAWS 2097')
$first = Get-Hashes

Section 'Repair'
Remove-Item $clap, $compiled -ErrorAction Ignore
Add-Content $editor 'damage'
Check 'succeeds' ((Invoke-Msi 'repair' '/fa', "`"$old`"") -eq 0)
Check 'all files are as before' ((Get-Hashes) -eq $first)
Check 'script is compiled again' (Test-Path $compiled)

Section 'Upgrade, repair and removal while a host uses a plugin'
foreach ($used in $vst3, $clap) {
    $audio_host = Start-Host $used
    foreach ($try in @('upgrade', '/i', $new), @('repair', '/fa', $old), @('remove', '/x', $old)) {
        $code = Invoke-Msi "busy-$($try[0])-$([IO.Path]::GetExtension($used).Trim('.'))" $try[1], "`"$($try[2])`""
        Check "$($try[0]) fails" ($code -eq 1603)
        Check 'the log names the program' ($last_log -match "\(process $($audio_host.Id)\)")
        Check 'nothing has changed' ((Get-Hashes) -eq $first -and (Get-Version) -eq '1.0.0')
        Check 'the host still runs' (-not $audio_host.HasExited)
        Check 'nothing waits for a restart' ((Get-Pending) -eq $pending)
        Check 'presets and scripts are still there' ((Test-Path "$presets\One.vstpreset") -and (Test-Path $compiled))
    }
    Stop-Own $audio_host
}

Section 'Upgrade while the editor runs'
$running = Start-Process $editor -PassThru -WindowStyle Hidden
Check 'fails' ((Invoke-Msi 'busy-editor' '/i', "`"$new`"") -eq 1603)
Check 'nothing has changed' ((Get-Hashes) -eq $first -and (Get-Version) -eq '1.0.0')
Check 'the editor still runs' (-not $running.HasExited)
Stop-Own $running

Section 'A file that was not really replaced'
# a copy of the new package that expects other contents
$wrong = "$env:TEMP\wrong.msi"
Copy-Item $new $wrong
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($wrong, 1)
$view = $database.OpenView("SELECT ``Action``, ``Target`` FROM ``CustomAction`` WHERE ``Action``='SetFreshenVerify'")
$view.Execute()
$row = $view.Fetch()
$row.StringData(2) = $row.StringData(2) -replace '\*[0-9a-f]{4}', '*0000'
$view.Modify(2, $row)
$view.Close()
$database.Commit()
foreach ($object in $row, $view, $database, $installer) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($object) }
Check 'fails' ((Invoke-Msi 'not-replaced' '/i', "`"$wrong`"") -eq 1603)
Check 'the log says why' ($last_log -match 'could not be replaced')
Check 'the old version is back' ((Get-Hashes) -eq $first -and (Get-Version) -eq '1.0.0')
Check 'the registry, too' ((Get-ItemProperty $key).Version -eq '1.0.0')
Check 'nothing waits for a restart' ((Get-Pending) -eq $pending)

Section 'Upgrade'
Set-Content "$presets\Mine.vstpreset" 'mine'
Check 'succeeds' ((Invoke-Msi 'upgrade' '/i', "`"$new`"") -eq 0)
$second = Get-Hashes
$changed = @(Compare-Object ($first -split ' ') ($second -split ' ') | Where-Object SideIndicator -eq '=>').Count
Check 'plugins and editor are new' ($changed -eq 3 -and $second -notmatch 'missing')
Check 'listed once, as 1.1.0' ((Get-Version) -eq '1.1.0')
Check 'presets follow' ((Test-Path "$presets\Three.vstpreset") -and -not (Test-Path "$presets\Two.vstpreset"))
Check "the user's preset stays" (Test-Path "$presets\Mine.vstpreset")
Check 'script follows' ((Get-Content $script -Raw) -match 'newer')
Check 'nothing waits for a restart' ((Get-Pending) -eq $pending)

Section 'Downgrade'
Check 'fails' ((Invoke-Msi 'downgrade' '/i', "`"$old`"") -eq 1603)
Check 'nothing has changed' ((Get-Hashes) -eq $second -and (Get-Version) -eq '1.1.0')

Section 'Removal, with a script that the user has changed'
Add-Content $script '; changed'
Check 'succeeds' ((Invoke-Msi 'remove' '/x', "`"$new`"") -eq 0)
Check-Gone
Check 'our presets are gone' (-not (Test-Path "$presets\One.vstpreset"))
Check "the user's preset and script stay" ((Test-Path "$presets\Mine.vstpreset") -and (Test-Path $script) -and (Test-Path $compiled))
Check 'no record stays' (-not (Test-Path 'HKCU:\Software\Tonal Freshen'))
Remove-Item "$presets\Mine.vstpreset", $script, $compiled -ErrorAction Ignore

Section 'Another folder, and no scripts'
$folder = 'C:\Own Folder\Demo'
Check 'succeeds' ((Invoke-Msi 'options' '/i', "`"$old`"", "INSTALLFOLDER=`"$folder`"", 'JAWSSCRIPTS=0') -eq 0)
Check 'the program is there' (Test-Path "$folder\$name Editor.exe")
Check 'the shortcuts follow' ((Get-Target "$name Editor") -eq "$folder\$name Editor.exe" -and (Get-Target "$name User Setup") -eq "$folder\$name User Setup.exe")
Check 'no scripts' (-not (Test-Path $script) -and -not (Test-Path $compiled))
Check 'the upgrade succeeds' ((Invoke-Msi 'options-upgrade' '/i', "`"$new`"") -eq 0)
Check 'it keeps the folder' ((Test-Path "$folder\$name Editor.exe") -and -not (Test-Path $program))
Check 'it keeps the choice' (-not (Test-Path $script))
Check 'the user can change it' ((Invoke-Msi 'options-change' '/i', "`"$new`"", 'JAWSSCRIPTS=1') -eq 0 -and (Test-Path $compiled))
Check 'the removal succeeds' ((Invoke-Msi 'options-remove' '/x', "`"$new`"") -eq 0)
Check-Gone
Check 'nothing is left' (-not (Test-Path $folder) -and -not (Test-Path $script) -and -not (Test-Path $presets) -and -not (Test-Path $record))

Section 'A compiler that fails does not stop the installation'
Copy-Item "$env:SystemRoot\System32\where.exe" 'C:\FakeJaws\2099\scompile.exe' -Force
Check 'succeeds' ((Invoke-Msi 'bad-compiler' '/i', "`"$new`"") -eq 0)
Check 'the log says so' ($last_log -match 'the scripts failed')
Check 'no half of a script' (-not (Test-Path $script) -and -not (Test-Path $compiled))
Check 'the removal succeeds' ((Invoke-Msi 'bad-compiler-remove' '/x', "`"$new`"") -eq 0)
Copy-Item "$packages\fake_scompile.exe" 'C:\FakeJaws\2099\scompile.exe' -Force

Section 'Installed by the system account, as management tools do'
$task = 'Freshen test'
foreach ($step in @('system-install', '/i'), @('system-remove', '/x')) {
    $arguments = "$($step[1]) `"$new`" /qn /l*v `"$logs\$($step[0]).log`""
    $action = New-ScheduledTaskAction -Execute msiexec.exe -Argument $arguments
    Register-ScheduledTask $task -Action $action -User 'SYSTEM' -RunLevel Highest -Force | Out-Null
    Start-ScheduledTask $task
    $end = (Get-Date).AddMinutes(3)
    do { Start-Sleep -Milliseconds 300; $info = Get-ScheduledTaskInfo $task }
    while (($info.LastTaskResult -in 267009, 267011) -and (Get-Date) -lt $end)
    Check "$($step[0]): succeeds" ($info.LastTaskResult -eq 0)
    $text = Get-Content "$logs\$($step[0]).log" -Raw
    Check 'it sets up nobody' ($text -match 'Nothing was set up for a user')
    if ($step[1] -eq '/i') {
        Check 'the program is there' (Test-Path $editor)
        Check 'no files of a user' (-not (Test-Path $script) -and -not (Test-Path $presets))
        $profile_of_system = "$env:SystemRoot\System32\config\systemprofile"
        Check 'nor of the system account' (-not (Test-Path "$profile_of_system\Documents\VST3 Presets"))
    }
}
Unregister-ScheduledTask $task -Confirm:$false
Check-Gone

Complete-Tests
