//! `astra --probe <file>`: checks, on the real PC, what Windows gives for the
//! features that depend on undocumented or contradictory APIs (ADR 0015), and
//! writes what it found to `<file>`. Read-only: nothing is changed, opened or
//! sent anywhere. Runs before anything else (no window, no single-instance).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

/// The file asked for with `--probe`, if any.
pub fn requested() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--probe" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

pub fn run(out: &PathBuf) {
    let mut r = String::new();
    let _ = writeln!(r, "ASTRA probe {} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::OS);

    section(&mut r, "monitors");
    for m in astra_platform::monitors() {
        let _ = writeln!(
            r,
            "{} | name={:?} | primary={} | {}x{} at {},{} | scale={} | path={}",
            m.gdi_name,
            m.name,
            m.primary,
            m.bounds.width,
            m.bounds.height,
            m.bounds.x,
            m.bounds.y,
            m.scale,
            m.device_path.as_deref().unwrap_or("-")
        );
    }

    section(&mut r, "folders");
    for (label, p) in [
        ("screenshots", astra_platform::folders::screenshots()),
        ("downloads", astra_platform::folders::downloads()),
    ] {
        match p {
            Some(p) => {
                let n = std::fs::read_dir(&p).map(|d| d.flatten().count()).unwrap_or(0);
                let _ = writeln!(r, "{label}: {} | exists={} | entries={n}", p.display(), p.is_dir());
            }
            None => {
                let _ = writeln!(r, "{label}: none");
            }
        }
    }

    section(&mut r, "audio");
    let t = Instant::now();
    match astra_platform::audio::mixer() {
        Ok(m) => {
            let _ = writeln!(
                r,
                "main {}% muted={} | mic muted={:?} | {} ms",
                m.volume,
                m.muted,
                m.mic_muted,
                t.elapsed().as_millis()
            );
            for a in m.apps {
                let _ = writeln!(
                    r,
                    "  {} | pid={} | system={} | {}% muted={} active={} | {}",
                    a.name,
                    a.pid,
                    a.system,
                    a.volume,
                    a.muted,
                    a.active,
                    a.exe.as_deref().unwrap_or("-")
                );
            }
        }
        Err(e) => {
            let _ = writeln!(r, "error: {e}");
        }
    }

    section(&mut r, "bluetooth");
    let t = Instant::now();
    match astra_platform::bluetooth::raw() {
        Ok(rows) => {
            let _ = writeln!(r, "{} nodes | {} ms", rows.len(), t.elapsed().as_millis());
            for row in rows {
                let _ = writeln!(r, "  {row}");
            }
        }
        Err(e) => {
            let _ = writeln!(r, "error: {e}");
        }
    }
    match astra_platform::bluetooth::batteries() {
        Ok(list) => {
            for b in list {
                let _ = writeln!(r, "battery: {} = {}% ({})", b.name, b.percent, b.id);
            }
        }
        Err(e) => {
            let _ = writeln!(r, "batteries error: {e}");
        }
    }

    section(&mut r, "notifications");
    let apps = astra_platform::desktop::apps().unwrap_or_default();
    let _ = writeln!(r, "start menu apps: {}", apps.len());
    match astra_platform::notifications::current() {
        Ok(list) => {
            let mut seen = std::collections::BTreeSet::new();
            let _ = writeln!(r, "{} notifications", list.len());
            for n in list {
                if seen.insert(n.app_id.clone()) {
                    let launchable = apps.iter().any(|a| a.id.eq_ignore_ascii_case(&n.app_id));
                    let _ = writeln!(r, "  {} | {} | in start menu={launchable}", n.app, n.app_id);
                }
            }
        }
        Err(e) => {
            let _ = writeln!(r, "error: {e}");
        }
    }

    section(&mut r, "ocr");
    let _ = writeln!(r, "available={}", astra_platform::ocr::available());
    if let Some(m) = astra_platform::monitors().into_iter().find(|m| m.primary) {
        let (w, h) = (m.bounds.width as u32, m.bounds.height as u32);
        match astra_platform::capture::screen(m.bounds.x as i32, m.bounds.y as i32, w, h, 0) {
            Ok(shot) => {
                let mut rgba = Vec::with_capacity(shot.data.len() / 3 * 4);
                for p in shot.data.as_chunks::<3>().0 {
                    rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
                }
                let t = Instant::now();
                match astra_platform::ocr::recognize(&rgba, shot.width, shot.height) {
                    Ok(text) => {
                        let sample: String = text.text.chars().take(400).collect();
                        let _ = writeln!(
                            r,
                            "language={} | {} chars | {} ms\n{sample}",
                            text.language,
                            text.text.chars().count(),
                            t.elapsed().as_millis()
                        );
                    }
                    Err(e) => {
                        let _ = writeln!(r, "error: {e} ({} ms)", t.elapsed().as_millis());
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(r, "capture error: {e}");
            }
        }
    }

    let _ = writeln!(r, "\nRESULT: DONE");
    let _ = std::fs::write(out, r);
}

fn section(r: &mut String, name: &str) {
    let _ = writeln!(r, "\n== {name} ==");
}
