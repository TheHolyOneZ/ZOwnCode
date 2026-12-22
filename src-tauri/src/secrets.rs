use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::{AppError, AppResult};

const DEFAULT_SERVICE: &str = "com.zowncode.app";

pub struct Secrets {
    cache: Mutex<HashMap<String, Option<String>>>,
    fallback_path: PathBuf,
    service: String,
    use_keyring: bool,
}

fn service_for(data_dir: &Path) -> String {
    data_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.starts_with("com.zowncode."))
        .unwrap_or(DEFAULT_SERVICE)
        .to_string()
}

impl Secrets {
    pub fn new(data_dir: PathBuf) -> Self {
        let use_keyring = match keyring::Entry::store_status() {
            Ok(()) => true,
            Err(e) => {
                log::warn!("system keychain unavailable ({e}); storing API keys in a local file");
                false
            }
        };
        Self {
            cache: Mutex::new(HashMap::new()),
            service: service_for(&data_dir),
            fallback_path: data_dir.join("secrets.json"),
            use_keyring,
        }
    }

    #[cfg(test)]
    pub fn in_file(data_dir: PathBuf) -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
            service: "com.zowncode.test".into(),
            fallback_path: data_dir.join("secrets.json"),
            use_keyring: false,
        }
    }

    fn account(provider_id: &str) -> String {
        format!("provider:{provider_id}")
    }

    pub fn get(&self, provider_id: &str) -> Option<String> {
        if let Some(v) = self
            .cache
            .lock()
            .ok()
            .and_then(|c| c.get(provider_id).cloned())
        {
            return v;
        }
        let value = if self.use_keyring {
            keyring::Entry::new(&self.service, &Self::account(provider_id))
                .and_then(|e| e.get_password())
                .ok()
                .or_else(|| self.read_file().remove(provider_id))
        } else {
            self.read_file().remove(provider_id)
        };
        if let Ok(mut c) = self.cache.lock() {
            c.insert(provider_id.to_string(), value.clone());
        }
        value
    }

    pub fn set(&self, provider_id: &str, key: &str) -> AppResult<()> {
        let stored_in_keyring = self.use_keyring
            && keyring::Entry::new(&self.service, &Self::account(provider_id))
                .and_then(|e| e.set_password(key))
                .map_err(|e| log::warn!("keychain write failed, using file fallback: {e}"))
                .is_ok();
        let mut map = self.read_file();
        if !stored_in_keyring {
            if self.use_keyring {
                let _ = keyring::Entry::new(&self.service, &Self::account(provider_id))
                    .and_then(|e| e.delete_credential());
            }
            map.insert(provider_id.to_string(), key.to_string());
            self.write_file(&map)?;
        } else if map.remove(provider_id).is_some() {
            self.write_file(&map)?;
        }
        if let Ok(mut c) = self.cache.lock() {
            c.insert(provider_id.to_string(), Some(key.to_string()));
        }
        Ok(())
    }

    pub fn delete(&self, provider_id: &str) -> AppResult<()> {
        if self.use_keyring {
            let _ = keyring::Entry::new(&self.service, &Self::account(provider_id))
                .and_then(|e| e.delete_credential());
        }
        let mut map = self.read_file();
        if map.remove(provider_id).is_some() {
            self.write_file(&map)?;
        }
        if let Ok(mut c) = self.cache.lock() {
            c.insert(provider_id.to_string(), None);
        }
        Ok(())
    }

    fn read_file(&self) -> HashMap<String, String> {
        std::fs::read_to_string(&self.fallback_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn write_file(&self, map: &HashMap<String, String>) -> AppResult<()> {
        let json = serde_json::to_string_pretty(map)?;
        crate::util::write_private(&self.fallback_path, json.as_bytes())
            .map_err(|e| AppError::internal(format!("could not save API key: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_copies_keep_separate_keys() {
        let service = |p: &str| service_for(Path::new(p));
        assert_eq!(
            service("/home/a/.local/share/com.zowncode.app"),
            DEFAULT_SERVICE
        );
        assert_eq!(
            service("/home/a/.local/share/com.zowncode.devtest"),
            "com.zowncode.devtest"
        );
        assert_eq!(service("/tmp/anything"), DEFAULT_SERVICE);
    }
}
