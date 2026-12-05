//! "Conectar" with a key: the main way to connect GitHub, Vercel, Stripe and
//! Cal.com while ASTRA ships no OAuth apps of its own (`oauth::*_CLIENT_ID`
//! are empty). Settings opens the page where the key is made — pre-filled
//! where the platform allows it — and the user pastes the key back.
//!
//! Pure: which page, what a pasted key must look like, which requests prove
//! it works and what their answers mean. The app does the HTTP, stores the
//! key (the credential store, like any other key) and never logs it.

use serde_json::Value;

use crate::connect::{plausible_key, Account, GITHUB_TOKEN_TEMPLATE};
use crate::integrations::Provider;

/// GitHub's classic token page with the scope ticked and the note written:
/// one click on "Generate token". `repo` because classic tokens have no
/// read-only scope for private repositories' Actions (nor their pull requests).
pub const GITHUB_CLASSIC: &str = "https://github.com/settings/tokens/new?description=ASTRA&scopes=repo";

/// Where the key is made. The second page is the read-only alternative
/// (GitHub: a fine-grained token, pre-filled, where the user also picks the
/// repositories).
pub fn key_page(p: Provider, alternative: bool) -> Option<&'static str> {
    Some(match (p, alternative) {
        (Provider::Github, false) => GITHUB_CLASSIC,
        (Provider::Github, true) => GITHUB_TOKEN_TEMPLATE,
        (Provider::Vercel | Provider::Stripe | Provider::Calcom, false) => Account::Service(p).key_page()?,
        _ => return None,
    })
}

/// What is wrong with a pasted key before asking anyone, as a Settings code
/// (`settings.integrations.live.error.<code>`).
pub fn check_shape(p: Provider, key: &str) -> Result<(), &'static str> {
    let k = key.trim();
    if k.is_empty() {
        return Err("invalid");
    }
    if !plausible_key(k) {
        return Err("keyShape");
    }
    if p == Provider::Stripe && k.starts_with("pk_") {
        return Err("keyPublishable");
    }
    let mine = Account::Service(p).recognises(k);
    let others = [Provider::Github, Provider::Vercel, Provider::Stripe, Provider::Calcom]
        .into_iter()
        .filter(|o| *o != p)
        .any(|o| Account::Service(o).recognises(k));
    if !mine && others {
        return Err("keyOtherService");
    }
    // Stripe's secret keys always say what they are; anything else (a webhook
    // secret, an account id) is not one.
    if p == Provider::Stripe && !mine {
        return Err("keyShape");
    }
    Ok(())
}

/// The requests that must answer for the key to be any use, in order: who it
/// is, and what the island reads (a key without that permission is turned
/// down now rather than failing quietly later).
pub fn probes(p: Provider) -> &'static [&'static str] {
    match p {
        // Who it is; its scopes (a classic token) come in a header.
        Provider::Github => &["https://api.github.com/user"],
        // Team- and project-scoped tokens can't read the user: the deployments are what count.
        Provider::Vercel => &["https://api.vercel.com/v6/deployments?limit=1"],
        // The tile reads the balance; the island, the events.
        Provider::Stripe => &[
            "https://api.stripe.com/v1/balance",
            "https://api.stripe.com/v1/events?limit=1",
        ],
        Provider::Calcom => &["https://api.cal.com/v2/me", "https://api.cal.com/v2/bookings?take=1"],
        _ => &[],
    }
}

/// Where to learn who a token belongs to, tried in order (best effort).
/// Vercel: an account token, then a "Sign in with Vercel" one.
pub fn whoami_urls(p: Provider) -> &'static [&'static str] {
    match p {
        Provider::Github => &["https://api.github.com/user"],
        Provider::Vercel => &[
            "https://api.vercel.com/v2/user",
            "https://api.vercel.com/login/oauth/userinfo",
        ],
        Provider::Stripe => &["https://api.stripe.com/v1/account"],
        Provider::Calcom => &["https://api.cal.com/v2/me"],
        _ => &[],
    }
}

/// The name to show from a who-am-I answer ("jgr-ry", "Cal Miguelón").
pub fn account_name(p: Provider, v: &Value) -> Option<String> {
    let pick: &[&str] = match p {
        Provider::Github => &["/login"],
        Provider::Vercel => &[
            "/user/username",
            "/user/name",
            "/user/email",
            "/preferred_username",
            "/name",
            "/email",
        ],
        Provider::Stripe => &["/settings/dashboard/display_name", "/business_profile/name", "/email"],
        Provider::Calcom => &["/data/username", "/data/name", "/data/email"],
        _ => return None,
    };
    pick.iter()
        .find_map(|k| v.pointer(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()))
        .map(|s| s.chars().take(60).collect())
}

/// Why a probe was turned down, as a Settings code.
pub fn failure(p: Provider, status: u16, body: &Value) -> &'static str {
    match status {
        401 => "badKey",
        // Vercel answers a wrong or deleted token with 403 and says so.
        403 if p == Provider::Vercel && body.pointer("/error/invalidToken").and_then(Value::as_bool) == Some(true) => "badKey",
        403 => "noPermission",
        429 => "rateLimited",
        _ => "api",
    }
}

/// Whether a GitHub token can read private repositories' Actions. A classic
/// token lists its scopes (`X-OAuth-Scopes`) and needs `repo`; fine-grained
/// tokens and apps send no such header (their permissions show on use).
pub fn github_scopes_ok(header: Option<&str>) -> bool {
    header.is_none_or(|h| h.split(',').map(str::trim).any(|s| s == "repo"))
}

/// A Stripe key of test mode (its payments are not real).
pub fn stripe_test_key(key: &str) -> bool {
    let k = key.trim();
    k.starts_with("rk_test_") || k.starts_with("sk_test_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const LIVE: [Provider; 4] = [Provider::Github, Provider::Vercel, Provider::Stripe, Provider::Calcom];

    #[test]
    fn every_platform_has_a_page_and_requests_on_its_own_hosts() {
        for p in LIVE {
            let page = key_page(p, false).unwrap();
            assert!(page.starts_with("https://"), "{page}");
            assert!(!probes(p).is_empty() && !whoami_urls(p).is_empty());
            for url in probes(p).iter().chain(whoami_urls(p)) {
                let host = url.trim_start_matches("https://").split('/').next().unwrap();
                assert!(
                    ["api.github.com", "api.vercel.com", "api.stripe.com", "api.cal.com"].contains(&host),
                    "{url}"
                );
            }
        }
        assert_eq!(key_page(Provider::Resend, false), None);
        assert_eq!(key_page(Provider::Vercel, true), None);
        assert_eq!(
            key_page(Provider::Vercel, false),
            Some("https://vercel.com/account/settings/tokens")
        );
        assert_eq!(
            key_page(Provider::Stripe, false),
            Some("https://dashboard.stripe.com/apikeys")
        );
        assert_eq!(
            key_page(Provider::Calcom, false),
            Some("https://app.cal.com/settings/developer/api-keys")
        );
    }

    #[test]
    fn github_pages_are_prefilled_and_only_the_classic_one_asks_for_repo() {
        let classic = key_page(Provider::Github, false).unwrap();
        assert!(classic.starts_with("https://github.com/settings/tokens/new?"));
        assert!(classic.contains("scopes=repo") && classic.contains("description=ASTRA"));
        let read_only = key_page(Provider::Github, true).unwrap();
        assert!(read_only.contains("actions=read"), "the island reads Actions");
        assert!(!read_only.contains("=write"));
    }

    #[test]
    fn pasted_keys_are_checked_before_asking() {
        assert_eq!(check_shape(Provider::Github, "  "), Err("invalid"));
        assert_eq!(check_shape(Provider::Github, "ghp_ not a key at all"), Err("keyShape"));
        assert_eq!(
            check_shape(Provider::Github, "ghp_0123456789abcdefghijklmnopqrstuvwxyz"),
            Ok(())
        );
        assert_eq!(
            check_shape(Provider::Github, "github_pat_11ABCDEFG0123456789_abcdefghijk"),
            Ok(())
        );
        // A key of another of the four, pasted in the wrong place.
        assert_eq!(
            check_shape(Provider::Vercel, "ghp_0123456789abcdefghijklmnopqrstuvwxyz"),
            Err("keyOtherService")
        );
        assert_eq!(
            check_shape(Provider::Github, "rk_live_0123456789abcdefghij"),
            Err("keyOtherService")
        );
        // Vercel's older tokens carry no prefix: taken as they are.
        assert_eq!(check_shape(Provider::Vercel, "AbCdEfGhIjKlMnOpQrStUvWx"), Ok(()));
        assert_eq!(check_shape(Provider::Vercel, "vcp_0123456789abcdefghijklmn"), Ok(()));
        assert_eq!(
            check_shape(Provider::Stripe, "pk_live_0123456789abcdefghij"),
            Err("keyPublishable")
        );
        assert_eq!(check_shape(Provider::Stripe, "whsec_0123456789abcdefghij"), Err("keyShape"));
        assert_eq!(check_shape(Provider::Stripe, " rk_test_0123456789abcdefghij\n"), Ok(()));
        assert_eq!(check_shape(Provider::Calcom, "cal_live_0123456789abcdef0123"), Ok(()));
    }

    #[test]
    fn answers_say_whether_the_key_is_wrong_or_short_of_permissions() {
        let none = Value::Null;
        assert_eq!(failure(Provider::Github, 401, &none), "badKey");
        assert_eq!(
            failure(
                Provider::Stripe,
                403,
                &json!({ "error": { "type": "invalid_request_error" } })
            ),
            "noPermission"
        );
        assert_eq!(
            failure(Provider::Vercel, 403, &json!({ "error": { "invalidToken": true } })),
            "badKey"
        );
        assert_eq!(
            failure(Provider::Vercel, 403, &json!({ "error": { "code": "forbidden" } })),
            "noPermission"
        );
        assert_eq!(failure(Provider::Calcom, 429, &none), "rateLimited");
        assert_eq!(failure(Provider::Calcom, 502, &none), "api");
    }

    #[test]
    fn classic_github_tokens_need_repo() {
        assert!(github_scopes_ok(None), "fine-grained: no header");
        assert!(github_scopes_ok(Some("read:user, repo")));
        assert!(github_scopes_ok(Some("repo")));
        assert!(!github_scopes_ok(Some("")));
        assert!(!github_scopes_ok(Some("public_repo, read:user")));
    }

    #[test]
    fn who_the_key_belongs_to() {
        assert_eq!(
            account_name(Provider::Github, &json!({ "login": "jgr-ry" })).as_deref(),
            Some("jgr-ry")
        );
        let vercel_user = json!({ "user": { "username": "jgr", "email": "j@example.com" } });
        assert_eq!(account_name(Provider::Vercel, &vercel_user).as_deref(), Some("jgr"));
        let vercel_oauth = json!({ "preferred_username": "jgr-oauth" });
        assert_eq!(account_name(Provider::Vercel, &vercel_oauth).as_deref(), Some("jgr-oauth"));
        let stripe = json!({ "settings": { "dashboard": { "display_name": "Cal Miguelón" } } });
        assert_eq!(account_name(Provider::Stripe, &stripe).as_deref(), Some("Cal Miguelón"));
        let cal = json!({ "status": "success", "data": { "username": null, "name": " ", "email": "a@b.c" } });
        assert_eq!(account_name(Provider::Calcom, &cal).as_deref(), Some("a@b.c"));
        assert_eq!(account_name(Provider::Calcom, &json!({ "data": [] })), None);
        assert!(stripe_test_key("rk_test_x") && !stripe_test_key("rk_live_x"));
    }
}
