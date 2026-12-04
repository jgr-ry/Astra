//! Signing in to the live integrations without a server of ASTRA's own.
//!
//! - **GitHub**: the OAuth *device flow*. ASTRA asks GitHub for a short code,
//!   the user types it at github.com/login/device, and ASTRA polls until
//!   GitHub hands over a token ([`DeviceFlow`]).
//! - **Vercel, Stripe, Cal.com**: the authorization-code flow with PKCE and
//!   a loopback redirect (`http://127.0.0.1:<port>/callback`) that a tiny
//!   one-shot listener in the app answers ([`authorize_url`], [`token_form`]).
//!
//! Pure: random bytes come from the caller, the app does the HTTP. Nothing
//! here ever logs a token.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::integrations::Provider;

/// The GitHub OAuth App's client ID (device flow enabled). Empty until Jose
/// registers the app (docs/dev/integrations.md); Settings › Integraciones ›
/// Avanzado can hold one meanwhile, and that one wins.
pub const GITHUB_CLIENT_ID: &str = "";
/// The "Sign in with Vercel" app's client ID (public client, PKCE).
pub const VERCEL_CLIENT_ID: &str = "";
/// The Stripe App's OAuth client ID (`ca_…`).
pub const STRIPE_CLIENT_ID: &str = "";
/// The Cal.com OAuth client's ID.
pub const CALCOM_CLIENT_ID: &str = "";

/// The loopback port of the browser sign-ins. Fixed, not random: Cal.com
/// and Stripe match the registered redirect URI exactly (port included), so
/// one known address is what can be registered with all three.
pub const LOOPBACK_PORT: u16 = 47821;

/// The redirect URI to register with each platform.
pub fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

/// How a platform signs ASTRA in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// GitHub: a code typed in the browser, then polling.
    Device,
    /// The browser comes back to the loopback listener with a code.
    Browser,
}

/// Everything about a platform's OAuth that is not secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OAuthApp {
    pub provider: Provider,
    pub flow: Flow,
    /// Browser: where the user approves. Device: where the code is asked for.
    pub authorize: &'static str,
    pub token: &'static str,
    /// Space-separated scopes ("" = none sent).
    pub scope: &'static str,
    /// Sends a PKCE challenge (Vercel, Cal.com; Stripe has none).
    pub pkce: bool,
    /// The token request must carry a secret (Stripe: the app developer's
    /// restricted key, as HTTP Basic). Without one the sign-in is not offered.
    pub needs_secret: bool,
    /// The built-in client ID ("" = none: Settings › Avanzado).
    pub client_id: &'static str,
    /// Where the user types the device code (GitHub).
    pub verify_page: &'static str,
}

/// The four live integrations, or None for the others (they take keys only).
pub fn app(p: Provider) -> Option<OAuthApp> {
    Some(match p {
        Provider::Github => OAuthApp {
            provider: p,
            flow: Flow::Device,
            authorize: "https://github.com/login/device/code",
            token: "https://github.com/login/oauth/access_token",
            // Private repositories' Actions need `repo` (OAuth Apps have no
            // read-only scope for them); a GitHub App ignores scopes and
            // uses its own (read-only) permissions instead.
            scope: "repo",
            pkce: false,
            needs_secret: false,
            client_id: GITHUB_CLIENT_ID,
            verify_page: "https://github.com/login/device",
        },
        Provider::Vercel => OAuthApp {
            provider: p,
            flow: Flow::Browser,
            authorize: "https://vercel.com/oauth/authorize",
            token: "https://api.vercel.com/login/oauth/token",
            scope: "openid offline_access",
            pkce: true,
            needs_secret: false,
            client_id: VERCEL_CLIENT_ID,
            verify_page: "",
        },
        Provider::Stripe => OAuthApp {
            provider: p,
            flow: Flow::Browser,
            authorize: "https://marketplace.stripe.com/oauth/v2/authorize",
            token: "https://api.stripe.com/v1/oauth/token",
            scope: "",
            pkce: false,
            needs_secret: true,
            client_id: STRIPE_CLIENT_ID,
            verify_page: "",
        },
        Provider::Calcom => OAuthApp {
            provider: p,
            flow: Flow::Browser,
            authorize: "https://app.cal.com/auth/oauth2/authorize",
            token: "https://api.cal.com/v2/auth/oauth2/token",
            // The bookings, and who signed in (Settings shows it).
            scope: "BOOKING_READ PROFILE_READ",
            pkce: true,
            needs_secret: false,
            client_id: CALCOM_CLIENT_ID,
            verify_page: "",
        },
        _ => return None,
    })
}

/// The client ID to use: the one typed in Settings › Avanzado, else the
/// built-in one. None: there is none, sign-in is not possible yet.
pub fn client_id(app: &OAuthApp, typed: Option<&str>) -> Option<String> {
    typed
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .or(Some(app.client_id).filter(|c| !c.is_empty()))
        .filter(|c| c.len() <= 200 && c.bytes().all(|b| b.is_ascii_graphic()))
        .map(str::to_string)
}

/// A PKCE pair (RFC 7636, S256).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pkce {
    /// 43 characters of base64url (32 random bytes).
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn from_random(bytes: &[u8; 32]) -> Pkce {
        let verifier = URL_SAFE_NO_PAD.encode(bytes);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Pkce { verifier, challenge }
    }
}

/// The `state` that ties the browser's answer to this sign-in.
pub fn state_from_random(bytes: &[u8; 16]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `application/x-www-form-urlencoded`, in the order given.
pub fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The page the browser opens to approve ASTRA.
pub fn authorize_url(app: &OAuthApp, client_id: &str, redirect: &str, state: &str, pkce: Option<&Pkce>) -> String {
    let mut pairs = vec![
        ("client_id", client_id),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("state", state),
    ];
    if !app.scope.is_empty() {
        pairs.push(("scope", app.scope));
    }
    if let (true, Some(p)) = (app.pkce, pkce) {
        pairs.push(("code_challenge", &p.challenge));
        pairs.push(("code_challenge_method", "S256"));
    }
    format!("{}?{}", app.authorize, form_body(&pairs))
}

/// What a token request carries: the code (with its verifier) or a refresh token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant<'a> {
    Code {
        code: &'a str,
        redirect: &'a str,
        verifier: Option<&'a str>,
    },
    Refresh(&'a str),
}

/// The token request's form body. A platform's secret (Stripe's key) goes in
/// the Authorization header, never here.
pub fn token_form(app: &OAuthApp, client_id: &str, grant: Grant) -> String {
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    match grant {
        Grant::Code {
            code,
            redirect,
            verifier,
        } => {
            pairs.push(("grant_type", "authorization_code"));
            pairs.push(("code", code));
            if app.provider != Provider::Stripe {
                pairs.push(("redirect_uri", redirect));
                pairs.push(("client_id", client_id));
            }
            if let (true, Some(v)) = (app.pkce, verifier) {
                pairs.push(("code_verifier", v));
            }
        }
        Grant::Refresh(token) => {
            pairs.push(("grant_type", "refresh_token"));
            pairs.push(("refresh_token", token));
            if app.provider != Provider::Stripe {
                pairs.push(("client_id", client_id));
            }
        }
    }
    form_body(&pairs)
}

/// A confidential client's secret, as a form field (`client_secret_post`:
/// what Cal.com asks for and Vercel offers). Stripe's goes in the header.
pub fn with_client_secret(body: String, secret: &str) -> String {
    format!("{body}&{}", form_body(&[("client_secret", secret)]))
}

/// What ASTRA keeps after signing in (in the system's credential store).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access: String,
    #[serde(default)]
    pub refresh: Option<String>,
    /// When the access token stops working (ms), if it does.
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
}

impl std::fmt::Display for Tokens {
    /// Never the tokens themselves (a log line that prints one by mistake).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Tokens(refresh: {}, expires: {:?})",
            self.refresh.is_some(),
            self.expires_at_ms
        )
    }
}

/// Stripe's token answer says nothing of when the access token ends; its
/// docs say an hour. Others say it themselves (`expires_in`).
pub fn with_known_expiry(mut t: Tokens, p: Provider, now_ms: i64) -> Tokens {
    if p == Provider::Stripe && t.expires_at_ms.is_none() && t.refresh.is_some() {
        t.expires_at_ms = Some(now_ms + 3_600_000);
    }
    t
}

/// Refresh a minute before it expires.
pub fn needs_refresh(t: &Tokens, now_ms: i64) -> bool {
    t.refresh.is_some() && t.expires_at_ms.is_some_and(|e| now_ms >= e - 60_000)
}

fn plausible(token: &str) -> bool {
    (8..=4096).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

/// A token endpoint's answer: the tokens, or the platform's short error
/// (`invalid_grant`, `access_denied`…).
pub fn parse_tokens(answer: &Value, now_ms: i64) -> Result<Tokens, String> {
    if let Some(e) = answer.get("error").and_then(Value::as_str) {
        return Err(e
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(40)
            .collect());
    }
    let access = answer
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|t| plausible(t))
        .ok_or_else(|| "bad_response".to_string())?;
    let refresh = answer
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|t| plausible(t))
        .map(str::to_string);
    let expires_at_ms = answer
        .get("expires_in")
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .filter(|s| *s > 0)
        .map(|s| now_ms + s * 1000);
    Ok(Tokens {
        access: access.to_string(),
        refresh,
        expires_at_ms,
    })
}

/// GitHub's first answer: the code to show and how to poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in_s: i64,
    pub interval_s: u64,
}

pub fn parse_device_start(answer: &Value) -> Result<DeviceStart, String> {
    if let Some(e) = answer.get("error").and_then(Value::as_str) {
        return Err(e
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(40)
            .collect());
    }
    let s = |k: &str| answer.get(k).and_then(Value::as_str).map(str::to_string);
    let user_code = s("user_code").filter(|c| (4..=16).contains(&c.len())).ok_or("bad_response")?;
    Ok(DeviceStart {
        device_code: s("device_code").ok_or("bad_response")?,
        user_code,
        // Only GitHub's own page is ever opened.
        verification_uri: s("verification_uri")
            .filter(|u| u.starts_with("https://github.com/"))
            .unwrap_or_else(|| "https://github.com/login/device".into()),
        expires_in_s: answer.get("expires_in").and_then(Value::as_i64).unwrap_or(900),
        interval_s: answer.get("interval").and_then(Value::as_u64).unwrap_or(5).clamp(1, 60),
    })
}

/// The device-code poll body.
pub fn device_poll_form(client_id: &str, device_code: &str) -> String {
    form_body(&[
        ("client_id", client_id),
        ("device_code", device_code),
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
    ])
}

/// What to do after one poll of the device flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceStep {
    /// Not yet: ask again in this many seconds.
    Wait(u64),
    Done(Tokens),
    /// It ended: "expired", "denied", "disabled" (device flow off in the
    /// app's settings), "bad_client" or GitHub's own error word.
    Fail(String),
}

/// The device flow's polling, one answer at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceFlow {
    pub interval_s: u64,
    pub deadline_ms: i64,
}

impl DeviceFlow {
    pub fn new(start: &DeviceStart, now_ms: i64) -> DeviceFlow {
        DeviceFlow {
            interval_s: start.interval_s,
            deadline_ms: now_ms + start.expires_in_s.max(1) * 1000,
        }
    }

    /// One answer of the token endpoint (`None`: the request itself failed,
    /// a network hiccup: wait and ask again).
    pub fn step(&mut self, answer: Option<&Value>, now_ms: i64) -> DeviceStep {
        if now_ms >= self.deadline_ms {
            return DeviceStep::Fail("expired".into());
        }
        let Some(answer) = answer else {
            return DeviceStep::Wait(self.interval_s);
        };
        match answer.get("error").and_then(Value::as_str) {
            None => match parse_tokens(answer, now_ms) {
                Ok(t) => DeviceStep::Done(t),
                Err(e) => DeviceStep::Fail(e),
            },
            Some("authorization_pending") => DeviceStep::Wait(self.interval_s),
            Some("slow_down") => {
                // GitHub says the new interval; else five seconds more (RFC 8628).
                self.interval_s = answer
                    .get("interval")
                    .and_then(Value::as_u64)
                    .unwrap_or(self.interval_s + 5)
                    .clamp(self.interval_s + 1, 120);
                DeviceStep::Wait(self.interval_s)
            }
            Some("expired_token") => DeviceStep::Fail("expired".into()),
            Some("access_denied") => DeviceStep::Fail("denied".into()),
            Some("device_flow_disabled") => DeviceStep::Fail("disabled".into()),
            Some("incorrect_client_credentials") | Some("unsupported_grant_type") => DeviceStep::Fail("bad_client".into()),
            Some(other) => DeviceStep::Fail(
                other
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .take(40)
                    .collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pkce_follows_the_rfc_example() {
        // RFC 7636 appendix B.
        let bytes: [u8; 32] = [
            116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77, 105, 214, 191, 240, 91,
            88, 5, 88, 83, 132, 141, 121,
        ];
        let p = Pkce::from_random(&bytes);
        assert_eq!(p.verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(p.challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(state_from_random(&[0u8; 16]).len(), 22);
    }

    #[test]
    fn authorize_urls_carry_the_challenge_only_where_used() {
        let p = Pkce::from_random(&[7u8; 32]);
        let redirect = redirect_uri(LOOPBACK_PORT);
        assert_eq!(redirect, "http://127.0.0.1:47821/callback");
        let v = app(Provider::Vercel).unwrap();
        let url = authorize_url(&v, "cl_abc", &redirect, "st", Some(&p));
        assert!(url.starts_with("https://vercel.com/oauth/authorize?client_id=cl_abc&redirect_uri=http%3A%2F%2F127.0.0.1%3A47821%2Fcallback&response_type=code&state=st&scope=openid%20offline_access&code_challenge="));
        assert!(url.ends_with("&code_challenge_method=S256"));
        let s = authorize_url(&app(Provider::Stripe).unwrap(), "ca_1", &redirect, "st", Some(&p));
        assert!(!s.contains("code_challenge") && !s.contains("scope"));
        assert!(s.starts_with("https://marketplace.stripe.com/oauth/v2/authorize?client_id=ca_1"));
        let c = authorize_url(&app(Provider::Calcom).unwrap(), "x", &redirect, "st", Some(&p));
        assert!(c.contains("scope=BOOKING_READ%20PROFILE_READ") && c.contains(&p.challenge));
        assert!(app(Provider::Notion).is_none());
        assert_eq!(app(Provider::Github).unwrap().flow, Flow::Device);
    }

    #[test]
    fn token_forms_for_codes_and_refreshes() {
        let v = app(Provider::Vercel).unwrap();
        let body = token_form(
            &v,
            "cl",
            Grant::Code {
                code: "a b",
                redirect: "http://127.0.0.1:1/callback",
                verifier: Some("ver"),
            },
        );
        assert_eq!(
            body,
            "grant_type=authorization_code&code=a%20b&redirect_uri=http%3A%2F%2F127.0.0.1%3A1%2Fcallback&client_id=cl&code_verifier=ver"
        );
        assert_eq!(
            token_form(&v, "cl", Grant::Refresh("r1")),
            "grant_type=refresh_token&refresh_token=r1&client_id=cl"
        );
        // Stripe's client is its key (the header), not a form field.
        let s = app(Provider::Stripe).unwrap();
        assert_eq!(
            token_form(&s, "ca", Grant::Refresh("r")),
            "grant_type=refresh_token&refresh_token=r"
        );
    }

    #[test]
    fn client_ids_typed_win_over_the_built_in_one() {
        let g = app(Provider::Github).unwrap();
        assert_eq!(client_id(&g, None), None, "no built-in GitHub client ID yet");
        assert_eq!(client_id(&g, Some("  Iv1.abc ")), Some("Iv1.abc".into()));
        assert_eq!(client_id(&g, Some("bad id")), None);
        let mut with = g;
        with.client_id = "Ov23li";
        assert_eq!(client_id(&with, Some("")), Some("Ov23li".into()));
    }

    #[test]
    fn token_answers() {
        let t = parse_tokens(
            &serde_json::from_str(include_str!("samples/vercel_token.json")).unwrap(),
            1_000,
        )
        .unwrap();
        assert_eq!(t.refresh.as_deref(), Some("vcr_refresh_0123456789"));
        assert_eq!(t.expires_at_ms, Some(1_000 + 3_600_000));
        assert!(!needs_refresh(&t, 1_000));
        assert!(needs_refresh(&t, 3_560_000));
        assert!(!format!("{t}").contains("vca_"), "Display never shows a token");
        assert_eq!(
            parse_tokens(&json!({ "error": "invalid_grant", "error_description": "x" }), 0),
            Err("invalid_grant".into())
        );
        assert_eq!(parse_tokens(&json!({ "access_token": "" }), 0), Err("bad_response".into()));
        let gh = parse_tokens(
            &json!({ "access_token": "gho_16C7e42F292c6912E7710c838347Ae178B4a", "token_type": "bearer", "scope": "repo" }),
            0,
        )
        .unwrap();
        assert_eq!((gh.refresh, gh.expires_at_ms), (None, None));
        assert!(
            !needs_refresh(
                &parse_tokens(&json!({ "access_token": "abcdefgh", "expires_in": 10 }), 0).unwrap(),
                50_000
            ),
            "no refresh token: nothing to refresh with"
        );
    }

    #[test]
    fn the_device_flow_waits_slows_down_and_finishes() {
        let start = parse_device_start(&serde_json::from_str(include_str!("samples/github_device_code.json")).unwrap()).unwrap();
        assert_eq!(start.user_code, "WDJB-MJHT");
        assert_eq!(start.interval_s, 5);
        assert_eq!(start.verification_uri, "https://github.com/login/device");
        let mut f = DeviceFlow::new(&start, 0);
        assert_eq!(
            f.step(Some(&json!({ "error": "authorization_pending" })), 1_000),
            DeviceStep::Wait(5)
        );
        assert_eq!(f.step(None, 2_000), DeviceStep::Wait(5), "a network hiccup: keep asking");
        assert_eq!(
            f.step(Some(&json!({ "error": "slow_down", "interval": 10 })), 3_000),
            DeviceStep::Wait(10)
        );
        assert_eq!(f.step(Some(&json!({ "error": "slow_down" })), 4_000), DeviceStep::Wait(15));
        match f.step(
            Some(&json!({ "access_token": "gho_16C7e42F292c6912E7710c838347Ae178B4a", "token_type": "bearer" })),
            5_000,
        ) {
            DeviceStep::Done(t) => assert!(t.access.starts_with("gho_")),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            f.step(Some(&json!({ "error": "access_denied" })), 6_000),
            DeviceStep::Fail("denied".into())
        );
        assert_eq!(
            f.step(Some(&json!({ "error": "device_flow_disabled" })), 6_000),
            DeviceStep::Fail("disabled".into())
        );
        assert_eq!(
            f.step(Some(&json!({ "error": "authorization_pending" })), 900_000),
            DeviceStep::Fail("expired".into())
        );
        // A page that is not GitHub's is never opened.
        let odd = parse_device_start(
            &json!({ "device_code": "d", "user_code": "ABCD-1234", "verification_uri": "https://evil.example/" }),
        )
        .unwrap();
        assert_eq!(odd.verification_uri, "https://github.com/login/device");
        assert_eq!(
            parse_device_start(&json!({ "error": "unauthorized_client" })),
            Err("unauthorized_client".into())
        );
        assert_eq!(
            device_poll_form("Iv1", "dc"),
            "client_id=Iv1&device_code=dc&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"
        );
    }
}
