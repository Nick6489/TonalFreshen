// SPDX-License-Identifier: MIT
//! Native controls need a manifest. It also keeps Windows from taking the program for an installer
//! because of its name, and asking for an administrator.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    embed_manifest::embed_manifest(embed_manifest::new_manifest("TonalFreshen.User"))
        .expect("the manifest could not be embedded");
}
