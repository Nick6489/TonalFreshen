// SPDX-License-Identifier: MIT
//! Gives the files a version. `FRESHEN_DEMO_VERSION` sets another one.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=FRESHEN_DEMO_VERSION");
    let version = std::env::var("FRESHEN_DEMO_VERSION").unwrap_or_else(|_| "1.0.0".into());
    let numbers = format!("VERSION_NUMBERS={},0", version.replace('.', ","));
    embed_resource::compile_for_everything("demo.rc", [numbers])
        .manifest_required()
        .expect("the version could not be embedded");
}
