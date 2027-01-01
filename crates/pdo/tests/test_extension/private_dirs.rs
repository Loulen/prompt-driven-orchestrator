//! The Dossiers privés the test extension makes in a `pdo runner` process
//! (`Extension::runner_private_dirs`), as one whose sessions run under
//! another Unix user would: none unless the Runner's command line says where
//! (`--private-dirs <base>`, through `RunnerSetup::args`), so a folder is
//! `<base>/<run id>`. Every call is written in `<base>/calls`, one `create
//! <run>`, `remove <run>`, `put <run>/<name>` or `erase <run>` per line; while
//! `<base>/stuck` exists, a removal is refused and leaves the folder.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use pdo::extension_api::{RunnerModeArgs, RunnerPrivateDirs, RUN_SECRETS_DIR};

struct Under(PathBuf);

/// The folders `args` ask the extension to make, if they do.
pub fn of(args: &RunnerModeArgs) -> Option<Arc<dyn RunnerPrivateDirs>> {
    let base = PathBuf::from(args.value("private-dirs")?);
    Some(Arc::new(Under(base)))
}

impl Under {
    fn called(&self, call: &str, run_id: &str) {
        std::fs::create_dir_all(&self.0).unwrap();
        let mut calls = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("calls"))
            .unwrap();
        // One write for the whole line: two threads of the Runner log at the
        // same time, and `writeln!` on a file writes each piece on its own.
        let line = format!("{call} {run_id}\n");
        calls.write_all(line.as_bytes()).unwrap();
    }
}

impl RunnerPrivateDirs for Under {
    fn create(&self, run_id: &str) -> Result<PathBuf, String> {
        self.called("create", run_id);
        let dir = self.0.join(run_id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    fn remove(&self, run_id: &str) -> Result<(), String> {
        self.called("remove", run_id);
        if self.0.join("stuck").exists() {
            return Err("the folder is stuck".into());
        }
        match std::fs::remove_dir_all(self.0.join(run_id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    fn put_secret(&self, run_id: &str, name: &str, value: &[u8]) -> Result<(), String> {
        self.called("put", &format!("{run_id}/{name}"));
        let dir = self.0.join(run_id).join(RUN_SECRETS_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(name), value).map_err(|e| e.to_string())
    }

    fn secret_names(&self, run_id: &str) -> Result<Vec<String>, String> {
        let names = std::fs::read_dir(self.0.join(run_id).join(RUN_SECRETS_DIR));
        Ok(names
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect())
    }

    fn remove_secrets(&self, run_id: &str) -> Result<(), String> {
        self.called("erase", run_id);
        match std::fs::remove_dir_all(self.0.join(run_id).join(RUN_SECRETS_DIR)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}
