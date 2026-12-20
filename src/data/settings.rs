use crate::domain::naming::NamingOptions;
use crate::domain::scan_rules::ScanSettings;
use crate::i18n::Language;
use crate::theme::ThemeMode;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const ENC_PREFIX: &str = "enc:v1:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceEntry {
    pub path: PathBuf,
    #[serde(default)]
    pub max_depth: Option<usize>,
    #[serde(default = "default_true")]
    pub include_subfolders: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub sources: Vec<SourceEntry>,
    pub destination: Option<PathBuf>,
    pub tmdb_key_enc: Option<String>,
    pub omdb_key_enc: Option<String>,
    pub download_posters: bool,
    pub last_update_check_at: i64,
    pub scan_settings: ScanSettings,
    pub naming_options: NamingOptions,
    pub language: Language,
    pub theme_mode: ThemeMode,
    pub rating_imdb_only: bool,
    pub normalize_genres: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            destination: None,
            tmdb_key_enc: None,
            omdb_key_enc: None,
            download_posters: false,
            last_update_check_at: 0,
            scan_settings: ScanSettings::default(),
            naming_options: NamingOptions::default(),
            language: Language::Fa,
            theme_mode: ThemeMode::Dark,
            rating_imdb_only: false,
            normalize_genres: true,
        }
    }
}

pub struct SecretCipher {
    key: [u8; 32],
}

impl SecretCipher {
    pub fn open(key_file: &Path) -> Self {
        if let Ok(text) = fs::read_to_string(key_file) {
            if let Ok(raw) = B64.decode(text.trim()) {
                if raw.len() == 32 {
                    let mut key = [0u8; 32];
                    key.copy_from_slice(&raw);
                    return Self { key };
                }
            }
        }
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        if let Some(parent) = key_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(key_file, B64.encode(key));
        Self { key }
    }

    pub fn encrypt(&self, plain: &str) -> String {
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("32-byte key");
        let mut iv = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut iv);
        let nonce = Nonce::from_slice(&iv);
        let ciphertext = cipher
            .encrypt(nonce, plain.as_bytes())
            .expect("aes-gcm encrypt");
        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&iv);
        combined.extend_from_slice(&ciphertext);
        format!("{ENC_PREFIX}{}", B64.encode(combined))
    }

    pub fn decrypt(&self, stored: &str) -> Option<String> {
        if !stored.starts_with(ENC_PREFIX) {
            return Some(stored.to_string());
        }
        let raw = B64.decode(stored.strip_prefix(ENC_PREFIX)?).ok()?;
        if raw.len() <= 12 {
            return None;
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key).ok()?;
        let nonce = Nonce::from_slice(&raw[..12]);
        let plain = cipher.decrypt(nonce, &raw[12..]).ok()?;
        String::from_utf8(plain).ok()
    }
}

pub struct SettingsStore {
    file: PathBuf,
    cipher: SecretCipher,
}

impl SettingsStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            file: data_dir.join("settings.json"),
            cipher: SecretCipher::open(&data_dir.join(".secret-key")),
        }
    }

    pub fn load(&self) -> AppSettings {
        let Ok(content) = fs::read_to_string(&self.file) else {
            return AppSettings::default();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), String> {
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = self.file.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.file).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn decrypt_tmdb(&self, s: &AppSettings) -> String {
        s.tmdb_key_enc
            .as_deref()
            .and_then(|v| self.cipher.decrypt(v))
            .unwrap_or_default()
    }

    pub fn decrypt_omdb(&self, s: &AppSettings) -> String {
        s.omdb_key_enc
            .as_deref()
            .and_then(|v| self.cipher.decrypt(v))
            .unwrap_or_default()
    }

    pub fn set_tmdb_key(&self, s: &mut AppSettings, plain: &str) {
        let trimmed = plain.trim();
        s.tmdb_key_enc = if trimmed.is_empty() {
            None
        } else {
            Some(self.cipher.encrypt(trimmed))
        };
    }

    pub fn set_omdb_key(&self, s: &mut AppSettings, plain: &str) {
        let trimmed = plain.trim();
        s.omdb_key_enc = if trimmed.is_empty() {
            None
        } else {
            Some(self.cipher.encrypt(trimmed))
        };
    }
}
