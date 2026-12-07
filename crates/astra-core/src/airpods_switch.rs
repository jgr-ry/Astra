//! «Cambiar solos al PC»: the user's AirPods put in an ear while they are
//! connected to this PC but the sound goes out through something else (the
//! speakers, a monitor), and the sound moves to them — as an iPhone or a Mac
//! does with "Connect to This iPhone/Mac: Automatically". Taken out (both)
//! for a while, it can go back to where it was.
//!
//! Pure: the app hands over which buds are in an ear (the Proximity Pairing
//! advertisement, `crate::airpods::decode`, or AAP's ear notification,
//! `crate::aap`), and the outputs as the system lists them now; this says
//! when to switch and where to. The in-ear flicker is left out by the same
//! settling as ear detection (`crate::airpods_ear::EarDetector`).
//!
//! It does not fight the user:
//! - the user's own change of output (Windows' sound settings, ASTRA's Sound
//!   page, a keyboard app…) within `MANUAL_QUIET_MS` means no switch;
//! - a change the system makes by itself (a device that came or went) is not
//!   the user's: Windows moves the sound off AirPods that disconnect, and
//!   onto a new headset that connects;
//! - one switch per putting-in: back to the speakers by hand while wearing
//!   them, it stays there;
//! - «Deshacer» within `UNDO_MS` goes back and counts as the user's change;
//! - back to the previous output only if the sound still goes out through
//!   the AirPods (nobody chose another meanwhile) and that output is still
//!   there.
//!
//! What "connected to this PC" means: the AirPods' own output is in the
//! system's list (Windows lists a Bluetooth headset's render endpoint as
//! active only while it is connected to this PC). The advertisement's
//! "connected" byte is not enough: it says connected to *something*, the
//! iPhone included.

use crate::airpods_ear::{EarDetector, PauseWhen, Worn};

/// The user chose an output by hand this recently: no switch.
pub const MANUAL_QUIET_MS: u64 = 3 * 60_000;
/// Put in, the AirPods may connect to the PC a moment later (out of the
/// case they reconnect to the last device): the switch waits this long.
pub const WEAR_WAIT_MS: u64 = 20_000;
/// «Deshacer» is taken this long after the switch (the alert shows it 6 s).
pub const UNDO_MS: u64 = 8_000;
/// A change of output this soon after ASTRA asked for it is ASTRA's own.
const OWN_CHANGE_MS: u64 = 10_000;
/// Minutes with both out before going back: the choices Settings offers.
pub const BACK_MINUTES: [u8; 5] = [1, 2, 5, 10, 15];
/// The default.
pub const BACK_DEFAULT_MINUTES: u8 = 5;

/// The outputs as the system lists them now (ids: what the platform's
/// `set_output` takes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outputs {
    /// The output the sound goes out through now.
    pub current: Option<String>,
    /// The user's AirPods' output, when listed (connected to this PC).
    pub airpods: Option<String>,
    /// Every output listed (to tell a device that went from a choice).
    pub listed: Vec<String>,
}

impl Outputs {
    fn has(&self, id: &str) -> bool {
        self.listed.iter().any(|l| l == id)
    }
}

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Make `to` (the AirPods) the default; `from` was.
    ToAirPods { to: String, from: String },
    /// Back to `to`, where the sound went before (both out long enough).
    Back { to: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Done {
    from: String,
    to: String,
    at: u64,
}

/// The state machine. Times in ms on a monotonic clock.
#[derive(Debug, Clone, Default)]
pub struct AutoSwitch {
    /// Only for its settling: what it says to pause is not used here.
    ear: EarDetector,
    /// A bud in an ear, as last settled (None: not heard lately).
    in_ear: Option<bool>,
    /// Just put in (from both out): the switch may happen until `WEAR_WAIT_MS`.
    put_in: Option<u64>,
    /// Both out (or not heard: in the closed case, out of reach) since.
    out_since: Option<u64>,
    /// The user's last own change of output.
    manual_at: Option<u64>,
    /// ASTRA's switch to the AirPods, while it stands.
    done: Option<Done>,
    /// The output ASTRA just asked for (to tell its change from the user's).
    own: Option<(String, u64)>,
    /// The outputs as last seen.
    last: Option<Outputs>,
    /// Back to the previous output after this long with both out (None: never).
    back_after: Option<u64>,
}

impl AutoSwitch {
    pub fn new(back_after_ms: Option<u64>) -> Self {
        Self {
            ear: EarDetector::new(PauseWhen::BothOut),
            back_after: back_after_ms,
            ..Self::default()
        }
    }

    pub fn set_back_after(&mut self, ms: Option<u64>) {
        self.back_after = ms;
    }

    /// The buds as one message says.
    pub fn worn(&mut self, now: u64, worn: Worn) {
        let _ = self.ear.observe(now, worn);
        self.settle(now);
    }

    fn settle(&mut self, now: u64) {
        let _ = self.ear.tick(now);
        let any = self.ear.settled(now).map(|w| w.left || w.right);
        let before = std::mem::replace(&mut self.in_ear, any);
        match (before, any) {
            // Put in: from both out (heard so), not from silence — the first
            // word heard is where things are.
            (Some(false), Some(true)) => {
                self.put_in = Some(now);
                self.out_since = None;
            }
            (_, Some(true)) => self.out_since = None,
            // Out, or gone quiet (in the closed case, out of reach): counts as out.
            (Some(true), Some(false) | None) | (None, Some(false)) => {
                self.out_since.get_or_insert(now);
                self.put_in = None;
            }
            _ => {}
        }
    }

    /// The outputs as the system lists them now (read every few seconds,
    /// and when the system says the default changed).
    pub fn outputs(&mut self, now: u64, o: &Outputs) {
        if let Some(last) = &self.last {
            if o.current != last.current {
                let ours = self
                    .own
                    .as_ref()
                    .is_some_and(|(id, at)| o.current.as_deref() == Some(id) && now.saturating_sub(*at) <= OWN_CHANGE_MS);
                // The user's choice: from an output still there to one that
                // was already there. A device that went (the sound moved off
                // it) or came (Windows moves the sound onto a new headset)
                // is the system's doing.
                let from_still_there = last.current.as_deref().is_none_or(|c| o.has(c));
                let to_was_there = o.current.as_deref().is_some_and(|c| last.has(c));
                if ours {
                    self.own = None;
                } else if from_still_there && to_was_there {
                    self.manual_at = Some(now);
                    self.put_in = None;
                    // Moved off what ASTRA chose: nothing to go back from.
                    if self
                        .done
                        .as_ref()
                        .is_some_and(|d| o.current.as_deref() != Some(d.to.as_str()))
                    {
                        self.done = None;
                    }
                }
            }
        }
        // The AirPods went (disconnected): nothing to undo or go back from.
        if self.done.as_ref().is_some_and(|d| !o.has(&d.to)) {
            self.done = None;
        }
        self.last = Some(o.clone());
    }

    /// Time passes (every half second or so): what to do now, if anything.
    pub fn tick(&mut self, now: u64, o: &Outputs) -> Option<Switch> {
        self.settle(now);
        if self
            .own
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_sub(*at) > OWN_CHANGE_MS)
        {
            self.own = None;
        }
        if let Some(at) = self.put_in {
            if now.saturating_sub(at) > WEAR_WAIT_MS {
                self.put_in = None;
            } else if self.in_ear == Some(true) {
                let quiet = self.manual_at.is_some_and(|m| now.saturating_sub(m) < MANUAL_QUIET_MS);
                match (o.airpods.as_ref(), o.current.as_ref()) {
                    // Already there, or the user chose lately: nothing, this time.
                    (Some(a), Some(c)) if a == c => self.put_in = None,
                    _ if quiet => self.put_in = None,
                    (Some(a), Some(c)) => {
                        self.put_in = None;
                        self.done = Some(Done {
                            from: c.clone(),
                            to: a.clone(),
                            at: now,
                        });
                        self.own = Some((a.clone(), now));
                        return Some(Switch::ToAirPods {
                            to: a.clone(),
                            from: c.clone(),
                        });
                    }
                    // Not connected to this PC (yet): wait.
                    _ => {}
                }
            }
        }
        let (Some(d), Some(after), Some(out)) = (self.done.as_ref(), self.back_after, self.out_since) else {
            return None;
        };
        if self.in_ear == Some(true) || now.saturating_sub(out) < after {
            return None;
        }
        if !o.has(&d.from) || o.current.as_deref() != Some(d.to.as_str()) {
            // Where it was is gone, or the sound is elsewhere already.
            self.done = None;
            return None;
        }
        let to = d.from.clone();
        self.done = None;
        self.own = Some((to.clone(), now));
        Some(Switch::Back { to })
    }

    /// «Deshacer»: where to go back to, if the switch is recent enough. It
    /// counts as the user's choice (no switch again for a while).
    pub fn undo(&mut self, now: u64) -> Option<String> {
        let d = self.done.take_if(|d| now.saturating_sub(d.at) <= UNDO_MS)?;
        self.manual_at = Some(now);
        self.put_in = None;
        self.own = Some((d.from.clone(), now));
        Some(d.from)
    }

    /// The switch asked for could not be made (the output went meanwhile).
    pub fn failed(&mut self) {
        self.done = None;
        self.own = None;
    }

    /// Whether ASTRA just moved the sound to `id` (its own alert says it:
    /// the plain "Now playing through" is left out).
    pub fn just_moved_to(&self, now: u64, id: &str) -> bool {
        self.own
            .as_ref()
            .is_some_and(|(o, at)| o == id && now.saturating_sub(*at) <= OWN_CHANGE_MS)
    }
}

/// Minutes of Settings' choice, made one of `BACK_MINUTES`.
pub fn back_minutes(m: u8) -> u8 {
    if BACK_MINUTES.contains(&m) {
        m
    } else {
        BACK_DEFAULT_MINUTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: Worn = Worn { left: true, right: true };
    const OUT: Worn = Worn {
        left: false,
        right: false,
    };
    const SPEAKERS: &str = "{0.0.0}.{speakers}";
    const PODS: &str = "{0.0.0}.{airpods}";
    const MONITOR: &str = "{0.0.0}.{hdmi}";

    fn outs(current: &str, airpods: bool) -> Outputs {
        let mut listed = vec![SPEAKERS.to_string(), MONITOR.to_string()];
        if airpods {
            listed.push(PODS.to_string());
        }
        Outputs {
            current: Some(current.to_string()),
            airpods: airpods.then(|| PODS.to_string()),
            listed,
        }
    }

    /// Messages every 300 ms (as the AirPods advertise) saying `w`, from
    /// `from` to `to`, with the outputs `o` read alongside; what it asked.
    fn run(s: &mut AutoSwitch, from: u64, to: u64, w: Option<Worn>, o: &Outputs) -> Vec<Switch> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            if let Some(w) = w {
                s.worn(t, w);
            }
            s.outputs(t, o);
            out.extend(s.tick(t, o));
            t += 300;
        }
        out
    }

    #[test]
    fn put_in_while_the_speakers_play_moves_the_sound_to_the_airpods() {
        let mut s = AutoSwitch::new(None);
        let o = outs(SPEAKERS, true);
        assert!(run(&mut s, 0, 3_000, Some(OUT), &o).is_empty());
        let did = run(&mut s, 3_300, 8_000, Some(IN), &o);
        assert_eq!(
            did,
            vec![Switch::ToAirPods {
                to: PODS.into(),
                from: SPEAKERS.into()
            }]
        );
        // The system follows; that change is ASTRA's, not the user's.
        let now = outs(PODS, true);
        assert!(s.just_moved_to(8_300, PODS));
        assert!(run(&mut s, 8_300, 12_000, Some(IN), &now).is_empty());
        assert!(s.manual_at.is_none());
    }

    #[test]
    fn already_worn_when_first_heard_is_where_things_are() {
        let mut s = AutoSwitch::new(None);
        assert!(run(&mut s, 0, 10_000, Some(IN), &outs(SPEAKERS, true)).is_empty());
    }

    #[test]
    fn a_flicker_of_the_sensor_is_not_putting_them_in() {
        let mut s = AutoSwitch::new(None);
        let o = outs(SPEAKERS, true);
        run(&mut s, 0, 3_000, Some(OUT), &o);
        // One message says "in", the rest "out".
        s.worn(3_300, IN);
        assert!(s.tick(3_300, &o).is_none());
        assert!(run(&mut s, 3_600, 10_000, Some(OUT), &o).is_empty());
    }

    #[test]
    fn the_users_own_choice_lately_means_no_switch() {
        let mut s = AutoSwitch::new(None);
        run(&mut s, 0, 1_000, Some(OUT), &outs(SPEAKERS, true));
        // The user picks the monitor by hand (both listed before and after).
        run(&mut s, 1_300, 3_000, Some(OUT), &outs(MONITOR, true));
        assert!(run(&mut s, 3_300, 9_000, Some(IN), &outs(MONITOR, true)).is_empty());
        // Out and in again after the quiet: it switches then.
        let later = MANUAL_QUIET_MS + 10_000;
        run(&mut s, later, later + 4_000, Some(OUT), &outs(MONITOR, true));
        let did = run(&mut s, later + 4_300, later + 9_000, Some(IN), &outs(MONITOR, true));
        assert_eq!(
            did,
            vec![Switch::ToAirPods {
                to: PODS.into(),
                from: MONITOR.into()
            }]
        );
    }

    #[test]
    fn a_device_that_comes_or_goes_is_not_the_users_choice() {
        let mut s = AutoSwitch::new(None);
        // The AirPods connect: Windows moves the sound to them, then they
        // disconnect and it moves back to the speakers.
        run(&mut s, 0, 1_000, None, &outs(SPEAKERS, false));
        run(&mut s, 1_300, 2_000, None, &outs(PODS, true));
        run(&mut s, 2_300, 3_000, None, &outs(SPEAKERS, false));
        assert!(s.manual_at.is_none());
    }

    #[test]
    fn put_in_before_they_connect_waits_a_moment_for_them() {
        let mut s = AutoSwitch::new(None);
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, false));
        assert!(run(&mut s, 3_300, 10_000, Some(IN), &outs(SPEAKERS, false)).is_empty());
        // They connect to the PC some seconds later.
        let did = run(&mut s, 10_300, 12_000, Some(IN), &outs(SPEAKERS, true));
        assert_eq!(did.len(), 1);

        // Too late (past `WEAR_WAIT_MS`): nothing.
        let mut s = AutoSwitch::new(None);
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, false));
        run(&mut s, 3_300, 3_300 + WEAR_WAIT_MS + 4_000, Some(IN), &outs(SPEAKERS, false));
        let t = 3_300 + WEAR_WAIT_MS + 4_300;
        assert!(run(&mut s, t, t + 3_000, Some(IN), &outs(SPEAKERS, true)).is_empty());
    }

    #[test]
    fn once_per_putting_in_back_to_the_speakers_by_hand_stays() {
        let mut s = AutoSwitch::new(Some(60_000));
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        assert_eq!(run(&mut s, 3_300, 8_000, Some(IN), &outs(SPEAKERS, true)).len(), 1);
        run(&mut s, 8_300, 20_000, Some(IN), &outs(PODS, true));
        // The user goes back to the speakers while wearing them.
        assert!(run(&mut s, 20_300, 60_000, Some(IN), &outs(SPEAKERS, true)).is_empty());
        assert!(s.manual_at.is_some());
        // Taken out for long: nothing to go back to (the user chose).
        assert!(run(&mut s, 60_300, 200_000, Some(OUT), &outs(SPEAKERS, true)).is_empty());
    }

    #[test]
    fn both_out_long_enough_goes_back_where_it_was() {
        let mut s = AutoSwitch::new(Some(2 * 60_000));
        run(&mut s, 0, 3_000, Some(OUT), &outs(MONITOR, true));
        run(&mut s, 3_300, 8_000, Some(IN), &outs(MONITOR, true));
        run(&mut s, 8_300, 60_000, Some(IN), &outs(PODS, true));
        // Out a minute: not yet.
        assert!(run(&mut s, 60_300, 120_000, Some(OUT), &outs(PODS, true)).is_empty());
        // In the closed case (no word from them): still out; past 2 min, back.
        let did = run(&mut s, 120_300, 200_000, None, &outs(PODS, true));
        assert_eq!(did, vec![Switch::Back { to: MONITOR.into() }]);
        assert!(s.done.is_none());
    }

    #[test]
    fn back_in_before_the_time_is_up_stays_on_the_airpods() {
        let mut s = AutoSwitch::new(Some(60_000));
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        run(&mut s, 3_300, 8_000, Some(IN), &outs(SPEAKERS, true));
        run(&mut s, 8_300, 20_000, Some(IN), &outs(PODS, true));
        run(&mut s, 20_300, 50_000, Some(OUT), &outs(PODS, true));
        assert!(run(&mut s, 50_300, 200_000, Some(IN), &outs(PODS, true)).is_empty());
    }

    #[test]
    fn going_back_is_an_option() {
        let mut s = AutoSwitch::new(None);
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        run(&mut s, 3_300, 8_000, Some(IN), &outs(SPEAKERS, true));
        run(&mut s, 8_300, 20_000, Some(IN), &outs(PODS, true));
        assert!(run(&mut s, 20_300, 40 * 60_000, Some(OUT), &outs(PODS, true)).is_empty());
    }

    #[test]
    fn undo_goes_back_and_counts_as_the_users_choice() {
        let mut s = AutoSwitch::new(Some(60_000));
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        let did = run(&mut s, 3_300, 6_000, Some(IN), &outs(SPEAKERS, true));
        assert_eq!(did.len(), 1);
        // About three seconds after it switched (at ~4.2 s).
        assert_eq!(s.undo(7_000).as_deref(), Some(SPEAKERS));
        assert!(s.undo(7_500).is_none());
        run(&mut s, 7_500, 12_000, Some(IN), &outs(SPEAKERS, true));
        // Out and in again soon: no switch (the user said no).
        run(&mut s, 12_300, 16_000, Some(OUT), &outs(SPEAKERS, true));
        assert!(run(&mut s, 16_300, 22_000, Some(IN), &outs(SPEAKERS, true)).is_empty());
    }

    #[test]
    fn undo_too_late_does_nothing() {
        let mut s = AutoSwitch::new(None);
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        run(&mut s, 3_300, 6_000, Some(IN), &outs(SPEAKERS, true));
        assert!(s.undo(6_000 + UNDO_MS + 1_000).is_none());
    }

    #[test]
    fn airpods_that_disconnect_leave_nothing_to_go_back_from() {
        let mut s = AutoSwitch::new(Some(60_000));
        run(&mut s, 0, 3_000, Some(OUT), &outs(SPEAKERS, true));
        run(&mut s, 3_300, 8_000, Some(IN), &outs(SPEAKERS, true));
        run(&mut s, 8_300, 10_000, Some(IN), &outs(PODS, true));
        // Into the case: they disconnect, Windows moves the sound itself.
        run(&mut s, 10_300, 12_000, None, &outs(SPEAKERS, false));
        assert!(s.done.is_none());
        assert!(run(&mut s, 12_300, 200_000, None, &outs(SPEAKERS, false)).is_empty());
    }

    #[test]
    fn minutes_are_one_of_the_choices() {
        assert_eq!(back_minutes(10), 10);
        assert_eq!(back_minutes(0), BACK_DEFAULT_MINUTES);
        assert_eq!(back_minutes(99), BACK_DEFAULT_MINUTES);
    }
}
