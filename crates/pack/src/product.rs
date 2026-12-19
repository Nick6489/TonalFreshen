// SPDX-License-Identifier: MIT
//! The description of a product, as docs/product.md explains it.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub upgrade_code: String,
    pub website: String,
    /// Below `HKEY_LOCAL_MACHINE`, for the folder of the programs.
    pub registry_key: String,
    #[serde(default)]
    pub vst3: Vec<Entry>,
    #[serde(default)]
    pub clap: Vec<Entry>,
    /// Programs, such as an editor. They are checked for being in use.
    #[serde(default)]
    pub program: Vec<Entry>,
    /// Anything else beside the programs, such as the license.
    #[serde(default)]
    pub file: Vec<Entry>,
    pub jaws: Option<Jaws>,
    pub presets: Option<Presets>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub source: PathBuf,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jaws {
    pub scripts: Vec<PathBuf>,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presets {
    /// All `.vstpreset` files in it are taken.
    pub source: PathBuf,
    /// Vendor and product, below `VST3 Presets`.
    pub folder: String,
}

pub fn read(file: &Path, version: Option<String>) -> Result<Product, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut product: Product =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(version) = version {
        product.version = version;
    }
    product.check()?;
    Ok(product)
}

impl Product {
    fn check(&self) -> Result<(), String> {
        if self.id.is_empty() || !self.id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("id: use letters and digits only".into());
        }
        // Windows Installer compares three numbers, and each has a limit
        let numbers: Vec<Option<u32>> = self.version.split('.').map(|n| n.parse().ok()).collect();
        let is_valid = matches!(
            numbers[..],
            [Some(major), Some(minor), Some(patch)]
                if major <= 255 && minor <= 255 && patch <= 65535
        );
        if !is_valid {
            return Err(format!(
                "version {}: it needs three numbers, up to 255.255.65535. Windows Installer \
                 cannot tell apart versions that differ in anything else",
                self.version
            ));
        }
        if self.registry_key.starts_with('\\') || !self.registry_key.contains('\\') {
            return Err(r"registry-key: use a form such as Software\My Product".into());
        }
        let names = [&self.vst3, &self.clap, &self.program, &self.file];
        for entry in names.into_iter().flatten() {
            check_name(&entry.name)?;
        }
        Ok(())
    }
}

/// Names go into lists and into texts that Windows Installer formats.
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '[', ']']) {
        return Err(format!("\"{name}\" is not possible as a file name"));
    }
    Ok(())
}
