//! «Aviso de volumen alto»: how much sound the user's ears took through the
//! AirPods over the last seven days, against the WHO's weekly limit, as the
//! iPhone's Headphone Notifications do — **as an estimate**.
//!
//! # The limit
//!
//! WHO-ITU H.870 "Safe listening devices and systems" (WHO 2019, revised
//! 2022): a weekly reference exposure of **1.6 Pa²h** for adults — 80 dB(A)
//! for 40 hours a week — on the equal-energy rule (3 dB more halves the
//! time: 83 dB for 20 h, 100 dB for 24 minutes). The dose is the integral of
//! the squared sound pressure over time (ITU Kaleidoscope 2019, "the
//! exposure is then compared to WHO's weekly dose of 1.6 Pa²h for adults and
//! 0.51 Pa²h for sensitive users"). Apple's Headphone Notifications use the
//! same 80 dB / 40 h over 7 days, warn past 100 % and lower the volume
//! (support.apple.com/HT211903).
//!
//! # The estimate (and why it is only one)
//!
//! Apple measures what AirPods play from their own calibrated profiles
//! ("most accurate with AirPods or Beats"; other headphones are estimated
//! from the volume: iPhone User Guide, "Monitor headphone audio levels").
//! Windows knows none of that. What it does know:
//!
//! - the output's peak meter (`IAudioMeterInformation::GetPeakValue`): the
//!   loudest sample sent to the device in the last metering period, 0–1 of
//!   full scale;
//! - the output's volume, in dB (`IAudioEndpointVolume::GetMasterVolumeLevel`).
//!
//! From those: **level ≈ `FULL_VOLUME_DB` + volume (dB) + peak (dBFS)**,
//! where `FULL_VOLUME_DB` stands for loud, modern music (peaks at full
//! scale) at full volume in AirPods, taken as 100 dB — about the most they
//! play, and the top of the iPhone's own «Reduce Loud Audio» slider. Peaks
//! overstate the average level a little (a crest factor of a few dB for
//! today's masters), which errs on the safe side. It is not A-weighted, it
//! does not know the fit of the tips nor noise cancellation, and whether
//! Windows' meter is read before or after the volume is not documented: a
//! headset with its own volume (Bluetooth absolute volume) is metered before
//! it, so the volume is added; with Windows' software volume it is taken as
//! already in the samples. Settings says all this in plain words.
//!
//! Only these daily totals are kept (state/hearing.json), on this PC.

use serde::{Deserialize, Serialize};

/// The WHO's weekly reference exposure for adults, Pa²h (80 dB(A), 40 h).
pub const WEEKLY_PA2H: f64 = 1.6;
/// The reference pressure, 20 µPa (0 dB SPL).
const P0: f64 = 20e-6;
/// A level counted as safe for as long as one likes (80 dB): where «Bajar
/// el volumen solo» brings it.
pub const SAFE_DB: f64 = 80.0;
/// Loud music at full volume in AirPods (see the module's notes).
pub const FULL_VOLUME_DB: f64 = 100.0;
/// Quieter than this (peaks under −50 dBFS) is silence, or near enough.
pub const SILENCE_DBFS: f64 = -50.0;
/// The window: seven days, today included.
pub const DAYS: i64 = 7;
/// One reading stands for at most this long (a PC that slept between two).
pub const MAX_STEP_S: f64 = 5.0;

/// One reading of the output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// The output's volume, dB (0 at full, negative below).
    pub volume_db: f32,
    /// The peak meter, 0–1 of full scale.
    pub peak: f32,
    pub muted: bool,
    /// The meter is read after the volume (Windows' software volume): the
    /// volume is in the samples already.
    pub meter_after_volume: bool,
}

/// The estimated level at the ear, dB SPL; None while silent or muted.
pub fn estimate_db(s: &Sample) -> Option<f64> {
    if s.muted || s.peak.is_nan() || s.peak <= 0.0 {
        return None;
    }
    let peak_dbfs = 20.0 * f64::from(s.peak.min(1.0)).log10();
    if peak_dbfs < SILENCE_DBFS {
        return None;
    }
    let volume = if s.meter_after_volume {
        0.0
    } else {
        f64::from(s.volume_db.clamp(-96.0, 0.0))
    };
    Some(FULL_VOLUME_DB + volume + peak_dbfs)
}

/// The squared sound pressure of a level, Pa².
pub fn pa2(db: f64) -> f64 {
    P0 * P0 * 10f64.powf(db / 10.0)
}

/// The exposure of `secs` seconds at `db`, Pa²h.
pub fn exposure(db: f64, secs: f64) -> f64 {
    pa2(db) * secs.clamp(0.0, MAX_STEP_S) / 3600.0
}

/// The equivalent continuous level of some readings (energy average), dB.
pub fn leq(levels: &[f64]) -> Option<f64> {
    if levels.is_empty() {
        return None;
    }
    let mean = levels.iter().map(|l| 10f64.powf(l / 10.0)).sum::<f64>() / levels.len() as f64;
    Some(10.0 * mean.log10())
}

/// The volume (dB) that brings a level of `leq_db` heard at `volume_db`
/// down to `SAFE_DB`; None when it is not above it.
pub fn safe_volume_db(volume_db: f32, leq_db: f64) -> Option<f32> {
    (leq_db > SAFE_DB + 0.5).then(|| (f64::from(volume_db) - (leq_db - SAFE_DB)) as f32)
}

/// The exposure of each of the last days, and what was warned.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dose {
    /// (day, Pa²h): days counted from 1970-01-01 in local time.
    pub days: Vec<(i64, f64)>,
    /// The last whole multiple of the limit warned for (1: 100 %, 2: 200 %…).
    pub warned: u32,
}

impl Dose {
    /// `secs` seconds heard at `db` on `day`.
    pub fn add(&mut self, day: i64, db: f64, secs: f64) {
        let e = exposure(db, secs);
        if !(e.is_finite() && e > 0.0) {
            return;
        }
        match self.days.iter_mut().find(|(d, _)| *d == day) {
            Some((_, v)) => *v += e,
            None => self.days.push((day, e)),
        }
        self.prune(day);
    }

    fn prune(&mut self, today: i64) {
        self.days
            .retain(|(d, v)| *d > today - DAYS && *d <= today && v.is_finite() && *v >= 0.0);
    }

    /// The exposure of the last seven days, Pa²h.
    pub fn week(&self, today: i64) -> f64 {
        self.days
            .iter()
            .filter(|(d, _)| *d > today - DAYS && *d <= today)
            .map(|(_, v)| v)
            .sum()
    }

    /// The last seven days as a share of the limit, percent.
    pub fn percent(&self, today: i64) -> f64 {
        self.week(today) / WEEKLY_PA2H * 100.0
    }

    /// Whether to warn now: past 100 % of the limit, then again at each
    /// further 100 % (200 %, 300 %…), once each; under 100 % again (old days
    /// leaving the window), it starts over. The percent to say.
    pub fn check(&mut self, today: i64) -> Option<u32> {
        let p = self.percent(today);
        let level = (p / 100.0).floor().clamp(0.0, 1000.0) as u32;
        if level == 0 {
            self.warned = 0;
            return None;
        }
        if level <= self.warned {
            return None;
        }
        self.warned = level;
        Some(p.round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6 * b.abs().max(1.0)
    }

    /// Hours at a level, as one-second readings would add them.
    fn listen(d: &mut Dose, day: i64, db: f64, hours: f64) {
        // Whole hours in big steps (the sum is the same as per second).
        let secs = hours * 3600.0;
        let steps = (secs / MAX_STEP_S).round() as i64;
        for _ in 0..steps {
            d.add(day, db, MAX_STEP_S);
        }
    }

    #[test]
    fn eighty_db_for_forty_hours_is_the_whole_weekly_limit() {
        assert!(close(pa2(80.0) * 40.0, WEEKLY_PA2H));
        let mut d = Dose::default();
        listen(&mut d, 100, 80.0, 40.0);
        assert!((d.percent(100) - 100.0).abs() < 0.01, "{}", d.percent(100));
    }

    #[test]
    fn three_db_more_halves_the_time() {
        let mut d = Dose::default();
        listen(&mut d, 100, 83.0, 20.0);
        assert!((d.percent(100) - 100.0).abs() < 1.0, "{}", d.percent(100));
        // 100 dB: the week's limit in about 24 minutes.
        let mut loud = Dose::default();
        listen(&mut loud, 100, 100.0, 0.4);
        assert!((loud.percent(100) - 100.0).abs() < 0.5, "{}", loud.percent(100));
    }

    #[test]
    fn the_estimate_adds_the_volume_to_the_peak() {
        let full = Sample {
            volume_db: 0.0,
            peak: 1.0,
            muted: false,
            meter_after_volume: false,
        };
        assert!(close(estimate_db(&full).unwrap(), FULL_VOLUME_DB));
        // Peaks at half scale (−6 dBFS) with the volume 10 dB down: ~84 dB.
        let mid = Sample {
            volume_db: -10.0,
            peak: 0.5,
            ..full
        };
        assert!((estimate_db(&mid).unwrap() - 83.98).abs() < 0.01);
        // Windows' own volume: already in the samples.
        let software = Sample {
            meter_after_volume: true,
            ..mid
        };
        assert!((estimate_db(&software).unwrap() - 93.98).abs() < 0.01);
    }

    #[test]
    fn silence_and_mute_are_no_sound() {
        let s = Sample {
            volume_db: 0.0,
            peak: 0.002,
            muted: false,
            meter_after_volume: false,
        };
        assert_eq!(estimate_db(&s), None);
        assert_eq!(
            estimate_db(&Sample {
                peak: 0.8,
                muted: true,
                ..s
            }),
            None
        );
        assert_eq!(estimate_db(&Sample { peak: 0.0, ..s }), None);
        assert_eq!(estimate_db(&Sample { peak: f32::NAN, ..s }), None);
    }

    #[test]
    fn only_the_last_seven_days_count() {
        let mut d = Dose::default();
        listen(&mut d, 10, 80.0, 20.0);
        listen(&mut d, 14, 80.0, 10.0);
        assert!((d.percent(14) - 75.0).abs() < 0.01);
        // Day 10 is still in the window on day 16, gone on day 17.
        assert!((d.percent(16) - 75.0).abs() < 0.01);
        assert!((d.percent(17) - 25.0).abs() < 0.01);
        // Adding on a later day drops what left the window.
        d.add(30, 80.0, 1.0);
        assert_eq!(d.days.len(), 1);
    }

    #[test]
    fn a_long_gap_counts_as_one_reading_at_most() {
        let mut d = Dose::default();
        d.add(1, 90.0, 3600.0);
        assert!(close(d.week(1), exposure(90.0, MAX_STEP_S)));
        d.add(1, f64::NAN, 1.0);
        d.add(1, 90.0, -3.0);
        assert!(close(d.week(1), exposure(90.0, MAX_STEP_S)));
    }

    #[test]
    fn warns_past_the_limit_once_then_at_each_further_hundred() {
        let mut d = Dose::default();
        listen(&mut d, 5, 80.0, 39.0);
        assert_eq!(d.check(5), None);
        listen(&mut d, 5, 80.0, 3.0);
        assert_eq!(d.check(5), Some(105));
        assert_eq!(d.check(5), None);
        listen(&mut d, 6, 80.0, 40.0);
        assert_eq!(d.check(6), Some(205));
        // A week later it is all gone: it starts over.
        assert_eq!(d.check(20), None);
        assert_eq!(d.warned, 0);
    }

    #[test]
    fn the_safe_volume_brings_the_level_to_eighty() {
        assert_eq!(safe_volume_db(-6.0, 92.0), Some(-18.0));
        assert_eq!(safe_volume_db(-6.0, 80.2), None);
        assert_eq!(safe_volume_db(-6.0, 70.0), None);
        assert!((leq(&[80.0, 80.0]).unwrap() - 80.0).abs() < 1e-9);
        // Energy average: 90 and 70 → ~87 dB, not 80.
        assert!((leq(&[90.0, 70.0]).unwrap() - 87.03).abs() < 0.01);
        assert_eq!(leq(&[]), None);
    }

    #[test]
    fn the_file_reads_leniently() {
        let d: Dose = serde_json::from_str(r#"{"days":[[3,0.5]],"warned":1}"#).unwrap();
        assert_eq!(d.days, vec![(3, 0.5)]);
        let empty: Dose = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Dose::default());
        let mut d = Dose::default();
        listen(&mut d, 2, 85.0, 1.0);
        let back: Dose = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }
}
