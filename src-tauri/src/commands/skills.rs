use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use super::St;
use crate::db::skills::NewSkill;
use crate::domain::{Skill, SkillSourceKind};
use crate::error::{AppError, AppResult};
use crate::skills::typed::{OwnCommand, Where};
use crate::skills::{self, SkillCandidate, SkillSource};

fn skills_dir(state: &crate::state::AppState) -> PathBuf {
    state.data_dir.join("skills")
}

fn staging(state: &crate::state::AppState) -> AppResult<PathBuf> {
    let root = state.data_dir.join("staging");
    if root.exists() {
        let _ = std::fs::remove_dir_all(&root);
    }
    let dir = root.join(crate::util::new_id());
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[tauri::command(async)]
pub fn own_commands(
    state: St<'_>,
    provider_id: String,
    project_ids: Vec<String>,
) -> AppResult<Vec<OwnCommand>> {
    let projects = state
        .db
        .list_projects()?
        .into_iter()
        .filter(|p| project_ids.contains(&p.id))
        .map(|p| PathBuf::from(p.path))
        .collect();
    Ok(Where::of(&state, &provider_id, projects)
        .list()
        .into_iter()
        .map(|t| t.shown)
        .collect())
}

#[tauri::command(async)]
pub fn list_skills(state: St<'_>) -> AppResult<Vec<Skill>> {
    state.db.list_skills()
}

#[tauri::command]
pub async fn scan_skills(state: St<'_>, source: SkillSource) -> AppResult<Vec<SkillCandidate>> {
    let installed: Vec<String> = state
        .db
        .list_skills()?
        .into_iter()
        .map(|s| s.name)
        .collect();
    let value = source.value.clone().unwrap_or_default();
    let roots: Vec<(PathBuf, usize)> = match source.kind {
        SkillSourceKind::Folder => {
            let p = PathBuf::from(&value);
            if !p.is_dir() {
                return Err(AppError::not_found("That folder doesn't exist."));
            }
            vec![(p, 6)]
        }
        SkillSourceKind::Zip => {
            let bytes = std::fs::read(&value)
                .map_err(|_| AppError::not_found("Couldn't open that file."))?;
            let dest = staging(&state)?;
            let d = dest.clone();
            tauri::async_runtime::spawn_blocking(move || skills::unzip(&bytes, &d))
                .await
                .map_err(|e| AppError::internal(e.to_string()))??;
            vec![(dest, 8)]
        }
        SkillSourceKind::Github => {
            let gh = skills::parse_github(&value)?;
            let dest = staging(&state)?;
            vec![(skills::fetch_github(&state.http, &gh, &dest).await?, 8)]
        }
        SkillSourceKind::Claude => {
            let paths: Vec<String> = state
                .db
                .list_projects()?
                .into_iter()
                .map(|p| p.path)
                .collect();
            skills::claude_roots(&paths)
        }
    };
    let found = tauri::async_runtime::spawn_blocking(move || {
        let mut all: Vec<SkillCandidate> = Vec::new();
        for (root, depth) in roots {
            for c in skills::scan_dir(&root, depth, &installed) {
                if !all.iter().any(|x| x.name == c.name) {
                    all.push(c);
                }
            }
        }
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(found)
}

#[tauri::command]
pub async fn install_skills(
    state: St<'_>,
    source: SkillSource,
    dirs: Vec<String>,
) -> AppResult<Vec<Skill>> {
    let base = skills_dir(&state);
    std::fs::create_dir_all(&base)?;
    let source_ref = match source.kind {
        SkillSourceKind::Claude => None,
        _ => source.value.clone(),
    };
    let mut out = Vec::new();
    for dir in dirs {
        let src = PathBuf::from(&dir);
        let text = std::fs::read_to_string(src.join("SKILL.md"))
            .map_err(|_| AppError::not_found(format!("No SKILL.md in {dir}.")))?;
        let folder = src
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let doc = skills::parse_skill_md(&text, &folder)?;
        let dest = base.join(&doc.name);
        let (s, d) = (src.clone(), dest.clone());
        tauri::async_runtime::spawn_blocking(move || skills::copy_skill(&s, &d))
            .await
            .map_err(|e| AppError::internal(e.to_string()))??;
        let candidate_scripts = skills::scan_dir(&dest, 1, &[])
            .first()
            .is_some_and(|c| c.has_scripts);
        let skill = state.db.upsert_skill(NewSkill {
            name: &doc.name,
            description: &doc.description,
            dir: &dest.to_string_lossy(),
            source: source.kind,
            source_ref: source_ref.as_deref(),
            hash: &skills::hash_dir(&dest),
            has_scripts: candidate_scripts,
        })?;
        out.push(skill);
    }
    let _ = std::fs::remove_dir_all(state.data_dir.join("staging"));
    crate::mcp::changed(crate::mcp::ALL);
    Ok(out)
}

#[tauri::command]
pub fn set_skill_enabled(state: St<'_>, id: String, enabled: bool) -> AppResult<()> {
    state.db.set_skill_enabled(&id, enabled)?;
    crate::mcp::changed(crate::mcp::ALL);
    Ok(())
}

#[tauri::command(async)]
pub fn delete_skill(state: St<'_>, id: String) -> AppResult<()> {
    let skill = state.db.get_skill(&id)?;
    let dir = Path::new(&skill.dir);
    if dir.starts_with(skills_dir(&state)) && dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    state.db.delete_skill(&id)?;
    crate::mcp::changed(crate::mcp::ALL);
    Ok(())
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SkillDetail {
    pub skill: Skill,
    pub body: String,
    pub files: Vec<String>,
}

#[tauri::command(async)]
pub fn read_skill(state: St<'_>, id: String) -> AppResult<SkillDetail> {
    let skill = state.db.get_skill(&id)?;
    let dir = Path::new(&skill.dir);
    let text = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
    let body = skills::parse_skill_md(&text, &skill.name)
        .map(|d| d.body)
        .unwrap_or(text);
    Ok(SkillDetail {
        files: skills::list_files(dir),
        skill,
        body,
    })
}
