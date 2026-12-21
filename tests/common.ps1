# SPDX-License-Identifier: MIT
# Shared by the tests that really install something.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') {
    throw 'These tests install and remove programs and change the registry. They only run on the temporary machines of GitHub Actions.'
}

$script:failures = 0
$logs = New-Item -ItemType Directory -Force "$env:GITHUB_WORKSPACE\logs"

function Check([string]$what, $is_right) {
    if ($is_right) { Write-Host "  ok: $what" }
    else { Write-Host "  FAILED: $what"; $script:failures++ }
}

function Section([string]$name) { Write-Host "`n== $name" }

# Runs Windows Installer without windows, and returns its exit code.
function Invoke-Msi([string]$name, [string[]]$arguments) {
    $log = "$logs\$name.log"
    $all = $arguments + @('/qn', '/l*v', "`"$log`"")
    $p = Start-Process msiexec -ArgumentList $all -PassThru -Wait
    Write-Host "  msiexec $($arguments -join ' '): $($p.ExitCode)"
    $script:last_log = Get-Content $log -Raw
    foreach ($match in [regex]::Matches($script:last_log, 'Tonal Freshen: ([^\r\n]*)')) {
        Write-Host "    $($match.Groups[1].Value)"
    }
    $p.ExitCode
}

# Loads a library in another program and keeps it, as an audio host does.
function Start-Host([string]$library) {
    $signal = "$env:TEMP\freshen-host-$(Get-Random).txt"
    $code = @"
Add-Type -Namespace N -Name K -MemberDefinition '[DllImport("kernel32", CharSet=CharSet.Unicode)] public static extern IntPtr LoadLibraryW(string f);'
[string][N.K]::LoadLibraryW('$library') | Set-Content '$signal'
while (`$true) { Start-Sleep 60 }
"@
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $p = Start-Process powershell -ArgumentList '-NoProfile', '-EncodedCommand', $encoded -PassThru -WindowStyle Hidden
    $end = (Get-Date).AddSeconds(60)
    while (-not (Test-Path $signal) -or -not (Get-Content $signal)) {
        if ((Get-Date) -gt $end) { throw 'The host did not start' }
        Start-Sleep -Milliseconds 50
    }
    if ((Get-Content $signal) -eq '0') { throw "The host could not load $library" }
    $p
}

function Stop-Own($process) { Stop-Process -Id $process.Id -Force; $process.WaitForExit() }

# What Windows will replace or delete at the next start.
function Get-Pending {
    $key = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager'
    @((Get-ItemProperty $key).PendingFileRenameOperations | Where-Object { $_ }) -join "`n"
}

function Get-Installed([string]$name) {
    @(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' |
        Where-Object DisplayName -eq $name)
}

# What a name in the start menu opens.
function Get-Target([string]$name) {
    $link = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\$name.lnk"
    if (Test-Path $link) { (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath }
}

# JAWS is not on these machines. This puts its registry keys and folders there, and a compiler that is
# as strict as the real one. 2097 is a leftover of an uninstalled version, and 2098 was never started.
function Install-FakeJaws([string]$compiler) {
    $root = 'HKLM:\SOFTWARE\Freedom Scientific\JAWS'
    New-Item "$root\2097" -Force | Out-Null
    foreach ($version in '2098', '2099') {
        $folder = "C:\FakeJaws\$version\"
        New-Item -ItemType Directory -Force $folder | Out-Null
        Copy-Item $compiler "${folder}scompile.exe"
        New-Item "$root\$version" -Force | Out-Null
        Set-ItemProperty "$root\$version" Target $folder
        Set-ItemProperty "$root\$version" SetupLanguages 'enu'
        Set-ItemProperty "$root\$version" PrimaryLanguage 'enu'
    }
    New-Item -ItemType Directory -Force "$env:APPDATA\Freedom Scientific\JAWS\2099\Settings\enu" | Out-Null
}

function Complete-Tests {
    Write-Host ''
    if ($script:failures) { Write-Host "$script:failures checks FAILED"; exit 1 }
    Write-Host 'All checks passed'
    exit 0
}
