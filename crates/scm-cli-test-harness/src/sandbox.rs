use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::HarnessError;

/// A temporary home for one test, removed when dropped. Only this user can read it.
#[derive(Debug)]
pub struct Sandbox {
    root: PathBuf,
    home: PathBuf,
    config_home: PathBuf,
    temporary: PathBuf,
}

impl Sandbox {
    pub fn new() -> Result<Self, HarnessError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let root = std::env::temp_dir().join(format!(
            "scm-cli-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            time.subsec_nanos()
        ));
        let sandbox = Self {
            home: root.join("home"),
            config_home: root.join("config"),
            temporary: root.join("tmp"),
            root,
        };
        // Creating the root fails if the path exists, so nobody else can have prepared it.
        for directory in [
            &sandbox.root,
            &sandbox.home,
            &sandbox.config_home,
            &sandbox.temporary,
        ] {
            DirBuilder::new()
                .mode(0o700)
                .create(directory)
                .map_err(HarnessError::io("create the sandbox"))?;
        }
        Ok(sandbox)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The child's `HOME` and working directory.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The child's `XDG_CONFIG_HOME`.
    pub fn config_home(&self) -> &Path {
        &self.config_home
    }

    /// The child's `TMPDIR`.
    pub(crate) fn temporary(&self) -> &Path {
        &self.temporary
    }

    /// Writes a file that only this user can read into the `scm-cli` configuration folder, and
    /// returns its path.
    pub fn write_config(
        &self,
        path: impl AsRef<Path>,
        contents: impl AsRef<[u8]>,
    ) -> Result<PathBuf, HarnessError> {
        let path = path.as_ref();
        let inside = path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        if !inside || path.as_os_str().is_empty() {
            return Err(HarnessError::Usage(
                "a configuration file needs a relative path without `..`",
            ));
        }
        let file = self.config_home.join("scm-cli").join(path);
        if let Some(parent) = file.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(HarnessError::io("create a configuration folder"))?;
        }
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&file)
            .and_then(|mut open| open.write_all(contents.as_ref()))
            .map_err(HarnessError::io("write a configuration file"))?;
        Ok(file)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
