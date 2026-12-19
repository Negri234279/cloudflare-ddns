//! Local cache of the last successfully-applied content (the public IP for A
//! records). Lets the service skip all API calls when nothing changed, and
//! survives restarts when the state file is on a mounted volume.

use std::path::{Path, PathBuf};

pub struct State {
    path: PathBuf,
    last: Option<String>,
}

impl State {
    /// Loads the cached value from disk. A missing or unreadable file is treated
    /// as "no previous value" (not an error).
    pub fn load(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let last = std::fs::read_to_string(&path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        State { path, last }
    }

    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// Persists the value to disk. Creates the parent directory if needed.
    /// Failures are logged but not fatal: the service stays correct (it just
    /// loses the optimization across restarts).
    pub fn save(&mut self, value: &str) {
        self.last = Some(value.to_string());

        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }

        if let Err(e) = std::fs::write(&self.path, value) {
            crate::log::warn(format!(
                "could not persist state to {}: {e} (continuing without persistence)",
                self.path.display()
            ));
        }
    }
}
