//! Screen time (Settings › Your PC): how long the PC was used, per app, today
//! and this week. The app samples the window in front every few seconds
//! while the user is there (not idle, not locked) and adds those seconds here;
//! five weeks are kept on this PC and never sent anywhere.
//!
//! Days are local days counted from 1970-01-01 (the app works them out).

use serde::{Deserialize, Serialize};

/// Days kept: five weeks.
pub const KEEP_DAYS: i64 = 35;
/// Away from the keyboard and mouse longer than this: not counted.
pub const IDLE_SECS: u64 = 120;
/// Apps kept per day (the rest of a very busy day goes to the last one seen).
const MAX_APPS: usize = 200;
/// Apps listed in Settings.
pub const TOP: usize = 10;

/// One day's seconds per app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub day: i64,
    /// App name → seconds in front.
    pub apps: Vec<(String, u32)>,
}

/// Everything kept (`state/screen-time.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenTime {
    /// Oldest first.
    pub days: Vec<Day>,
    /// App name → its program file, for its icon (the last one seen).
    #[serde(default)]
    pub exes: Vec<(String, String)>,
}

/// The days Settings asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Range {
    Today,
    Week,
}

/// One app's time in the summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTime {
    pub name: String,
    pub minutes: u32,
}

/// What Settings shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub today_minutes: u32,
    pub week_minutes: u32,
    /// The range's top apps, most first.
    pub apps: Vec<AppTime>,
    /// This week's minutes, Monday to Sunday.
    pub week_days: [u32; 7],
    /// Today, 0 (Monday) to 6 (Sunday).
    pub weekday: u8,
}

/// 0 for Monday … 6 for Sunday (1970-01-01 was a Thursday).
pub fn weekday(day: i64) -> u8 {
    (day + 3).rem_euclid(7) as u8
}

/// The Monday of `day`'s week.
pub fn monday_of(day: i64) -> i64 {
    day - i64::from(weekday(day))
}

/// The user is there: touched something within two minutes, and the session
/// is not locked. An idle time the system does not give counts as there.
pub fn active(idle_secs: Option<u64>, locked: bool) -> bool {
    !locked && idle_secs.is_none_or(|s| s <= IDLE_SECS)
}

/// Programs that are Windows itself showing no app (the lock screen, the
/// task switcher, the desktop's shell when nothing is in front) and ASTRA:
/// not counted.
pub fn counted(exe_file: &str) -> bool {
    let f = exe_file.to_ascii_lowercase();
    ![
        "astra.exe",
        "astra",
        "lockapp.exe",
        "logonui.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "shellhost.exe",
        "applicationframehost.exe",
        "",
    ]
    .contains(&f.as_str())
}

/// A name fit to keep: trimmed, without control characters, not too long.
pub fn clean_name(raw: &str) -> Option<String> {
    let s: String = raw.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// What to call the program in `exe`: its name in the Start menu when it is
/// there (a Store app by its package, a desktop app by its file), else the
/// program's own description, else its file name.
pub fn display_name(exe: &str, description: Option<&str>, apps: &[crate::actions::App]) -> Option<String> {
    let lower = exe.replace('/', "\\").to_lowercase();
    let file = lower.rsplit('\\').next().unwrap_or(&lower);
    // A Store app: …\WindowsApps\<name>_<version>_<arch>_<res>_<publisher>\…
    if let Some(rest) = lower.split("\\windowsapps\\").nth(1) {
        let folder = rest.split('\\').next().unwrap_or("");
        let parts: Vec<&str> = folder.split('_').collect();
        if parts.len() >= 2 {
            let family = format!("{}_{}!", parts[0], parts[parts.len() - 1]);
            if let Some(a) = apps.iter().find(|a| a.id.to_lowercase().starts_with(&family)) {
                return clean_name(&a.name);
            }
        }
    }
    if !file.is_empty() {
        let tail = format!("\\{file}");
        if let Some(a) = apps.iter().find(|a| a.id.replace('/', "\\").to_lowercase().ends_with(&tail)) {
            return clean_name(&a.name);
        }
    }
    if let Some(d) = description.and_then(clean_name) {
        return Some(d);
    }
    let original = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    clean_name(original.rsplit_once('.').map_or(original, |(s, _)| s))
}

fn minutes(secs: u64) -> u32 {
    u32::try_from((secs + 30) / 60).unwrap_or(u32::MAX)
}

impl ScreenTime {
    /// Adds `secs` in front to `app` on `day`.
    pub fn add(&mut self, day: i64, app: &str, exe: Option<&str>, secs: u32) {
        let Some(name) = clean_name(app) else { return };
        let at = match self.days.iter().position(|d| d.day == day) {
            Some(i) => i,
            None => {
                let i = self.days.iter().position(|d| d.day > day).unwrap_or(self.days.len());
                self.days.insert(i, Day { day, apps: Vec::new() });
                i
            }
        };
        let d = &mut self.days[at];
        let full = d.apps.len() >= MAX_APPS;
        match d.apps.iter().position(|(n, _)| *n == name) {
            Some(i) => d.apps[i].1 = d.apps[i].1.saturating_add(secs),
            None if !full => d.apps.push((name.clone(), secs)),
            None => {
                if let Some((_, s)) = d.apps.last_mut() {
                    *s = s.saturating_add(secs);
                }
            }
        }
        if let Some(exe) = exe.filter(|e| !e.is_empty() && e.len() < 1024) {
            match self.exes.iter_mut().find(|(n, _)| *n == name) {
                Some((_, e)) => exe.clone_into(e),
                None => self.exes.push((name, exe.to_string())),
            }
        }
    }

    /// Forgets days older than five weeks (and days in the future: a clock
    /// put back), and the files of apps no longer listed.
    pub fn prune(&mut self, today: i64) {
        self.days.retain(|d| d.day > today - KEEP_DAYS && d.day <= today);
        let days = &self.days;
        self.exes
            .retain(|(n, _)| days.iter().any(|d| d.apps.iter().any(|(a, _)| a == n)));
    }

    /// The program file last seen for an app.
    pub fn exe_of(&self, app: &str) -> Option<&str> {
        self.exes.iter().find(|(n, _)| n == app).map(|(_, e)| e.as_str())
    }

    fn seconds(&self, from: i64, to: i64) -> u64 {
        self.days
            .iter()
            .filter(|d| d.day >= from && d.day <= to)
            .flat_map(|d| d.apps.iter())
            .map(|(_, s)| u64::from(*s))
            .sum()
    }

    /// Today's and this week's time, the range's top apps and each day of the week.
    pub fn summary(&self, today: i64, range: Range) -> Summary {
        let monday = monday_of(today);
        let from = match range {
            Range::Today => today,
            Range::Week => monday,
        };
        let mut by: Vec<(String, u64)> = Vec::new();
        for d in self.days.iter().filter(|d| d.day >= from && d.day <= today) {
            for (name, s) in &d.apps {
                match by.iter_mut().find(|(n, _)| n == name) {
                    Some((_, t)) => *t += u64::from(*s),
                    None => by.push((name.clone(), u64::from(*s))),
                }
            }
        }
        by.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let apps = by
            .into_iter()
            .map(|(name, s)| AppTime {
                name,
                minutes: minutes(s),
            })
            .filter(|a| a.minutes > 0)
            .take(TOP)
            .collect();
        let mut week_days = [0u32; 7];
        for (i, m) in week_days.iter_mut().enumerate() {
            let d = monday + i as i64;
            *m = minutes(self.seconds(d, d));
        }
        Summary {
            today_minutes: minutes(self.seconds(today, today)),
            week_minutes: minutes(self.seconds(monday, today)),
            apps,
            week_days,
            weekday: weekday(today),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-07 is a Monday: 20_794 days after 1970-01-01.
    const MONDAY: i64 = 20_794;

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(weekday(0), 3, "1970-01-01 was a Thursday");
        assert_eq!(weekday(MONDAY), 0);
        assert_eq!(weekday(MONDAY + 6), 6);
        assert_eq!(monday_of(MONDAY + 4), MONDAY);
        assert_eq!(monday_of(MONDAY), MONDAY);
        assert_eq!(monday_of(MONDAY - 1), MONDAY - 7);
    }

    #[test]
    fn counts_only_while_the_user_is_there() {
        assert!(active(Some(5), false));
        assert!(active(Some(IDLE_SECS), false));
        assert!(!active(Some(IDLE_SECS + 1), false));
        assert!(!active(Some(0), true));
        assert!(active(None, false));
    }

    #[test]
    fn astra_and_windows_itself_are_not_apps() {
        assert!(!counted("astra.exe"));
        assert!(!counted("LockApp.exe"));
        assert!(!counted("ApplicationFrameHost.exe"));
        assert!(counted("chrome.exe"));
        assert!(counted("explorer.exe"));
    }

    #[test]
    fn adds_per_app_per_day_and_sums_the_week() {
        let mut st = ScreenTime::default();
        let today = MONDAY + 2; // Wednesday
        for _ in 0..30 {
            st.add(today, "Google Chrome", Some("C:\\chrome.exe"), 10); // 5 min
        }
        st.add(today, "Visual Studio Code", None, 600); // 10 min
        st.add(MONDAY, "Google Chrome", None, 3600); // 60 min on Monday
        st.add(MONDAY - 1, "Steam", None, 7200); // last Sunday: not this week
        let s = st.summary(today, Range::Today);
        assert_eq!(s.today_minutes, 15);
        assert_eq!(s.week_minutes, 75);
        assert_eq!(
            s.apps,
            vec![
                AppTime {
                    name: "Visual Studio Code".into(),
                    minutes: 10
                },
                AppTime {
                    name: "Google Chrome".into(),
                    minutes: 5
                },
            ]
        );
        assert_eq!(s.week_days, [60, 0, 15, 0, 0, 0, 0]);
        assert_eq!(s.weekday, 2);
        let w = st.summary(today, Range::Week);
        assert_eq!(
            w.apps[0],
            AppTime {
                name: "Google Chrome".into(),
                minutes: 65
            }
        );
        assert_eq!(w.apps.len(), 2);
        assert_eq!(st.exe_of("Google Chrome"), Some("C:\\chrome.exe"));
        // The days stay in order whatever order they came in.
        let days: Vec<i64> = st.days.iter().map(|d| d.day).collect();
        assert_eq!(days, vec![MONDAY - 1, MONDAY, today]);
    }

    #[test]
    fn keeps_the_top_ten_and_drops_less_than_a_minute() {
        let mut st = ScreenTime::default();
        for i in 0..14u32 {
            st.add(MONDAY, &format!("App {i:02}"), None, 60 * (i + 1));
        }
        st.add(MONDAY, "Glimpse", None, 20);
        let s = st.summary(MONDAY, Range::Today);
        assert_eq!(s.apps.len(), TOP);
        assert_eq!(s.apps[0].name, "App 13");
        assert!(s.apps.iter().all(|a| a.name != "Glimpse"));
    }

    #[test]
    fn five_weeks_are_kept() {
        let mut st = ScreenTime::default();
        st.add(MONDAY - 40, "Old", Some("old.exe"), 60);
        st.add(MONDAY - 34, "Kept", None, 60);
        st.add(MONDAY + 3, "Future", None, 60);
        st.prune(MONDAY);
        let names: Vec<&str> = st.days.iter().flat_map(|d| d.apps.iter().map(|(n, _)| n.as_str())).collect();
        assert_eq!(names, vec!["Kept"]);
        assert!(st.exes.is_empty());
    }

    #[test]
    fn apps_are_named_as_the_start_menu_names_them() {
        let app = |name: &str, id: &str| crate::actions::App {
            name: name.into(),
            id: id.into(),
        };
        let apps = [
            app(
                "Google Chrome",
                "{6D809377-6AF0-444B-8957-A3773F02200E}\\Google\\Chrome\\Application\\chrome.exe",
            ),
            app("Calculadora", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
        ];
        assert_eq!(
            display_name(
                "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
                Some("Google Chrome browser"),
                &apps
            )
            .as_deref(),
            Some("Google Chrome")
        );
        assert_eq!(
            display_name(
                "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCalculator_11.2307.4.0_x64__8wekyb3d8bbwe\\CalculatorApp.exe",
                Some("CalculatorApp"),
                &apps
            )
            .as_deref(),
            Some("Calculadora")
        );
        assert_eq!(
            display_name("C:\\Tools\\Code.exe", Some("Visual Studio Code"), &apps).as_deref(),
            Some("Visual Studio Code")
        );
        assert_eq!(display_name("C:\\Tools\\mytool.exe", None, &[]).as_deref(), Some("mytool"));
        assert_eq!(display_name("/usr/bin/gedit", None, &[]).as_deref(), Some("gedit"));
    }

    #[test]
    fn names_are_cleaned_and_empty_ones_skipped() {
        let mut st = ScreenTime::default();
        st.add(MONDAY, "   ", None, 60);
        st.add(MONDAY, " Word\n", None, 60);
        assert_eq!(st.days[0].apps, vec![("Word".to_string(), 60)]);
    }

    #[test]
    fn a_very_busy_day_stays_bounded() {
        let mut st = ScreenTime::default();
        for i in 0..(MAX_APPS + 50) {
            st.add(MONDAY, &format!("a{i}"), None, 1);
        }
        assert_eq!(st.days[0].apps.len(), MAX_APPS);
        assert_eq!(st.days[0].apps.iter().map(|(_, s)| *s).sum::<u32>(), (MAX_APPS + 50) as u32);
    }
}
