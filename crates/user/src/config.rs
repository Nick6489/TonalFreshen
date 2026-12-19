// SPDX-License-Identifier: MIT
//! What the packaging tool writes beside this program for each product.

use serde::Deserialize;
use std::path::{Path, PathBuf};

const FILE: &str = "user-setup.toml";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    /// Never changes. The record of installed files is kept under it.
    pub id: String,
    pub name: String,
    pub version: String,
    /// What JAWS users miss without the scripts.
    #[serde(default)]
    pub jaws_reason: String,
    /// File names in the folder `JAWS`.
    #[serde(default)]
    pub jaws_scripts: Vec<String>,
    /// File names in the folder `VST3 Presets`.
    #[serde(default)]
    pub presets: Vec<String>,
    /// Vendor and product, below `VST3 Presets`.
    #[serde(default)]
    pub preset_folder: String,
}

pub fn load() -> Result<(Config, PathBuf), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = program.parent().unwrap_or(Path::new("."));
    let file = folder.join(FILE);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let config = toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok((config, folder.into()))
}
