use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use super::St;
use crate::error::AppResult;

const NAMES: usize = 4;
const WORDS: usize = 420;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkNote {
    pub chat_id: String,
    pub at: i64,
    pub ms: i64,
    pub replies: u32,
    pub asked: String,
    pub said: String,
    pub files: Vec<String>,
    pub file_count: u32,
}

fn plain(text: &str) -> String {
    let mut fenced = false;
    let mut out = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.is_empty() || line.starts_with('|') || line.starts_with("---") {
            continue;
        }
        let line = line
            .trim_start_matches(['#', '>', '-', '*', ' '])
            .replace("**", "")
            .replace('`', "");
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&line);
        if out.chars().count() > WORDS {
            let cut: String = out.chars().take(WORDS).collect();
            return format!("{}…", cut.trim_end());
        }
    }
    out
}

#[tauri::command(async)]
pub fn work_since(state: St<'_>, since: i64) -> AppResult<Vec<WorkNote>> {
    let db = &state.db;
    db.worked_since(since)?
        .into_iter()
        .map(|w| {
            let files = db.files_touched(&w.chat_id, since)?;
            let name = |p: &String| {
                Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            };
            Ok(WorkNote {
                asked: plain(&db.last_words(&w.chat_id, "user")?),
                said: plain(&db.last_words(&w.chat_id, "assistant")?),
                file_count: files.len() as u32,
                files: files.iter().filter_map(name).take(NAMES).collect(),
                chat_id: w.chat_id,
                at: w.at,
                ms: w.ms,
                replies: w.replies,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_becomes_a_few_plain_words() {
        let said = "## Done\n\n**All** good in `a.ts`:\n\n```ts\nlet x;\n```\n\n- one\n- two\n\n| a | b |\n|---|---|\n";
        assert_eq!(plain(said), "Done All good in a.ts: one two");
        assert!(plain(&"word ".repeat(400)).ends_with('…'));
        assert_eq!(plain("```\nonly code\n```"), "");
    }
}
