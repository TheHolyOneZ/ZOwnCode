use serde::Serialize;
use ts_rs::TS;

use super::Db;
use crate::domain::{Part, ToolMeta, Usage};
use crate::error::AppResult;

const SLOT_MS: i64 = 30 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UsageSlot {
    pub at: i64,
    pub provider_id: String,
    pub model_id: String,
    pub replies: u32,
    pub usage: Usage,
}

fn add(to: &mut Usage, more: &Usage) {
    to.input_tokens += more.input_tokens;
    to.output_tokens += more.output_tokens;
    to.cache_read_tokens += more.cache_read_tokens;
    to.cache_write_tokens += more.cache_write_tokens;
}

impl Db {
    pub fn usage_slots(&self, since_ms: i64) -> AppResult<Vec<UsageSlot>> {
        self.settle_messages();
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT created_at / ?2 * ?2 AS slot, provider_id, COALESCE(model, '') AS name, COUNT(*),
                    SUM(json_extract(usage, '$.inputTokens')), SUM(json_extract(usage, '$.outputTokens')),
                    SUM(json_extract(usage, '$.cacheReadTokens')), SUM(json_extract(usage, '$.cacheWriteTokens'))
             FROM messages
             WHERE created_at >= ?1 AND usage IS NOT NULL AND provider_id IS NOT NULL
             GROUP BY slot, provider_id, name ORDER BY slot",
        )?;
        let count = |r: &rusqlite::Row, i: usize| -> rusqlite::Result<u64> {
            Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0).max(0) as u64)
        };
        let mut slots: Vec<UsageSlot> = stmt
            .query_map([since_ms, SLOT_MS], |r| {
                Ok(UsageSlot {
                    at: r.get(0)?,
                    provider_id: r.get(1)?,
                    model_id: r.get(2)?,
                    replies: r.get(3)?,
                    usage: Usage {
                        input_tokens: count(r, 4)?,
                        output_tokens: count(r, 5)?,
                        cache_read_tokens: count(r, 6)?,
                        cache_write_tokens: count(r, 7)?,
                        context_tokens: None,
                    },
                })
            })?
            .collect::<Result<_, _>>()?;

        let mut stmt = conn.prepare(
            "SELECT created_at / ?2 * ?2, parts FROM messages
             WHERE created_at >= ?1 AND role = 'assistant' AND parts LIKE '%\"helpers\":[%'",
        )?;
        let with_helpers = stmt
            .query_map([since_ms, SLOT_MS], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (at, parts) in with_helpers {
            for part in serde_json::from_str::<Vec<Part>>(&parts).unwrap_or_default() {
                let Part::Tool { call } = part else { continue };
                let Some(ToolMeta::Helpers { helpers }) = call.meta else {
                    continue;
                };
                for h in helpers {
                    match slots.iter_mut().find(|s| {
                        s.at == at
                            && s.provider_id == h.model.provider_id
                            && s.model_id == h.model.model_id
                    }) {
                        Some(s) => add(&mut s.usage, &h.usage),
                        None => slots.push(UsageSlot {
                            at,
                            provider_id: h.model.provider_id,
                            model_id: h.model.model_id,
                            replies: 0,
                            usage: h.usage,
                        }),
                    }
                }
            }
        }
        Ok(slots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_by_half_hour_and_counts_helpers() {
        let db = Db::memory().unwrap();
        let put = |id: &str, at: i64, model: &str, usage: Option<&str>, parts: &str| {
            let conn = db.conn();
            conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
            conn.execute(
                "INSERT INTO messages (id, chat_id, role, parts, model, provider_id, usage, created_at)
                 VALUES (?1, 'c', 'assistant', ?2, ?3, 'p', ?4, ?5)",
                rusqlite::params![id, parts, model, usage, at],
            )
            .unwrap();
        };
        let used =
            r#"{"inputTokens":10,"outputTokens":5,"cacheReadTokens":100,"cacheWriteTokens":1}"#;
        let helped = r#"[{"type":"tool","call":{"id":"t","name":"delegate","input":{},"status":"done","meta":{"kind":"helpers","helpers":[
            {"title":"Look","status":"done","model":{"providerId":"p","modelId":"small"},"steps":[],"stepCount":0,
             "usage":{"inputTokens":7,"outputTokens":3,"cacheReadTokens":0,"cacheWriteTokens":0}}]}}}]"#;
        let half = SLOT_MS;
        put("old", 5, "big", Some(used), "[]");
        put("a", 10 * half + 1, "big", Some(used), "[]");
        put("b", 10 * half + 99, "big", Some(used), helped);
        put("c", 11 * half, "big", Some(used), "[]");
        put("d", 11 * half, "big", None, "[]");
        let slots = db.usage_slots(half).unwrap();
        let seen: Vec<_> = slots
            .iter()
            .map(|s| {
                (
                    s.at / half,
                    s.model_id.as_str(),
                    s.replies,
                    s.usage.input_tokens,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [(10, "big", 2, 20), (11, "big", 1, 10), (10, "small", 0, 7)]
        );
        assert_eq!(slots[0].usage.cache_read_tokens, 200);
    }
}
