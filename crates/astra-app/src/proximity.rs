//! «Bloquear al alejarte» (Settings › iPhone): ASTRA locks the PC itself when
//! the user's paired iPhone goes out of Bluetooth range, without waiting for
//! Windows' own Dynamic Lock (which may only take effect after signing in
//! again, and is not needed for this).
//!
//! While it is on (`general.lock_away`, with a phone chosen in
//! `general.lock_phone`), a thread asks every 15 s whether the phone answers
//! (astra-platform `phone_presence`: a Bluetooth query only a phone in range
//! answers; nothing is exchanged) and how long the keyboard and mouse have
//! been idle (`idle`); astra-core `proximity` decides when to lock (about
//! 45 s away, nobody typing, once per absence, never before the phone has
//! been seen). Paused while the session is locked or the PC asleep. Never
//! unlocks. Logs say when it locked, never the phone's address.
//!
//! «Encender la pantalla al volver» (`general.wake_back`): after a lock of
//! its own, it keeps looking while the PC is locked, every 5 s, and turns
//! the screen on once the phone is back near for two looks in a row
//! (astra-core `welcome::Return`; platform `phone_presence::wake_display`).
//! The PIN or password is still asked: Windows lets no app unlock.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use astra_core::proximity::{self, State, Tracker, Verdict};
use astra_core::welcome::{self, Return, Wake};
use astra_platform::idle::IdleClock;
use astra_platform::phone_presence;
use parking_lot::Mutex;
use serde::Serialize;

use crate::AppCore;

/// How long one look for the phone may take.
const LIMIT: Duration = Duration::from_secs(8);

/// How it stands, for Settings (`apple_lock_state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LockState {
    Off,
    /// Not on this system (Linux).
    Unsupported,
    /// On, but no phone chosen.
    NoPhone,
    Checking,
    Near,
    Away,
    /// Not seen since it was switched on: its Bluetooth may be off.
    NotSeen,
    /// The PC's Bluetooth says nothing (off).
    Unavailable,
}

impl From<State> for LockState {
    fn from(s: State) -> Self {
        match s {
            State::Checking => LockState::Checking,
            State::Near => LockState::Near,
            State::Away => LockState::Away,
            State::NotSeen => LockState::NotSeen,
            State::Unavailable => LockState::Unavailable,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockStatus {
    pub state: LockState,
}

enum Msg {
    /// Awake: look now, and no lock for a while.
    Rest,
    /// Unlocked: the same, and no more looking for the phone's return.
    Unlocked,
    Stop,
}

struct Running {
    tx: Sender<Msg>,
    address: u64,
}

static RUN: Mutex<Option<Running>> = Mutex::new(None);
/// What Settings is told, and which run wrote it (a stopped one no longer does).
static STATE: Mutex<LockState> = Mutex::new(LockState::Off);
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The session is locked: nothing is looked for, nothing locked.
static LOCKED: AtomicBool = AtomicBool::new(false);
/// «Encender la pantalla al volver» is on.
static WAKE_BACK: AtomicBool = AtomicBool::new(false);

fn set_state(generation: u64, state: LockState) {
    let mut s = STATE.lock();
    if GENERATION.load(Ordering::SeqCst) == generation && *s != state {
        tracing::debug!(target: "apple", ?state, "lock away");
        *s = state;
    }
}

/// What the settings ask for: `None` off; `Some(None)` on without a phone.
fn wanted(core: &AppCore) -> Option<Option<u64>> {
    let g = core.general.lock();
    g.lock_away.then(|| proximity::parse_address(&g.lock_phone))
}

/// Starts, stops or restarts it as the settings say (at start, and when
/// `lock_away`, `lock_phone` or `wake_back` change).
pub fn apply(core: &AppCore) {
    WAKE_BACK.store(core.general.lock().wake_back, Ordering::Relaxed);
    let wanted = wanted(core);
    let mut run = RUN.lock();
    let address = wanted.flatten().filter(|_| phone_presence::supported());
    if address.is_some() && run.as_ref().map(|r| r.address) == address {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(r) = run.take() {
        let _ = r.tx.send(Msg::Stop);
        tracing::info!(target: "apple", "lock away off");
    }
    *STATE.lock() = match wanted {
        None => LockState::Off,
        Some(_) if !phone_presence::supported() => LockState::Unsupported,
        Some(None) => LockState::NoPhone,
        Some(Some(_)) => LockState::Checking,
    };
    let Some(address) = address else { return };
    let (tx, rx) = mpsc::channel::<Msg>();
    let spawned = std::thread::Builder::new()
        .name("astra-lock-away".into())
        .spawn(move || watch(address, generation, &rx));
    match spawned {
        Ok(_) => {
            tracing::info!(target: "apple", "lock away on");
            *run = Some(Running { tx, address });
        }
        Err(e) => tracing::error!(target: "apple", error = %e, "lock away could not start"),
    }
}

fn watch(address: u64, generation: u64, rx: &mpsc::Receiver<Msg>) {
    let start = Instant::now();
    let now = || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut tracker = Tracker::new(now());
    let mut clock = IdleClock::new();
    let every = Duration::from_millis(proximity::CHECK_EVERY_MS);
    // Locked by ASTRA for the phone: its return is looked for.
    let mut back: Option<Return> = None;
    loop {
        let mut wait = every;
        let watching_return = back.is_some() && LOCKED.load(Ordering::Relaxed) && WAKE_BACK.load(Ordering::Relaxed);
        if watching_return && !crate::system::suspended() {
            let seen = phone_presence::check(address, LIMIT);
            if GENERATION.load(Ordering::SeqCst) != generation {
                break;
            }
            let still = LOCKED.load(Ordering::Relaxed) && WAKE_BACK.load(Ordering::Relaxed);
            if let Some(r) = back.as_mut().filter(|_| still) {
                if r.check(seen, now()) == Wake::Screen {
                    match phone_presence::wake_display() {
                        Ok(()) => tracing::info!(target: "apple", "screen on: the iPhone is back"),
                        Err(e) => tracing::warn!(target: "apple", error = %e, "could not turn the screen on"),
                    }
                }
            }
            wait = Duration::from_millis(welcome::LOCKED_CHECK_MS);
        } else if !paused() {
            let seen = phone_presence::check(address, LIMIT);
            // Switched off, the session locked or the PC asleep meanwhile.
            if GENERATION.load(Ordering::SeqCst) != generation {
                break;
            }
            if !paused() {
                let idle = clock.idle().map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
                if tracker.check(seen, idle, now()) == Verdict::Lock {
                    // Told first: Windows reports the lock right after.
                    crate::welcome::phone_locked();
                    match phone_presence::lock_session() {
                        Ok(()) => {
                            tracing::info!(target: "apple", "PC locked: the iPhone went away");
                            back = Some(Return::new());
                        }
                        Err(e) => tracing::warn!(target: "apple", error = %e, "could not lock the PC"),
                    }
                }
                set_state(generation, tracker.state().into());
            }
        }
        match rx.recv_timeout(wait) {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Msg::Rest) => {
                tracker.rest(now());
                if let Some(r) = back.as_mut() {
                    r.rest();
                }
            }
            Ok(Msg::Unlocked) => {
                tracker.rest(now());
                back = None;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn paused() -> bool {
    LOCKED.load(Ordering::Relaxed) || crate::system::suspended()
}

/// The session was locked (true) or unlocked (false).
pub fn session_locked(locked: bool) {
    LOCKED.store(locked, Ordering::Relaxed);
    if !locked {
        if let Some(r) = RUN.lock().as_ref() {
            let _ = r.tx.send(Msg::Unlocked);
        }
    }
}

/// Back from sleep or the lock screen: no lock for a minute, and the phone
/// must be seen again before it may lock.
pub fn rest() {
    if let Some(r) = RUN.lock().as_ref() {
        let _ = r.tx.send(Msg::Rest);
    }
}

/// ASTRA is closing.
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(r) = RUN.lock().take() {
        let _ = r.tx.send(Msg::Stop);
    }
}

/// How it stands now (Settings polls it while the iPhone page is open).
#[tauri::command]
pub fn apple_lock_state() -> LockStatus {
    LockStatus { state: *STATE.lock() }
}
