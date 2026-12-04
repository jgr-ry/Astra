//! Connecting an AI or a service without hunting for keys (ADR 0012).
//!
//! - **Make a key**: opens the official page for it (GitHub's already asks for
//!   the read-only permissions ASTRA uses).
//! - **Copied key**: Settings asks, when the user comes back, whether the
//!   clipboard holds a key of that kind; storing it is the user's click.
//! - **Already on this PC**: keys in the usual environment variables, and the
//!   GitHub CLI's session (`gh auth token`), each only on the user's click.
//! - **OpenRouter**: its sign-in (OAuth PKCE) hands ASTRA a key directly.
//!
//! A key never reaches the page: Rust reads it, checks it, stores it in the
//! system's credential store and returns a masked hint. Nothing is logged but
//! which account was connected and how.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::ai_providers::AiProvider;
use astra_core::connect::{mask, openrouter_auth_url, parse_callback, plausible_key, Account, Callback};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::AppCore;

/// How long the browser has to come back from OpenRouter.
const SIGN_IN_WAIT: Duration = Duration::from_secs(300);
/// The most of a request to the local callback that is read.
const MAX_REQUEST: usize = 8 * 1024;

fn account(id: &str) -> Result<Account, String> {
    Account::parse(id).ok_or_else(|| "invalid".to_string())
}

/// Stores a key the user chose to use, exactly as typing it in Settings would.
fn store(a: Account, key: &str, how: &str) -> Result<String, String> {
    astra_platform::secrets::write_secret(a.secret(), key).map_err(|e| {
        tracing::warn!(target: "settings", "credential store: {e}");
        "keyStore".to_string()
    })?;
    crate::settings::keys_changed();
    if let Account::Service(p) = a {
        crate::integrations::refresh(p);
    }
    tracing::info!(target: "settings", account = a.id(), how, "account connected");
    Ok(mask(key))
}

/// Opens the page where the user makes a key for this account.
#[tauri::command]
pub fn connect_open(account_id: String) -> Result<(), String> {
    crate::setup::not_gated()?;
    let page = account(&account_id)?.key_page().ok_or("invalid")?;
    astra_platform::open::open_url(page)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

/// Opens the page where credit for an AI's API is bought (from the chat).
#[tauri::command]
pub fn ai_billing_open(provider: String) -> Result<(), String> {
    let page = account(&provider)?.billing_page().ok_or("invalid")?;
    astra_platform::open::open_url(page)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

/// The masked key on the clipboard, if it is one of this account's.
#[tauri::command(async)]
pub fn connect_clipboard(account_id: String) -> Result<Option<String>, String> {
    let a = account(&account_id)?;
    Ok(astra_platform::clipboard_text().filter(|t| a.recognises(t)).map(|t| mask(&t)))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvKey {
    pub account: &'static str,
    pub var: &'static str,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Keys in the usual environment variables (masked).
    pub env: Vec<EnvKey>,
    /// The GitHub CLI is installed (its session can be used, on a click).
    pub gh: bool,
    /// The clipboard can be read here (not on Linux yet).
    pub clipboard: bool,
}

fn env_key(a: Account) -> Option<(&'static str, String)> {
    a.env_vars().iter().find_map(|var| {
        std::env::var(var)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| plausible_key(v))
            .map(|v| (*var, v))
    })
}

/// What this computer already has: keys in environment variables and the GitHub CLI.
#[tauri::command(async)]
pub fn connect_detect() -> Found {
    let env = Account::all()
        .into_iter()
        .filter_map(|a| {
            env_key(a).map(|(var, v)| EnvKey {
                account: a.id(),
                var,
                hint: mask(&v),
            })
        })
        .collect();
    Found {
        env,
        gh: gh_path().is_some(),
        clipboard: cfg!(windows),
    }
}

/// Stores the account's key from `source`: "clipboard" (it must look like one
/// of its keys), "env" (its environment variable) or "gh" (the GitHub CLI).
/// Returns the masked key.
#[tauri::command(async)]
pub fn connect_import(account_id: String, source: String) -> Result<String, String> {
    crate::setup::not_gated()?;
    let a = account(&account_id)?;
    let key = match source.as_str() {
        "clipboard" => astra_platform::clipboard_text()
            .map(|t| t.trim().to_string())
            .filter(|t| a.recognises(t))
            .ok_or("notFound")?,
        "env" => env_key(a).map(|(_, v)| v).ok_or("notFound")?,
        "gh" if a == Account::Service(astra_core::integrations::Provider::Github) => gh_token()?,
        _ => return Err("invalid".into()),
    };
    store(a, &key, &source)
}

/// `gh` on the PATH.
fn gh_path() -> Option<std::path::PathBuf> {
    let exe = if cfg!(windows) { "gh.exe" } else { "gh" };
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(exe)).find(|f| f.is_file()))
}

/// The GitHub CLI's token for github.com, as `gh auth token` prints it.
fn gh_token() -> Result<String, String> {
    use std::process::{Command, Stdio};
    let gh = gh_path().ok_or("notFound")?;
    let mut cmd = Command::new(gh);
    cmd.args(["auth", "token", "--hostname", "github.com"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|_| "notFound".to_string())?;
    // It answers at once; never wait on it for long.
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                return Err("notFound".into());
            }
        }
    }
    let mut out = String::new();
    if let Some(stdout) = child.stdout.take() {
        use std::io::Read;
        let _ = stdout.take(1024).read_to_string(&mut out);
    }
    let token = out.trim().to_string();
    let github = Account::Service(astra_core::integrations::Provider::Github);
    if github.recognises(&token) {
        Ok(token)
    } else {
        // Not signed in: `gh` printed nothing (its message went to stderr).
        Err("ghSignedOut".into())
    }
}

/// The sign-in waiting for its browser, so a new one (or Cancel) can stop it.
static PENDING: Mutex<Option<(u64, oneshot::Sender<()>)>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn random_token(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|_| "network".to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

async fn accept_on(l: &Option<TcpListener>) -> std::io::Result<(TcpStream, SocketAddr)> {
    match l {
        Some(l) => l.accept().await,
        None => std::future::pending().await,
    }
}

/// The request's head (up to the blank line), within a few seconds.
pub(crate) async fn read_head(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let read = async {
        while buf.len() < MAX_REQUEST && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            match sock.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), read).await;
    String::from_utf8_lossy(&buf).into_owned()
}

pub(crate) async fn respond(sock: &mut TcpStream, status: &str, body: &str) {
    let page = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(page.as_bytes()).await;
    let _ = sock.shutdown().await;
}

pub(crate) fn page(core: &AppCore, key: &str) -> String {
    let c = core.catalog.lock();
    let title = c.t("connect.pageTitle", &[]);
    let text = c.t(key, &[]);
    format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>ASTRA</title>\
         <body style='font:16px system-ui,sans-serif;background:#111;color:#eee;display:grid;place-items:center;height:90vh;margin:0'>\
         <div style='text-align:center'><h1 style='font-size:22px'>{title}</h1><p>{text}</p></div>"
    )
}

/// Signs in with OpenRouter in the browser and stores the key it hands back.
/// Returns the masked key; "cancelled", "timeout", "denied", "network", "api" otherwise.
#[tauri::command]
pub async fn connect_openrouter(app: AppHandle) -> Result<String, String> {
    crate::setup::not_gated()?;
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    let (cancel_tx, mut cancelled) = oneshot::channel();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    if let Some((_, old)) = PENDING.lock().replace((id, cancel_tx)) {
        let _ = old.send(());
    }
    let result = sign_in(&core, &mut cancelled).await;
    let mut pending = PENDING.lock();
    if pending.as_ref().is_some_and(|(p, _)| *p == id) {
        *pending = None;
    }
    drop(pending);
    let key = result?;
    store(Account::Ai(AiProvider::Openrouter), &key, "openrouter")
}

async fn sign_in(core: &AppCore, cancelled: &mut oneshot::Receiver<()>) -> Result<String, String> {
    let verifier = random_token(48)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(16)?;
    // Loopback only, a port of the system's choosing; "localhost" may resolve
    // to either address, so both listen.
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| "network".to_string())?;
    let port = v4.local_addr().map_err(|_| "network".to_string())?.port();
    let v6 = TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await.ok();
    if !astra_platform::open::open_url(&openrouter_auth_url(port, &challenge, &state)) {
        return Err("open".into());
    }
    tracing::info!(target: "settings", "waiting for OpenRouter's sign-in");
    let deadline = tokio::time::sleep(SIGN_IN_WAIT);
    tokio::pin!(deadline);
    let (code, mut browser) = loop {
        let accepted = tokio::select! {
            r = v4.accept() => r,
            r = accept_on(&v6) => r,
            _ = &mut deadline => return Err("timeout".into()),
            _ = &mut *cancelled => return Err("cancelled".into()),
        };
        let Ok((mut sock, _)) = accepted else { continue };
        let head = read_head(&mut sock).await;
        match parse_callback(&head, &state) {
            Callback::Code(code) => break (code, sock),
            Callback::Denied => {
                respond(&mut sock, "200 OK", &page(core, "connect.pageDenied")).await;
                return Err("denied".into());
            }
            Callback::Other => respond(&mut sock, "404 Not Found", "").await,
        }
    };
    // The browser waits on its page while the code becomes a key, so the page
    // says what really happened.
    let key = exchange(&code, &verifier).await;
    let words = if key.is_ok() {
        "connect.pageDone"
    } else {
        "connect.pageFailed"
    };
    respond(&mut browser, "200 OK", &page(core, words)).await;
    key
}

/// Trades the code for a key (OpenRouter's `POST /api/v1/auth/keys`).
async fn exchange(code: &str, verifier: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())?;
    let r = client
        .post("https://openrouter.ai/api/v1/auth/keys")
        .json(&serde_json::json!({ "code": code, "code_verifier": verifier, "code_challenge_method": "S256" }))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !r.status().is_success() {
        tracing::warn!(target: "settings", status = r.status().as_u16(), "OpenRouter did not hand over a key");
        return Err("api".into());
    }
    let body: serde_json::Value = r.json().await.map_err(|_| "api".to_string())?;
    body["key"]
        .as_str()
        .map(str::to_string)
        .filter(|k| plausible_key(k))
        .ok_or_else(|| "api".to_string())
}

/// Stops a sign-in that is waiting for its browser.
#[tauri::command]
pub fn connect_cancel() {
    if let Some((_, tx)) = PENDING.lock().take() {
        let _ = tx.send(());
    }
}
