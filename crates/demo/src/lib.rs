// SPDX-License-Identifier: MIT
//! Stands in for a plugin. A test loads it, as a host would.

#[unsafe(no_mangle)]
pub extern "C" fn freshen_demo() -> u32 {
    1
}
