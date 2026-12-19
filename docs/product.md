# Describe a product

`freshen-pack <folder> <output folder>` reads `product.toml` in the folder, and takes all other files from there, too. [The demo](../crates/demo/product.toml) is a complete example. An entry that is not known is an error.

The version is not in the description. It comes from the version information of the plugins and programs, which all must have the same one, such as 1.2.3. Windows Installer ignores a fourth number, so it has to be 0.

## `[product]`

| Entry | What it is |
|---|---|
| `name` | The name in the list of installed apps. The record of each user's files is kept under it, so do not change it. |
| `publisher` | The name of the publisher |
| `website` | An address |
| `license` | One of the files in `[documents]` |
| `upgrade_code` | A GUID of your own. **Never change it.** Otherwise new versions are installed beside old ones. |
| `architectures` | `["x64"]`, nothing else so far |
| `scope` | `"machine"`, nothing else so far |

## `[editor]`

| Entry | What it is |
|---|---|
| `files` | The programs that belong to the plugins |
| `folder` | `{ProgramFiles}\` and one name |
| `registry_key`, `registry_value` | Where the folder is written, for the plugins to find it. It is in the part for 64 bits, and the text ends with a backslash. A value named `Version` is written beside it. |
| `start_menu` | The name of the first file in the start menu. Optional. |

## `[[plugins]]`

Once for each format. `format` and `folder` are either `VST3` and `{CommonProgramFiles}\VST3`, or `CLAP` and `{CommonProgramFiles}\CLAP`. `files` are files or whole folders, such as the bundle of a VST3 plugin.

## `[documents]`

`files` such as the license, and the same `folder` as that of the editor.

## `[presets]`

Optional. `files` may have a star in the last part, such as `presets\*.vstpreset`. `folder` is `{Documents}\VST3 Presets\<vendor>\<product>`. They are copied into the folder of each user.

## `[jaws]`

Optional. `script` is one `.jss` file with the same name as `program`, because that is how JAWS finds it. `reason` is one sentence that says what is wrong without it. The installer shows it.
