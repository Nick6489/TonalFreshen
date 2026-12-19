// SPDX-License-Identifier: MIT
//! Stands in for an editor. It runs until it is stopped.

fn main() {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}
