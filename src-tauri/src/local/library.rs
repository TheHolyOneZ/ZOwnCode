use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::PROVIDER_ID;
use super::hardware::{Fit, Hardware};
use crate::db::Db;
use crate::domain::{ModelCaps, ModelInfo, ProviderKind};
use crate::error::{AppError, AppResult};
use crate::providers::catalog;
use crate::state::AppState;

const SETTING: &str = "local.models";
const NOTE: &str = "zowncode-model.json";
const WORKSPACE: u64 = 800 << 20;
const WINDOWS: [u64; 5] = [65_536, 32_768, 16_384, 8_192, 4_096];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Installed {
    pub id: String,
    pub label: String,
    pub repo: String,
    pub variant: String,
    pub folder: String,
    pub files: Vec<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<String>,
    pub size: u64,
    pub max_context: u64,
    pub per_token: u64,
    pub thinks: bool,
    pub tools: bool,
    pub own_file: bool,
    pub added_at: i64,
}

impl Installed {
    pub fn path(&self) -> PathBuf {
        Path::new(&self.folder).join(self.files.first().map_or("", String::as_str))
    }

    pub fn check(&self) -> AppResult<()> {
        if self.path().is_file() {
            return Ok(());
        }
        Err(AppError::not_found(format!(
            "{} can't be found in {}. If it is on another disk, connect the disk and try again.",
            self.label, self.folder
        )))
    }

    pub fn needs(&self, window: u64) -> u64 {
        self.size + self.per_token * window + WORKSPACE
    }

    pub fn usual_window(&self, hw: &Hardware) -> u64 {
        let top = if self.max_context == 0 {
            32_768
        } else {
            self.max_context
        };
        let small = WINDOWS
            .into_iter()
            .filter(|w| *w <= top)
            .collect::<Vec<_>>();
        small
            .iter()
            .copied()
            .find(|w| hw.fit(self.needs(*w)) == Fit::Fast)
            .filter(|w| *w >= 16_384)
            .or_else(|| {
                small
                    .iter()
                    .copied()
                    .find(|w| *w <= 32_768 && hw.fit(self.needs(*w)) != Fit::TooBig)
            })
            .unwrap_or(top.min(8_192))
    }

    fn info(&self, hw: &Hardware) -> ModelInfo {
        ModelInfo {
            provider_id: PROVIDER_ID.into(),
            provider_kind: ProviderKind::Local,
            model_id: self.id.clone(),
            label: self.label.clone(),
            context_window: self.usual_window(hw) as i64,
            max_output: None,
            caps: ModelCaps {
                tools: self.tools,
                thinking: self.thinks,
                vision: self.eyes.is_some(),
            },
            efforts: catalog::ollama_efforts(&self.id, self.thinks),
            price: None,
            custom: None,
            favorite: false,
            older: false,
            max_context: (self.max_context > 0).then_some(self.max_context as i64),
        }
    }
}

pub fn list(db: &Db) -> Vec<Installed> {
    db.get_setting(SETTING).ok().flatten().unwrap_or_default()
}

pub fn find(db: &Db, id: &str) -> AppResult<Installed> {
    list(db)
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::not_found("This model isn't installed anymore."))
}

fn save(state: &AppState, all: &[Installed]) -> AppResult<()> {
    state.db.set_setting(SETTING, &all)?;
    publish(state)
}

pub fn models(state: &AppState) -> Vec<ModelInfo> {
    let hw = super::hardware::look();
    list(&state.db).iter().map(|m| m.info(&hw)).collect()
}

pub fn publish(state: &AppState) -> AppResult<()> {
    let models = models(state);
    if models.is_empty() && state.db.get_provider(PROVIDER_ID).is_err() {
        return Ok(());
    }
    super::ensure_provider(state)?;
    state.db.replace_models(PROVIDER_ID, &models)
}

pub fn add(state: &AppState, model: Installed) -> AppResult<()> {
    if !model.own_file {
        let text = serde_json::to_string_pretty(&model)?;
        std::fs::write(Path::new(&model.folder).join(NOTE), text)?;
    }
    let mut all = list(&state.db);
    all.retain(|m| m.id != model.id);
    all.push(model);
    save(state, &all)
}

pub fn remove(state: &AppState, id: &str) -> AppResult<()> {
    let model = find(&state.db, id)?;
    if !model.own_file {
        let folder = Path::new(&model.folder);
        let extra = [NOTE.to_string()];
        for name in model.files.iter().chain(&model.eyes).chain(&extra) {
            let file = folder.join(name);
            if file.is_file() {
                std::fs::remove_file(&file).map_err(|e| {
                    AppError::denied(format!("Couldn't delete {}: {e}", file.display()))
                })?;
            }
        }
        let _ = std::fs::remove_dir(folder);
    }
    let mut all = list(&state.db);
    all.retain(|m| m.id != id);
    save(state, &all)
}

pub fn rediscover(state: &AppState, folder: &Path) -> AppResult<usize> {
    let mut all = list(&state.db);
    let before = all.len();
    for dir in std::fs::read_dir(folder)?.flatten() {
        let Ok(text) = std::fs::read_to_string(dir.path().join(NOTE)) else {
            continue;
        };
        let Ok(mut model) = serde_json::from_str::<Installed>(&text) else {
            continue;
        };
        model.folder = dir.path().to_string_lossy().into_owned();
        let safe = model
            .files
            .iter()
            .chain(&model.eyes)
            .all(|f| Path::new(f).components().count() == 1 && !f.contains(['/', '\\']));
        if !safe || model.check().is_err() {
            continue;
        }
        match all.iter_mut().find(|m| m.id == model.id) {
            Some(known) if known.check().is_err() => *known = model,
            Some(_) => {}
            None => all.push(model),
        }
    }
    let found = all.len() - before;
    save(state, &all)?;
    Ok(found)
}

pub fn slug(repo: &str, variant: &str) -> String {
    let name = repo.rsplit('/').next().unwrap_or(repo);
    let raw = format!("{}-{variant}", strip_format(name)).to_ascii_lowercase();
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches(['-', '.']).to_string()
}

fn strip_format(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    match lower.rfind("-gguf") {
        Some(i) => &name[..i],
        None => name,
    }
}

pub fn pretty(repo: &str) -> String {
    static QUANT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[-_.](?:UD-)?(?:I?Q\d(?:_\w+)*|BF16|F16|FP16|F32)$").unwrap()
    });
    static SIZE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^[ea]?\d+(?:\.\d+)?[bm]$").unwrap());
    let name = strip_format(repo.rsplit('/').next().unwrap_or(repo));
    let name = QUANT.replace(name, "");
    let name = match name.split_once('_') {
        Some((who, rest)) if rest.len() > 3 && !who.contains(|c: char| c.is_ascii_digit()) => rest,
        _ => &name,
    };
    let words: Vec<String> = name
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .filter(|w| {
            let l = w.to_ascii_lowercase();
            !["it", "instruct", "gguf", "hf"].contains(&l.as_str())
                && !(l.len() == 4 && l.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|w| {
            let short = ["gpt", "oss", "vl", "qat", "glm", "lfm"];
            if SIZE.is_match(w) || short.contains(&w.to_ascii_lowercase().as_str()) {
                return w.to_ascii_uppercase();
            }
            let mut c = w.chars();
            match c.next() {
                Some(first) if first.is_lowercase() => first.to_uppercase().chain(c).collect(),
                _ => w.to_string(),
            }
        })
        .collect();
    if words.is_empty() {
        name.to_string()
    } else {
        words.join(" ")
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::local::hardware::tests::card;

    pub fn sample(folder: &Path) -> Installed {
        Installed {
            id: "small-one-q4_k_m".into(),
            label: "Small One".into(),
            repo: "me/Small-One-GGUF".into(),
            variant: "Q4_K_M".into(),
            folder: folder.to_string_lossy().into_owned(),
            files: vec!["small.gguf".into()],
            eyes: None,
            size: 5 << 30,
            max_context: 262_144,
            per_token: 32_768,
            thinks: true,
            tools: true,
            own_file: false,
            added_at: 1,
        }
    }

    #[test]
    fn names_read_well() {
        assert_eq!(pretty("unsloth/Qwen3.5-4B-GGUF"), "Qwen3.5 4B");
        assert_eq!(pretty("unsloth/gemma-4-E4B-it-GGUF"), "Gemma 4 E4B");
        assert_eq!(
            pretty("unsloth/Devstral-Small-2-24B-Instruct-2512-GGUF"),
            "Devstral Small 2 24B"
        );
        assert_eq!(pretty("unsloth/gpt-oss-20b-GGUF"), "GPT OSS 20B");
        assert_eq!(
            pretty("ggml-org/Qwen2.5-Coder-3B-Q8_0-GGUF"),
            "Qwen2.5 Coder 3B"
        );
        assert_eq!(pretty("bartowski/Qwen_Qwen3.5-9B-GGUF"), "Qwen3.5 9B");
        assert_eq!(
            slug("unsloth/Qwen3.5-4B-GGUF", "UD-Q4_K_XL"),
            "qwen3.5-4b-ud-q4_k_xl"
        );
        assert_eq!(slug("a/../../x:y", "Q4"), "x-y-q4");
    }

    #[test]
    fn the_window_is_chosen_so_it_fits() {
        let dir = std::env::temp_dir();
        let mut m = sample(&dir);
        assert_eq!(m.usual_window(&card(12, 32)), 65_536);
        m.size = 9 << 30;
        assert_eq!(m.usual_window(&card(12, 32)), 32_768);
        m.size = 18 << 30;
        assert_eq!(m.usual_window(&card(12, 32)), 32_768);
        m.max_context = 8_192;
        assert_eq!(m.usual_window(&card(12, 32)), 8_192);
    }

    #[test]
    fn models_are_found_again_and_removed_cleanly() {
        let root = std::env::temp_dir().join(format!("zown-lib-{}", crate::util::new_id()));
        let folder = root.join("Models").join("small-one");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("small.gguf"), "x").unwrap();
        std::fs::write(folder.join("my notes.txt"), "keep").unwrap();
        let state = AppState::new(root.join("data")).unwrap();
        add(&state, sample(&folder)).unwrap();
        assert_eq!(state.db.list_models().unwrap()[0].label, "Small One");

        state
            .db
            .set_setting(SETTING, &Vec::<Installed>::new())
            .unwrap();
        assert_eq!(rediscover(&state, &root.join("Models")).unwrap(), 1);
        assert_eq!(rediscover(&state, &root.join("Models")).unwrap(), 0);

        let evil = Installed {
            id: "evil".into(),
            files: vec!["../../secret".into()],
            ..sample(&folder)
        };
        let other = root.join("Models").join("evil");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(NOTE), serde_json::to_string(&evil).unwrap()).unwrap();
        std::fs::write(root.join("secret"), "x").unwrap();
        assert_eq!(rediscover(&state, &root.join("Models")).unwrap(), 0);

        remove(&state, "small-one-q4_k_m").unwrap();
        assert!(!folder.join("small.gguf").exists() && !folder.join(NOTE).exists());
        assert!(folder.join("my notes.txt").exists());
        assert!(state.db.list_models().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
