# Design

What is built, why, and what is open. [spec.md](../spec.md) is the plan for everything. This is its first stage.

| Path | What it is |
|---|---|
| `crates/pack` | Builds the MSI: reads the description, writes sources for WiX and starts it |
| `crates/guard` | The custom actions in the MSI |
| `crates/user` | The program that sets up one user |
| `crates/jaws` | Finds JAWS, compiles and removes scripts. It knows nothing of the rest and can be used alone. |
| `crates/demo` | A product that does nothing, for tests |
| `tests` | Real installations. They refuse to run anywhere but on GitHub's temporary machines. |

## Files in use

Turning off Restart Manager is not enough: Windows Installer then replaces a loaded file at the next restart, and reports success. So there are three checks:

1. Before anything changes, as the user. It asks Restart Manager who uses the files, and only asks. In the dialog, this comes before the question for an administrator.
2. The same with all rights, which also sees programs of other users. In an upgrade, the removal of the old version does it.
3. At the end, each program file is compared with its hash. If one is not the new one, everything is rolled back.

A host that loads the plugin between the checks cannot be excluded. The third one then still makes sure that the files on the disk belong together.

## One user and all users

The MSI is for the whole computer, but scripts and presets belong to a user. `crates/user` does that part, after the installation has succeeded, and as the user who started it. It refuses to work for a system account, and for an account that is not the one signed in at this session, such as an administrator who only typed the password. If it has administrator rights, it starts itself again without them.

It records each file and its hash in `HKEY_CURRENT_USER\Software\Tonal Freshen\<product>`. A file that no longer has this hash belongs to the user, and is neither replaced nor removed.

## Where presets go

REAPER 7.86 reads VST3 presets from the Documents folder of the user, and also from `C:\ProgramData\VST3 Presets\<vendor>\<product>`, which is for all users. It does not read such a folder in the public documents, below Program Files or Common Files, or beside REAPER. `tests/reaper.ps1` measures this. Only REAPER was tested, so the presets go to the Documents folder of each user.

## JAWS

- An uninstalled JAWS leaves registry keys and folders behind. Only a version whose folder has `scompile.exe` counts.
- The compiler takes a script only under its real name in the settings folder. So the script is written there first, and the old one is put back if the compilation fails. Only a new `.jsb` file counts as success.
- A settings folder that does not exist is not created. JAWS makes it at the first start, and may take over older settings then.

## The dialogs

They are those of Windows Installer, with few controls. Two things were found with NVDA:

- A field for a path gets no name that screen readers speak, whatever the order of the controls. So the folder is shown as text, and the property `INSTALLFOLDER` changes it.
- The message about files in use is an ordinary message box, which reads better than a dialog of Windows Installer.

## Validation of the package

These checks of Windows Installer are left out on purpose:

| Check | Why |
|---|---|
| ICE03 | The list of program files is longer than the column says. It works, and the tests prove it. |
| ICE20 | It wants a dialog that lets the user ignore files in use, and dialogs for administrative images |
| ICE40 | `REINSTALLMODE` is set, so that every file always comes from the package |
| ICE43, ICE57 | They take the start menu for that of one user. This package is for all. |
| ICE61 | The same version may be installed again, so that two builds of it do not end up side by side |

## What is open

- The packages are not signed. Nothing here installs updates, and nothing may until packages can be verified.
- Update checks, notifications and the update dialog are later stages. Nothing here stands in their way: the product writes its version to the registry, and an update is an ordinary installation of the newer MSI.
- JAWS itself has not been tested automatically. A stand-in for its compiler is used, because JAWS is not on GitHub's machines.
- Narrator, high contrast and larger text have not been tested.
- The question of Windows for an administrator does not appear on GitHub's machines, so the way through it has not been tested there.
