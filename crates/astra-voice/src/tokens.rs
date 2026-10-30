//! Whisper's tokens back to text. Its tokenizer is GPT-2's byte-level BPE:
//! each token is a string of stand-in characters, one per byte; turning the
//! model's output into text only needs that table read backwards (no BPE
//! merges, no `tokenizers` crate).

use std::collections::HashMap;

pub struct Tokens {
    /// The bytes of each ordinary token, by id.
    pieces: Vec<Vec<u8>>,
    /// `<|startoftranscript|>`, `<|es|>`… by name.
    special: HashMap<String, u32>,
}

/// GPT-2's table: the byte each stand-in character means.
fn byte_of_char() -> HashMap<char, u8> {
    let mut bytes: Vec<u32> = (u32::from(b'!')..=u32::from(b'~'))
        .chain(0xA1..=0xAC)
        .chain(0xAE..=0xFF)
        .collect();
    let mut chars = bytes.clone();
    let mut extra = 0;
    for b in 0..256u32 {
        if !bytes.contains(&b) {
            bytes.push(b);
            chars.push(256 + extra);
            extra += 1;
        }
    }
    bytes
        .iter()
        .zip(&chars)
        .filter_map(|(b, c)| Some((char::from_u32(*c)?, u8::try_from(*b).ok()?)))
        .collect()
}

impl Tokens {
    /// From the model's `tokenizer.json`.
    pub fn from_json(json: &[u8]) -> Result<Tokens, String> {
        let doc: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("tokenizer: {e}"))?;
        let vocab = doc["model"]["vocab"].as_object().ok_or("tokenizer: no vocabulary")?;
        let table = byte_of_char();
        let mut pieces: Vec<Vec<u8>> = Vec::new();
        for (text, id) in vocab {
            let Some(id) = id.as_u64().and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            if id >= 1 << 20 {
                return Err("tokenizer: id out of range".into());
            }
            if pieces.len() <= id {
                pieces.resize(id + 1, Vec::new());
            }
            pieces[id] = text.chars().filter_map(|c| table.get(&c).copied()).collect();
        }
        let special = doc["added_tokens"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|t| {
                        let name = t["content"].as_str()?;
                        let id = u32::try_from(t["id"].as_u64()?).ok()?;
                        Some((name.to_string(), id))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Tokens { pieces, special })
    }

    pub fn special(&self, name: &str) -> Option<u32> {
        self.special.get(name).copied()
    }

    /// The text of ordinary tokens (special ones are skipped), tidied: no
    /// leading or doubled spaces.
    pub fn decode(&self, ids: &[u32]) -> String {
        let specials: std::collections::HashSet<u32> = self.special.values().copied().collect();
        let mut bytes = Vec::new();
        for id in ids {
            if specials.contains(id) {
                continue;
            }
            if let Some(piece) = usize::try_from(*id).ok().and_then(|i| self.pieces.get(i)) {
                bytes.extend_from_slice(piece);
            }
        }
        String::from_utf8_lossy(&bytes)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_become_text_with_accents() {
        // "Ġ" is a space; "Ã±" are the two bytes of "ñ", "Â¿" those of "¿".
        let json = r#"{
            "model": {"type": "BPE", "vocab": {"Hola": 0, "ĠmaÃ±a": 1, "maÃ±": 2, "ana": 3, "ĠÂ¿": 4}},
            "added_tokens": [{"id": 50257, "content": "<|endoftext|>"}, {"id": 50262, "content": "<|es|>"}]
        }"#;
        let t = Tokens::from_json(json.as_bytes()).unwrap();
        assert_eq!(t.special("<|es|>"), Some(50262));
        assert_eq!(t.special("<|xx|>"), None);
        assert_eq!(t.decode(&[0, 4, 2, 3, 50257]), "Hola ¿mañana");
        // Unknown ids and specials are skipped; spaces are tidied.
        assert_eq!(t.decode(&[50262, 0, 999, 1]), "Hola maña");
        assert_eq!(t.decode(&[]), "");
        assert!(Tokens::from_json(b"{}").is_err());
        assert!(Tokens::from_json(b"not json").is_err());
    }

    #[test]
    fn the_byte_table_covers_every_byte_once() {
        let table = byte_of_char();
        assert_eq!(table.len(), 256);
        let mut seen: Vec<u8> = table.values().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 256);
        assert_eq!(table[&'Ġ'], b' ');
        assert_eq!(table[&'a'], b'a');
    }
}
