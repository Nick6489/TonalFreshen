// SPDX-License-Identifier: MIT
//! Sets up what belongs to one user: JAWS scripts and VST3 presets.
//!
//! Without arguments it shows a dialog. The installer calls it with one of these:
//!
//! - `apply`, `apply jaws`, `apply no-jaws`: installs or updates, with the choice about JAWS
//! - `remove`: removes everything that the user has not changed
//! - `status`: prints what it finds, and changes nothing
//!
//! Exit codes: 0 is success, 1 is a failure, 2 means that there was no signed-in user to do it for.
#![windows_subsystem = "windows"]

mod config;
mod dialog;
mod identity;
mod store;
mod work;

use config::Config;
use freshen_jaws::owned::Owned;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use store::Store;
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};
use work::{Jaws, Places, Report, Work, title};

const SKIPPED: u8 = 2;

/// Prints a line. If nobody listens any more, that is no reason to stop.
macro_rules! say {
    ($($text:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($text)*);
    }};
}

struct App {
    config: Config,
    source: PathBuf,
    places: Places,
    store: Store,
}

impl App {
    fn open() -> Result<Self, String> {
        let (config, source) = config::load()?;
        let store = Store::open(&config.id).map_err(|e| format!("The registry: {e}"))?;
        Ok(Self {
            config,
            source,
            places: identity::places()?,
            store,
        })
    }

    fn work(&mut self) -> Work<'_> {
        Work {
            targets: freshen_jaws::targets(&freshen_jaws::installations(), &self.places.roaming),
            config: &self.config,
            source: &self.source,
            places: &self.places,
            store: &mut self.store,
        }
    }
}

fn main() -> ExitCode {
    // SAFETY: has no conditions. Started from a console, the output goes there if nothing else
    // takes it.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments) {
        Ok(code) => ExitCode::from(code),
        Err(why) => {
            say!("{why}");
            if arguments.is_empty() {
                let _ = dialog::choose("Setup", "This did not work", &why, &[], true);
            }
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[&str]) -> Result<u8, String> {
    let jaws = match arguments {
        [] | ["remove" | "status" | "apply"] => Jaws::AsBefore,
        ["apply", "jaws"] => Jaws::Yes,
        ["apply", "no-jaws"] => Jaws::No,
        _ => return Err("Usage: apply [jaws | no-jaws], remove, or status".into()),
    };
    if arguments == ["status"] {
        return status();
    }
    if let Some(why) = identity::objection()? {
        let text = format!("Nothing was set up for a user, because {why}.");
        say!("{text}");
        if arguments.is_empty() {
            dialog::choose("Setup", "Nothing was set up", &text, &[], true)?;
        }
        return Ok(SKIPPED);
    }
    if let Some(code) = identity::run_without_elevation()? {
        return Ok(u8::try_from(code).unwrap_or(1));
    }
    let mut app = App::open()?;
    if arguments.is_empty() {
        return window(&mut app);
    }
    let is_removal = arguments == ["remove"];
    let report = if is_removal {
        app.work().remove()
    } else {
        app.work().apply(jaws)
    };
    if is_removal {
        app.store.close(&app.config.id);
    } else {
        app.store.set_result(&report.text());
    }
    say!("{}", report.text());
    Ok(u8::from(report.has_failed))
}

fn status() -> Result<u8, String> {
    match identity::objection()? {
        Some(why) => say!("No user to set up: {why}"),
        None => say!("The signed-in user can be set up"),
    }
    let places = identity::places()?;
    say!("Documents: {}", places.documents.display());
    for target in freshen_jaws::targets(&freshen_jaws::installations(), &places.roaming) {
        let ready = if target.is_ready() {
            "ready"
        } else {
            "this user never started it"
        };
        say!("{}: {} ({ready})", title(&target), target.folder.display());
        say!("  compiler: {}", target.compiler.display());
    }
    Ok(0)
}

fn window(app: &mut App) -> Result<u8, String> {
    let name = app.config.name.clone();
    let caption = format!("{name} {}", app.config.version);
    let mut last: Option<Report> = None;
    loop {
        let targets = if app.config.jaws_scripts.is_empty() {
            Vec::new()
        } else {
            app.work().targets
        };
        let (heading, text) = match &last {
            Some(report) if report.has_failed => ("Something did not work".into(), report.text()),
            Some(report) => ("Done".into(), report.text()),
            None => {
                let text = if app.config.jaws_scripts.is_empty() {
                    ""
                } else if targets.is_empty() {
                    "JAWS was not found on this computer."
                } else {
                    &app.config.jaws_reason
                };
                (
                    format!("Set up {name} for your user account"),
                    text.to_string(),
                )
            }
        };
        let mut choices = vec!["Install or repair everything for me".to_string()];
        let mut wanted = Vec::new();
        for target in &targets {
            let scripts = &app.config.jaws_scripts;
            let is_on = scripts
                .iter()
                .all(|script| app.store.contains(&target.folder.join(script)));
            let verb = if is_on { "Remove" } else { "Install" };
            choices.push(format!("{verb} the scripts for {}", title(target)));
            wanted.push(!is_on);
        }
        let has_failed = last.as_ref().is_some_and(|r| r.has_failed);
        let Some(choice) = dialog::choose(&caption, &heading, &text, &choices, has_failed)? else {
            return Ok(u8::from(has_failed));
        };
        let saved = |e: std::io::Error| format!("Your choice could not be saved: {e}");
        last = Some(if choice == 0 {
            for target in &targets {
                app.store.set_declined(&target.id(), false).map_err(saved)?;
            }
            app.work().apply(Jaws::Yes)
        } else {
            let (target, is_wanted) = (&targets[choice - 1], wanted[choice - 1]);
            // a yes for one version replaces a no to JAWS as a whole, but not for the other versions
            if is_wanted && app.store.is_declined("") {
                for other in &targets {
                    app.store.set_declined(&other.id(), true).map_err(saved)?;
                }
                app.store.set_declined("", false).map_err(saved)?;
            }
            app.store
                .set_declined(&target.id(), !is_wanted)
                .map_err(saved)?;
            let mut report = Report::default();
            app.work().scripts(target, is_wanted, &mut report);
            report
        });
    }
}
