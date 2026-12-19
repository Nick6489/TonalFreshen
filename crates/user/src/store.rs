// SPDX-License-Identifier: MIT
//! The record of what was installed for this user, in their part of the registry.

use freshen_jaws::owned::{Owned, hash};
use std::io;
use std::path::{Path, PathBuf};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const ROOT: &str = r"Software\Tonal Freshen";

pub struct Store {
    key: RegKey,
    files: RegKey,
    declined: RegKey,
}

impl Store {
    pub fn open(id: &str) -> io::Result<Self> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let key = user.create_subkey(format!("{ROOT}\\{id}"))?.0;
        Ok(Self {
            files: key.create_subkey("Files")?.0,
            declined: key.create_subkey("Declined")?.0,
            key,
        })
    }

    /// Whether the user does not want scripts in this place. An empty name stands for JAWS as a whole.
    pub fn is_declined(&self, target: &str) -> bool {
        self.declined.get_value::<u32, _>(name(target)).is_ok()
    }

    pub fn set_declined(&self, target: &str, is_declined: bool) -> io::Result<()> {
        if is_declined {
            return self.declined.set_value(name(target), &1u32);
        }
        match self.declined.delete_value(name(target)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// What the installer shows on its last page.
    pub fn set_result(&self, text: &str) {
        let _ = self.key.set_value("LastResult", &text);
    }

    /// Removes the record, unless files are still listed in it.
    pub fn close(self, id: &str) {
        if !self.files().is_empty() {
            return;
        }
        drop(self);
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let _ = user.delete_subkey_all(format!("{ROOT}\\{id}"));
        // only if no other product is left
        let is_empty = user
            .open_subkey(ROOT)
            .is_ok_and(|root| root.enum_keys().next().is_none());
        if is_empty {
            let _ = user.delete_subkey(ROOT);
        }
    }
}

fn name(target: &str) -> &str {
    if target.is_empty() { "JAWS" } else { target }
}

impl Owned for Store {
    fn hash(&self, file: &Path) -> Option<String> {
        self.files.get_value(file).ok()
    }
    fn remember(&mut self, file: &Path, content: &[u8]) -> io::Result<()> {
        self.files.set_value(file, &hash(content))
    }
    fn forget(&mut self, file: &Path) {
        let _ = self.files.delete_value(file);
    }
    fn files(&self) -> Vec<PathBuf> {
        let values = self.files.enum_values().flatten();
        values.map(|(name, _)| name.into()).collect()
    }
}
