// SPDX-License-Identifier: MIT
//! Remembers which files we put into a user's folders, and what was in them. A file that has
//! changed since then belongs to the user.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A store of file names and the hashes of what we wrote.
pub trait Owned {
    fn hash(&self, file: &Path) -> Option<String>;
    fn remember(&mut self, file: &Path, content: &[u8]) -> io::Result<()>;
    fn forget(&mut self, file: &Path);
    fn files(&self) -> Vec<PathBuf>;

    fn contains(&self, file: &Path) -> bool {
        self.hash(file).is_some()
    }
}

pub fn hash(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Missing,
    /// Ours, with the wanted content.
    Current,
    /// Ours, with other content, or the wanted content but not recorded yet.
    Old,
    /// Somebody else's, or changed since we wrote it.
    Foreign,
}

/// Whose a file is. `wanted` is what we are about to write.
pub fn state(file: &Path, wanted: Option<&[u8]>, owned: &dyn Owned) -> State {
    let content = match fs::read(file) {
        Ok(content) => content,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return State::Missing,
        // what cannot be read is not ours to replace
        Err(_) => return State::Foreign,
    };
    let is_recorded = owned.hash(file) == Some(hash(&content));
    match wanted {
        Some(wanted) if wanted == content && is_recorded => State::Current,
        // a copy made by hand may have other line ends
        Some(wanted) if without_returns(wanted) == without_returns(&content) => State::Old,
        _ if is_recorded => State::Old,
        _ => State::Foreign,
    }
}

fn without_returns(text: &[u8]) -> Vec<u8> {
    text.iter().copied().filter(|b| *b != b'\r').collect()
}

/// Keeps the record in memory only.
#[derive(Default)]
pub struct Memory(pub BTreeMap<PathBuf, String>);

impl Owned for Memory {
    fn hash(&self, file: &Path) -> Option<String> {
        self.0.get(file).cloned()
    }
    fn remember(&mut self, file: &Path, content: &[u8]) -> io::Result<()> {
        self.0.insert(file.into(), hash(content));
        Ok(())
    }
    fn forget(&mut self, file: &Path) {
        self.0.remove(file);
    }
    fn files(&self) -> Vec<PathBuf> {
        self.0.keys().cloned().collect()
    }
}
