//! Where ASTRA keeps its files: `%LOCALAPPDATA%\ASTRA\…` on Windows (never
//! Roaming, never the install folder), `~/.local/share/astra/…` on Linux (closed
//! to other users). See ASTRA_ARCHITECTURE.md §5.4.3.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub logs: PathBuf,
    /// `.astra-backup` files made from Settings (and before each restore).
    pub backups: PathBuf,
}

impl Paths {
    pub fn resolve() -> Paths {
        // `dirs` asks the shell (SHGetKnownFolderPath) rather than trusting %LOCALAPPDATA%.
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let root = base.join(if cfg!(windows) { "ASTRA" } else { "astra" });
        // A development build can be tried without touching the user's own data.
        #[cfg(debug_assertions)]
        let root = std::env::var_os("ASTRA_DATA_DIR").map_or(root, PathBuf::from);
        Paths {
            config: root.join("config"),
            state: root.join("state"),
            logs: root.join("logs"),
            backups: root.join("backups"),
            root,
        }
    }

    /// Makes the folders. The first that cannot be made is returned, with
    /// why: without its folders ASTRA can neither remember the notice being
    /// accepted nor save a setting, so the caller tells the user and stops.
    pub fn ensure(&self) -> Result<(), String> {
        let mut failed = None;
        for dir in [&self.root, &self.config, &self.state, &self.logs, &self.backups] {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("[astra] cannot create {}: {e}", dir.display());
                failed.get_or_insert_with(|| format!("{}: {e}", dir.display()));
            }
            // Logs, settings and backups are this user's business only.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        failed.map_or(Ok(()), Err)
    }
}
