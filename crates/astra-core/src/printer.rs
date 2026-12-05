//! Printing on the island: what the print queue says (Windows' spooler, read
//! by `astra_platform::printer`) turned into one thing to show — the document
//! printing with its pages, a short "Impreso" once it is gone, or a problem
//! (no paper, a jam, the printer offline…) with the printer's name.
//!
//! Pure: the platform layer reads the jobs, this decides what they mean.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A job's `JOB_STATUS_*` bits (winspool.h).
pub mod job {
    pub const PAUSED: u32 = 0x1;
    pub const ERROR: u32 = 0x2;
    pub const DELETING: u32 = 0x4;
    pub const SPOOLING: u32 = 0x8;
    pub const PRINTING: u32 = 0x10;
    pub const OFFLINE: u32 = 0x20;
    pub const PAPEROUT: u32 = 0x40;
    pub const PRINTED: u32 = 0x80;
    pub const DELETED: u32 = 0x100;
    pub const BLOCKED_DEVQ: u32 = 0x200;
    pub const USER_INTERVENTION: u32 = 0x400;
    pub const RESTART: u32 = 0x800;
    pub const COMPLETE: u32 = 0x1000;
}

/// A printer's `PRINTER_STATUS_*` bits (winspool.h).
pub mod printer_status {
    pub const PAUSED: u32 = 0x1;
    pub const ERROR: u32 = 0x2;
    pub const PAPER_JAM: u32 = 0x8;
    pub const PAPER_OUT: u32 = 0x10;
    pub const MANUAL_FEED: u32 = 0x20;
    pub const PAPER_PROBLEM: u32 = 0x40;
    pub const OFFLINE: u32 = 0x80;
    pub const OUTPUT_BIN_FULL: u32 = 0x800;
    pub const NOT_AVAILABLE: u32 = 0x1000;
    pub const TONER_LOW: u32 = 0x2_0000;
    pub const NO_TONER: u32 = 0x4_0000;
    pub const USER_INTERVENTION: u32 = 0x10_0000;
    pub const DOOR_OPEN: u32 = 0x40_0000;
    pub const SERVER_UNKNOWN: u32 = 0x80_0000;
}

/// One job in a printer's queue, as the spooler tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintJob {
    pub id: u32,
    pub printer: String,
    /// What the app called it ("factura.pdf", "Microsoft Word - carta.docx").
    pub document: String,
    /// The job's `JOB_STATUS_*` bits.
    pub status: u32,
    /// Its printer's `PRINTER_STATUS_*` bits.
    pub printer_status: u32,
    /// 0 when the driver does not say.
    pub total_pages: u32,
    pub pages_printed: u32,
}

/// What stops a job (or, toner low, will soon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PrintProblem {
    PaperOut,
    PaperJam,
    Offline,
    DoorOpen,
    NoToner,
    /// Something at the printer needs a hand (manual feed, output tray full…).
    NeedsYou,
    Error,
    Paused,
    TonerLow,
}

/// What the island shows of printing.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PrintNow {
    /// A document on its way: `printed` of `total` pages (`total` 0: not known).
    Printing {
        printer: String,
        document: String,
        printed: u32,
        total: u32,
    },
    /// The last one went through (shown a few seconds).
    Done { printer: String, document: String, pages: u32 },
    /// A job held up, and why.
    Problem {
        printer: String,
        document: String,
        problem: PrintProblem,
    },
}

/// How long "Impreso" stays.
pub const DONE_FOR_MS: u64 = 4_000;

/// Why this job is held up, if it is: the printer's own report first (it
/// names the cause), then the job's.
pub fn problem_of(j: &PrintJob) -> Option<PrintProblem> {
    let (s, p) = (j.status, j.printer_status);
    if s & job::PAPEROUT != 0 || p & printer_status::PAPER_OUT != 0 {
        return Some(PrintProblem::PaperOut);
    }
    if p & printer_status::PAPER_JAM != 0 {
        return Some(PrintProblem::PaperJam);
    }
    if s & job::OFFLINE != 0
        || p & (printer_status::OFFLINE | printer_status::NOT_AVAILABLE | printer_status::SERVER_UNKNOWN) != 0
    {
        return Some(PrintProblem::Offline);
    }
    if p & printer_status::DOOR_OPEN != 0 {
        return Some(PrintProblem::DoorOpen);
    }
    if p & printer_status::NO_TONER != 0 {
        return Some(PrintProblem::NoToner);
    }
    if s & job::USER_INTERVENTION != 0
        || p & (printer_status::USER_INTERVENTION
            | printer_status::PAPER_PROBLEM
            | printer_status::MANUAL_FEED
            | printer_status::OUTPUT_BIN_FULL)
            != 0
    {
        return Some(PrintProblem::NeedsYou);
    }
    if s & (job::ERROR | job::BLOCKED_DEVQ) != 0 || p & printer_status::ERROR != 0 {
        return Some(PrintProblem::Error);
    }
    if s & job::PAUSED != 0 || p & printer_status::PAUSED != 0 {
        return Some(PrintProblem::Paused);
    }
    if p & printer_status::TONER_LOW != 0 {
        return Some(PrintProblem::TonerLow);
    }
    None
}

/// The user (or the app) is cancelling it: not a problem, and never "Impreso".
fn cancelled(j: &PrintJob) -> bool {
    j.status & (job::DELETING | job::DELETED) != 0
}

/// Through already (a spooler that keeps printed documents lists them a while).
fn finished(j: &PrintJob) -> bool {
    j.status & (job::PRINTED | job::COMPLETE) != 0
}

/// The document's name as shown: no folders, no stray spaces, not too long.
pub fn document_name(raw: &str) -> String {
    let base = if raw.contains(":\\") || raw.starts_with("\\\\") {
        raw.rsplit(['\\', '/']).next().unwrap_or(raw)
    } else {
        raw
    };
    let s: String = base.trim().chars().filter(|c| !c.is_control()).collect();
    if s.chars().count() > 80 {
        let mut cut: String = s.chars().take(79).collect();
        cut.push('…');
        cut
    } else {
        s
    }
}

/// What was last seen of a job, to tell how it ended.
#[derive(Debug, Clone)]
struct Seen {
    printer: String,
    document: String,
    pages: u32,
    cancelled: bool,
    problem: bool,
    /// Told as done already (a "printed" job still listed).
    told: bool,
}

/// Follows the queue from one look to the next.
#[derive(Debug, Default)]
pub struct PrintTracker {
    seen: HashMap<(String, u32), Seen>,
    done: Option<(PrintNow, u64)>,
}

impl PrintTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Something is on show or about to be: worth looking again soon.
    pub fn busy(&self) -> bool {
        !self.seen.is_empty() || self.done.is_some()
    }

    /// Reads the jobs there are now (at `now`, ms): what to show.
    pub fn read(&mut self, jobs: &[PrintJob], now: u64) -> Option<PrintNow> {
        // Jobs gone since the last look: done, unless cancelled or held up.
        let here: Vec<(String, u32)> = jobs.iter().map(|j| (j.printer.clone(), j.id)).collect();
        let gone: Vec<(String, u32)> = self.seen.keys().filter(|k| !here.contains(k)).cloned().collect();
        for k in gone {
            if let Some(s) = self.seen.remove(&k) {
                if !s.cancelled && !s.problem && !s.told {
                    self.done = Some((done_of(&s), now + DONE_FOR_MS));
                }
            }
        }
        let mut active: Vec<&PrintJob> = Vec::new();
        for j in jobs {
            let key = (j.printer.clone(), j.id);
            let entry = self.seen.entry(key).or_insert_with(|| Seen {
                printer: j.printer.clone(),
                document: document_name(&j.document),
                pages: 0,
                cancelled: false,
                problem: false,
                told: false,
            });
            entry.document = document_name(&j.document);
            entry.pages = entry.pages.max(j.pages_printed).max(j.total_pages);
            entry.cancelled = cancelled(j);
            if finished(j) {
                entry.problem = false;
                if !entry.told && !entry.cancelled {
                    entry.told = true;
                    self.done = Some((done_of(entry), now + DONE_FOR_MS));
                }
                continue;
            }
            entry.problem = problem_of(j).is_some();
            if !entry.cancelled {
                active.push(j);
            }
        }
        if let Some(j) = active.iter().find(|j| problem_of(j).is_some()) {
            return Some(PrintNow::Problem {
                printer: j.printer.clone(),
                document: document_name(&j.document),
                problem: problem_of(j).unwrap_or(PrintProblem::Error),
            });
        }
        let first = active
            .iter()
            .find(|j| j.status & job::PRINTING != 0)
            .or_else(|| active.first());
        if let Some(j) = first {
            return Some(PrintNow::Printing {
                printer: j.printer.clone(),
                document: document_name(&j.document),
                printed: if j.total_pages > 0 {
                    j.pages_printed.min(j.total_pages)
                } else {
                    j.pages_printed
                },
                total: j.total_pages,
            });
        }
        match &self.done {
            Some((d, until)) if now < *until => Some(d.clone()),
            _ => {
                self.done = None;
                None
            }
        }
    }
}

fn done_of(s: &Seen) -> PrintNow {
    PrintNow::Done {
        printer: s.printer.clone(),
        document: s.document.clone(),
        pages: s.pages,
    }
}

/// How far a job is (0–1), when its pages are known.
pub fn fraction(printed: u32, total: u32) -> Option<f64> {
    (total > 0).then(|| (f64::from(printed) / f64::from(total)).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(id: u32, status: u32, printed: u32, total: u32) -> PrintJob {
        PrintJob {
            id,
            printer: "HP LaserJet".into(),
            document: "C:\\Users\\jose\\Documents\\factura.pdf".into(),
            status,
            printer_status: 0,
            total_pages: total,
            pages_printed: printed,
        }
    }

    #[test]
    fn status_bits_name_the_problem() {
        let mut a = j(1, job::PAPEROUT, 0, 3);
        assert_eq!(problem_of(&a), Some(PrintProblem::PaperOut));
        a.status = job::PRINTING;
        a.printer_status = printer_status::PAPER_JAM;
        assert_eq!(problem_of(&a), Some(PrintProblem::PaperJam));
        a.printer_status = printer_status::OFFLINE;
        assert_eq!(problem_of(&a), Some(PrintProblem::Offline));
        a.printer_status = printer_status::TONER_LOW;
        assert_eq!(problem_of(&a), Some(PrintProblem::TonerLow));
        a.printer_status = printer_status::TONER_LOW | printer_status::PAPER_OUT;
        assert_eq!(problem_of(&a), Some(PrintProblem::PaperOut), "the one that stops it wins");
        a.printer_status = 0;
        a.status = job::PAUSED;
        assert_eq!(problem_of(&a), Some(PrintProblem::Paused));
        a.status = job::ERROR | job::PRINTING;
        assert_eq!(problem_of(&a), Some(PrintProblem::Error));
        a.status = job::BLOCKED_DEVQ;
        assert_eq!(problem_of(&a), Some(PrintProblem::Error));
        a.status = job::USER_INTERVENTION;
        assert_eq!(problem_of(&a), Some(PrintProblem::NeedsYou));
        a.status = job::PRINTING | job::SPOOLING;
        assert_eq!(problem_of(&a), None);
    }

    #[test]
    fn pages_as_a_fraction() {
        assert_eq!(fraction(3, 12), Some(0.25));
        assert_eq!(fraction(15, 12), Some(1.0));
        assert_eq!(fraction(3, 0), None);
    }

    #[test]
    fn the_document_has_no_folders() {
        assert_eq!(document_name("C:\\a\\b\\factura.pdf"), "factura.pdf");
        assert_eq!(document_name("\\\\srv\\share\\x.docx"), "x.docx");
        assert_eq!(document_name("  Microsoft Word - carta.docx "), "Microsoft Word - carta.docx");
        assert_eq!(document_name("https://example.com/a/b"), "https://example.com/a/b");
        assert_eq!(document_name(&"x".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn follows_a_job_to_done_and_the_pop_goes() {
        let mut t = PrintTracker::new();
        assert_eq!(t.read(&[], 0), None);
        assert!(!t.busy());
        assert_eq!(
            t.read(&[j(7, job::SPOOLING, 0, 0)], 1_000),
            Some(PrintNow::Printing {
                printer: "HP LaserJet".into(),
                document: "factura.pdf".into(),
                printed: 0,
                total: 0
            })
        );
        assert_eq!(
            t.read(&[j(7, job::PRINTING, 3, 12)], 2_000),
            Some(PrintNow::Printing {
                printer: "HP LaserJet".into(),
                document: "factura.pdf".into(),
                printed: 3,
                total: 12
            })
        );
        let done = PrintNow::Done {
            printer: "HP LaserJet".into(),
            document: "factura.pdf".into(),
            pages: 12,
        };
        assert_eq!(t.read(&[], 3_000), Some(done.clone()));
        assert_eq!(t.read(&[], 3_000 + DONE_FOR_MS - 1), Some(done));
        assert_eq!(t.read(&[], 3_000 + DONE_FOR_MS), None);
        assert!(!t.busy());
    }

    #[test]
    fn a_job_seen_only_spooling_that_goes_was_printed() {
        // Print to PDF: in and out between two looks.
        let mut t = PrintTracker::new();
        let mut a = j(1, job::SPOOLING, 0, 0);
        a.printer = "Microsoft Print to PDF".into();
        t.read(&[a], 0);
        assert!(matches!(t.read(&[], 500), Some(PrintNow::Done { pages: 0, .. })));
    }

    #[test]
    fn a_cancelled_job_is_never_done() {
        let mut t = PrintTracker::new();
        t.read(&[j(1, job::PRINTING, 1, 5)], 0);
        assert_eq!(t.read(&[j(1, job::DELETING | job::PRINTING, 1, 5)], 500), None);
        assert_eq!(t.read(&[], 1_000), None);
    }

    #[test]
    fn a_job_gone_while_held_up_is_not_called_printed() {
        let mut t = PrintTracker::new();
        let mut a = j(1, job::PRINTING, 0, 2);
        a.printer_status = printer_status::PAPER_OUT;
        assert!(matches!(
            t.read(std::slice::from_ref(&a), 0),
            Some(PrintNow::Problem {
                problem: PrintProblem::PaperOut,
                ..
            })
        ));
        assert_eq!(t.read(&[], 500), None);
    }

    #[test]
    fn a_problem_shows_before_another_job_printing() {
        let mut t = PrintTracker::new();
        let ok = j(1, job::PRINTING, 1, 4);
        let mut held = j(2, job::PAUSED, 0, 1);
        held.printer = "Epson".into();
        held.document = "foto.jpg".into();
        assert_eq!(
            t.read(&[ok, held], 0),
            Some(PrintNow::Problem {
                printer: "Epson".into(),
                document: "foto.jpg".into(),
                problem: PrintProblem::Paused
            })
        );
    }

    #[test]
    fn a_printed_job_still_listed_is_done_once() {
        let mut t = PrintTracker::new();
        t.read(&[j(1, job::PRINTING, 2, 2)], 0);
        let kept = j(1, job::PRINTED, 2, 2);
        assert!(matches!(
            t.read(std::slice::from_ref(&kept), 100),
            Some(PrintNow::Done { pages: 2, .. })
        ));
        // Still listed after the pop: nothing more, and no second "done" when it goes.
        assert_eq!(t.read(std::slice::from_ref(&kept), 100 + DONE_FOR_MS), None);
        assert_eq!(t.read(&[], 200 + DONE_FOR_MS), None);
    }

    #[test]
    fn a_new_job_replaces_the_done_pop() {
        let mut t = PrintTracker::new();
        t.read(&[j(1, job::PRINTING, 1, 1)], 0);
        assert!(matches!(t.read(&[], 100), Some(PrintNow::Done { .. })));
        assert!(matches!(
            t.read(&[j(2, job::SPOOLING, 0, 0)], 200),
            Some(PrintNow::Printing { .. })
        ));
    }

    #[test]
    fn pages_printed_beyond_the_total_stay_at_the_total() {
        let mut t = PrintTracker::new();
        assert!(matches!(
            t.read(&[j(1, job::PRINTING, 9, 4)], 0),
            Some(PrintNow::Printing {
                printed: 4,
                total: 4,
                ..
            })
        ));
    }

    #[test]
    fn serialises_for_the_page() {
        let v = serde_json::to_value(PrintNow::Problem {
            printer: "HP".into(),
            document: "a.pdf".into(),
            problem: PrintProblem::PaperJam,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"kind": "problem", "printer": "HP", "document": "a.pdf", "problem": "paperJam"})
        );
    }
}
