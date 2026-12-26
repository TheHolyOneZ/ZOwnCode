use std::collections::HashMap;

use rusqlite::params;

use super::Db;
use crate::domain::{Effort, ModelCaps, ModelInfo, ModelOverride, ProviderKind};
use crate::error::AppResult;
use crate::util::now_ms;

#[derive(Debug, Clone)]
pub struct ProviderRow {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    pub headers: Vec<(String, String)>,
    pub enabled: bool,
}

fn provider_row(r: &rusqlite::Row) -> rusqlite::Result<ProviderRow> {
    let kind: String = r.get("kind")?;
    let headers: String = r.get("headers")?;
    let map: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&headers).unwrap_or_default();
    Ok(ProviderRow {
        id: r.get("id")?,
        kind: ProviderKind::parse(&kind).unwrap_or(ProviderKind::OpenaiCompat),
        name: r.get("name")?,
        base_url: r.get("base_url")?,
        headers: map.into_iter().collect(),
        enabled: r.get::<_, i64>("enabled")? != 0,
    })
}

impl Db {
    pub fn list_providers(&self) -> AppResult<Vec<ProviderRow>> {
        let conn = self.reader();
        let mut stmt = conn.prepare("SELECT * FROM providers ORDER BY created_at")?;
        let rows = stmt
            .query_map([], provider_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_provider(&self, id: &str) -> AppResult<ProviderRow> {
        Ok(self
            .reader()
            .query_row("SELECT * FROM providers WHERE id = ?1", [id], provider_row)?)
    }

    pub fn upsert_provider(&self, p: &ProviderRow) -> AppResult<()> {
        let headers: std::collections::BTreeMap<_, _> = p.headers.iter().cloned().collect();
        self.conn().execute(
            "INSERT INTO providers(id, kind, name, base_url, headers, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, base_url = excluded.base_url,
                 headers = excluded.headers, enabled = excluded.enabled",
            params![
                p.id,
                p.kind.as_str(),
                p.name,
                p.base_url,
                serde_json::to_string(&headers)?,
                p.enabled as i64,
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn delete_provider(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM providers WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT m.*, p.kind FROM models m JOIN providers p ON p.id = m.provider_id
             WHERE p.enabled = 1 ORDER BY p.created_at, m.position",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let kind: String = r.get("kind")?;
                let caps: String = r.get("caps")?;
                let efforts: String = r.get("efforts")?;
                let price: Option<String> = r.get("price")?;
                let custom: Option<String> = r.get("custom")?;
                let model = ModelInfo {
                    provider_id: r.get("provider_id")?,
                    provider_kind: ProviderKind::parse(&kind).unwrap_or(ProviderKind::OpenaiCompat),
                    model_id: r.get("model_id")?,
                    label: r.get("label")?,
                    context_window: r.get("context_window")?,
                    max_output: r.get("max_output")?,
                    caps: serde_json::from_str::<ModelCaps>(&caps).unwrap_or_default(),
                    efforts: serde_json::from_str::<Vec<Effort>>(&efforts).unwrap_or_default(),
                    price: price.and_then(|p| serde_json::from_str(&p).ok()),
                    custom: None,
                    favorite: r.get::<_, i64>("favorite")? != 0,
                    older: r.get::<_, i64>("older")? != 0,
                    max_context: r.get("max_context")?,
                };
                Ok(model.with_override(custom.and_then(|c| serde_json::from_str(&c).ok())))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn replace_models(&self, provider_id: &str, models: &[ModelInfo]) -> AppResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let kept: HashMap<String, (bool, Option<String>)> = {
            let mut stmt = tx.prepare(
                "SELECT model_id, favorite, custom FROM models
                 WHERE provider_id = ?1 AND (favorite = 1 OR custom IS NOT NULL)",
            )?;
            stmt.query_map([provider_id], |r| {
                Ok((r.get(0)?, (r.get::<_, i64>(1)? != 0, r.get(2)?)))
            })?
            .collect::<Result<_, _>>()?
        };
        tx.execute("DELETE FROM models WHERE provider_id = ?1", [provider_id])?;
        for (i, m) in models.iter().enumerate() {
            let (favorite, custom) = kept.get(&m.model_id).cloned().unwrap_or_default();
            tx.execute(
                "INSERT OR IGNORE INTO models(provider_id, model_id, label, context_window, caps, efforts, favorite,
                     position, max_output, price, custom, older, max_context)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    provider_id,
                    m.model_id,
                    m.label,
                    m.context_window,
                    serde_json::to_string(&m.caps)?,
                    serde_json::to_string(&m.efforts)?,
                    (m.favorite || favorite) as i64,
                    i as i64,
                    m.max_output,
                    m.price.map(|p| serde_json::to_string(&p)).transpose()?,
                    custom,
                    m.older as i64,
                    m.max_context
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_model_label(
        &self,
        provider_id: &str,
        model_id: &str,
        label: &str,
    ) -> AppResult<bool> {
        let changed = self.conn().execute(
            "UPDATE models SET label = ?3 WHERE provider_id = ?1 AND model_id = ?2 AND label <> ?3",
            params![provider_id, model_id, label],
        )?;
        Ok(changed > 0)
    }

    pub fn set_model_context(
        &self,
        provider_id: &str,
        model_id: &str,
        window: i64,
    ) -> AppResult<bool> {
        let changed = self.conn().execute(
            "UPDATE models SET context_window = ?3
             WHERE provider_id = ?1 AND model_id = ?2 AND context_window <> ?3",
            params![provider_id, model_id, window],
        )?;
        Ok(changed > 0)
    }

    pub fn set_model_override(
        &self,
        provider_id: &str,
        model_id: &str,
        custom: Option<&ModelOverride>,
    ) -> AppResult<()> {
        let custom = custom
            .filter(|c| **c != ModelOverride::default())
            .map(serde_json::to_string)
            .transpose()?;
        self.conn().execute(
            "UPDATE models SET custom = ?3 WHERE provider_id = ?1 AND model_id = ?2",
            params![provider_id, model_id, custom],
        )?;
        Ok(())
    }

    pub fn set_model_tools(
        &self,
        provider_id: &str,
        model_id: &str,
        tools: bool,
    ) -> AppResult<bool> {
        let changed = self.conn().execute(
            "UPDATE models SET caps = json_set(caps, '$.tools', json(?3))
             WHERE provider_id = ?1 AND model_id = ?2 AND json_extract(caps, '$.tools') <> ?4",
            params![
                provider_id,
                model_id,
                if tools { "true" } else { "false" },
                tools as i64
            ],
        )?;
        Ok(changed > 0)
    }

    pub fn set_model_favorite(
        &self,
        provider_id: &str,
        model_id: &str,
        fav: bool,
    ) -> AppResult<()> {
        self.conn().execute(
            "UPDATE models SET favorite = ?3 WHERE provider_id = ?1 AND model_id = ?2",
            params![provider_id, model_id, fav as i64],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ModelPrice;

    fn model(id: &str) -> ModelInfo {
        ModelInfo {
            provider_id: "p".into(),
            provider_kind: ProviderKind::OpenaiCompat,
            model_id: id.into(),
            label: id.into(),
            context_window: 32_768,
            max_output: Some(8_192),
            caps: ModelCaps {
                tools: true,
                ..Default::default()
            },
            efforts: vec![Effort::Off, Effort::Xhigh],
            price: Some(ModelPrice {
                input: 0.5,
                output: 1.5,
                cache_read: None,
                cache_write: None,
            }),
            custom: None,
            favorite: false,
            older: false,
            max_context: None,
        }
    }

    #[test]
    fn overrides_and_stars_survive_a_refresh() {
        let db = Db::memory().unwrap();
        db.upsert_provider(&ProviderRow {
            id: "p".into(),
            kind: ProviderKind::OpenaiCompat,
            name: "P".into(),
            base_url: "http://localhost".into(),
            headers: Vec::new(),
            enabled: true,
        })
        .unwrap();
        db.replace_models("p", &[model("a"), model("a"), model("b")])
            .unwrap();
        db.set_model_favorite("p", "a", true).unwrap();
        let custom = ModelOverride {
            context_window: Some(16_000),
            vision: Some(true),
            ..Default::default()
        };
        db.set_model_override("p", "a", Some(&custom)).unwrap();
        assert!(db.set_model_tools("p", "b", false).unwrap());
        assert!(!db.set_model_tools("p", "b", false).unwrap());

        let list = db.list_models().unwrap();
        assert_eq!(list.len(), 2);
        assert!(!list[1].caps.tools);

        db.replace_models("p", &[model("b"), model("a")]).unwrap();
        let list = db.list_models().unwrap();
        let a = list.iter().find(|m| m.model_id == "a").unwrap();
        assert!(a.favorite && a.caps.vision && a.caps.tools);
        assert_eq!((a.context_window, a.max_output), (16_000, Some(8_192)));
        assert_eq!(a.custom.as_ref(), Some(&custom));
        assert_eq!(a.price.unwrap().output, 1.5);
        assert_eq!(a.efforts, vec![Effort::Off, Effort::Xhigh]);

        let mut known = model("a");
        known.max_context = Some(200_000);
        db.replace_models("p", &[known]).unwrap();
        for (wanted, used) in [(150_000, 150_000), (900_000, 200_000)] {
            let custom = ModelOverride {
                context_window: Some(wanted),
                ..Default::default()
            };
            db.set_model_override("p", "a", Some(&custom)).unwrap();
            assert_eq!(db.list_models().unwrap()[0].context_window, used);
        }

        db.set_model_override("p", "a", Some(&ModelOverride::default()))
            .unwrap();
        let list = db.list_models().unwrap();
        assert!(list.iter().all(|m| m.custom.is_none()));
    }
}
