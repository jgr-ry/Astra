//! Where ASTRA keeps its files: `%LOCALAPPDATA%\ASTRA\…` (never Roaming, never the
//! install folder). See ASTRA_ARCHITECTURE.md §5.4.3.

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
        let root = base.join("ASTRA");
        Paths {
            config: root.join("config"),
            state: root.join("state"),
            logs: root.join("logs"),
            backups: root.join("backups"),
            root,
        }
    }

    pub fn ensure(&self) {
        for dir in [&self.root, &self.config, &self.state, &self.logs, &self.backups] {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("[astra] cannot create {}: {e}", dir.display());
            }
        }
    }
}
