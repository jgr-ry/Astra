//! «Oye ASTRA» (ADR 0022's voice, spoken to ASTRA): what the words Whisper
//! heard mean, without the microphone or the model. Pure, so every rule is
//! tested:
//!
//! - [`Sensitivity`]: how well a sound must fit the wake phrase ("Oye
//!   ASTRA", "Hey ASTRA", "Ei ASTRA") to be taken for it.
//! - [`find_wake`]: the wake phrase in a transcript, in the ways Whisper
//!   writes it, and what was said after it; [`after_wake`]: the command of a
//!   recording already known to start with it.
//! - [`parse`]: what a command asks for, in Spanish, English or Catalan —
//!   music, a timer, a reminder, a mode, an app, a search, a page of Windows
//!   Settings or of ASTRA, Do not disturb, the volume, locking the PC, a
//!   capture or a recording of the screen, the time and the date, the home
//!   (lights), the screen, or else a question for the AI. Everything but the
//!   screen and the question is done on the PC without any AI; the words for
//!   each are in the tables under «Phrases», one place to add a new way of
//!   saying something.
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

    /// The least `astra_voice::Transcriber::wake_score` taken for the wake
    /// phrase. Measured with both models on three Spanish voices at three
    /// speeds (45 times the phrase, 144 other sentences, many close to it):
    /// the phrase scores −2.7 to −10.7, the rest −10.1 at most.
    pub fn wake_score(self) -> f32 {
        match self {
            Sensitivity::Low => -7.0,
            Sensitivity::Normal => -9.5,
            Sensitivity::High => -10.7,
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

/// The command in a transcript of a recording known to start with the wake
/// phrase, however Whisper wrote it ("O ya extra, abre Spotify" → "abre
/// Spotify"). Without anything like the name near the start, all of it.
pub fn after_wake(text: &str) -> String {
    let ws = words(text);
    let name = (0..ws.len().min(4)).find_map(|i| {
        name_at(&ws, i, Sensitivity::High).map(|n| i + n).or_else(|| {
            let w = ws[i].norm.as_str();
            (["extra", "estra", "yestra", "oiestra", "ollaestra", "ellaestra"].contains(&w)).then_some(i + 1)
        })
    });
    match name {
        Some(i) => tail(text, &ws, i),
        None => text.trim().to_string(),
    }
}

/// A command written more than once in a row ("Sube el volumen. Sube el
/// volumen."), as Whisper sometimes does with a short one: said once.
fn once(ws: &mut Vec<Word>) {
    let n = ws.len();
    let size = (2..=n / 2).find(|&size| n.is_multiple_of(size) && (size..n).all(|i| ws[i].norm == ws[i - size].norm));
    if let Some(size) = size {
        ws.truncate(size);
    }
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
    /// "Búscame …", "find …": the palette with these words (apps, files,
    /// Settings pages); empty when nothing was named.
    Find {
        query: String,
    },
    /// A page of Windows Settings: its id in `palette::WINDOWS_SETTINGS`.
    WindowsSettings {
        page: String,
    },
    /// ASTRA's own Settings window.
    AstraSettings,
    /// One of ASTRA's own pages in the island: `media`, `notifications`,
    /// `chat`, `timer`, `note`, `files`.
    Show {
        view: String,
    },
    /// Lock the PC (Win+L).
    Lock,
    /// A capture of the screen (ASTRA's own snip).
    Screenshot,
    /// Start (`on`) or stop recording the screen.
    Record {
        on: bool,
    },
    /// "¿Qué hora es?"
    Time,
    /// "¿Qué día es hoy?"
    Date,
    DoNotDisturb {
        on: bool,
    },
    Volume {
        change: VolumeChange,
    },
    Home(HomeCommand),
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

// --- Phrases ------------------------------------------------------------------
//
// The offline commands' words, as matched: lower case, without accents, split
// at spaces and apostrophes ("obre'm" is "obre m"). Each list holds Spanish,
// then English, then Catalan. A new way of saying something goes here.

/// Said before a command and meaning nothing for it: "¿puedes abrir…?",
/// "can you open…", "pots obrir…".
#[rustfmt::skip]
const POLITE: &[&str] = &[
    "puedes", "podrias", "puede", "podria", "quiero", "quisiera", "me", "porfa", //
    "can", "could", "would", "will", "you", "please", "i", "want", "to", "d", "like", //
    "pots", "podries", "vull", "voldria", "em",
];

/// "Open …" (an app, a page, a view).
#[rustfmt::skip]
const OPEN: &[&str] = &[
    "abre", "abreme", "abrir", "abrime", "abres", "ejecuta", "lanza", "inicia", "arranca", //
    "open", "launch", "start", "run", //
    "obre", "obrir", "obrim", "executa",
];

/// "Show me …" (a view of ASTRA's).
#[rustfmt::skip]
const SHOW: &[&str] = &[
    "ensename", "muestrame", "ensena", "muestra", "ver", "mira", //
    "show", "see", //
    "ensenya", "ensenyam", "mostra", "mostram", "veure",
];

/// "Find …".
#[rustfmt::skip]
const FIND: &[&str] = &[
    "busca", "buscame", "buscar", "encuentra", "encuentrame", "localiza", //
    "find", "search", "look", "locate", //
    "cerca", "cercam", "troba", "trobam", "buscam",
];

/// Words between the verb and what is named: "abre **la app de** Spotify",
/// "busca **el archivo** factura", "find **me the file** …".
#[rustfmt::skip]
const FILLER: &[&str] = &[
    "me", "m", "te", "for", "up", "de", "del", "d", "en", "mis", "my", "in", "on", "els", "meus", "meves", //
    "app", "apps", "aplicacion", "aplicaciones", "programa", "archivo", "archivos", "fichero", "ficheros", //
    "application", "program", "file", "files", "aplicacio", "arxiu", "arxius", "fitxer", "fitxers",
];

/// What a name may end with and is not part of it: "the Discord **app**",
/// "the budget **file**".
#[rustfmt::skip]
const KINDS: &[&str] = &[
    "app", "aplicacion", "programa", "archivo", "fichero", //
    "application", "program", "file", //
    "aplicacio", "arxiu", "fitxer",
];

/// Small words after a verb: "enséñame **mis** notificaciones", "show **me the**…".
#[rustfmt::skip]
const SMALL: &[&str] = &[
    "me", "m", "te", "el", "la", "los", "las", "lo", "mi", "mis", "tus", "the", "my", "your", "els", "les", "l",
    "meus", "meves",
];

/// A search on the web is a question for the AI, not for the palette.
const WEB: &[&str] = &["internet", "google", "web", "bing", "online", "linea", "xarxa"];

/// Windows Settings ("los ajustes de Bluetooth", "bluetooth settings").
#[rustfmt::skip]
const SETTINGS: &[&str] = &[
    "ajustes", "ajuste", "configuracion", "opciones", "preferencias", //
    "settings", "setting", "options", "preferences", //
    "configuracio", "opcions", "preferencies", "ajustos",
];

/// Small words between "ajustes" and what they are of.
#[rustfmt::skip]
const OF: &[&str] = &[
    "de", "del", "dels", "d", "of", "for", "the", "el", "la", "los", "las", "l", "les", "els", "mi", "my", "a",
    "al",
];

/// What each Windows Settings page (`palette::WINDOWS_SETTINGS`' ids) is
/// called when spoken of, in order: the first that fits wins, so the more
/// precise come first ("luz nocturna" before "pantalla").
#[rustfmt::skip]
const SETTINGS_SUBJECTS: &[(&str, &[&str])] = &[
    ("nightLight", &["luz nocturna", "night light", "llum nocturna"]),
    ("airplane", &["modo avion", "avion", "airplane mode", "airplane", "flight mode", "mode avio", "avio"]),
    ("background", &["fondo de pantalla", "fondo", "wallpaper", "background", "fons de pantalla", "fons"]),
    ("taskbar", &["barra de tareas", "taskbar", "barra de tasques"]),
    ("focus", &["no molestar", "concentracion", "do not disturb", "focus", "no molestis", "concentracio"]),
    ("defaultApps", &["predeterminadas", "default apps", "default browser", "predeterminades"]),
    ("signIn", &["inicio de sesion", "contrasena", "pin", "huella", "sign in", "password", "inici de sessio", "contrasenya"]),
    ("startupApps", &["inicio", "arranque", "startup", "inici", "arrencada"]),
    ("bluetooth", &["bluetooth", "dispositivos", "devices", "dispositius"]),
    ("wifi", &["wifi", "wi fi", "wireless", "red inalambrica", "xarxa sense fil"]),
    ("vpn", &["vpn"]),
    ("proxy", &["proxy"]),
    ("microphone", &["microfono", "micro", "microphone", "mic", "microfon"]),
    ("camera", &["camara", "webcam", "camera"]),
    ("display", &["pantalla", "brillo", "resolucion", "monitor", "display", "screen", "brightness", "resolution", "brillantor", "resolucio"]),
    ("sound", &["sonido", "audio", "volumen", "altavoces", "sound", "volume", "speakers", "so", "volum", "altaveus"]),
    ("notifications", &["notificaciones", "notifications", "notificacions"]),
    ("power", &["energia", "bateria", "suspension", "power", "battery", "sleep", "suspensio"]),
    ("storage", &["almacenamiento", "disco", "storage", "disk", "emmagatzematge", "disc"]),
    ("multitasking", &["multitarea", "multitasking", "multitasca"]),
    ("clipboard", &["portapapeles", "clipboard", "porta retalls", "portaretalls"]),
    ("update", &["windows update", "actualizaciones", "actualizacion", "updates", "update", "actualitzacions"]),
    ("apps", &["aplicaciones", "apps", "programas", "applications", "aplicacions", "programes"]),
    ("mouse", &["raton", "puntero", "touchpad", "mouse", "ratoli"]),
    ("typing", &["teclado", "escritura", "keyboard", "typing", "teclat"]),
    ("printers", &["impresoras", "impresora", "escaner", "printers", "printer", "scanner", "impressores", "impressora"]),
    ("privacy", &["privacidad", "permisos", "privacy", "permissions", "privadesa"]),
    ("colors", &["colores", "modo oscuro", "tema", "colors", "colours", "dark mode", "theme", "mode fosc"]),
    ("personalization", &["personalizacion", "personalization", "personalisation", "personalitzacio"]),
    ("dateTime", &["fecha", "hora", "date", "time", "data"]),
    ("language", &["idioma", "region", "language", "regio"]),
    ("accessibility", &["accesibilidad", "accessibility", "accessibilitat"]),
    ("accounts", &["cuenta", "cuentas", "account", "accounts", "compte", "comptes"]),
    ("gaming", &["juegos", "modo juego", "gaming", "game mode", "game bar", "jocs"]),
    ("security", &["seguridad", "antivirus", "defender", "firewall", "cortafuegos", "security", "seguretat", "tallafoc"]),
    ("network", &["red", "internet", "ethernet", "network", "xarxa"]),
    ("about", &["acerca", "informacion del sistema", "sistema", "about", "system", "quant a"]),
];

/// Settings pages opened with "abre …" alone ("abre el wifi"): names no app has.
#[rustfmt::skip]
const SETTINGS_ALONE: &[&str] = &[
    "wifi", "wi fi", "bluetooth", "vpn", "modo avion", "airplane mode", "mode avio", "luz nocturna",
    "night light", "llum nocturna", "windows update",
];

/// ASTRA's own pages in the island, by what they are called: "abre **la
/// música**", "enséñame **las notificaciones**".
#[rustfmt::skip]
const VIEWS: &[(&str, &[&str])] = &[
    ("media", &["musica", "music", "reproductor"]),
    ("notifications", &["notificaciones", "avisos", "notifications", "notificacions"]),
    ("chat", &["chat", "xat"]),
    ("timer", &["temporizador", "timer", "temporitzador"]),
    ("note", &["nota", "notas", "note", "notes"]),
    ("files", &["archivos", "files", "arxius", "fitxers"]),
];

/// Lock the PC: "bloquea el PC", "lock the computer", "bloqueja l'ordinador".
const LOCK: &[&str] = &["bloquea", "bloquear", "bloqueame", "lock", "bloqueja", "bloquejar"];
/// What may follow "bloquea".
#[rustfmt::skip]
const LOCK_WHAT: &[&str] = &[
    "pc", "ordenador", "equipo", "pantalla", "sesion", "portatil", "windows", //
    "computer", "screen", "laptop", "session", //
    "ordinador", "sessio",
];

/// A capture of the screen.
const CAPTURE: &[&str] = &["captura", "pantallazo", "screenshot", "capture", "screengrab"];
/// A recording of the screen.
#[rustfmt::skip]
const RECORDING: &[&str] = &[
    "graba", "grabar", "grabacion", "grabando", "grabame", //
    "record", "recording", //
    "grava", "gravar", "gravacio", "gravant",
];
/// Stopping it: "para de grabar", "stop recording", "atura la gravació".
#[rustfmt::skip]
const STOP: &[&str] = &[
    "para", "parar", "deja", "dejar", "deten", "detener", "termina", "acaba", "quita", //
    "stop", "end", "finish", //
    "atura", "aturar", "deixa", "deixar", "acaba",
];
/// Starting it, when the screen is not named: "empieza a grabar".
const BEGIN: &[&str] = &["empieza", "comienza", "inicia", "start", "begin", "comenca", "comencar"];
const SCREEN: &[&str] = &["pantalla", "screen", "escritorio", "desktop", "escriptori"];

/// What may follow "sube" or "baja" when it is the volume that is meant.
#[rustfmt::skip]
const VOLUME_ALONE: &[&str] = &[
    "lo", "la", "le", "el", "un", "poco", "mas", "mucho", "musica", "sonido", "cancion", "audio", //
    "it", "the", "a", "bit", "little", "more", "music", "sound", "song", //
    "una", "mica", "mes", "so", "canco",
];

/// "¿Qué hora es?" and the ways of asking it.
const TIME: &[&[&str]] = &[
    &["que", "hora", "es"],
    &["que", "horas", "son"],
    &["que", "horas"],
    &["que", "horas", "es"],
    &["dime", "la", "hora"],
    &["la", "hora"],
    &["what", "time", "is", "it"],
    &["what", "s", "the", "time"],
    &["whats", "the", "time"],
    &["what", "is", "the", "time"],
    &["tell", "me", "the", "time"],
    &["the", "time"],
    &["quina", "hora", "es"],
    &["digues", "me", "l", "hora"],
    &["l", "hora"],
];
/// "¿Qué día es hoy?"
const DATE: &[&[&str]] = &[
    &["que", "dia", "es"],
    &["que", "fecha", "es"],
    &["a", "que", "dia", "estamos"],
    &["a", "cuanto", "estamos"],
    &["dime", "la", "fecha"],
    &["what", "day", "is", "it"],
    &["what", "s", "the", "date"],
    &["whats", "the", "date"],
    &["what", "is", "the", "date"],
    &["todays", "date"],
    &["today", "s", "date"],
    &["quin", "dia", "es"],
    &["a", "quin", "dia", "som"],
    &["quina", "data", "es"],
];
/// What may come after the time or the date ("¿qué día es hoy?").
const NOW: &[&str] = &["hoy", "ahora", "today", "now", "avui", "ara"];

/// The words `i..j`, joined by single spaces.
fn joined(w: &[Word], i: usize, j: usize) -> String {
    w.get(i.min(w.len())..j.min(w.len()))
        .unwrap_or_default()
        .iter()
        .map(|x| x.norm.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `phrase` (words joined by spaces) is in `said` as whole words.
fn contains_words(said: &str, phrase: &str) -> bool {
    format!(" {said} ").contains(&format!(" {phrase} "))
}

/// The Windows Settings page a subject names ("bluetooth", "la pantalla").
pub fn settings_page(subject: &str) -> Option<&'static str> {
    let said = joined(&words(subject), 0, usize::MAX);
    settings_page_of(&said)
}

fn settings_page_of(said: &str) -> Option<&'static str> {
    if said.is_empty() {
        return None;
    }
    SETTINGS_SUBJECTS
        .iter()
        .find(|(_, names)| names.iter().any(|n| contains_words(said, n)))
        .map(|(id, _)| *id)
}

/// Whether the words from `i` are exactly one of `seqs` (and then only
/// "today"/"now").
fn asks(w: &[Word], i: usize, seqs: &[&[&str]]) -> bool {
    seqs.iter().any(|seq| {
        let end = i + seq.len();
        end <= w.len()
            && seq.iter().enumerate().all(|(k, s)| w[i + k].norm == *s)
            && w[end..].iter().all(|x| NOW.contains(&x.norm.as_str()))
    })
}

/// How many words at the start only ask nicely ("¿puedes…?", "por favor").
fn polite(w: &[Word]) -> usize {
    let mut i = 0;
    loop {
        if is(w, i, &["por"]) && is(w, i + 1, &["favor"]) {
            i += 2;
        } else if is(w, i, POLITE) {
            i += 1;
        } else {
            return i;
        }
    }
}

/// The verb at `i` ("abre", "enséñame"), and where what it names starts.
fn verb_at(w: &[Word], i: usize) -> (bool, usize) {
    let verb = is(w, i, OPEN) || is(w, i, SHOW);
    let start = if verb { i + 1 } else { i };
    (verb, skip(w, start, SMALL))
}

/// What is named from `from` on, without "app" or "file" at its end.
fn named(text: &str, w: &[Word], from: usize) -> String {
    let mut end = w.len();
    while end > from + 1 && is(w, end - 1, KINDS) {
        end -= 1;
    }
    span(text, w, from, end)
}

/// Skips what stands between a verb and the name: "la app de", "el archivo".
fn past_filler(w: &[Word], mut i: usize) -> usize {
    loop {
        let next = skip(w, skip(w, i, FILLER), ARTICLES);
        if next == i {
            return i;
        }
        i = next;
    }
}

/// The PC's own commands, read before the others: the time and the date,
/// recording, a capture, locking, and Settings pages.
fn system(text: &str, w: &[Word], i: usize) -> Option<Intent> {
    let first = w.get(i)?.norm.as_str();
    if asks(w, i, TIME) {
        return Some(Intent::Time);
    }
    if asks(w, i, DATE) {
        return Some(Intent::Date);
    }

    // Recording the screen: "graba la pantalla", "para de grabar".
    if has(&w[i..], RECORDING) {
        let stop =
            STOP.contains(&first) || phrase(&w[i..], &["turn", "off"]).is_some() || (first != "start" && has(&w[i..], &["stop"]));
        if stop {
            return Some(Intent::Record { on: false });
        }
        if has(&w[i..], SCREEN) || BEGIN.contains(&first) || w.len() - i == 1 || RECORDING.contains(&first) {
            return Some(Intent::Record { on: true });
        }
    }

    // A capture: "haz una captura", "take a screenshot", "fes una captura".
    if has(&w[i..], CAPTURE) {
        return Some(Intent::Screenshot);
    }

    // Lock: "bloquea el PC".
    if LOCK.contains(&first) {
        let rest = skip(w, i + 1, OF);
        if rest >= w.len() || LOCK_WHAT.contains(&w[rest].norm.as_str()) {
            return Some(Intent::Lock);
        }
    }

    let (verb, after) = verb_at(w, i);

    // Settings: "abre los ajustes de Bluetooth", "ajustes de pantalla",
    // "bluetooth settings", "abre los ajustes de ASTRA".
    if let Some(s) = (i..w.len()).find(|&k| SETTINGS.contains(&w[k].norm.as_str())) {
        // "(abre) los ajustes de …" or "(open the) … settings".
        let (from, to) = if s == after || s == i {
            (skip(w, s + 1, OF), w.len())
        } else if s + 1 == w.len() {
            (after, s)
        } else {
            (s, s)
        };
        let subject = joined(w, from, to);
        let page = settings_page_of(&subject);
        let leads = s == after || s == i;
        if subject.split(' ').any(|x| x == "astra") && (leads || verb || to - from == 1) {
            return Some(Intent::AstraSettings);
        }
        if leads && from >= w.len() {
            return Some(Intent::OpenApp { name: "Settings".into() });
        }
        if let Some(page) = page.filter(|_| from < to) {
            return Some(Intent::WindowsSettings { page: page.into() });
        }
        if from < to && (leads || verb) {
            return Some(Intent::Find {
                query: span(text, w, from, to),
            });
        }
    }

    None
}

/// "Open …", "show me …", "find …": ASTRA's pages, Settings pages, the
/// palette, or an app. Read last: "start a timer" is a timer.
fn open(text: &str, w: &[Word], i: usize) -> Option<Intent> {
    let first = w.get(i)?.norm.as_str();
    let (verb, after) = verb_at(w, i);
    if verb {
        // What follows, without "de ASTRA" at the end.
        let mut end = w.len();
        if end >= 2 && w[end - 1].norm == "astra" && is(w, end - 2, &["de", "d", "of", "in", "en"]) {
            end -= 2;
        }
        let said = joined(w, after, end);
        // One of ASTRA's own pages: "abre la música", "enséñame las notificaciones".
        if let Some((view, _)) = VIEWS.iter().find(|(_, names)| names.contains(&said.as_str())) {
            return Some(Intent::Show { view: (*view).into() });
        }
        // A Settings page no app is called: "abre el wifi".
        if OPEN.contains(&first) && SETTINGS_ALONE.contains(&said.as_str()) {
            if let Some(page) = settings_page_of(&said) {
                return Some(Intent::WindowsSettings { page: page.into() });
            }
        }
    }

    // Find: "búscame Spotify", "busca el archivo factura", "find the budget".
    if FIND.contains(&first) && !has(&w[i..], WEB) {
        return Some(Intent::Find {
            query: named(text, w, past_filler(w, i + 1)),
        });
    }

    // An app: "ábreme Spotify", "abre la app de Discord", "open Spotify", "obre l'Spotify".
    if OPEN.contains(&first) {
        let name = named(text, w, past_filler(w, i + 1));
        if !name.is_empty() {
            return Some(Intent::OpenApp { name });
        }
    }
    None
}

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
    once(&mut w);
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
    // "¿Puedes…?", "can you…": what is asked comes after.
    let lead = polite(&w);
    if lead < w.len() {
        w.drain(..lead);
    }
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
    // "Recuérdame", as Whisper often writes it: "Recuerda me …".
    if ["recuerda", "acuerda", "avisa"].contains(&first) && is(&w, 1, &["me"]) && w.len() > 2 {
        return Intent::Remind {
            phrase: format!("Recuérdame {}", tail(text, &w, 2)),
        };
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

    // The PC: the time, recording, a capture, locking, Settings pages.
    if let Some(intent) = system(text, &w, 0) {
        return intent;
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
    // "Sube el brillo", "baja la persiana" are not about the volume: without
    // the word, only what can be nothing else ("súbelo un poco", "baja la música").
    let bare = w[1..].iter().all(|x| VOLUME_ALONE.contains(&x.norm.as_str()));
    // "Suben el volumen", "subes el volumen": as Whisper hears "sube el volumen".
    let up = ((volume || bare)
        && [
            "sube", "suben", "subes", "subir", "subele", "subelo", "aumenta", "raise", "louder", "puja", "apuja", "augmenta",
        ]
        .contains(&first))
        || phrase(&w, &["turn", "it", "up"]).is_some()
        || phrase(&w, &["volume", "up"]).is_some()
        || phrase(&w, &["mas", "alto"]).is_some()
        || phrase(&w, &["mes", "alt"]).is_some();
    let down = ((volume || bare)
        && [
            "baja", "bajan", "bajas", "bajar", "bajale", "bajalo", "reduce", "lower", "quieter", "baixa", "abaixa", "redueix",
        ]
        .contains(&first))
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
    if ["pausa", "pause", "pausar", "deten", "detener"].contains(&first)
        || (music && OFF.contains(&first))
        || (w.len() == 1 && ["para", "parar", "stop", "atura"].contains(&first))
    {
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

    // ASTRA's pages, Settings pages, a search, an app.
    if let Some(intent) = open(text, &w, 0) {
        return intent;
    }

    Intent::Ask { question: clean(text) }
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
    fn the_scores_go_from_strict_to_eager() {
        let [low, normal, high] = [Sensitivity::Low, Sensitivity::Normal, Sensitivity::High].map(Sensitivity::wake_score);
        assert!(low > normal && normal > high);
    }

    #[test]
    fn the_command_after_a_phrase_written_any_way() {
        for (said, command) in [
            ("Oye Astra, pon música.", "pon música"),
            ("O ya extra, abre Spotify.", "abre Spotify"),
            ("Oye a estra, pon música", "pon música"),
            ("Oiestra, sube el volumen", "sube el volumen"),
            ("Ella Astra. ¿Qué hora es?", "Qué hora es"),
            ("Oye Astra.", ""),
            // The phrase was cut away: all of it is the command.
            ("abre Spotify", "abre Spotify"),
        ] {
            assert_eq!(after_wake(said), command, "{said}");
        }
        // Said again further on, "extra" is a word like any other.
        assert_eq!(
            after_wake("pon un temporizador de cinco minutos extra"),
            "pon un temporizador de cinco minutos extra"
        );
    }

    #[test]
    fn a_command_written_twice_is_done_once() {
        assert_eq!(
            parse("Pon un temporizador de 10 minutos. Pon un temporizador de 10 minutos."),
            Intent::Timer { seconds: 600 }
        );
        assert_eq!(
            parse("Abre Spotify. Abre Spotify. Abre Spotify."),
            Intent::OpenApp { name: "Spotify".into() }
        );
        assert_eq!(parse("¿Qué hora es? ¿Qué hora es?"), Intent::Time);
        // Not the same twice: as said.
        assert_eq!(parse("temporizador 1 hora 30 minutos"), Intent::Timer { seconds: 5400 });
    }

    #[test]
    fn up_and_down_are_the_volume_only_when_nothing_else_is_named() {
        let v = |change| Intent::Volume { change };
        assert_eq!(parse("sube la música"), v(VolumeChange::Up));
        assert_eq!(parse("súbelo un poco"), v(VolumeChange::Up));
        assert_eq!(parse("Suben el volumen."), v(VolumeChange::Up));
        assert_eq!(parse("baja"), v(VolumeChange::Down));
        for other in ["sube el brillo", "baja la persiana del salón", "reduce este texto"] {
            assert!(!matches!(parse(other), Intent::Volume { .. }), "{other}");
        }
    }

    #[test]
    fn words_as_whisper_splits_them() {
        assert_eq!(
            parse("Recuerda me llamar a Ana a las 5."),
            Intent::Remind {
                phrase: "Recuérdame llamar a Ana a las 5".into()
            }
        );
        assert_eq!(parse("para"), media(MediaVerb::Pause));
        assert_eq!(parse("Stop."), media(MediaVerb::Pause));
        assert_eq!(parse("open the night light"), page("nightLight"));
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

    fn app(name: &str) -> Intent {
        Intent::OpenApp { name: name.into() }
    }

    fn find(query: &str) -> Intent {
        Intent::Find { query: query.into() }
    }

    fn page(id: &str) -> Intent {
        Intent::WindowsSettings { page: id.into() }
    }

    fn show(view: &str) -> Intent {
        Intent::Show { view: view.into() }
    }

    #[test]
    fn opening_apps_said_every_way() {
        // Spanish.
        assert_eq!(parse("Ábreme Spotify"), app("Spotify"));
        assert_eq!(parse("abre Spotify, por favor"), app("Spotify"));
        assert_eq!(parse("Abre el Discord."), app("Discord"));
        assert_eq!(parse("¿Puedes abrir Spotify?"), app("Spotify"));
        assert_eq!(parse("abre la app de Spotify"), app("Spotify"));
        assert_eq!(parse("Abre la aplicación de WhatsApp"), app("WhatsApp"));
        assert_eq!(parse("me abres el Steam"), app("Steam"));
        // English.
        assert_eq!(parse("open Spotify"), app("Spotify"));
        assert_eq!(parse("Can you open Spotify please?"), app("Spotify"));
        assert_eq!(parse("launch the Discord app"), app("Discord"));
        // Catalan.
        assert_eq!(parse("obre Spotify"), app("Spotify"));
        assert_eq!(parse("Obre'm l'Spotify"), app("Spotify"));
        assert_eq!(parse("pots obrir el Discord?"), app("Discord"));
        // "Los ajustes" alone: the Settings app.
        assert_eq!(parse("abre los ajustes"), app("Settings"));
        assert_eq!(parse("open settings"), app("Settings"));
    }

    #[test]
    fn finding_things() {
        assert_eq!(parse("búscame Spotify"), find("Spotify"));
        assert_eq!(parse("busca la app de Photoshop"), find("Photoshop"));
        assert_eq!(parse("Busca el archivo presupuesto"), find("presupuesto"));
        assert_eq!(parse("busca en mis archivos la factura de enero"), find("factura de enero"));
        assert_eq!(parse("find the budget file"), find("budget"));
        assert_eq!(parse("search for my CV"), find("CV"));
        assert_eq!(parse("cerca l'arxiu pressupost"), find("pressupost"));
        assert_eq!(parse("busca'm el Photoshop"), find("Photoshop"));
        assert_eq!(parse("busca"), find(""));
        // On the web: a question for the AI.
        assert!(matches!(parse("busca en internet el tiempo en Roma"), Intent::Ask { .. }));
        assert!(matches!(parse("search Google for flights"), Intent::Ask { .. }));
    }

    #[test]
    fn windows_settings_pages() {
        assert_eq!(parse("abre los ajustes de Bluetooth"), page("bluetooth"));
        assert_eq!(parse("Abre el wifi"), page("wifi"));
        assert_eq!(parse("ajustes de pantalla"), page("display"));
        assert_eq!(parse("abre la configuración de sonido"), page("sound"));
        assert_eq!(parse("abre los ajustes de no molestar"), page("focus"));
        assert_eq!(parse("configuración del fondo de pantalla"), page("background"));
        assert_eq!(parse("abre el modo avión"), page("airplane"));
        assert_eq!(parse("open bluetooth settings"), page("bluetooth"));
        assert_eq!(parse("open the display settings"), page("display"));
        assert_eq!(parse("night light settings"), page("nightLight"));
        assert_eq!(parse("obre la configuració del so"), page("sound"));
        assert_eq!(parse("obre el bluetooth"), page("bluetooth"));
        // A subject the table does not know: the palette looks for it.
        assert_eq!(parse("abre los ajustes de fuentes"), find("fuentes"));
        // Not settings at all.
        assert!(matches!(parse("dame opciones para cenar"), Intent::Ask { .. }));
        assert_eq!(settings_page("la luz nocturna"), Some("nightLight"));
        assert_eq!(settings_page("nada"), None);
        // Every page named is one the palette can open.
        for (id, _) in SETTINGS_SUBJECTS {
            assert!(crate::palette::windows_settings_uri(id).is_some(), "{id}");
        }
    }

    #[test]
    fn astra_itself() {
        assert_eq!(parse("abre los ajustes de ASTRA"), Intent::AstraSettings);
        assert_eq!(parse("ajustes de Astra"), Intent::AstraSettings);
        assert_eq!(parse("open ASTRA settings"), Intent::AstraSettings);
        assert_eq!(parse("obre la configuració d'ASTRA"), Intent::AstraSettings);
        assert_eq!(parse("abre la música"), show("media"));
        assert_eq!(parse("enséñame las notificaciones"), show("notifications"));
        assert_eq!(parse("muéstrame mis notificaciones"), show("notifications"));
        assert_eq!(parse("abre el chat"), show("chat"));
        assert_eq!(parse("abre el temporizador"), show("timer"));
        assert_eq!(parse("show me the notifications"), show("notifications"));
        assert_eq!(parse("open the chat"), show("chat"));
        assert_eq!(parse("ensenya'm les notificacions"), show("notifications"));
        assert_eq!(parse("obre el xat"), show("chat"));
        assert_eq!(parse("abre la nota de ASTRA"), show("note"));
    }

    #[test]
    fn the_pc() {
        assert_eq!(parse("bloquea el PC"), Intent::Lock);
        assert_eq!(parse("Bloquea el ordenador."), Intent::Lock);
        assert_eq!(parse("lock the computer"), Intent::Lock);
        assert_eq!(parse("bloqueja l'ordinador"), Intent::Lock);
        assert_eq!(parse("haz una captura"), Intent::Screenshot);
        assert_eq!(parse("haz una captura de pantalla"), Intent::Screenshot);
        assert_eq!(parse("take a screenshot"), Intent::Screenshot);
        assert_eq!(parse("fes una captura"), Intent::Screenshot);
        assert_eq!(parse("graba la pantalla"), Intent::Record { on: true });
        assert_eq!(parse("empieza a grabar"), Intent::Record { on: true });
        assert_eq!(parse("start recording"), Intent::Record { on: true });
        assert_eq!(parse("record the screen"), Intent::Record { on: true });
        assert_eq!(parse("grava la pantalla"), Intent::Record { on: true });
        assert_eq!(parse("para de grabar"), Intent::Record { on: false });
        assert_eq!(parse("deja de grabar"), Intent::Record { on: false });
        assert_eq!(parse("detén la grabación"), Intent::Record { on: false });
        assert_eq!(parse("stop recording"), Intent::Record { on: false });
        assert_eq!(parse("atura la gravació"), Intent::Record { on: false });
        assert_eq!(parse("¿Qué hora es?"), Intent::Time);
        assert_eq!(parse("dime la hora"), Intent::Time);
        assert_eq!(parse("What time is it?"), Intent::Time);
        assert_eq!(parse("what's the time"), Intent::Time);
        assert_eq!(parse("Quina hora és?"), Intent::Time);
        assert_eq!(parse("¿Qué día es hoy?"), Intent::Date);
        assert_eq!(parse("¿A qué día estamos?"), Intent::Date);
        assert_eq!(parse("what day is it today"), Intent::Date);
        assert_eq!(parse("quin dia és avui"), Intent::Date);
        // Questions about other times are for the AI.
        assert!(matches!(parse("¿Qué hora es en Tokio?"), Intent::Ask { .. }));
        assert!(matches!(parse("¿qué día es el partido?"), Intent::Ask { .. }));
        // The volume and the timer, asked nicely.
        assert_eq!(
            parse("pon el volumen al 30"),
            Intent::Volume {
                change: VolumeChange::Set(30)
            }
        );
        assert_eq!(
            parse("¿puedes subir el volumen?"),
            Intent::Volume {
                change: VolumeChange::Up
            }
        );
        assert_eq!(parse("start a timer for 5 minutes"), Intent::Timer { seconds: 300 });
        assert_eq!(parse("pon un temporizador de 10 minutos"), Intent::Timer { seconds: 600 });
    }

    /// The phrases quoted in a line («…» or “…”).
    fn quoted(line: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut rest = line;
        while let Some(i) = rest.find(['«', '“']) {
            let open = rest[i..].chars().next().unwrap();
            let close = if open == '«' { '»' } else { '”' };
            let from = i + open.len_utf8();
            let Some(j) = rest[from..].find(close) else { break };
            out.push(&rest[from..from + j]);
            rest = &rest[from + j + close.len_utf8()..];
        }
        out
    }

    /// The examples Settings shows ("Qué puedes decir") are all understood
    /// without the AI, in every language.
    #[test]
    fn the_examples_in_settings_work() {
        for (lang, file) in [
            ("es", include_str!("../../../locales/es-ES.json")),
            ("en", include_str!("../../../locales/en-US.json")),
            ("ca", include_str!("../../../locales/ca-ES.json")),
        ] {
            let cat: serde_json::Value = serde_json::from_str(file).unwrap();
            let say = cat["settings"]["dictation"]["say"]
                .as_object()
                .expect("settings.dictation.say");
            let mut n = 0;
            for (key, line) in say {
                if key == "title" || key == "intro" {
                    continue;
                }
                let line = line.as_str().unwrap();
                for example in quoted(line) {
                    n += 1;
                    let i = parse(example);
                    assert!(
                        !matches!(i, Intent::Ask { .. } | Intent::Nothing | Intent::Screen { .. }),
                        "{lang} {key}: «{example}» → {i:?}"
                    );
                }
            }
            assert!(n >= 12, "{lang}: {n} examples");
            // The examples given when ASTRA does not understand.
            let hint = cat["voice"]["examples"].as_str().unwrap();
            let examples = quoted(hint);
            assert_eq!(examples.len(), 3, "{lang}: {hint}");
            for example in examples {
                assert!(
                    !matches!(parse(example), Intent::Ask { .. } | Intent::Nothing),
                    "{lang}: «{example}»"
                );
            }
        }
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
    fn answers_are_read_without_their_marks() {
        assert_eq!(plain("**Sí**, mira [esto](https://example.com)."), "Sí, mira esto.");
        assert_eq!(plain("# Título\n- uno\n- dos"), "Título uno dos");
        assert_eq!(plain("Así:\n```rust\nfn main() {}\n```\nListo."), "Así: Listo.");
        assert_eq!(plain("`código` y _cursiva_"), "código y cursiva");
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
