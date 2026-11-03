//! `astra --probe <file>`: checks, on the real PC, what Windows gives for the
//! features that depend on undocumented or contradictory APIs (ADR 0015), and
//! writes what it found to `<file>`. Read-only: nothing is changed, opened or
//! sent anywhere. Runs before anything else (no window, no single-instance).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

/// How long the probe waits for a notification banner and the notification
/// centre to be on screen (send yourself a message; press Win+N).
const TOAST_WAIT_S: u64 = 25;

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

    // Round K: the battery Windows keeps for Bluetooth devices (undocumented
    // device property, read-only). Decides whether ASTRA shows it (ADR 0021).
    section(&mut r, "bluetooth battery");
    let t = Instant::now();
    let found = astra_platform::bluetooth::batteries();
    if found.is_empty() {
        let _ = writeln!(r, "none ({} ms)", t.elapsed().as_millis());
    }
    for b in &found {
        let _ = writeln!(r, "{} | {} % | {}", b.name, b.percent, b.instance_id);
    }
    if !found.is_empty() {
        let _ = writeln!(r, "({} ms)", t.elapsed().as_millis());
    }

    // Round L: which apps Windows says use the camera and the microphone now
    // (its privacy indicator's own record): the green and yellow dot (ADR 0022).
    section(&mut r, "camera and microphone");
    let t = Instant::now();
    let now = astra_platform::inuse::read();
    let _ = writeln!(r, "({} ms)", t.elapsed().as_millis());
    if cfg!(windows) {
        // Apps in the record, in use or not: "none" below is then a reading.
        match astra_platform::inuse::known() {
            Some((camera, microphone)) => {
                let _ = writeln!(r, "record: {camera} apps for the camera, {microphone} for the microphone");
            }
            None => {
                let _ = writeln!(r, "record: unreadable");
            }
        }
    }
    for (what, list) in [("camera", &now.camera), ("microphone", &now.microphone)] {
        if list.is_empty() {
            let _ = writeln!(r, "{what}: none");
        }
        for u in list {
            let _ = writeln!(
                r,
                "{what}: {} | exe={} | package={} | since={}",
                u.name,
                u.exe
                    .as_deref()
                    .map(astra_platform::inuse::probe_path)
                    .as_deref()
                    .unwrap_or("-"),
                u.package.as_deref().unwrap_or("-"),
                u.since_ms.map_or("-".to_string(), ago)
            );
        }
    }
    // Everything Windows recorded for desktop programs, in use or not: what
    // it writes during a call (start, stop: 0 while in use), and whether the
    // program's file is still there. Paths: only the file name and a version
    // folder.
    if cfg!(windows) {
        let (camera, microphone) = astra_platform::inuse::recorded();
        for (what, list) in [("camera", camera), ("microphone", microphone)] {
            let _ = writeln!(r, "{what} record (desktop programs): {}", list.len());
            for e in list {
                let stop = match e.stop {
                    None => "missing".to_string(),
                    Some(0) => "0 (in use)".to_string(),
                    Some(ft) => astra_platform::inuse::filetime_to_unix_ms(ft).map_or(format!("{ft}"), ago),
                };
                let _ = writeln!(
                    r,
                    "  {} | start={} | stop={} | file {}",
                    astra_platform::inuse::probe_path(&e.exe),
                    e.start
                        .map_or("missing".to_string(), |ft| astra_platform::inuse::filetime_to_unix_ms(ft)
                            .map_or(format!("{ft}"), ago)),
                    stop,
                    if e.exists { "there" } else { "gone" }
                );
            }
        }
        // Who holds the default microphone through Core Audio, whatever the
        // record says (a call muted in the app may still be recording).
        #[cfg(windows)]
        match astra_platform::audio::recording() {
            Ok(list) => {
                let _ = writeln!(r, "microphone sessions: {}", list.len());
                for (exe, active) in list {
                    let _ = writeln!(
                        r,
                        "  {} | {}",
                        astra_platform::inuse::probe_path(&exe),
                        if active { "recording" } else { "idle" }
                    );
                }
            }
            Err(e) => {
                let _ = writeln!(r, "microphone sessions: unreadable ({e})");
            }
        }
    }

    // «Mientras no estabas»: only the time since the last input (ADR 0022).
    section(&mut r, "idle");
    let t = Instant::now();
    match astra_platform::idle::IdleClock::new().idle() {
        Some(d) => {
            let _ = writeln!(
                r,
                "{} ms since the last input ({} ms)",
                d.as_millis(),
                t.elapsed().as_millis()
            );
        }
        None => {
            let _ = writeln!(r, "unknown ({} ms)", t.elapsed().as_millis());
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

    section(&mut r, "notifications");
    let apps = astra_platform::desktop::apps().unwrap_or_default();
    let _ = writeln!(r, "start menu apps: {}", apps.len());
    // Round M (M-2): the apps Windows keeps notification settings for (whose
    // banners "hide Windows banners" switches off ahead of time), and each
    // one's banner switch as the registry has it now.
    let registered = astra_platform::notifications::registered_apps();
    let banners_off = registered
        .iter()
        .filter(|a| astra_platform::notifications::banner(a) == Some(0))
        .count();
    let system = registered
        .iter()
        .filter(|a| astra_platform::notifications::is_system_entry(a))
        .count();
    let _ = writeln!(
        r,
        "registered apps: {} ({system} of Windows itself) | ShowBanner=0: {banners_off}",
        registered.len()
    );
    match astra_platform::notifications::current() {
        Ok(list) => {
            let mut seen = std::collections::BTreeSet::new();
            let _ = writeln!(r, "{} notifications", list.len());
            for n in list {
                if seen.insert(n.app_id.clone()) {
                    let launchable = apps.iter().any(|a| a.id.eq_ignore_ascii_case(&n.app_id));
                    let has_key = registered.iter().any(|a| a.eq_ignore_ascii_case(&n.app_id));
                    let banner =
                        astra_platform::notifications::banner(&n.app_id).map_or_else(|| "unset".to_string(), |v| v.to_string());
                    let icon = astra_platform::desktop::App {
                        name: String::new(),
                        id: n.app_id.clone(),
                    };
                    let start_icon = launchable && astra_platform::desktop::app_icon(&icon, 48).is_some();
                    let _ = writeln!(
                        r,
                        "  {} | {} | in start menu={launchable} | start menu icon={start_icon} | settings key={has_key} | ShowBanner={banner}",
                        n.app, n.app_id
                    );
                }
            }
        }
        Err(e) => {
            let _ = writeln!(r, "error: {e}");
        }
    }

    // Round M (M-1): a notification banner and the notification centre as UI
    // Automation sees them (masked names, read-only), on a thread of its own
    // with a deadline: a shell that does not answer cannot hold the probe.
    section(&mut r, "toast ui automation");
    let _ = std::fs::write(out, &r);
    let wait = std::time::Duration::from_secs(TOAST_WAIT_S);
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("astra-probe-uia".into()).spawn(move || {
        let _ = tx.send(astra_platform::probe::toast_ui(wait));
    });
    match rx.recv_timeout(wait + std::time::Duration::from_secs(15)) {
        Ok(s) => r.push_str(&s),
        Err(_) => {
            let _ = writeln!(r, "STUCK: UI Automation did not answer in {} s", TOAST_WAIT_S + 15);
        }
    }

    // Round M (M-5): whether Windows records screen capture as it does the
    // camera and the microphone.
    section(&mut r, "screen capture record");
    match astra_platform::probe::capture_consent() {
        Some(keys) => {
            let _ = writeln!(
                r,
                "consent store keys ({}): {}",
                keys.len(),
                keys.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")
            );
            let capture: Vec<_> = keys.iter().filter_map(|k| k.capture.map(|c| (&k.name, c))).collect();
            if capture.is_empty() {
                let _ = writeln!(r, "no graphicsCapture key");
            }
            for (name, (apps, in_use)) in capture {
                let _ = writeln!(r, "{name}: {apps} apps | LastUsedTimeStop=0 for one: {in_use}");
            }
        }
        None => {
            let _ = writeln!(r, "unreadable");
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

    section(&mut r, "phone tls");
    let t = Instant::now();
    let _ = std::fs::write(out, &r);
    // On a thread of its own: each step is noted as it starts, and if one
    // hangs (a system dialog waiting for someone), the probe gives up after
    // 20 s, says which step it was and ends — which also closes the dialog.
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let steps = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let noted = steps.clone();
    std::thread::spawn(move || {
        let mut step = |what: &str| {
            if let Ok(mut s) = noted.lock() {
                s.push(what.to_string());
            }
        };
        let _ = tx.send(phone_tls(&mut step));
    });
    let result = rx.recv_timeout(std::time::Duration::from_secs(20));
    let done: Vec<String> = steps.lock().map(|s| s.clone()).unwrap_or_default();
    let _ = writeln!(r, "steps: {}", done.join(" > "));
    match result {
        Ok(Ok(s)) => {
            let _ = writeln!(r, "{s} ({} ms)", t.elapsed().as_millis());
        }
        Ok(Err(e)) => {
            let _ = writeln!(r, "error: {e}");
        }
        Err(_) => {
            let _ = writeln!(r, "STUCK at: {} (20 s)", done.last().map(String::as_str).unwrap_or("?"));
            let _ = writeln!(r, "\nRESULT: DONE");
            let _ = std::fs::write(out, &r);
            std::process::exit(2);
        }
    }

    let _ = writeln!(r, "\nRESULT: DONE");
    let _ = std::fs::write(out, r);
}

/// The phone's TLS on this system, on loopback only (no firewall prompt): a
/// new certificate, a server with it and a client presenting it, as with a
/// phone. Nothing is kept.
fn phone_tls(step: &mut dyn FnMut(&str)) -> Result<String, String> {
    use std::io::{Read, Write};
    step("certificate");
    let made = astra_platform::certificate::self_signed("ASTRA")?;
    let fp = crate::phone::fingerprint(&made.cert_der);
    let (cert, key) = (
        crate::phone::pem("CERTIFICATE", &made.cert_der),
        crate::phone::pem("PRIVATE KEY", &made.key_pkcs8_der),
    );
    let identity = || native_tls::Identity::from_pkcs8(cert.as_bytes(), key.as_bytes()).map_err(|e| format!("identity: {e}"));
    step("server identity");
    let mut server = native_tls::TlsAcceptor::builder(identity()?);
    server.min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    #[cfg(windows)]
    server.max_protocol_version(Some(native_tls::Protocol::Tlsv12));
    let acceptor = server.build().map_err(|e| format!("server: {e}"))?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let serving = std::thread::spawn(move || -> Result<(), String> {
        let (tcp, _) = listener.accept().map_err(|e| format!("accept: {e}"))?;
        let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(5)));
        let mut tls = acceptor.accept(tcp).map_err(|e| format!("handshake (server): {e}"))?;
        let mut buf = [0u8; 512];
        let _ = tls.read(&mut buf);
        tls.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .map_err(|e| e.to_string())?;
        let _ = tls.shutdown();
        Ok(())
    });
    step("client identity");
    let mut client = native_tls::TlsConnector::builder();
    client
        .identity(identity()?)
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    #[cfg(windows)]
    client.max_protocol_version(Some(native_tls::Protocol::Tlsv12));
    let connector = client.build().map_err(|e| format!("client: {e}"))?;
    let tcp = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("connect: {e}"))?;
    let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    step("handshake");
    let mut tls = connector
        .connect("localhost", tcp)
        .map_err(|e| format!("handshake (client): {e}"))?;
    let peer = tls
        .peer_certificate()
        .map_err(|e| e.to_string())?
        .ok_or("no certificate")?
        .to_der()
        .map_err(|e| e.to_string())?;
    tls.write_all(b"GET / HTTP/1.0\r\n\r\n").map_err(|e| e.to_string())?;
    let mut answer = String::new();
    let _ = tls.read_to_string(&mut answer);
    serving.join().map_err(|_| "server thread".to_string())??;
    Ok(format!(
        "certificate {} bytes, key {} bytes | fingerprint {}… | same certificate seen: {} | answer ok: {}",
        made.cert_der.len(),
        made.key_pkcs8_der.len(),
        &fp[..16],
        crate::phone::fingerprint(&peer) == fp,
        answer.ends_with("ok")
    ))
}

fn section(r: &mut String, name: &str) {
    let _ = writeln!(r, "\n== {name} ==");
}

/// A Unix time (ms) as how long ago, for the probe: `"95 s ago"`.
fn ago(ms: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    match now.checked_sub(ms) {
        Some(d) => format!("{} s ago", d / 1000),
        None => format!("in {} s", (ms - now) / 1000),
    }
}
