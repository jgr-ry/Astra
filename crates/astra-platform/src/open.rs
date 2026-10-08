//! Handing a URL or a folder to the system — the default browser, the file
//! manager, VS Code's `vscode://` handler — without a shell in between.
//!
//! Windows: `rundll32 url.dll,FileProtocolHandler` for URLs, `explorer.exe` for
//! folders. Linux: `xdg-open` for both. Callers check URLs first.

use std::path::Path;
use std::process::Command;

/// Opens `url` with its registered handler. True when the handler was started.
pub fn open_url(url: &str) -> bool {
    #[cfg(windows)]
    let spawned = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(not(windows))]
    let spawned = Command::new("xdg-open").arg(url).spawn();
    match spawned {
        Ok(child) => {
            crate::reap(child);
            true
        }
        Err(err) => {
            tracing::warn!(target: "windows", %err, "cannot open a link");
            false
        }
    }
}

/// Shows `path` in the file manager.
pub fn open_folder(path: &Path) -> bool {
    #[cfg(windows)]
    let spawned = Command::new("explorer.exe").arg(path).spawn();
    #[cfg(not(windows))]
    let spawned = Command::new("xdg-open").arg(path).spawn();
    match spawned {
        Ok(child) => {
            crate::reap(child);
            true
        }
        Err(err) => {
            tracing::warn!(target: "windows", %err, "cannot open a folder");
            false
        }
    }
}
