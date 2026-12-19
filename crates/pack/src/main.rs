// SPDX-License-Identifier: MIT
//! Builds the MSI of a product from its description:
//! `freshen-pack <folder with product.toml> <output folder>`
//!
//! The program itself, `freshen-user.exe` and `freshen_guard.dll` have to be in the same folder. WiX is
//! taken from the variable `WIX_EXE` or from the path.

mod package;
mod product;
mod version;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(msi) => {
            println!("{}", msi.display());
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<PathBuf, String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, output] = &arguments[..] else {
        return Err("Usage: freshen-pack <folder with product.toml> <output folder>".into());
    };
    let show = |e: std::io::Error| e.to_string();
    let root = std::path::absolute(folder).map_err(show)?;
    let output = std::path::absolute(output).map_err(show)?;
    let description = product::read(&root.join("product.toml"))?;
    let name = &description.product.name;
    let tools = std::env::current_exe().map_err(show)?;
    let tools = tools.parent().unwrap_or(Path::new("."));
    let work = output.join(format!("{name} parts"));
    std::fs::create_dir_all(&work).map_err(show)?;

    let (sources, version) = package::write(&description, &root, tools, &work)?;
    let msi = output.join(format!("{name} {version} x64.msi").replace(' ', "-"));
    let wix = std::env::var_os("WIX_EXE").unwrap_or_else(|| "wix".into());
    let status = Command::new(wix)
        .arg("build")
        .args(sources)
        .args(["-arch", "x64", "-pdbtype", "none", "-acceptEula", "wix7"])
        .arg("-intermediatefolder")
        .arg(work.join("wix"))
        .arg("-out")
        .arg(&msi)
        .status()
        .map_err(|e| format!("WiX could not be started: {e}"))?;
    if !status.success() {
        return Err(format!("WiX failed: {status}"));
    }
    Ok(msi)
}
