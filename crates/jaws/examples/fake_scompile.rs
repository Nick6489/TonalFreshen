// SPDX-License-Identifier: MIT
//! Stands in for the script compiler of JAWS in tests on machines without JAWS. As the real one, it
//! takes a script only inside the settings folder. It also refuses to run as administrator.

use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let script = std::env::args().nth(1).expect("usage: scompile <script>");
    let script = Path::new(&script);
    let is_in_settings = script
        .ancestors()
        .nth(2)
        .is_some_and(|f| f.ends_with("Settings"));
    if !is_in_settings {
        println!("Error: not in the settings folder");
        return ExitCode::FAILURE;
    }
    // S-1-16-12288 is the high integrity level of an elevated program
    let groups = Command::new("whoami").arg("/groups").output().unwrap();
    if String::from_utf8_lossy(&groups.stdout).contains("S-1-16-12288") {
        println!("Error: running as administrator");
        return ExitCode::FAILURE;
    }
    let source = std::fs::read(script).unwrap();
    std::fs::write(
        script.with_extension("jsb"),
        [b"JSB ", &source[..]].concat(),
    )
    .unwrap();
    println!("Compiled");
    ExitCode::SUCCESS
}
