// SPDX-License-Identifier: MIT
//! Finds installations of JAWS, and installs, updates and removes scripts for the signed-in user.
//!
//! Knows nothing of Windows Installer or of any product, so it can be used alone.

pub mod owned;

use owned::{Owned, State};
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

/// An installed version of JAWS.
#[derive(Debug, Clone, PartialEq)]
pub struct Installation {
    /// As JAWS names its folders, such as `2027`.
    pub version: String,
    /// The script compiler of this version.
    pub compiler: PathBuf,
    /// The languages that were set up, such as `enu`.
    pub languages: Vec<String>,
}

/// A folder that takes scripts: one version in one language, for one user.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub version: String,
    pub language: String,
    pub compiler: PathBuf,
    pub folder: PathBuf,
}

impl Target {
    /// Names the target in stored settings, such as `2027\enu`.
    pub fn id(&self) -> String {
        format!("{}\\{}", self.version, self.language)
    }

    /// JAWS creates the folder when this user starts it for the first time, and may take over the
    /// settings of an older version then. Creating it ourselves could prevent that.
    pub fn is_ready(&self) -> bool {
        self.folder.is_dir()
    }
}

/// All versions that are really there. Uninstalled ones leave registry keys and folders behind, so
/// neither is enough: the compiler must exist.
pub fn installations() -> Vec<Installation> {
    let mut all: Vec<Installation> = Vec::new();
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(r"SOFTWARE\Freedom Scientific\JAWS", KEY_READ | view)
        else {
            continue;
        };
        for version in root.enum_keys().flatten() {
            let Ok(key) = root.open_subkey_with_flags(&version, KEY_READ | view) else {
                continue;
            };
            let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
            let target = text("Target");
            let compiler = Path::new(&target).join("scompile.exe");
            if target.is_empty() || !compiler.is_file() || all.iter().any(|i| i.version == version)
            {
                continue;
            }
            let languages = languages(&text("SetupLanguages"), &text("PrimaryLanguage"));
            all.push(Installation {
                version,
                compiler,
                languages,
            });
        }
    }
    all.sort_by(|a, b| a.version.cmp(&b.version));
    all
}

fn languages(setup: &str, primary: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for word in format!("{primary} {setup}").split(|c: char| !c.is_ascii_alphanumeric()) {
        let word = word.to_ascii_lowercase();
        if word.len() == 3 && !all.contains(&word) {
            all.push(word);
        }
    }
    all
}

/// Where a user's scripts go, given the folder of their roaming application data.
pub fn targets(installations: &[Installation], roaming: &Path) -> Vec<Target> {
    let mut all = Vec::new();
    for i in installations {
        for language in &i.languages {
            all.push(Target {
                version: i.version.clone(),
                language: language.clone(),
                compiler: i.compiler.clone(),
                folder: roaming
                    .join(r"Freedom Scientific\JAWS")
                    .join(&i.version)
                    .join("Settings")
                    .join(language),
            });
        }
    }
    all
}

/// What became of a script.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Installed,
    Unchanged,
    Removed,
    /// Not ours, or changed by the user. It was left alone.
    Kept,
    /// Nothing changed.
    Failed(String),
}

/// Installs one script and compiles it. `name` is the file name, such as `My Program.jss`.
/// If anything fails, the folder is as it was before.
pub fn install(target: &Target, name: &str, source: &[u8], owned: &mut dyn Owned) -> Outcome {
    let script = target.folder.join(name);
    let binary = script.with_extension("jsb");
    let state = owned::state(&script, Some(source), owned);
    let has_binary = binary.exists();
    match state {
        State::Foreign => return Outcome::Kept,
        // somebody else's compiled script without its source
        State::Missing if has_binary && !owned.contains(&binary) => return Outcome::Kept,
        State::Current if has_binary && owned.contains(&binary) => return Outcome::Unchanged,
        _ => {}
    }
    let before = (fs::read(&script).ok(), fs::read(&binary).ok());
    match write_and_compile(target, &script, &binary, source) {
        Ok(compiled) => {
            let stored = owned
                .remember(&script, source)
                .and_then(|()| owned.remember(&binary, &compiled));
            match stored {
                Ok(()) => Outcome::Installed,
                Err(e) => {
                    restore(&script, before.0);
                    restore(&binary, before.1);
                    Outcome::Failed(format!("the installation could not be recorded: {e}"))
                }
            }
        }
        Err(e) => {
            restore(&script, before.0);
            restore(&binary, before.1);
            Outcome::Failed(e)
        }
    }
}

fn restore(file: &Path, content: Option<Vec<u8>>) {
    let _ = match content {
        Some(content) => fs::write(file, content),
        None => fs::remove_file(file),
    };
}

fn write_and_compile(
    target: &Target,
    script: &Path,
    binary: &Path,
    source: &[u8],
) -> Result<Vec<u8>, String> {
    fs::write(script, source).map_err(|e| format!("{} : {e}", script.display()))?;
    // Only a new file proves success. The compiler does not promise an exit code.
    match fs::remove_file(binary) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{} : {e}", binary.display()));
        }
        _ => {}
    }
    let said = compile(&target.compiler, script)?;
    match fs::read(binary) {
        Ok(content) if !content.is_empty() => Ok(content),
        _ => Err(format!("the JAWS script compiler reported: {said}")),
    }
}

const PATIENCE: Duration = Duration::from_secs(60);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The compiler accepts a script only under its real name and inside the settings folder.
fn compile(compiler: &Path, script: &Path) -> Result<String, String> {
    let error = |e: io::Error| format!("the JAWS script compiler could not run: {e}");
    static RUN: AtomicU32 = AtomicU32::new(0);
    let run = RUN.fetch_add(1, Relaxed);
    let log = format!("freshen-scompile-{}-{run}.txt", std::process::id());
    let log = std::env::temp_dir().join(log);
    let output = fs::File::create(&log).map_err(error)?;
    let errors = output.try_clone().map_err(error)?;
    let mut child = Command::new(compiler)
        .arg(script)
        .current_dir(script.parent().unwrap_or(Path::new(".")))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .spawn()
        .map_err(error)?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(error)? {
            break Ok(status);
        }
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            break Err("the JAWS script compiler did not finish within a minute".to_string());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = fs::read(&log).unwrap_or_default();
    let _ = fs::remove_file(&log);
    let text = String::from_utf8_lossy(&text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    status.map(|s| format!("{s}. {text}"))
}

/// Removes a script that [`install`] put there, unless the user has changed it.
pub fn remove(folder: &Path, name: &str, owned: &mut dyn Owned) -> Outcome {
    let script = folder.join(name);
    let binary = script.with_extension("jsb");
    if !owned.contains(&script) && !owned.contains(&binary) {
        return if script.exists() {
            Outcome::Kept
        } else {
            Outcome::Unchanged
        };
    }
    if owned::state(&script, None, owned) == State::Foreign {
        // it belongs to the user from now on
        owned.forget(&script);
        owned.forget(&binary);
        return Outcome::Kept;
    }
    for file in [&binary, &script] {
        match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Outcome::Failed(format!("{} : {e}", file.display()));
            }
            _ => owned.forget(file),
        }
    }
    Outcome::Removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use owned::Memory;

    #[test]
    fn languages_are_found_in_any_list() {
        assert_eq!(languages("enu", "enu"), ["enu"]);
        assert_eq!(languages("ENU,deu;fra", "deu"), ["deu", "enu", "fra"]);
        assert!(languages("", "").is_empty());
    }

    /// A folder like that of JAWS, and a compiler that is the fake one if `works`.
    fn target(name: &str, works: bool) -> Target {
        let root = std::env::temp_dir().join(format!("freshen-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = root.join(r"JAWS\2099\Settings\enu");
        fs::create_dir_all(&folder).unwrap();
        let compiler = root.join("scompile.cmd");
        // a batch file is enough here. examples/fake_scompile.rs is stricter
        let script = if works {
            "@copy /y %1 \"%~dpn1.jsb\" >nul\r\n"
        } else {
            "@echo Unknown function\r\n@exit /b 1\r\n"
        };
        fs::write(&compiler, script).unwrap();
        Target {
            version: "2099".into(),
            language: "enu".into(),
            compiler,
            folder,
        }
    }

    const NAME: &str = "My Program.jss";

    #[test]
    fn install_update_and_remove() {
        let t = target("cycle", true);
        let mut owned = Memory::default();
        let (script, binary) = (t.folder.join(NAME), t.folder.join("My Program.jsb"));
        assert_eq!(install(&t, NAME, b"one", &mut owned), Outcome::Installed);
        assert!(binary.exists());
        assert_eq!(install(&t, NAME, b"one", &mut owned), Outcome::Unchanged);
        // repair
        fs::remove_file(&binary).unwrap();
        assert_eq!(install(&t, NAME, b"one", &mut owned), Outcome::Installed);
        assert_eq!(install(&t, NAME, b"two", &mut owned), Outcome::Installed);
        assert_eq!(fs::read(&binary).unwrap(), b"two");
        assert_eq!(remove(&t.folder, NAME, &mut owned), Outcome::Removed);
        assert!(!script.exists() && !binary.exists() && owned.0.is_empty());
    }

    #[test]
    fn what_the_user_wrote_stays() {
        let t = target("foreign", true);
        let mut owned = Memory::default();
        let script = t.folder.join(NAME);
        fs::write(&script, "theirs").unwrap();
        assert_eq!(install(&t, NAME, b"ours", &mut owned), Outcome::Kept);
        assert_eq!(remove(&t.folder, NAME, &mut owned), Outcome::Kept);
        assert_eq!(fs::read(&script).unwrap(), b"theirs");
        // only a compiled one
        fs::rename(&script, script.with_extension("jsb")).unwrap();
        assert_eq!(install(&t, NAME, b"ours", &mut owned), Outcome::Kept);
        assert!(!script.exists());
        fs::remove_file(script.with_extension("jsb")).unwrap();
        // ours, edited later
        assert_eq!(install(&t, NAME, b"ours", &mut owned), Outcome::Installed);
        fs::write(&script, "ours, edited").unwrap();
        assert_eq!(install(&t, NAME, b"newer", &mut owned), Outcome::Kept);
        assert_eq!(remove(&t.folder, NAME, &mut owned), Outcome::Kept);
        assert_eq!(fs::read(&script).unwrap(), b"ours, edited");
        assert!(script.with_extension("jsb").exists());
    }

    #[test]
    fn the_same_script_put_there_by_hand_is_taken_over() {
        let t = target("adopt", true);
        let mut owned = Memory::default();
        fs::write(t.folder.join(NAME), "a\nb\n").unwrap();
        fs::write(t.folder.join("My Program.jsb"), "old").unwrap();
        let outcome = install(&t, NAME, b"a\r\nb\r\n", &mut owned);
        assert_eq!(outcome, Outcome::Installed);
        assert_eq!(remove(&t.folder, NAME, &mut owned), Outcome::Removed);
    }

    #[test]
    fn a_failed_compilation_changes_nothing() {
        let good = target("failed", true);
        let mut owned = Memory::default();
        install(&good, NAME, b"one", &mut owned);
        let bad = Target {
            compiler: target("failed-compiler", false).compiler,
            ..good.clone()
        };
        let Outcome::Failed(why) = install(&bad, NAME, b"two", &mut owned) else {
            panic!("it must fail");
        };
        assert!(why.contains("Unknown function"), "{why}");
        assert_eq!(fs::read(good.folder.join(NAME)).unwrap(), b"one");
        assert_eq!(
            fs::read(good.folder.join("My Program.jsb")).unwrap(),
            b"one"
        );
        assert_eq!(install(&good, NAME, b"one", &mut owned), Outcome::Unchanged);
    }
}
