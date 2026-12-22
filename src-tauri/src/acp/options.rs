use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

const OLD_MODE: &str = "session:mode";
const OLD_MODEL: &str = "session:model";

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentChoice {
    pub value: String,
    pub name: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentOption {
    pub id: String,
    pub name: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub toggle: bool,
    pub value: String,
    pub choices: Vec<AgentChoice>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentCommand {
    pub name: String,
    pub description: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn choice(v: &Value, id: &str, group: Option<&str>) -> Option<AgentChoice> {
    let value = v[id].as_str()?.to_string();
    Some(AgentChoice {
        name: text(&v["name"]).unwrap_or_else(|| value.clone()),
        description: text(&v["description"]),
        group: group.map(str::to_owned),
        value,
    })
}

fn option(v: &Value) -> Option<AgentOption> {
    let id = v["id"].as_str()?.to_string();
    let toggle = v["type"] == "boolean";
    let choices: Vec<AgentChoice> = v["options"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|o| match o["options"].as_array() {
            Some(inner) => {
                let group = o["name"].as_str().or_else(|| o["group"].as_str());
                inner
                    .iter()
                    .filter_map(|c| choice(c, "value", group))
                    .collect()
            }
            None => choice(o, "value", None).into_iter().collect::<Vec<_>>(),
        })
        .collect();
    let value = match &v["currentValue"] {
        Value::Bool(b) => b.to_string(),
        other => other.as_str().unwrap_or_default().to_string(),
    };
    if !toggle && (choices.is_empty() || v["type"].as_str().is_some_and(|t| t != "select")) {
        return None;
    }
    Some(AgentOption {
        name: text(&v["name"]).unwrap_or_else(|| id.clone()),
        description: text(&v["description"]),
        category: text(&v["category"]),
        toggle,
        value,
        choices,
        id,
    })
}

fn old_style(
    list: &Value,
    choice_id: &str,
    current: &Value,
    id: &str,
    name: &str,
    category: &str,
) -> Option<AgentOption> {
    let choices: Vec<AgentChoice> = list
        .as_array()?
        .iter()
        .filter_map(|c| choice(c, choice_id, None))
        .collect();
    if choices.is_empty() {
        return None;
    }
    Some(AgentOption {
        id: id.into(),
        name: name.into(),
        description: None,
        category: Some(category.into()),
        toggle: false,
        value: current.as_str().unwrap_or_default().to_string(),
        choices,
    })
}

pub fn read(setup: &Value) -> Vec<AgentOption> {
    let mut out: Vec<AgentOption> = setup["configOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(option)
        .collect();
    let has = |out: &[AgentOption], c: &str| {
        out.iter()
            .any(|o| o.category.as_deref() == Some(c) || o.id == c)
    };
    if !has(&out, "mode") {
        let m = &setup["modes"];
        out.extend(old_style(
            &m["availableModes"],
            "id",
            &m["currentModeId"],
            OLD_MODE,
            "Mode",
            "mode",
        ));
    }
    if !has(&out, "model") {
        let m = &setup["models"];
        out.extend(old_style(
            &m["availableModels"],
            "modelId",
            &m["currentModelId"],
            OLD_MODEL,
            "Model",
            "model",
        ));
    }
    out
}

pub fn commands(update: &Value) -> Vec<AgentCommand> {
    update["availableCommands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(AgentCommand {
                name: text(&c["name"])?.trim_start_matches('/').to_string(),
                description: text(&c["description"]).unwrap_or_default(),
                hint: text(&c["input"]["hint"]),
            })
        })
        .collect()
}

pub fn is_model(o: &AgentOption) -> bool {
    o.category.as_deref() == Some("model") || (o.category.is_none() && o.id == "model")
}

pub fn accepts(o: &AgentOption, value: &str) -> bool {
    if o.toggle {
        matches!(value, "true" | "false")
    } else {
        o.choices.iter().any(|c| c.value == value)
    }
}

pub fn change(session: &str, o: &AgentOption, value: &str) -> (&'static str, Value) {
    match o.id.as_str() {
        OLD_MODE => (
            "session/set_mode",
            json!({ "sessionId": session, "modeId": value }),
        ),
        OLD_MODEL => (
            "session/set_model",
            json!({ "sessionId": session, "modelId": value }),
        ),
        id if o.toggle => (
            "session/set_config_option",
            json!({
                "sessionId": session, "configId": id, "type": "boolean", "value": value == "true"
            }),
        ),
        id => (
            "session/set_config_option",
            json!({ "sessionId": session, "configId": id, "value": value }),
        ),
    }
}

pub fn after_change(
    current: &[AgentOption],
    reply: &Value,
    id: &str,
    value: &str,
) -> Vec<AgentOption> {
    if reply["configOptions"].is_array() {
        let mut next = read(reply);
        for old in current
            .iter()
            .filter(|o| o.id == OLD_MODE || o.id == OLD_MODEL)
        {
            if !next.iter().any(|o| o.category == old.category) {
                next.push(old.clone());
            }
        }
        return next;
    }
    let mut next = current.to_vec();
    if let Some(o) = next.iter_mut().find(|o| o.id == id) {
        o.value = value.to_string();
    }
    next
}

pub fn mode_changed(current: &mut [AgentOption], mode: &str) {
    if let Some(o) = current
        .iter_mut()
        .find(|o| o.category.as_deref() == Some("mode"))
        && accepts(o, mode)
    {
        o.value = mode.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_new_and_old_settings() {
        let setup = json!({
            "configOptions": [
                { "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "b",
                  "options": [{ "group": "g", "name": "Best", "options": [
                      { "value": "a", "name": "A" }, { "value": "b", "name": "B", "description": "Big" }] }] },
                { "id": "fast", "name": "Fast", "type": "boolean", "currentValue": true },
                { "id": "slider", "name": "Slider", "type": "range", "currentValue": 3, "options": [] }
            ],
            "modes": { "currentModeId": "ask", "availableModes": [{ "id": "ask", "name": "Ask" }] },
            "models": { "currentModelId": "x", "availableModels": [{ "modelId": "x", "name": "X" }] }
        });
        let opts = read(&setup);
        assert_eq!(
            opts.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
            ["model", "fast", OLD_MODE]
        );
        assert_eq!(opts[0].choices[1].group.as_deref(), Some("Best"));
        assert!(opts[1].toggle && opts[1].value == "true");
        assert!(accepts(&opts[0], "a") && !accepts(&opts[0], "c"));

        let (method, params) = change("s", &opts[2], "code");
        assert_eq!(
            (method, &params["modeId"]),
            ("session/set_mode", &json!("code"))
        );
        let (_, params) = change("s", &opts[1], "false");
        assert_eq!(params["value"], json!(false));
        let next = after_change(&opts, &json!({}), "model", "a");
        assert_eq!(next[0].value, "a");
        let next = after_change(
            &opts,
            &json!({ "configOptions": setup["configOptions"] }),
            "model",
            "a",
        );
        assert_eq!(next.len(), 3);
    }

    #[test]
    fn command_names_lose_their_slash() {
        let list = commands(&json!({ "availableCommands": [
            { "name": "/web", "description": "Search", "input": { "hint": "query" } }, { "name": " " }] }));
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].name.as_str(), list[0].hint.as_deref()),
            ("web", Some("query"))
        );
    }
}
