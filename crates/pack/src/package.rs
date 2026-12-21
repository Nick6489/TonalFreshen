// SPDX-License-Identifier: MIT
//! Writes the sources for WiX.

use crate::product::{self, Description};
use crate::version;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const DIALOGS: &str = include_str!("dialogs.wxs");
const LICENSE: &str = include_str!("../../../LICENSE");

/// What the setup for the user reads. `crates/user/src/config.rs` is the other end.
#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct UserConfig<'a> {
    id: &'a str,
    name: &'a str,
    version: &'a str,
    jaws_reason: &'a str,
    jaws_scripts: Vec<String>,
    presets: Vec<String>,
    preset_folder: &'a str,
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Default)]
struct Files {
    components: String,
    /// Paths as Windows Installer formats them, of everything that a program may hold open.
    programs: Vec<String>,
    hashes: Vec<String>,
    count: usize,
}

impl Files {
    /// `folder` is the identifier of a directory, and `path` what is below it. `more` goes into the
    /// file, because a shortcut opens what it is written in: in the component, that is only the folder.
    fn add(&mut self, folder: &str, path: &str, source: &Path, more: &str) -> Result<(), String> {
        self.count += 1;
        let (below, name) = path.rsplit_once('\\').unwrap_or(("", path));
        let below = if below.is_empty() {
            String::new()
        } else {
            format!(" Subdirectory=\"{}\"", xml(below))
        };
        self.components.push_str(&format!(
            "      <Component Id=\"File{n}\" Directory=\"{folder}\"{below}>\n        \
             <File Id=\"File{n}\" Source=\"{}\" Name=\"{}\" KeyPath=\"yes\">\n{more}        </File>\n      \
             </Component>\n",
            xml(&source.display().to_string()),
            xml(name),
            n = self.count,
        ));
        let mut start = [0; 2];
        let content = fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        start.copy_from_slice(content.get(..2).unwrap_or(&[0; 2]));
        // programs and libraries of any extension
        if &start == b"MZ" {
            let full = format!("[{folder}]{path}");
            let hash: String = Sha256::digest(&content)[..8]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            self.hashes.push(format!("{full}*{hash}"));
            self.programs.push(full);
        }
        Ok(())
    }
}

/// A name in the start menu.
fn shortcut(id: &str, name: &str, description: &str) -> String {
    format!(
        "          <Shortcut Id=\"{id}\" Directory=\"ProgramMenuFolder\" Name=\"{}\" \
         Description=\"{}\" WorkingDirectory=\"INSTALLFOLDER\" />\n",
        xml(name),
        xml(description)
    )
}

/// The sources and the version.
pub fn write(
    description: &Description,
    root: &Path,
    tools: &Path,
    work: &Path,
) -> Result<(Vec<PathBuf>, String), String> {
    let show = |e: std::io::Error| e.to_string();
    let (product, editor) = (&description.product, &description.editor);
    let mut files = Files::default();
    // everything that has to be of one version
    let mut parts: Vec<PathBuf> = Vec::new();

    for plugin in &description.plugins {
        let directory = plugin.directory()?;
        for pattern in &plugin.files {
            for path in product::expand(root, pattern)? {
                for (below, file) in product::inside(&path)? {
                    let before = files.programs.len();
                    files.add(directory, &below, &file, "")?;
                    if files.programs.len() > before {
                        parts.push(file);
                    }
                }
            }
        }
    }
    let mut menu = editor
        .start_menu
        .as_ref()
        .map(|name| shortcut("Editor", name, &format!("The editor of {}", product.name)));
    for pattern in &editor.files {
        for path in product::expand(root, pattern)? {
            for (below, file) in product::inside(&path)? {
                let menu = menu.take().unwrap_or_default();
                files.add("INSTALLFOLDER", &below, &file, &menu)?;
                parts.push(file);
            }
        }
    }
    let mut versions = Vec::new();
    for file in &parts {
        versions.push((version::of(file)?, file));
    }
    let version = versions[0].0.clone();
    if let Some((other, file)) = versions.iter().find(|(v, _)| *v != version) {
        return Err(format!(
            "{} is version {other}, and {} is version {version}. All parts have to be of the same one",
            file.display(),
            versions[0].1.display()
        ));
    }

    for pattern in &description.documents.files {
        for path in product::expand(root, pattern)? {
            for (below, file) in product::inside(&path)? {
                files.add("INSTALLFOLDER", &below, &file, "")?;
            }
        }
    }

    let mut scripts = Vec::new();
    if let Some(jaws) = &description.jaws {
        for (name, file) in product::inside(&root.join(&jaws.script))? {
            files.add("INSTALLFOLDER", &format!(r"JAWS\{name}"), &file, "")?;
            scripts.push(name);
        }
    }
    let mut presets = Vec::new();
    for pattern in description.presets.iter().flat_map(|p| &p.files) {
        for path in product::expand(root, pattern)? {
            for (name, file) in product::inside(&path)? {
                files.add("INSTALLFOLDER", &format!(r"VST3 Presets\{name}"), &file, "")?;
                presets.push(name);
            }
        }
    }

    let reason = description.jaws.as_ref().map_or("", |j| &j.reason);
    let config = UserConfig {
        id: &product.name,
        name: &product.name,
        version: &version,
        jaws_reason: reason,
        jaws_scripts: scripts,
        presets,
        preset_folder: match &description.presets {
            Some(presets) => presets.below()?,
            None => "",
        },
    };
    let config = toml::to_string(&config).map_err(|e| e.to_string())?;
    for (name, text) in [
        ("user-setup.toml", config.as_str()),
        ("Tonal Freshen License.txt", LICENSE),
    ] {
        let file = work.join(name);
        fs::write(&file, text).map_err(show)?;
        files.add("INSTALLFOLDER", name, &file, "")?;
    }
    let setup = format!("{} User Setup.exe", product.name);
    let menu = shortcut(
        "UserSetup",
        &format!("{} User Setup", product.name),
        &format!(
            "Sets up JAWS scripts and presets of {} for your user account",
            product.name
        ),
    );
    files.add(
        "INSTALLFOLDER",
        &setup,
        &tools.join("freshen-user.exe"),
        &menu,
    )?;

    // a folder chosen earlier may differ from the one for this version
    let mut in_use = files.programs.clone();
    in_use.extend(
        files
            .programs
            .iter()
            .filter_map(|p| p.strip_prefix("[INSTALLFOLDER]"))
            .map(|p| format!("[FRESHEN_OLD_FOLDER]{p}")),
    );
    let source = format!(
        include_str!("package.wxs"),
        name = xml(&product.name),
        publisher = xml(&product.publisher),
        version = version,
        upgrade_code = xml(&product.upgrade_code),
        website = xml(&product.website),
        folder = xml(editor.folder_name()?),
        registry_key = xml(editor.key()?),
        registry_value = xml(&editor.registry_value),
        guard = xml(&tools.join("freshen_guard.dll").display().to_string()),
        // a property cannot be empty
        reason = xml(if reason.is_empty() { "-" } else { reason }),
        // without scripts, nothing about JAWS is offered
        has_scripts = if description.jaws.is_some() {
            "yes"
        } else {
            "no"
        },
        setup = xml(&setup),
        in_use = xml(&in_use.join("|")),
        hashes = xml(&files.hashes.join("|")),
        components = files.components,
    );
    let (package, dialogs) = (work.join("package.wxs"), work.join("dialogs.wxs"));
    fs::write(&package, source).map_err(show)?;
    fs::write(&dialogs, DIALOGS).map_err(show)?;
    Ok((vec![package, dialogs], version))
}
