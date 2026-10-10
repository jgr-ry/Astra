//! Keeps secrets out of logs: anything that looks like an API key or a token is
//! replaced before a line is written (§5.4.5). Prefix-based, no regex: the
//! patterns are the documented shapes of the keys ASTRA handles.

use std::borrow::Cow;

/// Token prefixes whose value is masked (the prefix stays, so a log still says
/// which kind of key was involved), with how long the rest must be to count —
/// long enough to be a key, not a word like "re_try" or "sk-learn". The more
/// specific prefixes come first.
const PREFIXES: &[(&str, usize)] = &[
    ("sk-ant-", 8),     // Anthropic
    ("sk-or-v1-", 8),   // OpenRouter
    ("sk-proj-", 8),    // OpenAI (project)
    ("sk-svcacct-", 8), // OpenAI (service account)
    ("sk-", 20),        // OpenAI (legacy and others)
    ("AIza", 30),       // Google (Gemini)
    ("sk_live_", 8),    // Stripe
    ("sk_test_", 8),    // Stripe
    ("rk_live_", 8),    // Stripe restricted
    ("rk_test_", 8),    // Stripe restricted
    ("ghp_", 8),        // GitHub classic
    ("gho_", 8),        // GitHub OAuth
    ("ghu_", 8),        // GitHub user-to-server
    ("ghs_", 8),        // GitHub server-to-server
    ("ghr_", 8),        // GitHub refresh
    ("github_pat_", 8), // GitHub fine-grained
    ("re_", 8),         // Resend
    ("secret_", 8),     // Notion (legacy)
    ("ntn_", 8),        // Notion
    ("cal_live_", 8),   // Cal.com
    ("cal_", 8),        // Cal.com
    ("vcp_", 8),        // Vercel
];

/// Words after which the next token is a credential (any letter case), with
/// how long it must be ("a bearer of news" is prose, not a header).
const SCHEMES: &[(&str, usize)] = &[
    ("bearer ", 8),
    ("basic ", 8),
    ("x-api-key: ", 1),
    ("x-goog-api-key: ", 1),
    ("x-n8n-api-key: ", 1),
];

const MASK: &str = "•••";

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '=' | '+' | '/')
}

/// The text with every recognised secret masked. Borrowed when nothing matched.
pub fn redact(text: &str) -> Cow<'_, str> {
    let lower = text.to_ascii_lowercase();
    if !PREFIXES.iter().any(|(p, _)| text.contains(p)) && !SCHEMES.iter().any(|(p, _)| lower.contains(p)) {
        return Cow::Borrowed(text);
    }
    let token_len = |after: &str| -> usize { after.chars().take_while(|c| is_token_char(*c)).map(char::len_utf8).sum() };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'scan: while !rest.is_empty() {
        for (p, min) in SCHEMES {
            let matches = rest.get(..p.len()).is_some_and(|head| head.eq_ignore_ascii_case(p));
            if matches {
                let (scheme, after) = rest.split_at(p.len());
                let len = token_len(after);
                if len >= *min {
                    out.push_str(scheme);
                    out.push_str(MASK);
                    rest = &after[len..];
                    continue 'scan;
                }
            }
        }
        // Only at the start of a token, so "secret_" inside a word is left alone.
        let at_boundary = out
            .chars()
            .last()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        if at_boundary {
            for (p, min) in PREFIXES {
                if let Some(after) = rest.strip_prefix(p) {
                    let len = token_len(after);
                    if len >= *min {
                        out.push_str(p);
                        out.push_str(MASK);
                        rest = &after[len..];
                        continue 'scan;
                    }
                }
            }
        }
        let c = rest.chars().next().expect("not empty");
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn keys_and_tokens_are_masked() {
        assert_eq!(redact("key=sk-ant-api03-AbCdEf123456_xyz rest"), "key=sk-ant-••• rest");
        assert_eq!(
            redact("Authorization: Bearer ghp_abcdefghij1234"),
            "Authorization: Bearer •••"
        );
        assert_eq!(
            redact("stripe sk_live_51HxYzABCDEFG and re_123456789abc"),
            "stripe sk_live_••• and re_•••"
        );
        assert_eq!(redact("X-N8N-API-KEY: eyJhbGciOi.abc"), "X-N8N-API-KEY: •••");
    }

    #[test]
    fn ordinary_text_is_untouched() {
        for s in [
            "no secrets here",
            "re_try later",
            "the secret_ word",
            "a bearer of news",
            "naïve café",
        ] {
            assert_eq!(redact(s), s);
        }
        assert!(matches!(redact("plain"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn every_kind_of_key_astra_stores_is_masked() {
        assert_eq!(redact("k sk-proj-AbCdEfGhIjKlMnOp123 x"), "k sk-proj-••• x");
        assert_eq!(redact("k sk-or-v1-0123456789abcdef x"), "k sk-or-v1-••• x");
        assert_eq!(redact("sk-0123456789abcdefghijklmnop"), "sk-•••");
        assert_eq!(redact("key=AIzaSyA1234567890abcdefghijklmnopqrs"), "key=AIza•••");
        assert_eq!(redact("ghs_abcdefghij123 ghu_abcdefghij123"), "ghs_••• ghu_•••");
        assert_eq!(redact("authorization: BEARER abc.def.ghi"), "authorization: BEARER •••");
        assert_eq!(redact("x-goog-api-key: AIzaSyQ"), "x-goog-api-key: •••");
        assert_eq!(redact("vercel vcp_AbCdEfGhIjKlMnOp ok"), "vercel vcp_••• ok");
        // Words that only look like the start of a key.
        for s in ["use sk-learn here", "Aizawa san", "AIzaShort"] {
            assert_eq!(redact(s), s);
        }
    }
}
