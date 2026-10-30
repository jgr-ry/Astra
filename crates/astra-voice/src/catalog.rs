//! The two models the user can choose when dictation is first used: OpenAI's
//! own files on Hugging Face, pinned to a revision, with their size and
//! SHA-256 (what the download is checked against before it is used).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Model {
    /// Whisper tiny: 151 MB, quicker, rougher.
    Fast,
    /// Whisper base: 290 MB, recognises Spanish (and Catalan) much better.
    Better,
}

/// One file of a model, as published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const TOKENIZER: File = File {
    name: "tokenizer.json",
    size: 2_480_466,
    sha256: "27fc476bfe7f17299480be2273fc0608e4d5a99aba2ab5dec5374b4482d1a566",
};

impl Model {
    pub const ALL: [Model; 2] = [Model::Fast, Model::Better];

    pub fn id(self) -> &'static str {
        match self {
            Model::Fast => "tiny",
            Model::Better => "base",
        }
    }

    pub fn from_id(id: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Its folder under ASTRA's `models` folder.
    pub fn folder(self) -> String {
        format!("whisper-{}", self.id())
    }

    fn repo(self) -> &'static str {
        match self {
            Model::Fast => "openai/whisper-tiny",
            Model::Better => "openai/whisper-base",
        }
    }

    /// The commit of the repository the files are taken from (never "main":
    /// a file that changed upstream would not match its hash).
    fn revision(self) -> &'static str {
        match self {
            Model::Fast => "169d4a4341b33bc18d8881c4b69c2e104e1cc0af",
            Model::Better => "e37978b90ca9030d5170a5c07aadb050351a65bb",
        }
    }

    pub fn files(self) -> [File; 3] {
        match self {
            Model::Fast => [
                File {
                    name: "config.json",
                    size: 1_983,
                    sha256: "ffdccec4f3211f4c63310f2b7098f309fe70f3952cedc5e4d11e43f5b2379b98",
                },
                TOKENIZER,
                File {
                    name: "model.safetensors",
                    size: 151_061_672,
                    sha256: "7ebd0e69e78190ffe1438491fa05cc1f5c1aa3a4c4db3bc1723adbb551ea2395",
                },
            ],
            Model::Better => [
                File {
                    name: "config.json",
                    size: 1_983,
                    sha256: "a153c53883a6799b6f056b4a8d1a515c9926d03994682ba88a7616618d7da0c1",
                },
                TOKENIZER,
                File {
                    name: "model.safetensors",
                    size: 290_403_936,
                    sha256: "07cadb9f25677c8d50df603e66a98fbd842cce45047139baeb16e6219a1e807b",
                },
            ],
        }
    }

    /// Where a file is downloaded from.
    pub fn url(self, file: &File) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo(),
            self.revision(),
            file.name
        )
    }

    /// What the download weighs, all files together.
    pub fn size(self) -> u64 {
        self.files().iter().map(|f| f.size).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_is_pinned_and_checked() {
        for m in Model::ALL {
            assert_eq!(Model::from_id(m.id()), Some(m));
            for f in m.files() {
                let url = m.url(&f);
                assert!(url.starts_with("https://huggingface.co/openai/whisper-"), "{url}");
                assert!(!url.contains("/main/"), "pinned to a commit: {url}");
                assert_eq!(f.sha256.len(), 64);
                assert!(f.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
                assert!(f.size > 0);
            }
        }
        assert_eq!(
            Model::Fast.url(&Model::Fast.files()[2]),
            "https://huggingface.co/openai/whisper-tiny/resolve/169d4a4341b33bc18d8881c4b69c2e104e1cc0af/model.safetensors"
        );
        // What the user is told: about 151 and 290 MB.
        assert_eq!(Model::Fast.size() / 1_000_000, 153);
        assert_eq!(Model::Better.size() / 1_000_000, 292);
        assert_eq!(Model::Better.folder(), "whisper-base");
        assert_eq!(Model::from_id("large"), None);
    }
}
