# Use an installer

Close your audio programs and open the `.msi` file. The dialog has a check box for the JAWS script, if JAWS is there, and the buttons Install and Cancel. At the end it says what was set up.

Open the same file again to repair or remove the product. The Windows settings remove it, too.

**Windows warns about an unknown publisher** as long as a product is not signed. With Smart App Control, Windows may refuse to open the file at all.

## Files in use

If a host or the editor uses the files, a message names the programs. Save your work, close them, and choose Retry. Nothing is closed for you, and nothing has changed until then.

## JAWS scripts and presets for other users

They are set up for the user who runs the installer. Every other user opens **User Setup** of the product in the start menu. It also adds or removes the scripts for single versions of JAWS, and helps when JAWS was installed later. A new version of JAWS has to be started once before.

When the product is uninstalled, the scripts and presets of the other users stay. They can open User Setup before that and remove the scripts. What stays does no harm.

## Without windows

Run this as administrator:

```
msiexec /i Product-1.0.0-x64.msi /qn /l*v install.log
```

| Instead of `/i` | What it does |
|---|---|
| `/x` | Uninstalls |
| `/fa` | Repairs |

| Property | What it does |
|---|---|
| `JAWSSCRIPTS=0` | Installs no JAWS scripts, and removes ours. This is remembered for upgrades. |
| `JAWSSCRIPTS=1` | Installs them, also if that was declined before |
| `INSTALLFOLDER="D:\Folder"` | Puts the programs somewhere else. Upgrades keep it. The plugins always go where hosts look for them. |

| Exit code | What it means |
|---|---|
| 0 | Success |
| 1602 | The user has cancelled |
| 1603 | It failed and nothing has changed. The log says why: files in use, a newer version that is already there, or something else. |
| 1618 | Another installation is running |

Files in use are the line in the log that begins with "Files that have to be replaced or removed are in use by". Lines with "Tonal Freshen:" say what was done for the user. Scripts or presets that fail are only written there, and do not make the installation fail.

Management tools often install as the system account. Then nothing is set up for any user, and each one opens User Setup.
