use serde::Serialize;
use ts_rs::TS;

use super::Db;
use crate::domain::{MediaKind, MediaShape, Part};
use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Creation {
    pub chat_id: String,
    pub kind: MediaKind,
    pub file: String,
    pub shape: MediaShape,
    pub prompt: String,
    pub created_at: i64,
}

impl Db {
    pub fn creations(&self, most: usize) -> AppResult<Vec<Creation>> {
        self.settle_messages();
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT m.chat_id, m.parts, m.created_at FROM messages m JOIN chats c ON c.id = m.chat_id
             WHERE c.archived = 0 AND m.role = 'assistant' AND m.parts LIKE '%\"type\":\"media\"%'
             ORDER BY m.created_at DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([most as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for (chat_id, parts, created_at) in rows {
            for p in serde_json::from_str::<Vec<Part>>(&parts).unwrap_or_default() {
                if let Part::Media {
                    kind,
                    file,
                    shape,
                    prompt,
                    ..
                } = p
                    && !out.iter().any(|c: &Creation| c.file == file)
                {
                    out.push(Creation {
                        chat_id: chat_id.clone(),
                        kind,
                        file,
                        shape,
                        prompt,
                        created_at,
                    });
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Message, Role};

    #[test]
    fn everything_made_is_found_once() {
        let db = Db::memory().unwrap();
        for id in ["a", "b"] {
            db.insert_chat(&crate::db::runs::tests::chat(id)).unwrap();
            db.upsert_message(&Message {
                id: format!("m{id}"),
                chat_id: id.into(),
                role: Role::Assistant,
                parts: vec![Part::Media {
                    kind: MediaKind::Image,
                    file: "boat.png".into(),
                    shape: MediaShape::Wide,
                    prompt: "a boat".into(),
                    from: None,
                    how: Default::default(),
                    helper: None,
                    remote: None,
                }],
                model: None,
                provider_id: None,
                usage: None,
                created_at: if id == "a" { 1 } else { 2 },
                duration_ms: None,
            })
            .unwrap();
        }
        let found = db.creations(10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].chat_id.as_str(), found[0].file.as_str()),
            ("b", "boat.png")
        );
        db.archive_chat("b").unwrap();
        assert_eq!(db.creations(10).unwrap()[0].chat_id, "a");
    }

    #[test]
    fn older_entries_still_open() {
        let old = r#"[{"type":"create","request":{"kind":"image","providerId":"p","modelId":"m","shape":"wide"}},
            {"type":"media","kind":"image","file":"a.png","shape":"wide","prompt":"x"}]"#;
        assert_eq!(serde_json::from_str::<Vec<Part>>(old).unwrap().len(), 2);
    }
}
