//! «Hola de nuevo» (Settings › iPhone › «Bloquear al alejarte»): right after
//! the session is unlocked (`WTS_SESSION_UNLOCK`, system.rs), the island
//! greets the user — «Hola de nuevo, Jose» — with how long the PC was locked
//! and what arrived meanwhile: notifications, missed calls, agents waiting
//! or done, downloads finished (astra-core `welcome` decides and counts).
//! Only after at least the minimum chosen (5 min by default), and by default
//! only when ASTRA locked because the iPhone went away (proximity.rs tells
//! `phone_locked` just before it locks).
//!
//! The name is the one written in Settings, else the Windows account's
//! (platform `account`, read once). Everything is read on the PC from what
//! the drop already holds; nothing leaves it. Logs say minutes and counts,
//! never a name or a notification.
//!
//! The screen coming on as the phone comes back is proximity.rs's (it keeps
//! looking for the phone while the PC is locked by it).

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::agents::AgentState;
use astra_core::recent::Source;
use astra_core::welcome::{self, Arrival, Lock, Rules, What};
use parking_lot::Mutex;
use tauri::AppHandle;

use crate::quick::{self, WelcomeCard};
use crate::AppCore;

/// When ASTRA last locked the PC because the phone went away (Unix ms; 0: never).
static ASKED: AtomicI64 = AtomicI64::new(0);
/// The lock Windows reported last, and whose it was.
static LOCK: Mutex<Option<Lock>> = Mutex::new(None);
/// When the last greeting was decided (Unix ms): «Mientras no estabas» does
/// not open the drop over it (away.rs).
static GREETED: AtomicI64 = AtomicI64::new(0);
/// The account's names, read once (Windows answers in a moment, but not
/// instantly).
static NAMES: OnceLock<(String, String)> = OnceLock::new();

/// A greeting this recent stands in for «Mientras no estabas» opening the drop.
const GREETING_COVERS_MS: i64 = 30_000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// ASTRA is about to lock the PC because the phone went away.
pub fn phone_locked() {
    ASKED.store(now_ms(), Ordering::SeqCst);
}

/// Windows says the session was locked.
pub fn session_locked() {
    let asked = Some(ASKED.load(Ordering::SeqCst)).filter(|&a| a > 0);
    *LOCK.lock() = Some(welcome::lock_cause(now_ms(), asked));
}

/// A greeting was decided a moment ago: the drop does not come out for
/// «Mientras no estabas» on top of it (the greeting's tap opens that page).
pub fn greeted_recently() -> bool {
    now_ms().saturating_sub(GREETED.load(Ordering::SeqCst)) < GREETING_COVERS_MS
}

/// Windows says the session was unlocked: the greeting, if it is due. The
/// decision is made here at once (before «Mientras no estabas» looks); what
/// it says is gathered on a thread of its own (the disk and Windows are asked).
pub fn session_unlocked(app: &AppHandle, core: &Arc<AppCore>) {
    let lock = LOCK.lock().take();
    let rules = {
        let g = core.general.lock();
        Rules {
            on: g.welcome_back,
            min_minutes: g.welcome_min_minutes,
            only_by_phone: g.welcome_only_away,
        }
    };
    let now = now_ms();
    let Some(away) = welcome::greet(lock, now, rules) else {
        return;
    };
    if crate::setup::gated() {
        return;
    }
    GREETED.store(now, Ordering::SeqCst);
    let since = now - away;
    let (app, core) = (app.clone(), core.clone());
    let spawned = std::thread::Builder::new().name("astra-welcome".into()).spawn(move || {
        let summary = welcome::summarize(&arrivals(&core), since, now);
        let quiet = summary.quiet();
        let chosen = core.general.lock().welcome_name.clone();
        let (display, login) = NAMES.get_or_init(astra_platform::account::names);
        let name = welcome::first_name(&chosen, display, login);
        tracing::info!(
            target: "core",
            minutes = away / 60_000,
            by_phone = lock.is_some_and(|l| l.by_phone),
            quiet,
            "welcome back"
        );
        let card = WelcomeCard {
            name,
            since,
            until: now,
            summary,
            quiet,
        };
        if !quick::show_welcome(&app, &core, card) {
            tracing::debug!(target: "core", "welcome back not shown (quiet asked, or the drop mode)");
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(target: "core", error = %e, "welcome back could not start");
    }
}

/// What the drop holds, as the greeting counts it: notifications (missed
/// calls apart) and agents only with their features on.
fn arrivals(core: &AppCore) -> Vec<Arrival> {
    let (notifications, agents) = {
        let f = core.features.lock();
        (f.notifications, f.agents)
    };
    let mut out = Vec::new();
    if notifications {
        let missed = crate::notifications::missed_calls();
        out.extend(crate::notifications::shown().into_iter().map(|n| Arrival {
            at: n.created_at_ms,
            what: if missed.contains(&n.id) {
                What::MissedCall
            } else {
                What::Notification { app: n.app }
            },
        }));
    }
    if agents {
        if let Some(view) = crate::agents::remote_view() {
            out.extend(view.sessions.into_iter().filter_map(|s| {
                let what = match s.state {
                    AgentState::Approval | AgentState::Question => What::AgentWaiting,
                    AgentState::Finished => What::AgentFinished,
                    _ => return None,
                };
                Some(Arrival {
                    at: s.updated_at_ms,
                    what,
                })
            }));
        }
    }
    out.extend(
        crate::recent::present()
            .into_iter()
            .filter(|f| f.source == Source::Download)
            .map(|f| Arrival {
                at: i64::try_from(f.at).unwrap_or(i64::MAX),
                what: What::Download,
            }),
    );
    out
}
