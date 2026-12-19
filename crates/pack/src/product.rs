// SPDX-License-Identifier: MIT
//! The description of a product, as docs/product.md explains it.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub product: Product,
    pub editor: Editor,
    pub plugins: Vec<Plugin>,
    pub documents: Documents,
    pub presets: Option<Presets>,
    pub jaws: Option<Jaws>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub name: String,
    pub publisher: String,
    pub website: String,
    /// One of the documents.
    pub license: String,
    pub upgrade_code: String,
    pub architectures: Vec<String>,
    pub scope: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Editor {
    pub files: Vec<String>,
    pub folder: String,
    pub registry_key: String,
    pub registry_value: String,
    /// The name of the first file in the start menu.
    pub start_menu: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    pub format: String,
    /// Files, or folders such as the bundle of a VST3 plugin.
    pub files: Vec<String>,
    pub folder: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Documents {
    pub files: Vec<String>,
    pub folder: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presets {
    pub files: Vec<String>,
    pub folder: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jaws {
    pub script: String,
    pub program: String,
    pub reason: String,
}

/// Which folder of the package a plugin goes to.
const PLUGIN_FOLDERS: [(&str, &str, &str); 2] = [
    ("VST3", r"{CommonProgramFiles}\VST3", "VST3FOLDER"),
    ("CLAP", r"{CommonProgramFiles}\CLAP", "CLAPFOLDER"),
];

impl Plugin {
    pub fn directory(&self) -> Result<&'static str, String> {
        PLUGIN_FOLDERS
            .iter()
            .find(|(format, folder, _)| *format == self.format && *folder == self.folder)
            .map(|(_, _, directory)| *directory)
            .ok_or_else(|| {
                format!(
                    "plugins: {} in {} is not possible. Hosts only look in fixed folders",
                    self.format, self.folder
                )
            })
    }
}

impl Editor {
    /// The name of the folder below Program Files.
    pub fn folder_name(&self) -> Result<&str, String> {
        self.folder
            .strip_prefix(r"{ProgramFiles}\")
            .filter(|name| is_name(name))
            .ok_or_else(|| r"editor: folder has to be {ProgramFiles}\ and one name".into())
    }

    pub fn key(&self) -> Result<&str, String> {
        self.registry_key
            .strip_prefix(r"HKEY_LOCAL_MACHINE\")
            .filter(|key| key.contains('\\'))
            .ok_or_else(|| r"editor: registry_key has to begin with HKEY_LOCAL_MACHINE\".into())
    }
}

impl Presets {
    /// Vendor and product.
    pub fn below(&self) -> Result<&str, String> {
        self.folder
            .strip_prefix(r"{Documents}\VST3 Presets\")
            .filter(|below| below.split('\\').count() == 2 && below.split('\\').all(is_name))
            .ok_or_else(|| {
                r"presets: folder has to be {Documents}\VST3 Presets\<vendor>\<product>".into()
            })
    }
}

/// Names go into lists and into texts that Windows Installer formats.
fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '[', ']'])
}

pub fn read(file: &Path) -> Result<Description, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let description: Description =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    description.check()?;
    Ok(description)
}

impl Description {
    fn check(&self) -> Result<(), String> {
        let product = &self.product;
        if !is_name(&product.name) {
            return Err("product: name is not possible as the name of a folder".into());
        }
        if product.architectures != ["x64"] || product.scope != "machine" {
            return Err("product: only x64 and scope = \"machine\" are possible so far".into());
        }
        let documents = &self.documents;
        if !documents.files.contains(&product.license) {
            return Err("product: license has to be one of the documents".into());
        }
        if documents.folder != self.editor.folder {
            return Err("documents: the folder has to be that of the editor".into());
        }
        if self.editor.files.is_empty() || self.plugins.is_empty() {
            return Err("at least one plugin and one program are needed".into());
        }
        if let Some(jaws) = &self.jaws {
            let stem = |name: &str| Path::new(name).file_stem().map(|s| s.to_ascii_lowercase());
            // JAWS finds scripts by the name of the program
            if stem(&jaws.script) != stem(&jaws.program) {
                return Err("jaws: the script needs the name of the program".into());
            }
        }
        Ok(())
    }
}

/// The files that a pattern stands for. Only its last part may contain a star.
pub fn expand(root: &Path, pattern: &str) -> Result<Vec<PathBuf>, String> {
    let path = root.join(pattern);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut all = if let Some((start, end)) = name.split_once('*') {
        let folder = path.parent().unwrap_or(root);
        let entries = std::fs::read_dir(folder).map_err(|e| format!("{pattern}: {e}"))?;
        let mut all: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        all.retain(|path| {
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.len() >= start.len() + end.len() && n.starts_with(start) && n.ends_with(end)
            })
        });
        all
    } else {
        vec![path]
    };
    all.retain(|path| path.exists());
    all.sort();
    if all.is_empty() {
        return Err(format!("{pattern}: there is no such file"));
    }
    Ok(all)
}

/// All files in a folder, or the file itself, each with its path below the folder around it.
pub fn inside(path: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_name(n))
        .ok_or_else(|| format!("{}: this name is not possible", path.display()))?;
    if !path.is_dir() {
        return Ok(vec![(name.into(), path.into())]);
    }
    let mut all = Vec::new();
    let entries = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
    for entry in entries.flatten() {
        for (below, file) in inside(&entry.path())? {
            all.push((format!(r"{name}\{below}"), file));
        }
    }
    all.sort();
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: &str = include_str!("../../demo/product.toml");

    #[test]
    fn mistakes_are_found() {
        let check = |text: &str| {
            toml::from_str::<Description>(text)
                .map_err(|e| e.to_string())
                .and_then(|d| {
                    d.check()?;
                    d.editor.folder_name()?;
                    d.editor.key()?;
                    for plugin in &d.plugins {
                        plugin.directory()?;
                    }
                    d.presets.as_ref().map_or(Ok(""), |p| p.below()).map(|_| ())
                })
        };
        assert_eq!(check(DEMO), Ok(()));
        for (right, wrong) in [
            ("upgrade_code", "upgrade-code"),
            (r"{CommonProgramFiles}\CLAP", r"{ProgramFiles}\CLAP"),
            ("\"x64\"", "\"arm64\""),
            ("\"machine\"", "\"user\""),
            (r"HKEY_LOCAL_MACHINE\", r"HKEY_CURRENT_USER\"),
            (r"{Documents}\VST3 Presets\", r"{Documents}\"),
            (r"JAWS\Freshen Demo Editor.jss", r"JAWS\Other.jss"),
            ("license = \"LICENSE.txt\"", "license = \"OTHER.txt\""),
        ] {
            assert!(DEMO.contains(right), "{right}");
            assert!(check(&DEMO.replace(right, wrong)).is_err(), "{wrong}");
        }
    }
}
