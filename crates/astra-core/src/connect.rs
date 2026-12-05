//! Connecting an AI or a service with less copying and pasting (ADR 0012):
//! the page where its key is made, telling a copied key apart from other text,
//! the environment variables developers already keep keys in, and the pieces
//! of OpenRouter's sign-in (OAuth PKCE) that do not touch the network.
//!
//! Pure: the app reads the clipboard, the environment and the browser's
//! callback, and stores what it finds in the system's credential store. A key
//! never reaches the page — only a masked hint of it ("sk-ant-…a1b2").

use crate::ai_providers::AiProvider;
use crate::integrations::Provider;

/// Something that takes a key: an AI or an integration, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Account {
    Ai(AiProvider),
    Service(Provider),
}

impl Account {
    pub fn parse(id: &str) -> Option<Account> {
        AiProvider::parse(id)
            .filter(|p| !p.local())
            .map(Account::Ai)
            .or_else(|| Provider::from_id(id).map(Account::Service))
    }

    pub fn id(self) -> &'static str {
        match self {
            Account::Ai(p) => p.id(),
            Account::Service(p) => p.id(),
        }
    }

    /// Where its credential is kept (the same names as typing it in Settings).
    pub fn secret(self) -> &'static str {
        match self {
            // Cloud AIs always have one (`parse` leaves the local ones out).
            Account::Ai(p) => p.key_name().unwrap_or_default(),
            Account::Service(p) => p.secret(),
        }
    }

    /// The official page where the user makes a key for ASTRA. GitHub's is a
    /// template that already ticks the read-only permissions ASTRA uses.
    pub fn key_page(self) -> Option<&'static str> {
        Some(match self {
            Account::Ai(AiProvider::Anthropic) => "https://platform.claude.com/settings/keys",
            Account::Ai(AiProvider::Openai) => "https://platform.openai.com/api-keys",
            Account::Ai(AiProvider::Gemini) => "https://aistudio.google.com/apikey",
            Account::Ai(AiProvider::Openrouter) => "https://openrouter.ai/settings/keys",
            Account::Ai(_) => return None,
            Account::Service(Provider::Github) => GITHUB_TOKEN_TEMPLATE,
            Account::Service(Provider::Stripe) => "https://dashboard.stripe.com/apikeys",
            Account::Service(Provider::Vercel) => "https://vercel.com/account/settings/tokens",
            Account::Service(Provider::Resend) => "https://resend.com/api-keys",
            Account::Service(Provider::Notion) => "https://www.notion.so/profile/integrations",
            Account::Service(Provider::Calcom) => "https://app.cal.com/settings/developer/api-keys",
            // A self-hosted n8n: its own address, which only the user knows.
            Account::Service(Provider::N8n) => return None,
        })
    }

    /// Where credit for its API is bought (the chat links it when an AI has
    /// none left). Gemini's API has a free tier; local AIs need none.
    pub fn billing_page(self) -> Option<&'static str> {
        match self {
            Account::Ai(AiProvider::Anthropic) => Some("https://platform.claude.com/settings/billing"),
            Account::Ai(AiProvider::Openai) => Some("https://platform.openai.com/settings/organization/billing/"),
            Account::Ai(AiProvider::Openrouter) => Some("https://openrouter.ai/settings/credits"),
            _ => None,
        }
    }

    /// Whether `text` (trimmed) looks like this account's key. Only accounts
    /// whose keys carry a recognisable prefix can be told apart: a copied
    /// password or sentence is never taken for a key.
    pub fn recognises(self, text: &str) -> bool {
        let t = text.trim();
        if !plausible_key(t) {
            return false;
        }
        let any = |prefixes: &[&str]| prefixes.iter().any(|p| t.starts_with(p));
        match self {
            Account::Ai(AiProvider::Anthropic) => any(&["sk-ant-"]),
            Account::Ai(AiProvider::Openai) => t.starts_with("sk-") && !any(&["sk-ant-", "sk-or-"]) && t.len() >= 40,
            // Google API keys: "AIza" and 35 more characters.
            Account::Ai(AiProvider::Gemini) => t.starts_with("AIza") && t.len() == 39,
            Account::Ai(AiProvider::Openrouter) => any(&["sk-or-"]),
            Account::Ai(_) => false,
            Account::Service(Provider::Github) => any(&["github_pat_", "ghp_", "gho_"]),
            Account::Service(Provider::Stripe) => any(&["rk_live_", "rk_test_", "sk_live_", "sk_test_"]),
            Account::Service(Provider::Vercel) => any(&["vcp_"]),
            Account::Service(Provider::Resend) => any(&["re_"]),
            Account::Service(Provider::Notion) => any(&["ntn_", "secret_"]),
            Account::Service(Provider::Calcom) => any(&["cal_live_", "cal_"]),
            Account::Service(Provider::N8n) => false,
        }
    }

    /// Environment variables where developers usually keep this key.
    pub fn env_vars(self) -> &'static [&'static str] {
        match self {
            Account::Ai(AiProvider::Anthropic) => &["ANTHROPIC_API_KEY"],
            Account::Ai(AiProvider::Openai) => &["OPENAI_API_KEY"],
            Account::Ai(AiProvider::Gemini) => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            Account::Ai(AiProvider::Openrouter) => &["OPENROUTER_API_KEY"],
            Account::Ai(_) => &[],
            Account::Service(Provider::Github) => &["GITHUB_TOKEN", "GH_TOKEN"],
            Account::Service(Provider::Stripe) => &["STRIPE_API_KEY"],
            Account::Service(Provider::Vercel) => &["VERCEL_TOKEN"],
            Account::Service(Provider::Resend) => &["RESEND_API_KEY"],
            Account::Service(Provider::Notion) => &["NOTION_TOKEN", "NOTION_API_KEY"],
            Account::Service(Provider::Calcom) => &["CAL_API_KEY"],
            Account::Service(Provider::N8n) => &["N8N_API_KEY"],
        }
    }

    /// Every account that takes a key, AIs first.
    pub fn all() -> Vec<Account> {
        AiProvider::ALL
            .into_iter()
            .filter(|p| !p.local())
            .map(Account::Ai)
            .chain(Provider::ALL.into_iter().map(Account::Service))
            .collect()
    }
}

/// A fine-grained personal access token, pre-filled (GitHub's template URLs):
/// read-only contents (a repository's default branch), pull requests, checks,
/// commit statuses and Actions (the island's CI), 90 days. The user still
/// chooses which repositories it reaches.
pub const GITHUB_TOKEN_TEMPLATE: &str = "https://github.com/settings/personal-access-tokens/new?name=ASTRA&description=ASTRA%20(read%20only)%3A%20your%20pull%20requests%2C%20their%20CI%2C%20review%20requests%20and%20your%20repositories%27%20CI&expires_in=90&contents=read&pull_requests=read&checks=read&statuses=read&actions=read";

/// One token: no spaces, printable ASCII, a sensible length.
pub fn plausible_key(t: &str) -> bool {
    (16..=512).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_graphic())
}

/// What the page may show of a key: its start and its last four characters.
pub fn mask(key: &str) -> String {
    let k = key.trim();
    if k.len() < 12 || !k.is_ascii() {
        return "…".into();
    }
    // The prefix up to its last '-' or '_' in the first 12 characters ("sk-ant-",
    // "github_pat_"), else the first four.
    let head = k[..12].rfind(['-', '_']).map(|i| i + 1).unwrap_or(4).min(12);
    format!("{}…{}", &k[..head], &k[k.len() - 4..])
}

/// OpenRouter's sign-in page (PKCE, S256), back to ASTRA on this computer.
pub fn openrouter_auth_url(port: u16, challenge: &str, state: &str) -> String {
    let callback = format!("http://localhost:{port}/callback");
    format!(
        "https://openrouter.ai/auth?callback_url={}&code_challenge={challenge}&code_challenge_method=S256&state={state}",
        percent_encode(&callback)
    )
}

/// What the browser brought back to the local callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Callback {
    /// The user said yes: the code to trade for a key.
    Code(String),
    /// The user said no (or the page sent no code).
    Denied,
    /// Not the request we are waiting for (a favicon, another tab, a forged
    /// one without our `state`): answer it and keep waiting.
    Other,
}

/// Reads the request line of an HTTP request to the local callback:
/// `GET /callback?code=…&state=… HTTP/1.1`.
pub fn parse_callback(request: &str, state: &str) -> Callback {
    let line = request.lines().next().unwrap_or_default();
    let mut parts = line.split(' ');
    let (Some("GET"), Some(target)) = (parts.next(), parts.next()) else {
        return Callback::Other;
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Callback::Other;
    }
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| percent_decode(v))
    };
    match (param("state"), param("code"), param("error")) {
        (Some(s), Some(code), _) if s == state && !code.is_empty() && code.len() <= 512 => Callback::Code(code),
        // A refusal comes back as an error (without the state), or as our
        // state with no code. Anything else without a code (a stray tab, a
        // page probing the port) is not an answer: keep waiting.
        (_, None, Some(_)) => Callback::Denied,
        (Some(s), None, None) if s == state => Callback::Denied,
        _ => Callback::Other,
    }
}

fn percent_encode(s: &str) -> String {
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

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16);
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_parse_and_cloud_ais_and_services_take_keys() {
        assert_eq!(Account::parse("openai"), Some(Account::Ai(AiProvider::Openai)));
        assert_eq!(Account::parse("github"), Some(Account::Service(Provider::Github)));
        assert_eq!(Account::parse("ollama"), None, "a local server has no key");
        assert_eq!(Account::parse("weather"), None);
        for a in Account::all() {
            assert!(!a.secret().is_empty(), "{} has somewhere to keep its key", a.id());
            for page in [a.key_page(), a.billing_page()].into_iter().flatten() {
                assert!(page.starts_with("https://"), "{page}");
            }
        }
        assert_eq!(Account::all().len(), 4 + Provider::ALL.len());
    }

    #[test]
    fn copied_keys_are_recognised_by_their_prefix_and_nothing_else_is() {
        let openai = Account::Ai(AiProvider::Openai);
        let anthropic = Account::Ai(AiProvider::Anthropic);
        let openrouter = Account::Ai(AiProvider::Openrouter);
        let gemini = Account::Ai(AiProvider::Gemini);
        let github = Account::Service(Provider::Github);
        let ant = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";
        assert!(anthropic.recognises(ant));
        assert!(!openai.recognises(ant), "an Anthropic key is not OpenAI's");
        assert!(openai.recognises("  sk-proj-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH \n"));
        assert!(openrouter.recognises("sk-or-v1-0123456789abcdef0123456789abcdef"));
        assert!(!openai.recognises("sk-or-v1-0123456789abcdef0123456789abcdef0123"));
        assert!(gemini.recognises("AIzaSyA-0123456789abcdefghijklmnopqrstu"));
        assert!(!gemini.recognises("AIza-too-short"));
        assert!(github.recognises("github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz"));
        assert!(github.recognises("gho_0123456789abcdefghijklmnopqrstuvwxyz"));
        // A sentence, a password with spaces, a URL: never a key.
        assert!(!github.recognises("ghp_ this is a sentence about tokens"));
        assert!(!anthropic.recognises("sk-ant-"));
        assert!(!Account::Service(Provider::N8n).recognises("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.e30.x"));
        assert!(
            !Account::Service(Provider::Stripe).recognises("pk_live_0123456789abcdefghij"),
            "a publishable key is not a secret one"
        );
        assert!(Account::Service(Provider::Stripe).recognises("rk_live_0123456789abcdefghij"));
    }

    #[test]
    fn keys_are_masked_to_their_prefix_and_last_four() {
        assert_eq!(mask("sk-ant-api03-abcdefghijklmnopqrstuvwxyzWXYZ"), "sk-ant-…WXYZ");
        assert_eq!(mask("sk-proj-abcdefghijklmnopqrstuvwxyzWXYZ"), "sk-proj-…WXYZ");
        assert_eq!(mask("github_pat_11ABCDEFG0123456789_abcdWXYZ"), "github_pat_…WXYZ");
        assert_eq!(mask("AIzaSyA0123456789abcdefghijklmnopqrWXYZ"), "AIza…WXYZ");
        assert_eq!(mask("short"), "…");
    }

    #[test]
    fn the_github_template_asks_only_for_reading() {
        let t = GITHUB_TOKEN_TEMPLATE;
        assert!(t.starts_with("https://github.com/settings/personal-access-tokens/new?"));
        for p in [
            "contents=read",
            "pull_requests=read",
            "checks=read",
            "statuses=read",
            "actions=read",
            "expires_in=90",
        ] {
            assert!(t.contains(p), "{p}");
        }
        assert!(!t.contains("=write"));
        assert!(!t.contains(' '));
    }

    #[test]
    fn openrouter_sign_in_and_its_callback() {
        let url = openrouter_auth_url(51423, "CHALLENGE", "st4te");
        assert_eq!(
            url,
            "https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A51423%2Fcallback&code_challenge=CHALLENGE&code_challenge_method=S256&state=st4te"
        );
        let ok = "GET /callback?code=abc%2D123&state=st4te HTTP/1.1\r\nHost: localhost:51423\r\n\r\n";
        assert_eq!(parse_callback(ok, "st4te"), Callback::Code("abc-123".into()));
        // A forged or stale callback (wrong state) is ignored, not trusted.
        assert_eq!(
            parse_callback("GET /callback?code=abc&state=other HTTP/1.1", "st4te"),
            Callback::Other
        );
        assert_eq!(
            parse_callback("GET /callback?error=access_denied HTTP/1.1", "st4te"),
            Callback::Denied
        );
        assert_eq!(parse_callback("GET /favicon.ico HTTP/1.1", "st4te"), Callback::Other);
        // A request to the callback that is neither a code nor a refusal (a
        // stray tab) does not end the sign-in.
        assert_eq!(parse_callback("GET /callback HTTP/1.1", "st4te"), Callback::Other);
        assert_eq!(parse_callback("GET /callback?state=other HTTP/1.1", "st4te"), Callback::Other);
        assert_eq!(
            parse_callback("GET /callback?state=st4te HTTP/1.1", "st4te"),
            Callback::Denied
        );
        assert_eq!(
            parse_callback("POST /callback?code=abc&state=st4te HTTP/1.1", "st4te"),
            Callback::Other
        );
        assert_eq!(parse_callback("", "st4te"), Callback::Other);
        // A broken escape at the end does not panic.
        assert_eq!(
            parse_callback("GET /callback?code=ab%2&state=st4te HTTP/1.1", "st4te"),
            Callback::Code("ab%2".into())
        );
    }
}
