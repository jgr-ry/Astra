//! The print queue, for printing on the island (`astra_core::printer`).
//!
//! - **Windows**: the spooler (winspool): every printer (`EnumPrintersW`,
//!   level 4: names only, no network round trip), the jobs of each
//!   (`EnumJobsW`, `JOB_INFO_2`) and, for a printer with jobs, its own status
//!   (`GetPrinterW`, level 2). `Changes` wakes the watcher when a job is
//!   added or changes (`FindFirstPrinterChangeNotification` on the local
//!   print server), so a quick Print to PDF is not missed between two looks.
//!   The queue window is Windows' own (`printui.dll,PrintUIEntry /o`).
//! - **Elsewhere**: nothing yet (no jobs, never woken).

use std::time::Duration;

pub use astra_core::printer::PrintJob;

/// The jobs in every printer's queue now; `None` when the spooler cannot be
/// asked (not running, or this system has none).
pub fn jobs() -> Option<Vec<PrintJob>> {
    imp::jobs()
}

/// The names of the printers installed.
pub fn printers() -> Vec<String> {
    imp::printers()
}

/// Opens Windows' queue window for this printer (or the printers page).
pub fn open_queue(printer: &str) -> Result<(), String> {
    imp::open_queue(printer)
}

/// Wakes up when something changes in a queue.
pub struct Changes {
    inner: imp::Changes,
}

impl Default for Changes {
    fn default() -> Self {
        Self::new()
    }
}

impl Changes {
    pub fn new() -> Self {
        Self {
            inner: imp::Changes::new(),
        }
    }

    /// Waits up to `d` (shorter when the system cannot tell changes); true
    /// when something changed.
    pub fn wait(&mut self, d: Duration) -> bool {
        self.inner.wait(d)
    }
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows::Win32::Graphics::Printing::{
        ClosePrinter, EnumJobsW, EnumPrintersW, FindClosePrinterChangeNotification, FindFirstPrinterChangeNotification,
        FindNextPrinterChangeNotification, GetPrinterW, OpenPrinterW, JOB_INFO_2W, PRINTER_CHANGE_ADD_JOB,
        PRINTER_CHANGE_DELETE_JOB, PRINTER_CHANGE_SET_JOB, PRINTER_CHANGE_SET_PRINTER, PRINTER_ENUM_CONNECTIONS,
        PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_2W, PRINTER_INFO_4W,
    };
    use windows::Win32::System::Threading::WaitForSingleObject;

    use super::PrintJob;

    /// Jobs read per printer (a long queue: the first ones are what prints).
    const MAX_JOBS: u32 = 32;

    /// A buffer the spooler fills with structs (and their strings after them),
    /// aligned for those structs' pointers.
    fn buffer(bytes: u32) -> Vec<u64> {
        vec![0u64; (bytes as usize).div_ceil(8).max(1)]
    }

    fn bytes_of(buf: &mut [u64]) -> &mut [u8] {
        let len = std::mem::size_of_val(buf);
        // SAFETY: the same memory seen as bytes; u8 has no alignment needs.
        unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), len) }
    }

    fn text(p: PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: a NUL-terminated string the spooler wrote into our buffer.
        unsafe { p.to_string() }.unwrap_or_default()
    }

    pub fn printers() -> Vec<String> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: first the size, then into a buffer of that size.
        unsafe {
            let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut count);
            if needed == 0 {
                return Vec::new();
            }
            let mut buf = buffer(needed);
            if EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes_of(&mut buf)), &mut needed, &mut count).is_err() {
                return Vec::new();
            }
            let infos = std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize);
            infos.iter().map(|i| text(i.pPrinterName)).filter(|n| !n.is_empty()).collect()
        }
    }

    struct Printer(PRINTER_HANDLE);

    impl Printer {
        fn open(name: Option<&str>) -> Option<Printer> {
            let mut h = PRINTER_HANDLE::default();
            let wide = name.map(HSTRING::from);
            let p = wide.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
            // SAFETY: a plain open with the default access (enough to read).
            unsafe { OpenPrinterW(p, &mut h, None) }.ok()?;
            Some(Printer(h))
        }
    }

    impl Drop for Printer {
        fn drop(&mut self) {
            // SAFETY: opened by us, closed once.
            let _ = unsafe { ClosePrinter(self.0) };
        }
    }

    fn status_of(p: &Printer) -> u32 {
        let mut needed = 0u32;
        // SAFETY: first the size, then into a buffer of that size.
        unsafe {
            let _ = GetPrinterW(p.0, 2, None, &mut needed);
            if needed == 0 {
                return 0;
            }
            let mut buf = buffer(needed);
            if GetPrinterW(p.0, 2, Some(bytes_of(&mut buf)), &mut needed).is_err() {
                return 0;
            }
            (*buf.as_ptr().cast::<PRINTER_INFO_2W>()).Status
        }
    }

    fn jobs_of(name: &str, out: &mut Vec<PrintJob>) {
        let Some(p) = Printer::open(Some(name)) else { return };
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: first the size, then into a buffer of that size.
        unsafe {
            let _ = EnumJobsW(p.0, 0, MAX_JOBS, 2, None, &mut needed, &mut count);
            if needed == 0 {
                return;
            }
            let mut buf = buffer(needed);
            if EnumJobsW(p.0, 0, MAX_JOBS, 2, Some(bytes_of(&mut buf)), &mut needed, &mut count).is_err() || count == 0 {
                return;
            }
            let status = status_of(&p);
            let jobs = std::slice::from_raw_parts(buf.as_ptr().cast::<JOB_INFO_2W>(), count as usize);
            for j in jobs {
                let printer = text(j.pPrinterName);
                out.push(PrintJob {
                    id: j.JobId,
                    printer: if printer.is_empty() { name.to_string() } else { printer },
                    document: text(j.pDocument),
                    status: j.Status,
                    printer_status: status,
                    total_pages: j.TotalPages,
                    pages_printed: j.PagesPrinted,
                });
            }
        }
    }

    pub fn jobs() -> Option<Vec<PrintJob>> {
        let names = printers();
        let mut out = Vec::new();
        for n in names.iter().take(64) {
            jobs_of(n, &mut out);
        }
        Some(out)
    }

    pub fn open_queue(printer: &str) -> Result<(), String> {
        // Only a printer that is installed: its name goes on a command line.
        if !printer.is_empty() && printers().iter().any(|p| p == printer) {
            let mut cmd = std::process::Command::new("rundll32.exe");
            cmd.args(["printui.dll,PrintUIEntry", "/o", "/n", printer]);
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            if let Ok(child) = cmd.spawn() {
                crate::reap(child);
                return Ok(());
            }
        }
        crate::desktop::open_uri("ms-settings:printers")
    }

    /// The local print server's change notification (None: not available,
    /// then `wait` is a plain sleep).
    pub struct Changes {
        server: Option<Printer>,
        change: Option<HANDLE>,
    }

    // SAFETY: the handles are only used by the thread that owns the watcher.
    unsafe impl Send for Changes {}

    impl Changes {
        pub fn new() -> Self {
            let server = Printer::open(None);
            let change = server.as_ref().and_then(|s| {
                let filter =
                    PRINTER_CHANGE_ADD_JOB | PRINTER_CHANGE_SET_JOB | PRINTER_CHANGE_DELETE_JOB | PRINTER_CHANGE_SET_PRINTER;
                // SAFETY: a registration against our own server handle.
                let h = unsafe { FindFirstPrinterChangeNotification(s.0, filter, 0, None) };
                (!h.is_invalid() && h != INVALID_HANDLE_VALUE).then_some(h)
            });
            if change.is_none() {
                tracing::debug!(target: "windows", "no print queue notifications: looking every few seconds");
            }
            Changes { server, change }
        }

        pub fn wait(&mut self, d: Duration) -> bool {
            let Some(h) = self.change else {
                std::thread::sleep(d);
                return false;
            };
            let ms = u32::try_from(d.as_millis()).unwrap_or(u32::MAX);
            // SAFETY: our own notification handle; reset by FindNext once signalled.
            unsafe {
                if WaitForSingleObject(h, ms) == WAIT_OBJECT_0 {
                    let mut why = 0u32;
                    let _ = FindNextPrinterChangeNotification(h, Some(&mut why), None, None);
                    return true;
                }
            }
            false
        }
    }

    impl Drop for Changes {
        fn drop(&mut self) {
            if let Some(h) = self.change.take() {
                // SAFETY: registered by us, closed once (before the server handle).
                let _ = unsafe { FindClosePrinterChangeNotification(h) };
            }
            self.server.take();
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::time::Duration;

    use super::PrintJob;

    pub fn jobs() -> Option<Vec<PrintJob>> {
        None
    }

    pub fn printers() -> Vec<String> {
        Vec::new()
    }

    pub fn open_queue(_printer: &str) -> Result<(), String> {
        Err("unavailable".into())
    }

    pub struct Changes;

    impl Changes {
        pub fn new() -> Self {
            Changes
        }

        pub fn wait(&mut self, d: Duration) -> bool {
            std::thread::sleep(d);
            false
        }
    }
}
