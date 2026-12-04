//! One-time codes in notifications ("Tu código de verificación es 482913",
//! "123-456 es tu código de Google", "Your code: 7Y2KQ9", "Codi: 4821"), so
//! the drop can show the code big with a Copy button. Pure and
//! platform-independent: only what the notification says (title and text).
//!
//! A code is told only next to a word that says so — código, code, codi,
//! codice, verificación, verification, clave, PIN, OTP, TAN, contraseña de
//! un solo uso, one-time password, Bestätigungscode… (Spanish, English,
//! Catalan, French, German, Italian, Portuguese) — within `MAX_GAP` words.
//! What can be one:
//! - 4 to 8 digits, or two groups of 3–4 digits with one space or dash
//!   between ("123 456", "123-456"); copied as the digits alone;
//! - 6 to 8 capitals and digits with at least two digits ("7Y2KQ9").
//!
//! What never is: an amount (€, $, EUR, "49,90"), a percentage, a date
//! ("12/05/2025", "2025-05-12"), a time ("14:30"), a phone number ("+34",
//! three groups or more, nine digits or more), a year (unless right after
//! the word: "Código: 2025"), and a number nearer to an order, tracking,
//! booking, invoice, postal or discount word than to the code word
//! ("Pedido 482913", "código de seguimiento ES12345678", "código promocional
//! VERANO25").
//!
//! Nothing here keeps or logs the text or the code.

use crate::actions::normalize;

/// How many words may stand between the code and the word that says it is one.
pub const MAX_GAP: usize = 10;

/// Words that say a code is near (normalised: lower case, no accents).
const CODE_WORDS: &[&str] = &[
    "codigo",
    "codigos",
    "code",
    "codes",
    "codi",
    "codis",
    "codice",
    "codici",
    "otp",
    "pin",
    "tan",
    "mtan",
    "smstan",
    "pushtan",
    "2fa",
    "mfa",
    "clave",
    "claves",
    "clau",
    "contrasena",
    "contrasenya",
    "password",
    "passwort",
    "senha",
];

/// Beginnings of words that say so (verificación, verification, verifica,
/// Verifizierung, verificació, autenticación, authentification, Bestätigung,
/// Einmalpasswort, confirmación…).
const CODE_PREFIXES: &[&str] = &["verif", "autentic", "authentic", "authentif", "bestatig", "einmal", "confirm"];

/// Two words that say it together ("un solo uso", "one time", "un sol ús",
/// "usage unique", "single use"): the second one counts.
const CODE_PAIRS: &[(&str, &str)] = &[
    ("solo", "uso"),
    ("one", "time"),
    ("sol", "us"),
    ("usage", "unique"),
    ("single", "use"),
    ("uso", "unico"),
];

/// Words that make a number near them something else: an order, a parcel,
/// a booking, an invoice, a customer, a postal code, a discount, a phone.
const OTHER_WORDS: &[&str] = &[
    "pedido",
    "pedidos",
    "order",
    "orders",
    "orden",
    "seguimiento",
    "seguiment",
    "tracking",
    "track",
    "suivi",
    "rastreo",
    "rastreio",
    "envio",
    "enviament",
    "shipment",
    "shipping",
    "paquete",
    "paquet",
    "package",
    "parcel",
    "sendung",
    "spedizione",
    "factura",
    "invoice",
    "rechnung",
    "fattura",
    "referencia",
    "reference",
    "ref",
    "ticket",
    "reserva",
    "booking",
    "localizador",
    "postal",
    "zip",
    "zipcode",
    "postcode",
    "cp",
    "promocional",
    "promo",
    "promocode",
    "descuento",
    "descompte",
    "discount",
    "rabatt",
    "sconto",
    "cupon",
    "coupon",
    "gutschein",
    "regalo",
    "gift",
    "comanda",
    "encarrec",
    "commande",
    "bestellung",
    "ordine",
    "encomenda",
    "cliente",
    "client",
    "customer",
    "kunde",
    "kundennummer",
    "expediente",
    "poliza",
    "contrato",
    "contract",
    "iban",
    "tel",
    "telf",
    "telefono",
    "telefon",
    "phone",
];

/// Money after or before a number ("49 EUR", "USD 20").
const CURRENCY_WORDS: &[&str] = &[
    "eur", "euro", "euros", "usd", "dolar", "dolares", "dollar", "dollars", "gbp", "libras", "pounds", "chf", "mxn",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code,
    Other,
    Plain,
}

/// A word of the text: where it is, as written, and what it says.
#[derive(Debug)]
struct Word<'a> {
    start: usize,
    end: usize,
    text: &'a str,
    norm: String,
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            out.push(word(text, s, i));
        }
    }
    if let Some(s) = start {
        out.push(word(text, s, text.len()));
    }
    out
}

fn word(text: &str, start: usize, end: usize) -> Word<'_> {
    let t = &text[start..end];
    Word {
        start,
        end,
        text: t,
        norm: normalize(t),
    }
}

fn kind(words: &[Word<'_>], i: usize) -> Kind {
    let w = words[i].norm.as_str();
    if OTHER_WORDS.contains(&w) {
        return Kind::Other;
    }
    let paired = i > 0 && CODE_PAIRS.iter().any(|(a, b)| *b == w && words[i - 1].norm == *a);
    if paired
        || CODE_WORDS.contains(&w)
        || CODE_PREFIXES.iter().any(|p| w.starts_with(p))
        // Passcode, Sicherheitscode, Anmeldecode…
        || (w.len() > 4 && (w.ends_with("code") || w.ends_with("codes")))
    {
        return Kind::Code;
    }
    Kind::Plain
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// What lies between word `i - 1` and word `i` (or before the first).
fn gap_before<'a>(text: &'a str, words: &[Word<'_>], i: usize) -> &'a str {
    let from = if i == 0 { 0 } else { words[i - 1].end };
    &text[from..words[i].start]
}

fn gap_after<'a>(text: &'a str, words: &[Word<'_>], i: usize) -> &'a str {
    let to = words.get(i + 1).map_or(text.len(), |w| w.start);
    &text[words[i].end..to]
}

/// A number or code that could be the one: words `first..=last`, and the code.
#[derive(Debug)]
struct Candidate {
    first: usize,
    last: usize,
    code: String,
    /// Four digits that read as a year (1900–2099).
    year: bool,
}

fn money_or_percent(text: &str, words: &[Word<'_>], first: usize, last: usize) -> bool {
    let before = gap_before(text, words, first).trim_end();
    let after = gap_after(text, words, last).trim_start();
    let symbol = |c: char| matches!(c, '€' | '$' | '£' | '¥' | '₿');
    if before.chars().last().is_some_and(symbol) || after.chars().next().is_some_and(|c| symbol(c) || c == '%') {
        return true;
    }
    // "49 EUR", "USD 20" (only with nothing but spaces between).
    let next_word = (gap_after(text, words, last).trim().is_empty())
        .then(|| words.get(last + 1))
        .flatten();
    let prev_word = (first > 0 && gap_before(text, words, first).trim().is_empty()).then(|| &words[first - 1]);
    [next_word, prev_word]
        .into_iter()
        .flatten()
        .any(|w| CURRENCY_WORDS.contains(&w.norm.as_str()))
}

/// The numbers and codes of the text that could be one-time codes.
fn candidates(text: &str, words: &[Word<'_>]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        if !is_digits(w.text) {
            if let Some(code) = letters_and_digits(w.text) {
                out.push(Candidate {
                    first: i,
                    last: i,
                    code,
                    year: false,
                });
            }
            i += 1;
            continue;
        }
        // A run of digit groups: joined by one space or dash (a code in two
        // halves, or a phone number), or by a dot, comma, slash or colon
        // (an amount, a date, a time: never a code).
        let first = i;
        let mut tainted = false;
        while i + 1 < words.len() && is_digits(words[i + 1].text) {
            let between = gap_before(text, words, i + 1);
            match between {
                " " | "-" | "\u{a0}" => {}
                "." | "," | "/" | ":" | "'" => tainted = true,
                _ => break,
            }
            i += 1;
        }
        let last = i;
        i += 1;
        if tainted {
            continue;
        }
        // "+34 600…": a phone number; "#4821", "nº 4821": a number of something.
        let before = gap_before(text, words, first);
        if before.ends_with('+') || before.ends_with('#') || before.ends_with('º') || before.ends_with('°') {
            continue;
        }
        // A number glued to more of itself ("4821.", "4821,"): an amount or
        // a decimal ("482.913" would be tainted already).
        let groups: Vec<&str> = words[first..=last].iter().map(|w| w.text).collect();
        let digits: String = groups.concat();
        let ok = match groups.as_slice() {
            [one] => (4..=8).contains(&one.len()),
            [a, b] => (3..=4).contains(&a.len()) && (3..=4).contains(&b.len()) && !(is_year(a) && is_year(b)),
            _ => false,
        };
        if !ok || money_or_percent(text, words, first, last) {
            continue;
        }
        out.push(Candidate {
            first,
            last,
            year: groups.len() == 1 && is_year(&digits),
            code: digits,
        });
    }
    out
}

fn is_year(s: &str) -> bool {
    s.len() == 4 && s.parse::<u32>().is_ok_and(|y| (1900..=2099).contains(&y))
}

/// "7Y2KQ9": 6–8 capitals and digits, at least two digits and one letter.
fn letters_and_digits(w: &str) -> Option<String> {
    let len = w.len();
    let ascii = w.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let digits = w.bytes().filter(u8::is_ascii_digit).count();
    (ascii && (6..=8).contains(&len) && digits >= 2 && digits < len).then(|| w.to_string())
}

/// Word distance between the candidate and word `k` (the words between).
fn distance(c: &Candidate, k: usize) -> usize {
    if k < c.first {
        c.first - k - 1
    } else {
        k.saturating_sub(c.last + 1)
    }
}

/// Which sentence each word is in: a word only says something of a number
/// in its own sentence ("Tu reserva es XK72PD. Código enviado." is no code).
fn sentences(text: &str, words: &[Word<'_>]) -> Vec<usize> {
    let mut n = 0;
    (0..words.len())
        .map(|i| {
            let gap = gap_before(text, words, i);
            // "1.500" is one number, not two sentences.
            let inside_number = gap.len() == 1 && i > 0 && is_digits(words[i - 1].text) && is_digits(words[i].text);
            if i > 0 && !inside_number && gap.contains(['.', '!', '?', '\n', ';']) {
                n += 1;
            }
            n
        })
        .collect()
}

/// The best code in one text, with how near its word is.
fn best_in(text: &str) -> Option<(usize, String)> {
    let words = words(text);
    let kinds: Vec<Kind> = (0..words.len()).map(|i| kind(&words, i)).collect();
    if !kinds.contains(&Kind::Code) {
        return None;
    }
    let sentence = sentences(text, &words);
    let nearest = |c: &Candidate, want: Kind| {
        kinds
            .iter()
            .enumerate()
            .filter(|(k, kd)| **kd == want && (*k < c.first || *k > c.last) && sentence[*k] == sentence[c.first])
            .map(|(k, _)| (distance(c, k), k))
            .min()
    };
    let mut best: Option<(usize, String)> = None;
    for c in candidates(text, &words) {
        let Some((gap, at)) = nearest(&c, Kind::Code) else { continue };
        if gap > MAX_GAP {
            continue;
        }
        // Nearer (or as near) to an order, a parcel, a discount…: not this one.
        if nearest(&c, Kind::Other).is_some_and(|(other, _)| other <= gap) {
            continue;
        }
        // A year only right after the word ("Código: 2025").
        if c.year && !(at < c.first && gap <= 1) {
            continue;
        }
        if best.as_ref().is_none_or(|(g, _)| gap < *g) {
            best = Some((gap, c.code));
        }
    }
    best
}

/// The one-time code a notification carries, if it carries one: from its
/// text, else from its title and text together.
pub fn find_code(title: &str, body: &str) -> Option<String> {
    if let Some((_, code)) = best_in(body) {
        return Some(code);
    }
    // Joined as one sentence: "Código de verificación" over "482913".
    let both = format!("{title}: {body}");
    best_in(&both).map(|(_, code)| code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(body: &str) -> Option<String> {
        find_code("", body)
    }

    fn is(body: &str, want: &str) {
        assert_eq!(code(body).as_deref(), Some(want), "{body}");
    }

    fn none(body: &str) {
        assert_eq!(code(body), None, "{body}");
    }

    #[test]
    fn spanish_sms_and_apps() {
        is("Tu código de verificación es 482913", "482913");
        is(
            "Tu código de verificación de WhatsApp: 123-456. No compartas este código con nadie.",
            "123456",
        );
        is("<#> Tu código de WhatsApp: 284-913. No lo compartas.", "284913");
        is("G-482913 es tu código de verificación de Google.", "482913");
        is("123-456 es tu código de Google", "123456");
        is("Código: 4821", "4821");
        is("Tu código de Uber es 5821. No lo compartas con nadie.", "5821");
        is("Instagram: 123 456 es tu código de Instagram. No lo compartas.", "123456");
        is("Glovo: tu código de acceso es 7293", "7293");
        is(
            "Amazon: 482913 es tu contraseña de un solo uso (OTP). No la compartas.",
            "482913",
        );
        is("Tu clave de acceso de un solo uso es 82736154", "82736154");
        is("Tu PIN de acceso es 9047", "9047");
    }

    #[test]
    fn banks_with_amounts_and_dates_around() {
        is(
            "BBVA: Tu clave de un solo uso para la operacion de 49,90 EUR en AMAZON es 482913. Si no la reconoces llama al 900 102 801",
            "482913",
        );
        is(
            "CaixaBank: Código 4821 para la compra de 120,00 EUR en MERCADONA el 12/05/2025 a las 14:30.",
            "4821",
        );
        is(
            "Santander: Introduce el código 73920184 para confirmar la transferencia de 1.500,00 €.",
            "73920184",
        );
        is(
            "ING: El código para confirmar tu operación es 529 104. Válido 5 minutos.",
            "529104",
        );
        is(
            "Revolut: tu código de verificación es 120-394. Nunca lo compartas con nadie, ni siquiera con Revolut.",
            "120394",
        );
        is("Código de verificación 381920 para el pago de 1500 € a PEPE SL", "381920");
    }

    #[test]
    fn english_french_german_italian_portuguese() {
        is("Your code: 7Y2KQ9", "7Y2KQ9");
        is("Your verification code is 573920. It expires in 10 minutes.", "573920");
        is("482913 is your Amazon OTP. Do not share it with anyone.", "482913");
        is("Use 4821 as Microsoft account security code", "4821");
        is("Telegram code: 51936", "51936");
        is("Your Steam Guard login code: 4KQ9P2", "4KQ9P2");
        is("Your one-time password is 83920174", "83920174");
        is("Votre code de vérification est 384756", "384756");
        is("Ihr Bestätigungscode lautet 482913", "482913");
        is("Ihre TAN: 772310", "772310");
        is("Il tuo codice di verifica è 573920", "573920");
        is("O seu código de verificação é 123456", "123456");
    }

    #[test]
    fn catalan() {
        is("El teu codi de verificació és 583920", "583920");
        is("Codi: 4821. No el comparteixis amb ningú.", "4821");
        is("La teva contrasenya d'un sol ús és 29384756", "29384756");
    }

    #[test]
    fn the_sender_in_the_title_is_not_the_code() {
        // Phone Link: the sender (a short number) is the title.
        assert_eq!(
            find_code("22000", "Tu código de verificación es 482913").as_deref(),
            Some("482913")
        );
        assert_eq!(find_code("+34 600 123 456", "Código: 4821").as_deref(), Some("4821"));
        // The word in the title, the code alone in the text.
        assert_eq!(find_code("Código de verificación", "482913").as_deref(), Some("482913"));
        assert_eq!(find_code("Marta", "¿Bajamos a cenar a las 21:30?"), None);
    }

    #[test]
    fn no_code_word_no_code() {
        none("Te espero a las 1930 en la puerta");
        none("Llámame al 612345678");
        none("Marta: ¿quedamos el 12/05?");
        none("Nuevo mensaje en #lanzamiento");
        none("Tu factura de octubre ya está disponible: 48,90 €");
        none("Your PIN was changed. If this wasn't you, contact us.");
        none("Tu código de verificación ha caducado. Pide uno nuevo.");
    }

    #[test]
    fn orders_parcels_and_discounts_are_not_codes() {
        none("Tu pedido 123456 ha sido enviado. Código de seguimiento: ES12345678");
        none("Tu pedido nº 4821 está en camino");
        none("Order #482913 confirmed: your code will arrive by email");
        none("Tracking code: 1Z999AA10123456784");
        none("Código postal 08233, Vacarisses");
        none("Usa el código promocional VERANO25 y ahorra un 20%");
        none("Código de descuento: AHORRA20");
        none("Tu número de reserva es XK72PD. Código de confirmación enviado por email.");
    }

    #[test]
    fn amounts_dates_times_phones_and_years_are_not_codes() {
        none("Código de pago: 1.500,00 €");
        none("Tu código: 4821 €");
        none("Code: $4821");
        none("Código válido hasta el 12/05/2025");
        none("Código válido hasta 2025-05-12");
        none("Código enviado a las 14:30");
        none("Si no has pedido el código, llama al +34 600 123 456");
        none("Código enviado al 600 123 456");
        none("Code sent to 612345678");
        none("Has recibido tu código anual de 2025 — feliz año");
        none("Descuento del 4821% con código"); // a percentage
        none("Temporada de códigos 2024-2025");
    }

    #[test]
    fn a_year_right_after_the_word_is_a_code() {
        is("Código: 2025", "2025");
        is("Your code is 1987", "1987");
    }

    #[test]
    fn the_nearest_number_wins() {
        // A year in the footer, the code by its word.
        is("© 2024 Google. Tu código es 482913", "482913");
        is("Código 4821. Ref 99887766", "4821");
        is("Tu pedido 1234 está listo. Código de recogida: 5521", "5521");
    }

    #[test]
    fn letters_and_digits_need_capitals_and_two_digits() {
        none("Your code is ABCDEF"); // no digits
        none("Your code is A1BCDE"); // one digit
        none("Your code is abc123"); // lower case: a word, not a code
        none("Your code: 7Y2KQ9ABC"); // too long
        is("Your code: 7Y2KQ9AB", "7Y2KQ9AB");
    }

    #[test]
    fn codes_have_four_to_eight_digits() {
        none("Código: 123");
        none("Código: 123456789");
        is("Código: 12345678", "12345678");
        // Two halves of 3–4 digits only.
        none("Código: 12 34");
        is("Código: 1234 5678", "12345678");
    }
}
