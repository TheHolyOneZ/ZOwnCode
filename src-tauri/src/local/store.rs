use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::gguf;
use super::hardware::{Fit, Hardware};
use super::library;
use crate::error::{AppError, AppResult};

const SITE: &str = "https://huggingface.co";
const FRONT: [&str; 2] = ["unsloth", "ggml-org"];
const KNOWN: &[&str] = &[
    "unsloth",
    "ggml-org",
    "lmstudio-community",
    "bartowski",
    "qwen",
    "google",
    "mistralai",
    "openai",
    "nvidia",
    "liquidai",
    "microsoft",
    "ibm-granite",
    "huggingfacetb",
    "meta-llama",
    "deepseek-ai",
    "openbmb",
    "tencent",
    "allenai",
    "coherelabs",
    "zai-org",
    "moonshotai",
    "bytedance-seed",
    "internlm",
    "baidu",
    "nanbeige",
    "minimaxai",
    "stepfun-ai",
];
const NOT_CHAT: &[&str] = &[
    "embed",
    "rerank",
    "whisper",
    "-asr",
    "tts",
    "ocr",
    "transcribe",
    "reward",
    "guard",
    "-dflash",
    "functiongemma",
    "translate",
    "speculator",
    "speculative",
    "-mtp",
    "-draft",
];
const WORKSPACE: u64 = 1_400 << 20;
const TALK: u64 = 1_500 << 20;
const UNFILTERED: &[&str] = &[
    "abliterat",
    "obliterat",
    "uncensor",
    "heretic",
    "nsfw",
    "unfiltered",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreSort {
    Trending,
    Downloads,
    Newest,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StoreModel {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub size_label: String,
    pub download: u64,
    pub needs: u64,
    pub max_context: u64,
    pub downloads: u64,
    pub trending: f64,
    pub updated: String,
    pub sees: bool,
    pub thinks: bool,
    pub tools: bool,
    pub codes: bool,
    pub license: String,
    pub fit: Fit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteFile {
    pub path: String,
    pub size: u64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Variant {
    pub name: String,
    pub bits: u32,
    pub size: u64,
    pub needs: u64,
    pub files: Vec<RemoteFile>,
    pub fit: Fit,
    pub best: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StoreDetail {
    pub model: StoreModel,
    pub variants: Vec<Variant>,
    #[ts(optional)]
    pub eyes: Option<RemoteFile>,
    pub url: String,
    pub base: Option<String>,
}

fn param_label(id: &str, total: u64) -> String {
    static SIZE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:^|[-_ ])(E?\d+(?:\.\d+)?B)(?:[-_ ]|$)").unwrap());
    if let Some(c) = SIZE.captures(id.rsplit('/').next().unwrap_or(id)) {
        return c[1].to_ascii_uppercase();
    }
    let b = total as f64 / 1e9;
    if b >= 1.0 {
        format!("{}B", b.round())
    } else {
        format!("{}M", (total as f64 / 1e6).round())
    }
}

fn likely_size(params: u64, hw: &Hardware) -> u64 {
    [83, 73]
        .into_iter()
        .map(|percent| params * percent / 100)
        .find(|size| hw.fit(size + WORKSPACE + TALK) == Fit::Fast)
        .unwrap_or(params * 62 / 100)
}

fn parse(m: &Value, hw: &Hardware) -> Option<StoreModel> {
    let id = m["id"].as_str()?;
    let lower = id.to_ascii_lowercase();
    if NOT_CHAT.iter().any(|w| lower.contains(w)) || m["gated"].as_bool() != Some(false) {
        return None;
    }
    let task = m["pipeline_tag"].as_str().unwrap_or("");
    let chat = [
        "",
        "text-generation",
        "image-text-to-text",
        "any-to-any",
        "video-text-to-text",
    ];
    if !chat.contains(&task) {
        return None;
    }
    let g = &m["gguf"];
    let total = g["total"].as_u64().filter(|n| *n >= 300_000_000)?;
    let max_context = g["context_length"].as_u64()?;
    let template = g["chat_template"].as_str().unwrap_or("");
    let tags = || {
        m["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    };
    let download = likely_size(total, hw);
    Some(StoreModel {
        name: library::pretty(id),
        maker: id.split('/').next().unwrap_or("").into(),
        size_label: param_label(id, total),
        download,
        needs: download + WORKSPACE,
        max_context,
        downloads: m["downloads"].as_u64().unwrap_or(0),
        trending: m["trendingScore"].as_f64().unwrap_or(0.0),
        updated: m["lastModified"].as_str().unwrap_or("").into(),
        sees: ["image-text-to-text", "any-to-any"].contains(&task),
        thinks: gguf::thinks(template),
        tools: gguf::calls_tools(template),
        codes: ["coder", "code", "devstral", "codestral", "starcoder"]
            .iter()
            .any(|w| lower.contains(w)),
        license: tags()
            .find_map(|t| t.strip_prefix("license:"))
            .unwrap_or("")
            .into(),
        fit: hw.fit(download + WORKSPACE),
        id: id.into(),
    })
}

fn ask(base: &str, extra: &[(&str, &str)], sort: StoreSort, limit: &str) -> AppResult<url::Url> {
    let mut url = url::Url::parse(&format!("{base}/api/models"))
        .map_err(|e| AppError::internal(e.to_string()))?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("filter", "gguf")
            .append_pair("limit", limit)
            .append_pair(
                "sort",
                match sort {
                    StoreSort::Trending => "trendingScore",
                    StoreSort::Downloads => "downloads",
                    StoreSort::Newest => "createdAt",
                },
            );
        for (k, v) in extra {
            q.append_pair(k, v);
        }
        for field in [
            "gguf",
            "downloads",
            "tags",
            "lastModified",
            "gated",
            "trendingScore",
            "pipeline_tag",
        ] {
            q.append_pair("expand[]", field);
        }
    }
    Ok(url)
}

async fn get(http: &Client, url: url::Url) -> AppResult<Value> {
    let offline = || {
        AppError::network(
            "Couldn't reach Hugging Face, where the models come from. Check your connection and try again.",
        )
    };
    let reply = http
        .get(url)
        .timeout(std::time::Duration::from_secs(25))
        .send()
        .await
        .map_err(|_| offline())?;
    match reply.status().as_u16() {
        200..=299 => reply.json().await.map_err(|_| offline()),
        404 => Err(AppError::not_found("This model isn't online anymore.")),
        401 | 403 => Err(AppError::denied(
            "The maker of this model only shares it with approved accounts.",
        )),
        429 => Err(AppError::network(
            "Hugging Face is asking for a short break. Try again in a minute.",
        )),
        s => Err(AppError::network(format!(
            "Hugging Face answered with {s}."
        ))),
    }
}

fn is_known(maker: &str) -> bool {
    KNOWN.contains(&maker.to_ascii_lowercase().as_str())
}

pub async fn search(
    http: &Client,
    hw: &Hardware,
    query: &str,
    sort: StoreSort,
    everyone: bool,
) -> AppResult<Vec<StoreModel>> {
    search_at(SITE, http, hw, query, sort, everyone).await
}

async fn search_at(
    base: &str,
    http: &Client,
    hw: &Hardware,
    query: &str,
    sort: StoreSort,
    everyone: bool,
) -> AppResult<Vec<StoreModel>> {
    let query = query.trim();
    let mut asks = Vec::new();
    if everyone || !query.is_empty() {
        let mut extra = Vec::new();
        if !query.is_empty() {
            extra.push(("search", query));
        }
        asks.push(ask(base, &extra, sort, "100")?);
    }
    if !everyone {
        for maker in FRONT {
            let mut extra = vec![("author", maker)];
            if !query.is_empty() {
                extra.push(("search", query));
            }
            asks.push(ask(base, &extra, sort, "80")?);
        }
    }
    let replies = futures_util::future::join_all(asks.into_iter().map(|u| get(http, u))).await;
    if replies.iter().all(Result::is_err) {
        return Err(replies
            .into_iter()
            .find_map(Result::err)
            .unwrap_or_else(|| AppError::network("Nothing came back.")));
    }
    let mut out: Vec<StoreModel> = Vec::new();
    for m in replies
        .iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
    {
        let Some(model) = parse(m, hw) else { continue };
        let lower = model.id.to_ascii_lowercase();
        if !everyone && (!is_known(&model.maker) || UNFILTERED.iter().any(|w| lower.contains(w))) {
            continue;
        }
        out.push(model);
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.downloads));
    let mut seen = HashSet::new();
    out.retain(|m| {
        seen.insert(if everyone {
            m.id.to_ascii_lowercase()
        } else {
            m.name.to_ascii_lowercase()
        })
    });
    match sort {
        StoreSort::Trending => out.sort_by(|a, b| b.trending.total_cmp(&a.trending)),
        StoreSort::Downloads => out.sort_by_key(|m| std::cmp::Reverse(m.downloads)),
        StoreSort::Newest => out.sort_by(|a, b| b.updated.cmp(&a.updated)),
    }
    Ok(out)
}

pub fn valid_repo(id: &str) -> AppResult<()> {
    let ok = id.split('/').count() == 2
        && id.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ['-', '_', '.'].contains(&c))
        });
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid("This isn't a model name."))
    }
}

pub async fn detail(http: &Client, hw: &Hardware, id: &str) -> AppResult<StoreDetail> {
    valid_repo(id)?;
    let info = url::Url::parse(&format!("{SITE}/api/models/{id}"))
        .map_err(|e| AppError::internal(e.to_string()))?;
    let tree = url::Url::parse(&format!("{SITE}/api/models/{id}/tree/main?recursive=true"))
        .map_err(|e| AppError::internal(e.to_string()))?;
    let (info, tree) = tokio::try_join!(get(http, info), get(http, tree))?;
    let model = parse(&info, hw)
        .ok_or_else(|| AppError::invalid("This isn't a chat model that can run here."))?;
    let (mut variants, eyes) = sort_files(&tree);
    let extra = WORKSPACE + eyes.as_ref().map_or(0, |e| e.size);
    rate(&mut variants, hw, extra);
    if variants.is_empty() {
        return Err(AppError::invalid("There are no model files in here."));
    }
    Ok(StoreDetail {
        url: format!("{SITE}/{id}"),
        base: info["cardData"]["base_model"][0]
            .as_str()
            .or_else(|| info["cardData"]["base_model"].as_str())
            .map(str::to_owned),
        model,
        variants,
        eyes,
    })
}

pub async fn remote_file(http: &Client, repo: &str, path: &str) -> AppResult<RemoteFile> {
    valid_repo(repo)?;
    let mut url = url::Url::parse(SITE).map_err(|e| AppError::internal(e.to_string()))?;
    let folder = path.rsplit_once('/').map_or("", |(d, _)| d);
    url.path_segments_mut()
        .map_err(|()| AppError::internal("bad address"))?
        .extend(["api", "models"])
        .extend(repo.split('/'))
        .extend(["tree", "main"])
        .extend(folder.split('/').filter(|s| !s.is_empty()));
    let tree = get(http, url).await?;
    let file = tree
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["path"].as_str() == Some(path))
        .ok_or_else(|| AppError::not_found(format!("{path} isn't online anymore.")))?;
    Ok(RemoteFile {
        path: path.to_string(),
        size: file["size"].as_u64().unwrap_or(0),
        sha256: file["lfs"]["oid"].as_str().map(str::to_owned),
        repo: Some(repo.to_string()),
    })
}

pub fn file_url(repo: &str, path: &str) -> String {
    let mut url = url::Url::parse(SITE).expect("the site's address is fixed");
    if let Ok(mut parts) = url.path_segments_mut() {
        parts
            .extend(repo.split('/'))
            .extend(["resolve", "main"])
            .extend(path.split('/'));
    }
    url.to_string()
}

fn sort_files(tree: &Value) -> (Vec<Variant>, Option<RemoteFile>) {
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-\d{5}-of-\d{5}$").unwrap());
    static QUANT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|[-_.])((?:UD-)?(?:I?Q\d\w*|TQ\d\w*|BF16|F16|F32))$").unwrap()
    });
    let mut groups: BTreeMap<String, Vec<RemoteFile>> = BTreeMap::new();
    let mut eyes: Vec<RemoteFile> = Vec::new();
    for f in tree.as_array().into_iter().flatten() {
        let Some(path) = f["path"].as_str().filter(|p| p.ends_with(".gguf")) else {
            continue;
        };
        let lower = path.to_ascii_lowercase();
        let name = lower.rsplit('/').next().unwrap_or("");
        let file = RemoteFile {
            path: path.into(),
            size: f["size"].as_u64().unwrap_or(0),
            sha256: f["lfs"]["oid"].as_str().map(str::to_owned),
            repo: None,
        };
        if name.starts_with("mmproj") {
            eyes.push(file);
            continue;
        }
        if ["mtp-", "dflash", "eagle", "imatrix"]
            .iter()
            .any(|w| name.starts_with(w) || lower.contains(&format!("{w}/")))
            || name.contains("imatrix")
            || lower.starts_with("mtp/")
        {
            continue;
        }
        let stem = path.trim_end_matches(".gguf");
        let stem = PART.replace(stem.rsplit('/').next().unwrap_or(stem), "");
        if let Some(q) = QUANT.captures(&stem) {
            groups
                .entry(q[1].to_ascii_uppercase())
                .or_default()
                .push(file);
        }
    }
    let mut out: Vec<Variant> = groups
        .into_iter()
        .map(|(name, mut files)| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            Variant {
                bits: bits(&name),
                size: files.iter().map(|f| f.size).sum(),
                needs: 0,
                fit: Fit::TooBig,
                best: false,
                files,
                name,
            }
        })
        .collect();
    out.sort_by_key(|v| v.size);
    let rank = |f: &RemoteFile| {
        let l = f.path.to_ascii_lowercase();
        ["q8_0", "-f16", "bf16"]
            .iter()
            .position(|k| l.contains(k))
            .unwrap_or(9)
    };
    eyes.sort_by_key(rank);
    (out, eyes.into_iter().next())
}

fn bits(name: &str) -> u32 {
    if name.contains("F32") {
        return 32;
    }
    if name.contains("F16") {
        return 16;
    }
    name.chars().find_map(|c| c.to_digit(10)).unwrap_or(4)
}

fn rate(variants: &mut [Variant], hw: &Hardware, extra: u64) {
    for v in variants.iter_mut() {
        v.needs = v.size + extra;
        v.fit = hw.fit(v.needs);
    }
    let roomy = variants
        .iter()
        .enumerate()
        .filter(|(_, v)| (4..=6).contains(&v.bits))
        .filter(|(_, v)| hw.fit(v.size + extra + TALK) == Fit::Fast)
        .max_by_key(|(_, v)| v.size)
        .map(|(i, _)| i);
    match roomy.and_then(|i| variants.get_mut(i)) {
        Some(v) => v.best = true,
        None => mark_best(variants),
    }
}

fn mark_best(variants: &mut [Variant]) {
    let pick = |fit: Fit, bits: std::ops::RangeInclusive<u32>, biggest: bool| {
        let fits = variants
            .iter()
            .enumerate()
            .filter(|(_, v)| v.fit == fit && bits.contains(&v.bits));
        if biggest {
            fits.max_by_key(|(_, v)| v.size).map(|(i, _)| i)
        } else {
            fits.min_by_key(|(_, v)| (!v.name.contains("K_M"), !v.name.contains("K_XL"), v.size))
                .map(|(i, _)| i)
        }
    };
    let best = pick(Fit::Fast, 4..=6, true)
        .or_else(|| pick(Fit::Fast, 3..=3, true))
        .or_else(|| pick(Fit::Slow, 4..=4, false))
        .or_else(|| pick(Fit::Slow, 2..=3, true))
        .or_else(|| pick(Fit::Fast, 1..=32, true))
        .or_else(|| pick(Fit::Slow, 1..=32, false));
    if let Some(v) = best.and_then(|i| variants.get_mut(i)) {
        v.best = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::hardware::tests::card;
    use serde_json::json;

    fn file(path: &str, gb: f64) -> Value {
        json!({ "path": path, "size": (gb * 1e9) as u64, "lfs": { "oid": "ab" } })
    }

    #[test]
    fn files_become_choices_and_the_best_one_is_marked() {
        let tree = json!([
            file("Q-9B-Q4_K_M.gguf", 5.6),
            file("Q-9B-UD-Q6_K_XL.gguf", 7.9),
            file("Q-9B-Q8_0.gguf", 9.6),
            file("Q-9B-BF16.gguf", 18.0),
            file("mmproj-BF16.gguf", 0.9),
            file("mmproj-F16.gguf", 0.9),
            file("MTP/mtp-Q-9B-Q8_0.gguf", 0.4),
            file("dflash/dflash-Q-9B-Q8_0.gguf", 0.4),
            file("imatrix_unsloth.gguf", 0.1),
            file("README.md", 0.0),
        ]);
        let pc = card(12, 32);
        let (mut v, eyes) = sort_files(&tree);
        rate(&mut v, &pc, WORKSPACE);
        let names: Vec<_> = v.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Q4_K_M", "UD-Q6_K_XL", "Q8_0", "BF16"]);
        assert_eq!(v.iter().find(|x| x.best).unwrap().name, "UD-Q6_K_XL");
        rate(&mut v, &pc, WORKSPACE + (1 << 30));
        assert!(v[0].best);
        assert_eq!(eyes.unwrap().path, "mmproj-F16.gguf");
    }

    #[test]
    fn parts_belong_together_and_big_models_get_a_middle_size() {
        let tree = json!([
            file("UD-Q4_K_M/Q-35B-UD-Q4_K_M-00001-of-00002.gguf", 12.0),
            file("UD-Q4_K_M/Q-35B-UD-Q4_K_M-00002-of-00002.gguf", 9.0),
            file("Q-35B-UD-Q2_K_XL.gguf", 13.0),
            file("Q-35B-Q8_0.gguf", 60.0),
        ]);
        let pc = card(12, 32);
        let (mut v, _) = sort_files(&tree);
        rate(&mut v, &pc, WORKSPACE);
        let best = v.iter().find(|x| x.best).unwrap();
        assert_eq!((best.name.as_str(), best.files.len()), ("UD-Q4_K_M", 2));
        assert_eq!(v.last().unwrap().fit, Fit::TooBig);
    }

    #[test]
    fn a_listing_is_read_and_other_kinds_are_left_out() {
        let pc = card(12, 32);
        let m = json!({
            "id": "unsloth/Qwen3.5-9B-GGUF", "gated": false, "downloads": 12,
            "pipeline_tag": "image-text-to-text", "tags": ["license:apache-2.0"],
            "gguf": { "total": 9_000_000_000_u64, "context_length": 262_144,
                      "chat_template": "{% if tools %}{% if enable_thinking %}" }
        });
        let got = parse(&m, &pc).unwrap();
        assert_eq!(
            (got.name.as_str(), got.size_label.as_str()),
            ("Qwen3.5 9B", "9B")
        );
        assert!(got.sees && got.thinks && got.tools && got.fit == Fit::Fast);
        assert_eq!(got.license, "apache-2.0");
        for (k, v) in [
            ("id", json!("x/Qwen3-Embedding-8B-GGUF")),
            ("pipeline_tag", json!("text-to-image")),
            ("gated", json!("manual")),
        ] {
            let mut other = m.clone();
            other[k] = v;
            assert!(parse(&other, &pc).is_none(), "{k}");
        }
    }

    #[test]
    fn addresses_are_safe() {
        assert!(valid_repo("unsloth/Qwen3.5-4B-GGUF").is_ok());
        for bad in ["x", "../x", "a/b/c", "a/b?x=1", "a/ b", ".a/b", ""] {
            assert!(valid_repo(bad).is_err(), "{bad}");
        }
        assert_eq!(
            file_url("a/b", "Q4 x/m#1.gguf"),
            "https://huggingface.co/a/b/resolve/main/Q4%20x/m%231.gguf"
        );
    }
}

#[cfg(test)]
mod live {
    use super::*;
    use crate::local::hardware::tests::card;

    fn line(m: &StoreModel) -> String {
        format!(
            "{:<34} {:<6} {:>5.1} GB {:<7} trend {:>4} down {:>8} {}{}{}{} {} [{}]",
            m.name,
            m.size_label,
            m.download as f64 / 1e9,
            format!("{:?}", m.fit),
            m.trending,
            m.downloads,
            if m.sees { "V" } else { "-" },
            if m.thinks { "R" } else { "-" },
            if m.tools { "T" } else { "-" },
            if m.codes { "C" } else { "-" },
            m.license,
            m.id
        )
    }

    #[tokio::test]
    #[ignore = "asks the real Hugging Face"]
    async fn the_real_store_answers() {
        let http = Client::new();
        let pc = card(12, 32);
        for (query, everyone) in [("", false), ("qwen coder", false), ("qwen3.5 9b", true)] {
            let all = search(&http, &pc, query, StoreSort::Trending, everyone)
                .await
                .unwrap();
            eprintln!("== {query:?} {everyone}: {}", all.len());
            for m in all.iter().take(34) {
                eprintln!("{}", line(m));
            }
        }
        for id in [
            "unsloth/Qwen3.5-9B-GGUF",
            "unsloth/gemma-4-12B-it-GGUF",
            "unsloth/gpt-oss-20b-GGUF",
        ] {
            match detail(&http, &pc, id).await {
                Err(e) => eprintln!("{id}: {}", e.message),
                Ok(d) => {
                    eprintln!("== {} base {:?} eyes {:?}", d.model.name, d.base, d.eyes);
                    for v in d.variants {
                        eprintln!(
                            "  {:<14} {} bit {:>5.1} GB {:?} {} {}",
                            v.name,
                            v.bits,
                            v.size as f64 / 1e9,
                            v.fit,
                            v.files.len(),
                            if v.best { "BEST" } else { "" }
                        );
                    }
                }
            }
        }
    }
}
