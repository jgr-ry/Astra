//! Keeps secrets out of logs: anything that looks like an API key or a token is
//! replaced before a line is written (§5.4.5). Prefix-based, no regex: the
//! patterns are the documented shapes of the keys ASTRA handles.

use std::borrow::Cow;

/// Token prefixes whose value is masked (the prefix stays, so a log still says
/// which kind of key was involved).
const PREFIXES: &[&str] = &[
    "sk-ant-",     // Anthropic
    "sk_live_",    // Stripe
    "sk_test_",    // Stripe
    "rk_live_",    // Stripe restricted
    "rk_test_",    // Stripe restricted
    "ghp_",        // GitHub classic
    "gho_",        // GitHub OAuth
    "github_pat_", // GitHub fine-grained
    "re_",         // Resend
    "secret_",     // Notion (legacy)
    "ntn_",        // Notion
    "cal_live_",   // Cal.com
    "cal_",        // Cal.com
];

/// Words after which the next token is a credential.
const SCHEMES: &[&str] = &["Bearer ", "Basic ", "x-api-key: ", "X-N8N-API-KEY: ", "x-n8n-api-key: "];

const MASK: &str = "•••";

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '=' | '+' | '/')
}

/// The text with every recognised secret masked. Borrowed when nothing matched.
pub fn redact(text: &str) -> Cow<'_, str> {
    if !PREFIXES.iter().chain(SCHEMES).any(|p| text.contains(p)) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'scan: while !rest.is_empty() {
        for p in SCHEMES {
            if let Some(after) = rest.strip_prefix(p) {
                let len: usize = after.chars().take_while(|c| is_token_char(*c)).map(char::len_utf8).sum();
                if len > 0 {
                    out.push_str(p);
                    out.push_str(MASK);
                    rest = &after[len..];
                    continue 'scan;
                }
            }
        }
        for p in PREFIXES {
            // Only at the start of a token, so "secret_" inside a word is left alone.
            let at_boundary = out
                .chars()
                .last()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
            if at_boundary {
                if let Some(after) = rest.strip_prefix(p) {
                    let len: usize = after.chars().take_while(|c| is_token_char(*c)).map(char::len_utf8).sum();
                    // Long enough to be a key, not a word like "re_try".
                    if len >= 8 {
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
}
