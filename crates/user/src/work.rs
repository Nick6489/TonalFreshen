// SPDX-License-Identifier: MIT
//! Brings a user's files in line with the installed version, or removes them.

use crate::config::Config;
use crate::store::Store;
use freshen_jaws::owned::{self, Owned, State};
use freshen_jaws::{Outcome, Target};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Places {
    /// Roaming application data.
    pub roaming: PathBuf,
    pub documents: PathBuf,
}

/// What to do about JAWS.
#[derive(Clone, Copy, PartialEq)]
pub enum Jaws {
    /// As the user chose before, and otherwise yes.
    AsBefore,
    Yes,
    No,
}

#[derive(Default)]
pub struct Report {
    pub lines: Vec<String>,
    pub has_failed: bool,
}

impl Report {
    fn say(&mut self, line: String) {
        self.lines.push(line);
    }
    fn fail(&mut self, line: String) {
        self.lines.push(line);
        self.has_failed = true;
    }
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

pub struct Work<'a> {
    pub config: &'a Config,
    /// Where the product is installed.
    pub source: &'a Path,
    pub places: &'a Places,
    pub targets: Vec<Target>,
    pub store: &'a mut Store,
}

pub fn title(target: &Target) -> String {
    let language = match target.language.as_str() {
        "enu" => "English (US)",
        "eng" => "English (UK)",
        "deu" => "German",
        "fra" => "French",
        "esn" | "esp" => "Spanish",
        "ita" => "Italian",
        "ptb" => "Portuguese (Brazil)",
        other => other,
    };
    format!("JAWS {}, {language}", target.version)
}

impl Work<'_> {
    pub fn apply(&mut self, jaws: Jaws) -> Report {
        let mut report = Report::default();
        if !self.config.jaws_scripts.is_empty() {
            let stored = match jaws {
                Jaws::AsBefore => Ok(()),
                Jaws::Yes => self.store.set_declined("", false),
                Jaws::No => self.store.set_declined("", true),
            };
            if let Err(e) = stored {
                report.fail(format!("Your choice could not be saved: {e}"));
            }
            for target in self.targets.clone() {
                let is_wanted =
                    !self.store.is_declined("") && !self.store.is_declined(&target.id());
                self.scripts(&target, is_wanted, &mut report);
            }
        }
        self.remove_old_scripts(&mut report);
        self.presets(&mut report);
        report
    }

    /// Installs or removes the scripts of one version and language.
    pub fn scripts(&mut self, target: &Target, is_wanted: bool, report: &mut Report) {
        let title = title(target);
        if is_wanted && !target.is_ready() {
            report.say(format!(
                "{title}: start this JAWS once, then set up the scripts from the Start menu."
            ));
            return;
        }
        for name in &self.config.jaws_scripts {
            let outcome = if is_wanted {
                match fs::read(self.source.join("JAWS").join(name)) {
                    Ok(source) => freshen_jaws::install(target, name, &source, self.store),
                    Err(e) => Outcome::Failed(e.to_string()),
                }
            } else {
                freshen_jaws::remove(&target.folder, name, self.store)
            };
            match outcome {
                Outcome::Installed => report.say(format!("{title}: scripts installed.")),
                Outcome::Unchanged if is_wanted => {
                    report.say(format!("{title}: scripts are up to date."));
                }
                Outcome::Unchanged => report.say(format!("{title}: no scripts, as you chose.")),
                Outcome::Removed => report.say(format!("{title}: scripts removed.")),
                Outcome::Kept => report.say(format!(
                    "{title}: your own version of \"{name}\" was left as it is."
                )),
                Outcome::Failed(why) => report.fail(format!("{title}: the scripts failed. {why}")),
            }
        }
    }

    /// Scripts that an earlier version of the product had and this one does not.
    fn remove_old_scripts(&mut self, report: &mut Report) {
        for file in self.store.files() {
            let Some((folder, name)) = script(&file) else {
                continue;
            };
            if !self.config.jaws_scripts.iter().any(|n| n == name)
                && let Outcome::Failed(why) = freshen_jaws::remove(folder, name, self.store)
            {
                report.fail(format!("\"{name}\" could not be removed: {why}"));
            }
        }
    }

    fn preset_folder(&self) -> PathBuf {
        let root = self.places.documents.join("VST3 Presets");
        root.join(&self.config.preset_folder)
    }

    fn presets(&mut self, report: &mut Report) {
        let folder = self.preset_folder();
        let wanted: Vec<PathBuf> = self.config.presets.iter().map(|n| folder.join(n)).collect();
        for file in self.store.files() {
            if is_preset(&file) && !wanted.contains(&file) {
                self.remove_preset(&file, report);
            }
        }
        if wanted.is_empty() {
            return;
        }
        if let Err(e) = fs::create_dir_all(&folder) {
            report.fail(format!("VST3 presets: {}: {e}", folder.display()));
            return;
        }
        let (mut kept, mut failure) = (0, None);
        for (file, name) in wanted.iter().zip(&self.config.presets) {
            let written =
                fs::read(self.source.join("VST3 Presets").join(name)).and_then(|content| {
                    match owned::state(file, Some(&content), self.store) {
                        State::Current => Ok(()),
                        State::Foreign => {
                            kept += 1;
                            Ok(())
                        }
                        State::Missing | State::Old => {
                            fs::write(file, &content)?;
                            self.store.remember(file, &content)
                        }
                    }
                });
            if let Err(e) = written {
                failure = Some(format!("{name}: {e}"));
            }
        }
        match failure {
            Some(why) => report.fail(format!("VST3 presets: some are missing. {why}")),
            None => report.say("VST3 presets: installed.".into()),
        }
        if kept > 0 {
            report.say(format!(
                "VST3 presets: {kept} that you have changed were left as they are."
            ));
        }
    }

    fn remove_preset(&mut self, file: &Path, report: &mut Report) {
        if owned::state(file, None, self.store) == State::Old
            && let Err(e) = fs::remove_file(file)
        {
            report.fail(format!("{}: {e}", file.display()));
            return;
        }
        self.store.forget(file);
    }

    /// Removes everything that is ours and unchanged.
    pub fn remove(&mut self) -> Report {
        let mut report = Report::default();
        for file in self.store.files() {
            if let Some((folder, name)) = script(&file) {
                match freshen_jaws::remove(folder, name, self.store) {
                    Outcome::Failed(why) => report.fail(why),
                    Outcome::Kept => {
                        report.say(format!("Your own version was kept: {}", file.display()));
                    }
                    _ => {}
                }
            } else if is_preset(&file) {
                self.remove_preset(&file, &mut report);
            }
        }
        // both only if they are empty
        let folder = self.preset_folder();
        if !self.config.preset_folder.is_empty() && fs::remove_dir(&folder).is_ok() {
            let _ = fs::remove_dir(folder.parent().unwrap_or(&folder));
        }
        if !report.has_failed {
            report.say("JAWS scripts and presets of this user: removed.".into());
        }
        report
    }
}

fn has_extension(file: &Path, extension: &str) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

fn is_preset(file: &Path) -> bool {
    has_extension(file, "vstpreset")
}

fn script(file: &Path) -> Option<(&Path, &str)> {
    if !has_extension(file, "jss") {
        return None;
    }
    Some((file.parent()?, file.file_name()?.to_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_follow_the_version_and_spare_the_users_own() {
        let root = std::env::temp_dir().join(format!("freshen-work-{}", std::process::id()));
        let source = root.join("program");
        fs::create_dir_all(source.join("VST3 Presets")).unwrap();
        for name in ["A", "B"] {
            let file = source
                .join("VST3 Presets")
                .join(format!("{name}.vstpreset"));
            fs::write(file, name).unwrap();
        }
        let places = Places {
            roaming: root.join("roaming"),
            documents: root.join("documents"),
        };
        let id = format!("Test {}", std::process::id());
        let mut store = Store::open(&id).unwrap();
        let config = |presets: &[&str]| Config {
            presets: presets.iter().map(|p| format!("{p}.vstpreset")).collect(),
            preset_folder: r"Vendor\Product".into(),
            ..Config::default()
        };
        let (both, one) = (config(&["A", "B"]), config(&["A"]));
        let folder = root.join(r"documents\VST3 Presets\Vendor\Product");
        let mut run = |config: &Config, is_removal: bool| {
            let mut work = Work {
                config,
                source: &source,
                places: &places,
                targets: Vec::new(),
                store: &mut store,
            };
            let report = if is_removal {
                work.remove()
            } else {
                work.apply(Jaws::AsBefore)
            };
            assert!(!report.has_failed, "{}", report.text());
        };
        run(&both, false);
        assert!(folder.join("A.vstpreset").exists() && folder.join("B.vstpreset").exists());
        run(&one, false);
        assert!(!folder.join("B.vstpreset").exists());
        fs::write(folder.join("A.vstpreset"), "changed").unwrap();
        fs::write(folder.join("Mine.vstpreset"), "mine").unwrap();
        run(&one, false);
        run(&one, true);
        assert_eq!(fs::read(folder.join("A.vstpreset")).unwrap(), b"changed");
        assert!(folder.join("Mine.vstpreset").exists());
        fs::remove_dir_all(&folder).unwrap();
        run(&both, false);
        run(&both, true);
        assert!(!folder.parent().unwrap().exists());
        store.close(&id);
        fs::remove_dir_all(root).unwrap();
    }
}
