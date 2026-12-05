//! «Oye ASTRA» (ADR 0022's voice, spoken to ASTRA): what the words Whisper
//! heard mean, without the microphone or the model. Pure, so every rule is
//! tested:
//!
//! - [`find_wake`]: whether a short transcript is the wake phrase ("Oye
//!   ASTRA", "Hey ASTRA", "Ei ASTRA" and the ways Whisper writes them), and
//!   what was said after it in the same breath.
//! - [`parse`]: what a command asks for, in Spanish, English or Catalan —
//!   music, a timer, a reminder, a mode, an app, Do not disturb, the volume,
//!   the home (lights), a reply to someone, the screen, or else a question
//!   for the AI.
//! - [`screen_context`]: which question fits what is on screen ("¿Cómo
//!   arreglo este error?", "Explícame este código"…), from the window in front.

use serde::{Deserialize, Serialize};

// --- Words --------------------------------------------------------------------

/// One word of the transcript: as said (a span of the original text) and as
/// matched (lower case, no accents, letters and digits only).
#[derive(Debug, Clone, PartialEq)]
struct Word {
    norm: String,
    start: usize,
    end: usize,
}

fn fold(c: char) -> Option<char> {
    let c = match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    };
    c.is_alphanumeric().then_some(c)
}

/// The words of `text`, split on spaces, punctuation and apostrophes
/// ("l'Spotify" is two words, "5:30" one).
fn words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, String)> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let lower: String = c.to_lowercase().collect();
        let folded: String = lower.chars().filter_map(fold).collect();
        // A colon or a dot between digits stays inside the word (a time, 2.5).
        let joins = (c == ':' || c == '.' || c == ',')
            && cur.as_ref().is_some_and(|(_, w)| w.ends_with(|d: char| d.is_ascii_digit()))
            && chars.peek().is_some_and(|(_, n)| n.is_ascii_digit());
        if !folded.is_empty() || joins {
            let piece = if joins { ":".to_string() } else { folded };
            match cur.as_mut() {
                Some((_, w)) => w.push_str(&piece),
                None => cur = Some((i, piece)),
            }
        } else if let Some((s, w)) = cur.take() {
            out.push(Word {
                norm: w,
                start: s,
                end: i,
            });
        }
    }
    if let Some((s, w)) = cur {
        out.push(Word {
            norm: w,
            start: s,
            end: text.len(),
        });
    }
    out
}

/// The original text from word `i` to the end (trimmed of trailing punctuation).
fn tail(text: &str, ws: &[Word], i: usize) -> String {
    match ws.get(i) {
        Some(w) => clean(&text[w.start..]),
        None => String::new(),
    }
}

/// The original text of words `i..j`.
fn span(text: &str, ws: &[Word], i: usize, j: usize) -> String {
    if i >= j || j > ws.len() {
        return String::new();
    }
    clean(&text[ws[i].start..ws[j - 1].end])
}

fn clean(s: &str) -> String {
    s.trim()
        .trim_end_matches(['.', '!', '?', ',', ';', ':', '¡', '¿'])
        .trim_start_matches(['.', '!', '?', ',', ';', ':', '¡', '¿'])
        .trim()
        .to_string()
}

/// Levenshtein distance (short words: the allocation does not matter).
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            row[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(row[j] + 1);
        }
        prev = row;
    }
    prev[b.len()]
}

// --- The wake phrase ----------------------------------------------------------

/// How readily ASTRA takes what it hears for its name (Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sensitivity {
    /// Only "Oye/Hey/Ei ASTRA" written just so.
    Low,
    #[default]
    Normal,
    /// Also "ASTRA, …" alone at the start, and greetings Whisper mishears.
    High,
}

impl Sensitivity {
    /// At most this many short recordings are run through the model per
    /// minute while waiting for the wake phrase (the CPU budget).
    pub fn decodes_per_minute(self) -> u32 {
        match self {
            Sensitivity::Low => 6,
            Sensitivity::Normal => 10,
            Sensitivity::High => 15,
        }
    }
}

/// Greetings before the name, as Whisper writes "Oye", "Hey" and "Ei".
const GREETINGS: &[&str] = &[
    "oye", "oie", "olle", "oi", "oy", "hey", "hei", "ei", "ey", "hay", "ay", "eh", "he",
];
/// Mishearings taken only with a high sensitivity.
const LOOSE_GREETINGS: &[&str] = &["hoy", "hoye", "oiga", "hi", "hola", "ok", "okay", "vale", "ya"];
/// Words one letter away from "astra" that are common words, never the name.
const NOT_NAME: &[&str] = &["asta", "astre"];

/// How far the name may be from "astra".
fn name_at(ws: &[Word], i: usize, s: Sensitivity) -> Option<usize> {
    let w = &ws.get(i)?.norm;
    let max = if s == Sensitivity::Low { 0 } else { 1 };
    if (distance(w, "astra") <= max && !NOT_NAME.contains(&w.as_str())) || (s != Sensitivity::Low && w == "hastra") {
        return Some(1);
    }
    // "As tra", "A stra": the name cut in two.
    let two = format!("{w}{}", ws.get(i + 1)?.norm);
    (two == "astra" || (s != Sensitivity::Low && distance(&two, "astra") <= 1 && two.len() >= 5)).then_some(2)
}

fn greeting(w: &str, s: Sensitivity) -> bool {
    if s == Sensitivity::Low {
        return ["oye", "hey", "ei"].contains(&w);
    }
    GREETINGS.contains(&w) || (s == Sensitivity::High && LOOSE_GREETINGS.contains(&w))
}

/// The wake phrase found in a transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wake {
    /// What was said after it ("pon música"), as said; empty when nothing.
    pub rest: String,
}

/// Whether `text` holds the wake phrase. With a low or normal sensitivity a
/// greeting must come right before the name ("oye astra"); with a high one
/// the name alone at the very start ("Astra, pon música") counts too.
pub fn find_wake(text: &str, s: Sensitivity) -> Option<Wake> {
    let ws = words(text);
    for i in 0..ws.len() {
        let Some(len) = name_at(&ws, i, s) else { continue };
        let greeted = i > 0 && greeting(&ws[i - 1].norm, s);
        // "Oye, oye Astra", "Hey there Astra" do not matter: the word before counts.
        if greeted || (s == Sensitivity::High && i == 0) {
            return Some(Wake {
                rest: tail(text, &ws, i + len),
            });
        }
    }
    None
}

// --- Commands -----------------------------------------------------------------

/// What to do with the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaVerb {
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "how", content = "value")]
pub enum VolumeChange {
    Up,
    Down,
    Mute,
    Unmute,
    /// 0–100.
    Set(u8),
}

/// A command for the home (lights, plugs): what the Home Assistant feature
/// consumes. `target` is what was named, as said ("la luz del salón"),
/// `device` and `room` its two halves when the phrase has both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeCommand {
    pub on: bool,
    pub target: String,
    pub device: String,
    pub room: Option<String>,
}

/// What a spoken command asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Intent {
    Media {
        verb: MediaVerb,
    },
    Timer {
        seconds: u64,
    },
    TimerStop,
    /// A reminder: the phrase with its time inside ("llamar a Ana a las 5").
    Remind {
        phrase: String,
    },
    /// `normal`, `work`, `game`, `night` (personality::Mode ids).
    Mode {
        mode: String,
    },
    OpenApp {
        name: String,
    },
    DoNotDisturb {
        on: bool,
    },
    Volume {
        change: VolumeChange,
    },
    Home(HomeCommand),
    /// Write `message` to `to` (the latest notification from them).
    Reply {
        to: String,
        message: String,
    },
    /// Look at the screen and ask the AI `question`.
    Screen {
        question: String,
    },
    /// Anything else: a question for the AI.
    Ask {
        question: String,
    },
    /// Nothing was said after the wake phrase.
    Nothing,
}

fn is(w: &[Word], i: usize, options: &[&str]) -> bool {
    w.get(i).is_some_and(|x| options.contains(&x.norm.as_str()))
}

fn has(w: &[Word], options: &[&str]) -> bool {
    w.iter().any(|x| options.contains(&x.norm.as_str()))
}

/// Whether the words `seq` come in order, one after the other, anywhere.
fn phrase(w: &[Word], seq: &[&str]) -> Option<usize> {
    (0..w.len().saturating_sub(seq.len() - 1)).find(|&i| seq.iter().enumerate().all(|(k, s)| w[i + k].norm == *s))
}

/// Articles and small words skipped before a name.
const ARTICLES: &[&str] = &[
    "el", "la", "los", "las", "lo", "the", "els", "les", "l", "un", "una", "a", "en", "al", "mi", "my",
];

fn skip(w: &[Word], mut i: usize, small: &[&str]) -> usize {
    while is(w, i, small) {
        i += 1;
    }
    i
}

fn number(word: &str) -> Option<u64> {
    if let Ok(n) = word.parse::<u64>() {
        return Some(n);
    }
    Some(match word {
        "un" | "uno" | "una" | "one" | "a" | "an" => 1,
        "dos" | "two" | "dues" => 2,
        "tres" | "three" => 3,
        "cuatro" | "four" | "quatre" => 4,
        "cinco" | "five" | "cinc" => 5,
        "seis" | "six" | "sis" => 6,
        "siete" | "seven" | "set" => 7,
        "ocho" | "eight" | "vuit" => 8,
        "nueve" | "nine" | "nou" => 9,
        "diez" | "ten" | "deu" => 10,
        "once" | "eleven" | "onze" => 11,
        "doce" | "twelve" | "dotze" => 12,
        "quince" | "fifteen" | "quinze" => 15,
        "veinte" | "twenty" | "vint" => 20,
        "veinticinco" | "vinticinc" => 25,
        "treinta" | "thirty" | "trenta" => 30,
        "cuarenta" | "forty" | "quaranta" => 40,
        "cuarenta y cinco" => 45,
        "cincuenta" | "fifty" | "cinquanta" => 50,
        "sesenta" | "sixty" | "seixanta" => 60,
        "noventa" | "ninety" | "noranta" => 90,
        "cien" | "hundred" | "cent" => 100,
        _ => return None,
    })
}

fn unit(word: &str) -> Option<u64> {
    Some(match word {
        "s" | "seg" | "segundo" | "segundos" | "second" | "seconds" | "sec" | "secs" | "segon" | "segons" => 1,
        "m" | "min" | "mins" | "minuto" | "minutos" | "minute" | "minutes" | "minut" | "minuts" => 60,
        "h" | "hora" | "horas" | "hour" | "hours" | "hores" => 3600,
        _ => return None,
    })
}

/// A length of time said in words: "10 minutos", "una hora y media", "half an
/// hour", "mitja hora", "1 hora 30 minutos", "90 segundos".
pub fn duration(text: &str) -> Option<u64> {
    let w = words(text);
    let mut total = 0u64;
    let mut found = false;
    let mut i = 0;
    while i < w.len() {
        let n = &w[i].norm;
        // "media hora", "half an hour", "mitja hora".
        if ["media", "half", "mitja"].contains(&n.as_str()) {
            let j = skip(&w, i + 1, &["an", "a"]);
            if let Some(u) = w.get(j).and_then(|x| unit(&x.norm)) {
                total += u / 2;
                found = true;
                i = j + 1;
                continue;
            }
        }
        // "veinte y cinco" / "twenty five": numbers said in two words.
        let mut value = number(n);
        let mut next = i + 1;
        if let Some(v) = value {
            let j = skip(&w, i + 1, &["y", "and", "i"]);
            if let Some(more) = w.get(j).and_then(|x| number(&x.norm)) {
                if v >= 20 && v % 10 == 0 && more < 10 {
                    value = Some(v + more);
                    next = j + 1;
                }
            }
        }
        if let Some(v) = value {
            if let Some(u) = w.get(next).and_then(|x| unit(&x.norm)) {
                total += v * u;
                found = true;
                i = next + 1;
                // "una hora y media", "an hour and a half", "una hora i mitja".
                let j = skip(&w, i, &["y", "and", "i", "a"]);
                if is(&w, j, &["media", "medio", "half", "mitja", "mig"]) {
                    total += u / 2;
                    i = j + 1;
                }
                continue;
            }
        }
        i += 1;
    }
    (found && total > 0).then_some(total.min(24 * 3600))
}

/// A volume level: "al 50", "to 30 percent", "50%".
fn level(w: &[Word]) -> Option<u8> {
    w.iter().find_map(|x| x.norm.parse::<u16>().ok()).map(|n| n.min(100) as u8)
}

const OFF: &[&str] = &[
    "apaga",
    "apagar",
    "quita",
    "quitar",
    "desactiva",
    "desactivar",
    "off",
    "disable",
    "stop",
    "treu",
    "treure",
    "atura",
    "para",
    "sal",
    "salir",
    "deja",
    "dejar",
];

/// Reads a command (what was said after the wake phrase, or a dictation).
pub fn parse(text: &str) -> Intent {
    // The wake phrase said again at the start goes ("Oye Astra, pon música").
    let owned;
    let text = match find_wake(text, Sensitivity::Normal) {
        Some(w)
            if words(text)
                .first()
                .is_some_and(|f| greeting(&f.norm, Sensitivity::High) || f.norm == "astra") =>
        {
            owned = w.rest;
            owned.as_str()
        }
        _ => text,
    };
    let text = text.trim();
    let mut w = words(text);
    // "Por favor", "please", "si us plau" say nothing.
    while w.len() >= 2
        && ((w[w.len() - 2].norm == "por" && w[w.len() - 1].norm == "favor")
            || (w[w.len() - 2].norm == "us" && w[w.len() - 1].norm == "plau"))
    {
        w.truncate(w.len() - 2);
        if w.last().is_some_and(|x| x.norm == "si") {
            w.pop();
        }
    }
    while w
        .last()
        .is_some_and(|x| ["please", "porfa", "porfavor"].contains(&x.norm.as_str()))
    {
        w.pop();
    }
    let text = match w.last() {
        Some(l) => &text[..l.end],
        None => return Intent::Nothing,
    };
    let first = w[0].norm.as_str();

    // The screen: "¿qué es esto?", "ayúdame con esto", "what's on my screen".
    let screen = phrase(&w, &["que", "es", "esto"]).is_some()
        || phrase(&w, &["que", "es", "eso"]).is_some()
        || (has(&w, &["pantalla", "screen"]) && has(&w, &["que", "what", "whats", "mira", "look", "ves", "see", "hay", "veus"]))
        || phrase(&w, &["ayudame", "con", "esto"]).is_some()
        || phrase(&w, &["what", "is", "this"]).is_some()
        || phrase(&w, &["whats", "this"]).is_some()
        || phrase(&w, &["help", "me", "with", "this"]).is_some()
        || phrase(&w, &["que", "es", "aixo"]).is_some()
        || phrase(&w, &["ajudam", "amb", "aixo"]).is_some()
        || phrase(&w, &["ajuda", "m", "amb", "aixo"]).is_some();
    if screen {
        return Intent::Screen { question: clean(text) };
    }

    // A reply: "responde a Marta que ya voy", "dile a Marta que…", "reply to Marta that…".
    if [
        "responde",
        "contesta",
        "responder",
        "contestar",
        "dile",
        "escribe",
        "escribele",
        "reply",
        "answer",
        "tell",
        "text",
        "respon",
        "digues",
        "escriu",
    ]
    .contains(&first)
    {
        let i = skip(&w, 1, &["a", "to", "al", "le"]);
        if let Some(k) = (i + 1..w.len()).find(|&k| ["que", "that", "diciendo", "saying"].contains(&w[k].norm.as_str())) {
            let to = span(text, &w, i, k);
            let message = tail(text, &w, k + 1);
            if !to.is_empty() && !message.is_empty() {
                return Intent::Reply { to, message };
            }
        }
    }

    // A reminder: the reminders' own reader finds the time.
    if [
        "recuerdame",
        "recordarme",
        "acuerdame",
        "avisame",
        "recordam",
        "recorda",
        "remind",
    ]
    .contains(&first)
    {
        return Intent::Remind { phrase: clean(text) };
    }

    // The timer.
    let timer_word = has(
        &w,
        &["temporizador", "timer", "temporitzador", "cuenta", "countdown", "alarma"],
    );
    if timer_word && (OFF.contains(&first) || ["cancela", "cancel", "cancelar", "cancella"].contains(&first)) {
        return Intent::TimerStop;
    }
    if timer_word || ["cuenta", "count"].contains(&first) {
        if let Some(seconds) = duration(text) {
            return Intent::Timer { seconds };
        }
    }

    // Modes: "modo juego", "game mode", "mode joc", "quita el modo".
    if has(&w, &["modo", "mode"]) {
        let mode = w.iter().find_map(|x| {
            Some(match x.norm.as_str() {
                "juego" | "game" | "gaming" | "joc" | "jugar" => "game",
                "trabajo" | "work" | "treball" | "feina" | "trabajar" | "focus" | "concentracion" => "work",
                "noche" | "night" | "nit" | "nocturno" => "night",
                "normal" => "normal",
                _ => return None,
            })
        });
        let mode = mode.or_else(|| OFF.contains(&first).then_some("normal"));
        if let Some(m) = mode {
            let m = if OFF.contains(&first) { "normal" } else { m };
            return Intent::Mode { mode: m.into() };
        }
    }

    // Do not disturb.
    if phrase(&w, &["no", "molestar"]).is_some()
        || phrase(&w, &["no", "molestes"]).is_some()
        || phrase(&w, &["no", "molestis"]).is_some()
        || phrase(&w, &["do", "not", "disturb"]).is_some()
        || phrase(&w, &["dont", "disturb"]).is_some()
    {
        let off = OFF.contains(&first) || phrase(&w, &["turn", "off"]).is_some() || phrase(&w, &["switch", "off"]).is_some();
        return Intent::DoNotDisturb { on: !off };
    }

    // The volume.
    let volume = has(&w, &["volumen", "volume", "volum"]);
    let up = [
        "sube", "subir", "subele", "aumenta", "raise", "louder", "puja", "apuja", "augmenta",
    ]
    .contains(&first)
        || phrase(&w, &["turn", "it", "up"]).is_some()
        || phrase(&w, &["volume", "up"]).is_some()
        || phrase(&w, &["mas", "alto"]).is_some()
        || phrase(&w, &["mes", "alt"]).is_some();
    let down = [
        "baja", "bajar", "bajale", "reduce", "lower", "quieter", "baixa", "abaixa", "redueix",
    ]
    .contains(&first)
        || phrase(&w, &["turn", "it", "down"]).is_some()
        || phrase(&w, &["volume", "down"]).is_some()
        || phrase(&w, &["mas", "bajo"]).is_some()
        || phrase(&w, &["mes", "baix"]).is_some();
    if volume || up || down || ["silencia", "mute", "unmute", "dessilencia"].contains(&first) {
        let change = if first == "unmute" || first == "dessilencia" || (first == "quita" && has(&w, &["silencio"])) {
            Some(VolumeChange::Unmute)
        } else if ["silencia", "mute"].contains(&first) {
            Some(VolumeChange::Mute)
        } else if let Some(n) = volume.then(|| level(&w)).flatten() {
            Some(VolumeChange::Set(n))
        } else if up {
            Some(VolumeChange::Up)
        } else if down {
            Some(VolumeChange::Down)
        } else {
            None
        };
        if let Some(change) = change {
            return Intent::Volume { change };
        }
    }

    // The music.
    let music = has(&w, &["musica", "music", "cancion", "song", "canco", "tema", "track"]);
    if ["pausa", "pause", "pausar", "deten", "detener"].contains(&first) || (music && OFF.contains(&first)) {
        return Intent::Media { verb: MediaVerb::Pause };
    }
    if ["siguiente", "next", "skip", "salta", "seguent", "passa", "pasa"].contains(&first)
        || (music && has(&w, &["siguiente", "next", "seguent", "otra", "another", "altra"]))
    {
        return Intent::Media { verb: MediaVerb::Next };
    }
    if ["anterior", "previous", "atras"].contains(&first) || (music && has(&w, &["anterior", "previous"])) {
        return Intent::Media {
            verb: MediaVerb::Previous,
        };
    }
    if (["pon", "poner", "play", "reproduce", "posa", "reprodueix", "toca"].contains(&first) && (music || w.len() == 1))
        || ["continua", "reanuda", "resume", "sigue", "segueix"].contains(&first)
    {
        return Intent::Media { verb: MediaVerb::Play };
    }

    // The home: "enciende la luz del salón", "turn off the kitchen light".
    // "turn on the lamp", "turn the lamp on".
    let phrasal = ["turn", "switch"].contains(&first);
    let particle = if is(&w, 1, &["on", "off"]) { w.get(1) } else { w.last() }.map(|x| x.norm.as_str());
    let on_verb =
        ["enciende", "encender", "prende", "encen", "engega", "activa"].contains(&first) || (phrasal && particle == Some("on"));
    let off_verb = ["apaga", "apagar", "desactiva"].contains(&first) || (phrasal && particle == Some("off"));
    if on_verb || off_verb {
        let start = if phrasal && is(&w, 1, &["on", "off"]) { 2 } else { 1 };
        let i = skip(&w, start, &["el", "la", "los", "las", "the", "els", "les", "l"]);
        let mut end = w.len();
        // "turn the light on" / "turn the kitchen light off".
        if is(&w, end.saturating_sub(1), &["on", "off"]) {
            end -= 1;
        }
        if i < end {
            let split = (i + 1..end).find(|&k| ["del", "de", "en", "in", "of", "dels", "al"].contains(&w[k].norm.as_str()));
            let device_end = split.unwrap_or(end);
            let room = split.map(|k| {
                let r = skip(&w, k + 1, &["el", "la", "los", "las", "the", "l"]);
                span(text, &w, r, end)
            });
            let device = span(text, &w, i, device_end);
            let target = span(text, &w, i, end);
            return Intent::Home(HomeCommand {
                on: on_verb,
                target,
                device,
                room: room.filter(|r| !r.is_empty()),
            });
        }
    }

    // An app: "abre Discord", "open Spotify", "obre el Discord".
    if [
        "abre", "abrir", "ejecuta", "lanza", "inicia", "open", "launch", "start", "obre", "obrir", "executa",
    ]
    .contains(&first)
    {
        let i = skip(&w, 1, ARTICLES);
        let name = tail(text, &w, i);
        if !name.is_empty() {
            return Intent::OpenApp { name };
        }
    }

    Intent::Ask { question: clean(text) }
}

/// Whether a notification's title names `who` ("Marta" in "Marta García",
/// "la Marta" in "Marta"): every word said, articles aside, is a word of the
/// title, accents and case aside.
pub fn names_person(title: &str, who: &str) -> bool {
    let said: Vec<String> = words(who)
        .into_iter()
        .map(|w| w.norm)
        .filter(|w| !["el", "la", "l", "en", "na", "the", "a"].contains(&w.as_str()))
        .collect();
    let title: Vec<String> = words(title).into_iter().map(|w| w.norm).collect();
    !said.is_empty() && said.iter().all(|w| title.contains(w))
}

/// An answer as it is read aloud: Markdown's marks, code blocks and links
/// addresses left out ("**Sí**, mira [esto](https://…)" → "Sí, mira esto").
pub fn plain(markdown: &str) -> String {
    let mut out = String::new();
    let mut code = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            continue;
        }
        let line = line.trim_start_matches(['#', '>', ' ']);
        let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line);
        // [text](address) → text.
        let mut rest = line;
        let mut kept = String::new();
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find("](").map(|c| open + c) else {
                break;
            };
            let Some(end) = rest[close..].find(')').map(|e| close + e) else {
                break;
            };
            kept.push_str(&rest[..open]);
            kept.push_str(&rest[open + 1..close]);
            rest = &rest[end + 1..];
        }
        kept.push_str(rest);
        let kept: String = kept.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '~' | '|')).collect();
        let kept = kept.trim();
        if !kept.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(kept);
        }
    }
    out
}

// --- The screen ---------------------------------------------------------------

/// Which question suits what is in front: an error, code, or anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenContext {
    Error,
    Code,
    General,
}

const ERROR_WORDS: &[&str] = &[
    "error",
    "errores",
    "errors",
    "exception",
    "excepcion",
    "fallo",
    "failed",
    "failure",
    "fatal",
    "crash",
    "crashed",
    "problema",
    "problem",
    "warning",
    "advertencia",
    "panic",
    "traceback",
    "unhandled",
];
const EDITORS: &[&str] = &[
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "zed",
    "devenv",
    "idea64",
    "idea",
    "pycharm64",
    "pycharm",
    "webstorm64",
    "clion64",
    "rider64",
    "goland64",
    "rustrover64",
    "phpstorm64",
    "studio64",
    "sublime_text",
    "notepad++",
    "eclipse",
    "fleet",
    "kate",
    "gedit",
    "nvim-qt",
    "neovide",
    "vim",
    "emacs",
];
const CODE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "py", "java", "kt", "cs", "cpp", "cc", "c", "h", "hpp", "go", "swift", "php", "rb", "lua",
    "dart", "scala", "sql", "sh", "ps1", "vue", "svelte",
];

/// What the window in front shows: from its program (`exe`, the file name
/// with or without ".exe"), its title and its class (a standard dialog is
/// "#32770" on Windows).
pub fn screen_context(exe: &str, title: &str, class: &str) -> ScreenContext {
    let exe = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    let exe = exe.strip_suffix(".exe").unwrap_or(&exe);
    let tw = words(title);
    let errorish = tw.iter().any(|w| ERROR_WORDS.contains(&w.norm.as_str()))
        || phrase(&tw, &["no", "responde"]).is_some()
        || phrase(&tw, &["not", "responding"]).is_some()
        || phrase(&tw, &["no", "respon"]).is_some();
    if exe == "werfault" || errorish {
        return ScreenContext::Error;
    }
    if EDITORS.contains(&exe) || title.contains("Visual Studio") {
        return ScreenContext::Code;
    }
    // A file of code named in the title ("main.rs - proyecto").
    let code_file = title.split([' ', '—', '-', '·', '|', '(', ')', '[', ']', '•']).any(|part| {
        part.rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.is_empty() && CODE_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
    });
    if code_file {
        return ScreenContext::Code;
    }
    // A plain dialog box with a warning in it is most often an error.
    if class == "#32770"
        && tw
            .iter()
            .any(|w| ["no", "cannot", "unable", "puede", "pudo", "pot"].contains(&w.norm.as_str()))
    {
        return ScreenContext::Error;
    }
    ScreenContext::General
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wake(text: &str) -> Option<String> {
        find_wake(text, Sensitivity::Normal).map(|w| w.rest)
    }

    #[test]
    fn the_wake_phrase_in_the_ways_whisper_writes_it() {
        for t in [
            "Oye ASTRA",
            "Oye, Astra.",
            "oie astra",
            "Hey Astra!",
            "Ey, Astra",
            "Ei Astra",
            "¿Oye Ástra?",
            "Hey, Astro.",
        ] {
            assert_eq!(wake(t).as_deref(), Some(""), "{t}");
        }
        // The name cut in two.
        assert_eq!(wake("Oye, as tra").as_deref(), Some(""));
        // In one breath with the command: what comes after.
        assert_eq!(wake("Oye Astra, pon música.").as_deref(), Some("pon música"));
        assert_eq!(wake("Hey Astra what's the weather?").as_deref(), Some("what's the weather"));
    }

    #[test]
    fn what_is_not_the_wake_phrase() {
        for t in [
            "",
            "Oye, esta tarde vamos",
            "hasta luego",
            "Astra",
            "estrella",
            "oye",
            "una astra",
            "la astronomía",
            "Oye, hasta mañana",
            "oye extra",
        ] {
            assert_eq!(wake(t), None, "{t}");
        }
    }

    #[test]
    fn sensitivity_changes_what_counts() {
        assert!(find_wake("Oye Astra", Sensitivity::Low).is_some());
        assert!(find_wake("Oye Astro", Sensitivity::Low).is_none(), "low: the name just so");
        assert!(find_wake("Oi Astra", Sensitivity::Low).is_none(), "low: oye, hey, ei only");
        assert!(find_wake("Astra, pon música", Sensitivity::Normal).is_none());
        assert_eq!(
            find_wake("Astra, pon música", Sensitivity::High).map(|w| w.rest).as_deref(),
            Some("pon música")
        );
        assert!(find_wake("Hoy Astra", Sensitivity::Normal).is_none());
        assert!(find_wake("Hoy, Astra", Sensitivity::High).is_some());
        assert!(Sensitivity::Low.decodes_per_minute() < Sensitivity::High.decodes_per_minute());
    }

    #[test]
    fn durations_in_three_languages() {
        assert_eq!(duration("10 minutos"), Some(600));
        assert_eq!(duration("diez minutos"), Some(600));
        assert_eq!(duration("una hora y media"), Some(5400));
        assert_eq!(duration("media hora"), Some(1800));
        assert_eq!(duration("1 hora 30 minutos"), Some(5400));
        assert_eq!(duration("90 segundos"), Some(90));
        assert_eq!(duration("veinte y cinco minutos"), Some(1500));
        assert_eq!(duration("five minutes"), Some(300));
        assert_eq!(duration("half an hour"), Some(1800));
        assert_eq!(duration("an hour and a half"), Some(5400));
        assert_eq!(duration("deu minuts"), Some(600));
        assert_eq!(duration("mitja hora"), Some(1800));
        assert_eq!(duration("un temporizador"), None);
    }

    fn media(verb: MediaVerb) -> Intent {
        Intent::Media { verb }
    }

    #[test]
    fn music() {
        assert_eq!(parse("pon música"), media(MediaVerb::Play));
        assert_eq!(parse("Pausa"), media(MediaVerb::Pause));
        assert_eq!(parse("para la música"), media(MediaVerb::Pause));
        assert_eq!(parse("siguiente canción"), media(MediaVerb::Next));
        assert_eq!(parse("Siguiente."), media(MediaVerb::Next));
        assert_eq!(parse("la canción anterior"), media(MediaVerb::Previous));
        assert_eq!(parse("play some music"), media(MediaVerb::Play));
        assert_eq!(parse("next song please"), media(MediaVerb::Next));
        assert_eq!(parse("pause"), media(MediaVerb::Pause));
        assert_eq!(parse("posa música"), media(MediaVerb::Play));
        assert_eq!(parse("la següent cançó"), media(MediaVerb::Next));
        assert_eq!(parse("atura la música"), media(MediaVerb::Pause));
        assert_eq!(parse("apaga la música"), media(MediaVerb::Pause));
    }

    #[test]
    fn timers_and_reminders() {
        assert_eq!(parse("temporizador 10 minutos"), Intent::Timer { seconds: 600 });
        assert_eq!(
            parse("pon un temporizador de cinco minutos, por favor"),
            Intent::Timer { seconds: 300 }
        );
        assert_eq!(parse("set a timer for 20 minutes"), Intent::Timer { seconds: 1200 });
        assert_eq!(parse("posa un temporitzador de deu minuts"), Intent::Timer { seconds: 600 });
        assert_eq!(parse("cancela el temporizador"), Intent::TimerStop);
        assert_eq!(parse("stop the timer"), Intent::TimerStop);
        assert_eq!(
            parse("Recuérdame llamar a Ana a las 5"),
            Intent::Remind {
                phrase: "Recuérdame llamar a Ana a las 5".into()
            }
        );
        assert!(matches!(parse("remind me to call mum at 6"), Intent::Remind { .. }));
        assert!(matches!(parse("recorda'm trucar a l'Anna a les cinc"), Intent::Remind { .. }));
    }

    #[test]
    fn modes_and_quiet() {
        let mode = |m: &str| Intent::Mode { mode: m.into() };
        assert_eq!(parse("modo juego"), mode("game"));
        assert_eq!(parse("activa el modo trabajo"), mode("work"));
        assert_eq!(parse("Modo noche."), mode("night"));
        assert_eq!(parse("modo normal"), mode("normal"));
        assert_eq!(parse("quita el modo juego"), mode("normal"));
        assert_eq!(parse("game mode"), mode("game"));
        assert_eq!(parse("mode joc"), mode("game"));
        assert_eq!(parse("mode nit"), mode("night"));
        assert_eq!(parse("no molestar"), Intent::DoNotDisturb { on: true });
        assert_eq!(parse("activa no molestar"), Intent::DoNotDisturb { on: true });
        assert_eq!(parse("desactiva no molestar"), Intent::DoNotDisturb { on: false });
        assert_eq!(parse("turn on do not disturb"), Intent::DoNotDisturb { on: true });
        assert_eq!(parse("turn off do not disturb"), Intent::DoNotDisturb { on: false });
        assert_eq!(parse("no molestis"), Intent::DoNotDisturb { on: true });
    }

    #[test]
    fn volume() {
        let v = |change| Intent::Volume { change };
        assert_eq!(parse("sube el volumen"), v(VolumeChange::Up));
        assert_eq!(parse("baja el volumen"), v(VolumeChange::Down));
        assert_eq!(parse("más alto"), v(VolumeChange::Up));
        assert_eq!(parse("volumen al 30"), v(VolumeChange::Set(30)));
        assert_eq!(parse("silencia"), v(VolumeChange::Mute));
        assert_eq!(parse("turn it up"), v(VolumeChange::Up));
        assert_eq!(parse("volume down"), v(VolumeChange::Down));
        assert_eq!(parse("set the volume to 50"), v(VolumeChange::Set(50)));
        assert_eq!(parse("puja el volum"), v(VolumeChange::Up));
        assert_eq!(parse("abaixa el volum"), v(VolumeChange::Down));
    }

    #[test]
    fn apps() {
        assert_eq!(parse("abre Discord"), Intent::OpenApp { name: "Discord".into() });
        assert_eq!(parse("Abre el Spotify."), Intent::OpenApp { name: "Spotify".into() });
        assert_eq!(
            parse("open Visual Studio Code"),
            Intent::OpenApp {
                name: "Visual Studio Code".into()
            }
        );
        assert_eq!(parse("obre l'Spotify"), Intent::OpenApp { name: "Spotify".into() });
    }

    #[test]
    fn the_home() {
        assert_eq!(
            parse("enciende la luz del salón"),
            Intent::Home(HomeCommand {
                on: true,
                target: "luz del salón".into(),
                device: "luz".into(),
                room: Some("salón".into())
            })
        );
        assert_eq!(
            parse("Apaga la luz de la cocina."),
            Intent::Home(HomeCommand {
                on: false,
                target: "luz de la cocina".into(),
                device: "luz".into(),
                room: Some("cocina".into())
            })
        );
        assert_eq!(
            parse("turn off the kitchen light"),
            Intent::Home(HomeCommand {
                on: false,
                target: "kitchen light".into(),
                device: "kitchen light".into(),
                room: None
            })
        );
        assert_eq!(
            parse("turn the lamp on"),
            Intent::Home(HomeCommand {
                on: true,
                target: "lamp".into(),
                device: "lamp".into(),
                room: None
            })
        );
        assert!(matches!(
            parse("encén el llum del menjador"),
            Intent::Home(HomeCommand { on: true, .. })
        ));
    }

    #[test]
    fn replies() {
        assert_eq!(
            parse("Responde a Marta que ya voy."),
            Intent::Reply {
                to: "Marta".into(),
                message: "ya voy".into()
            }
        );
        assert_eq!(
            parse("dile a Ana García que llego en 5 minutos"),
            Intent::Reply {
                to: "Ana García".into(),
                message: "llego en 5 minutos".into()
            }
        );
        assert_eq!(
            parse("reply to Tom that I'm on my way"),
            Intent::Reply {
                to: "Tom".into(),
                message: "I'm on my way".into()
            }
        );
        assert_eq!(
            parse("digues a la Marta que ja vinc"),
            Intent::Reply {
                to: "la Marta".into(),
                message: "ja vinc".into()
            }
        );
    }

    #[test]
    fn answers_are_read_without_their_marks() {
        assert_eq!(plain("**Sí**, mira [esto](https://example.com)."), "Sí, mira esto.");
        assert_eq!(plain("# Título\n- uno\n- dos"), "Título uno dos");
        assert_eq!(plain("Así:\n```rust\nfn main() {}\n```\nListo."), "Así: Listo.");
        assert_eq!(plain("`código` y _cursiva_"), "código y cursiva");
    }

    #[test]
    fn who_a_notification_is_from() {
        assert!(names_person("Marta García", "Marta"));
        assert!(names_person("Marta", "la Marta"));
        assert!(names_person("JOSÉ LUIS", "jose luis"));
        assert!(names_person("Familia: Marta", "Marta"));
        assert!(!names_person("Martina", "Marta"));
        assert!(!names_person("Marta", "Ana"));
        assert!(!names_person("Marta", "la"));
    }

    #[test]
    fn the_screen_and_everything_else() {
        assert!(matches!(parse("¿Qué es esto?"), Intent::Screen { .. }));
        assert!(matches!(parse("ayúdame con esto"), Intent::Screen { .. }));
        assert!(matches!(parse("what's on my screen"), Intent::Screen { .. }));
        assert!(matches!(parse("què és això?"), Intent::Screen { .. }));
        assert_eq!(
            parse("¿Cuál es la capital de Australia?"),
            Intent::Ask {
                question: "Cuál es la capital de Australia".into()
            }
        );
        assert_eq!(parse(""), Intent::Nothing);
        assert_eq!(parse("  por favor "), Intent::Nothing);
        // The wake phrase said again in front.
        assert_eq!(parse("Oye Astra, pausa"), media(MediaVerb::Pause));
    }

    #[test]
    fn the_question_for_what_is_on_screen() {
        assert_eq!(
            screen_context("C:\\Windows\\System32\\WerFault.exe", "Explorer", ""),
            ScreenContext::Error
        );
        assert_eq!(
            screen_context("app.exe", "Error de la aplicación", "#32770"),
            ScreenContext::Error
        );
        assert_eq!(
            screen_context("word.exe", "Documento1 - Word (No responde)", ""),
            ScreenContext::Error
        );
        assert_eq!(screen_context("setup.exe", "Instalación", "#32770"), ScreenContext::General);
        assert_eq!(
            screen_context("setup.exe", "No se puede abrir el archivo", "#32770"),
            ScreenContext::Error
        );
        assert_eq!(
            screen_context("Code.exe", "main.rs - astra - Visual Studio Code", ""),
            ScreenContext::Code
        );
        assert_eq!(
            screen_context("notepad.exe", "lib.py - Bloc de notas", ""),
            ScreenContext::Code
        );
        assert_eq!(
            screen_context("firefox", "YouTube — Mozilla Firefox", ""),
            ScreenContext::General
        );
        assert_eq!(screen_context("", "", ""), ScreenContext::General);
    }
}
