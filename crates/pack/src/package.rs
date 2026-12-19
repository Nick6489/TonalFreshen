// SPDX-License-Identifier: MIT
//! Writes the sources for WiX.

use crate::product::Product;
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

fn file_name(path: &Path) -> Result<String, String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| format!("{}: not a file", path.display()))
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
    /// `folder` is the identifier of a directory, and `path` what is below it.
    fn add(
        &mut self,
        folder: &str,
        path: &str,
        source: &Path,
        is_program: bool,
        inside: &str,
    ) -> Result<(), String> {
        let content = fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        self.count += 1;
        let (below, name) = path.rsplit_once('\\').unwrap_or(("", path));
        let below = if below.is_empty() {
            String::new()
        } else {
            format!(" Subdirectory=\"{}\"", xml(below))
        };
        self.components.push_str(&format!(
            "      <Component Id=\"File{n}\" Directory=\"{folder}\"{below}>\n        \
             <File Id=\"File{n}\" Source=\"{}\" Name=\"{}\" KeyPath=\"yes\" />\n{inside}      \
             </Component>\n",
            xml(&source.display().to_string()),
            xml(name),
            n = self.count,
        ));
        if is_program {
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

pub fn write(
    product: &Product,
    root: &Path,
    tools: &Path,
    work: &Path,
) -> Result<Vec<PathBuf>, String> {
    let show = |e: std::io::Error| e.to_string();
    let mut files = Files::default();
    for entry in &product.vst3 {
        let path = format!(r"{0}.vst3\Contents\x86_64-win\{0}.vst3", entry.name);
        files.add("VST3FOLDER", &path, &root.join(&entry.source), true, "")?;
    }
    for entry in &product.clap {
        let path = format!("{}.clap", entry.name);
        files.add("CLAPFOLDER", &path, &root.join(&entry.source), true, "")?;
    }
    for entry in &product.program {
        let source = root.join(&entry.source);
        files.add("INSTALLFOLDER", &entry.name, &source, true, "")?;
    }
    for entry in &product.file {
        let source = root.join(&entry.source);
        files.add("INSTALLFOLDER", &entry.name, &source, false, "")?;
    }

    let mut scripts = Vec::new();
    for script in product.jaws.iter().flat_map(|jaws| &jaws.scripts) {
        let name = file_name(script)?;
        let path = format!(r"scripts\{name}");
        files.add("INSTALLFOLDER", &path, &root.join(script), false, "")?;
        scripts.push(name);
    }
    let mut presets = Vec::new();
    if let Some(source) = &product.presets {
        let folder = root.join(&source.source);
        let list = fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut list: Vec<PathBuf> = list.flatten().map(|entry| entry.path()).collect();
        list.retain(|path| path.extension().is_some_and(|e| e == "vstpreset"));
        list.sort();
        if list.is_empty() {
            return Err(format!("{}: no presets", folder.display()));
        }
        for preset in list {
            let name = file_name(&preset)?;
            files.add(
                "INSTALLFOLDER",
                &format!(r"presets\{name}"),
                &preset,
                false,
                "",
            )?;
            presets.push(name);
        }
    }

    let config = UserConfig {
        id: &product.id,
        name: &product.name,
        version: &product.version,
        jaws_reason: product.jaws.as_ref().map_or("", |j| &j.reason),
        jaws_scripts: scripts,
        presets,
        preset_folder: product.presets.as_ref().map_or("", |p| &p.folder),
    };
    let config = toml::to_string(&config).map_err(|e| e.to_string())?;
    let config_file = work.join("user-setup.toml");
    fs::write(&config_file, config).map_err(show)?;
    files.add("INSTALLFOLDER", "user-setup.toml", &config_file, false, "")?;
    let license = work.join("Tonal Freshen License.txt");
    fs::write(&license, LICENSE).map_err(show)?;
    files.add(
        "INSTALLFOLDER",
        "Tonal Freshen License.txt",
        &license,
        false,
        "",
    )?;

    let setup = format!("{} User Setup.exe", product.name);
    let shortcut = format!(
        "        <Shortcut Id=\"UserSetup\" Directory=\"ProgramMenuFolder\" Name=\"{name} User \
         Setup\" Description=\"Sets up JAWS scripts and presets of {name} for your user account\" \
         WorkingDirectory=\"INSTALLFOLDER\" />\n",
        name = xml(&product.name)
    );
    let user = tools.join("freshen-user.exe");
    files.add("INSTALLFOLDER", &setup, &user, true, &shortcut)?;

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
        id = product.id,
        name = xml(&product.name),
        publisher = xml(&product.publisher),
        version = product.version,
        upgrade_code = xml(&product.upgrade_code),
        website = xml(&product.website),
        registry_key = xml(&product.registry_key),
        guard = xml(&tools.join("freshen_guard.dll").display().to_string()),
        reason = xml(product
            .jaws
            .as_ref()
            .map(|j| j.reason.as_str())
            .filter(|r| !r.is_empty())
            .unwrap_or("None")),
        setup = xml(&setup),
        in_use = xml(&in_use.join("|")),
        hashes = xml(&files.hashes.join("|")),
        components = files.components,
    );
    let (package, dialogs) = (work.join("package.wxs"), work.join("dialogs.wxs"));
    fs::write(&package, source).map_err(show)?;
    fs::write(&dialogs, DIALOGS).map_err(show)?;
    Ok(vec![package, dialogs])
}
