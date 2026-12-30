use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use super::St;
use super::checks::{DECLINED, RULE};
use super::files::{aside, find_text};
use crate::domain::Project;
use crate::error::AppResult;
use crate::lsp::Spot;

const MOST: usize = 80;
const PREVIEW: usize = 160;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SymbolPlace {
    pub path: String,
    pub name: String,
    pub line: u32,
    pub column: u32,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SymbolFound {
    pub word: String,
    pub places: Vec<SymbolPlace>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

const FAMILIES: [&[&str]; 9] = [
    &[
        "ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "vue", "svelte", "astro",
    ],
    &["py", "pyi"],
    &["rs"],
    &["go"],
    &["c", "h", "cc", "cpp", "cxx", "hpp", "hh", "m", "mm"],
    &["java", "kt", "kts", "scala", "groovy"],
    &["css", "scss", "sass", "less", "html", "htm"],
    &["rb", "erb"],
    &["sh", "bash", "zsh", "fish"],
];

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn family(ext: &str) -> Vec<&str> {
    FAMILIES
        .iter()
        .find(|f| f.contains(&ext))
        .map_or_else(|| vec![ext], |f| f.to_vec())
}

fn word_at(text: &str, line: u32, column: u32, dashes: bool) -> Option<String> {
    let l = text.lines().nth(line.checked_sub(1)? as usize)?;
    let ok = |c: char| c.is_alphanumeric() || c == '_' || c == '$' || (dashes && c == '-');
    let mut units = 0;
    let chars: Vec<(usize, char)> = l
        .chars()
        .map(|c| {
            let at = units;
            units += c.len_utf16();
            (at, c)
        })
        .collect();
    let at = (column.max(1) - 1) as usize;
    let mut i = chars
        .iter()
        .position(|(u, _)| *u >= at)
        .unwrap_or(chars.len());
    if i >= chars.len() || !ok(chars[i].1) {
        i = i.checked_sub(1)?;
    }
    if !ok(chars.get(i)?.1) {
        return None;
    }
    let from = (0..=i).rev().take_while(|k| ok(chars[*k].1)).last()?;
    let to = (i..chars.len()).take_while(|k| ok(chars[*k].1)).last()?;
    let word: String = chars[from..=to].iter().map(|(_, c)| c).collect();
    let word = word.trim_matches('-').to_string();
    (!word.is_empty() && !word.chars().all(|c| c.is_ascii_digit())).then_some(word)
}

fn defines(ext: &str, word: &str) -> String {
    let n = regex::escape(word);
    let all: Vec<String> = match ext {
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" | "vue" | "svelte"
        | "astro" => vec![
            format!(
                r"\b(?:function\*?|class|interface|type|enum|const|let|var|namespace)\s+{n}(?:[^\w$]|$)"
            ),
            format!(
                r"^\s*(?:(?:public|private|protected|static|async|readonly|override|get|set)\s+)*{n}\s*(?:<[^>]*>)?\([^;]*\)\s*(?::[^;{{]+)?\{{"
            ),
            format!(
                r"^\s*{n}\s*[:=]\s*(?:async\s*)?(?:function\b|(?:\([^)]*\)|[\w$]+)\s*(?::[^=]+)?=>)"
            ),
        ],
        "py" | "pyi" => vec![
            format!(r"^\s*(?:async\s+)?(?:def|class)\s+{n}\b"),
            format!(r"^{n}\s*(?::[^=]+)?=[^=]"),
        ],
        "rs" => vec![
            format!(r"\b(?:fn|struct|enum|trait|type|const|static|mod|union)\s+(?:mut\s+)?{n}\b"),
            format!(r"\bmacro_rules!\s+{n}\b"),
        ],
        "go" => vec![
            format!(r"^func\s+(?:\([^)]*\)\s*)?{n}\b"),
            format!(r"^\s*(?:type|var|const)\s+{n}\b"),
            format!(r"^\s+{n}\s+(?:struct|interface|func)\b"),
        ],
        "css" | "scss" | "sass" | "less" | "html" | "htm" => vec![
            format!(r"[.#]{n}(?:[^\w-][^;{{]*)?\{{"),
            format!(r"^\s*--{n}\s*:"),
            format!(r"@(?:mixin|keyframes|function)\s+{n}\b"),
        ],
        "sh" | "bash" | "zsh" | "fish" => vec![
            format!(r"^\s*(?:function\s+)?{n}\s*\(\)"),
            format!(r"^\s*function\s+{n}\b"),
            format!(r"^\s*(?:export\s+|local\s+|readonly\s+)*{n}="),
        ],
        _ => vec![
            format!(
                r"\b(?:class|struct|enum|union|interface|trait|protocol|object|record|func|fun|fn|def|module|namespace|typedef|extension|mixin)\s+(?:self\.)?{n}\b"
            ),
            format!(r"^\s*#\s*define\s+{n}\b"),
            format!(r"^[\w:<>,*&\[\]\s]*[\w>*&\]]\s+[*&]?(?:\w+::)*{n}\s*\([^;]*$"),
        ],
    };
    all.join("|")
}

fn column_of(line: &str, word: &str) -> u32 {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let at = line
        .match_indices(word)
        .map(|(i, _)| i)
        .find(|i| {
            !line[..*i].chars().next_back().is_some_and(part)
                && !line[i + word.len()..].chars().next().is_some_and(part)
        })
        .unwrap_or(0);
    line[..at].encode_utf16().count() as u32 + 1
}

fn by_text(root: &Path, file: &Path, word: &str, uses: bool) -> AppResult<Vec<SymbolPlace>> {
    let own = ext(file);
    let kin = family(&own);
    let pattern = if uses {
        format!(r"(?:^|[^\w$]){}(?:[^\w$]|$)", regex::escape(word))
    } else {
        defines(&own, word)
    };
    let find = |pattern: &str, kin: &[&str]| -> AppResult<Vec<SymbolPlace>> {
        let mut out = Vec::new();
        for f in find_text(root, pattern, true, true)?.files {
            let path = PathBuf::from(&f.path);
            if !kin.contains(&ext(&path).as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for h in f.hits {
                let line = lines.get(h.line.saturating_sub(1) as usize);
                let line = line.copied().unwrap_or_default();
                out.push(SymbolPlace {
                    path: f.path.clone(),
                    name: f.name.clone(),
                    line: h.line,
                    column: column_of(line, word),
                    text: line.trim().chars().take(PREVIEW).collect(),
                });
            }
        }
        out.sort_by_key(|p| {
            (
                Path::new(&p.path) != file,
                p.name.matches('/').count(),
                p.name.clone(),
                p.line,
            )
        });
        out.truncate(MOST);
        Ok(out)
    };
    let found = find(&pattern, &kin)?;
    if !found.is_empty() || uses {
        return Ok(found);
    }
    find(&defines("css", word), FAMILIES[6])
}

fn shown(root: &Path, s: &Spot, own: (&Path, &str)) -> SymbolPlace {
    let text = if s.path == own.0 {
        own.1.to_string()
    } else {
        std::fs::read_to_string(&s.path).unwrap_or_default()
    };
    SymbolPlace {
        name: s
            .path
            .strip_prefix(root)
            .unwrap_or(&s.path)
            .to_string_lossy()
            .replace('\\', "/"),
        path: s.path.to_string_lossy().into_owned(),
        line: s.line,
        column: s.column,
        text: text
            .lines()
            .nth(s.line.saturating_sub(1) as usize)
            .unwrap_or_default()
            .trim()
            .chars()
            .take(PREVIEW)
            .collect(),
    }
}

fn project_of(list: Vec<Project>, file: &Path) -> Option<Project> {
    list.into_iter()
        .filter(|p| file.starts_with(&p.path))
        .max_by_key(|p| p.path.len())
}

#[tauri::command]
pub async fn find_symbol(
    state: St<'_>,
    path: String,
    text: String,
    line: u32,
    column: u32,
    uses: bool,
) -> AppResult<SymbolFound> {
    let file = dunce::canonicalize(&path)?;
    let styles = FAMILIES[6].contains(&ext(&file).as_str());
    let word = word_at(&text, line, column, styles)
        .or_else(|| word_at(&text, line, column, true))
        .unwrap_or_default();
    let mut out = SymbolFound {
        word: word.clone(),
        places: Vec::new(),
        by: None,
        offer: None,
        project_id: None,
    };
    if word.is_empty() {
        return Ok(out);
    }
    let project = project_of(state.db.list_projects()?, &file);
    let root = project.as_ref().map_or_else(
        || file.parent().unwrap_or(&file).to_path_buf(),
        |p| PathBuf::from(&p.path),
    );
    if let Some(p) = &project
        && let Some(tool) = state.lsp.offers(&root, &file)
    {
        let ids = std::slice::from_ref(&p.id);
        if !state.db.approval_prefixes(ids, RULE)?.is_empty() {
            let found = state
                .lsp
                .places(&root, &file, &text, (line, column), uses)
                .await;
            if let Some((name, list)) = found
                && !list.is_empty()
            {
                out.by = Some(name.to_string());
                let own = (file.as_path(), text.as_str());
                out.places = list
                    .iter()
                    .take(MOST)
                    .map(|s| shown(&root, s, own))
                    .collect();
                return Ok(out);
            }
        } else {
            let declined: Vec<String> = state.db.get_setting(DECLINED)?.unwrap_or_default();
            if !declined.contains(&p.id) {
                out.offer = Some(tool.to_string());
                out.project_id = Some(p.id.clone());
            }
        }
    }
    let wide = text
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .is_some_and(|l| l.contains('-'));
    out.places = aside(move || {
        let found = by_text(&root, &file, &word, uses)?;
        if !found.is_empty() || !wide {
            return Ok(found);
        }
        match word_at(&text, line, column, true) {
            Some(long) if long != word => by_text(&root, &file, &long, uses),
            _ => Ok(found),
        }
    })
    .await?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_word_under_the_mouse() {
        let text = "let größe = sum(a, $b);\n<p class=\"card-big x\">😀 name</p>";
        assert_eq!(word_at(text, 1, 6, false).as_deref(), Some("größe"));
        assert_eq!(word_at(text, 1, 10, false).as_deref(), Some("größe"));
        assert_eq!(word_at(text, 1, 21, false).as_deref(), Some("$b"));
        assert_eq!(word_at(text, 2, 13, false).as_deref(), Some("card"));
        assert_eq!(word_at(text, 2, 13, true).as_deref(), Some("card-big"));
        assert_eq!(word_at(text, 2, 26, false).as_deref(), Some("name"));
        assert_eq!(word_at(text, 1, 12, false), None);
        assert_eq!(word_at(text, 9, 1, false), None);
    }

    #[test]
    fn finds_definitions_without_a_language_tool() {
        let dir = std::env::temp_dir().join(format!("zown-jump-{}", crate::util::new_id()));
        let put = |name: &str, text: &str| {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        };
        put(
            "src/price.ts",
            "import x from 'y';\nexport function total(a: number) {\n  return a;\n}\nexport const Total = 1;\nclass Cart {\n  async sum(list: number[]): Promise<number> {\n    return total(1);\n  }\n  add = (a) => a;\n}\n",
        );
        put(
            "src/use.tsx",
            "const n = total(3); // function totals\nconst c = new Cart(); c.sum([]); <p className=\"card-big\" />\n",
        );
        put(
            "style.css",
            ".card { color: red }\n.card-big:hover { top: 0 }\n:root { --gap: 1px }\n",
        );
        put("a.py", "def total(a):\n    pass\n\nLIMIT: int = 3\n");
        put(
            "lib.rs",
            "pub struct Tide;\nimpl Tide {\n    pub async fn next(&self) {}\n}\n",
        );
        put("m.go", "func (c *Cart) Sum(a int) int {\n}\n");
        put("m.c", "static int add_up(int a,\n");
        let root = dunce::canonicalize(&dir).unwrap();
        let find = |from: &str, word: &str, uses: bool| -> Vec<(String, u32, u32)> {
            by_text(&root, &root.join(from), word, uses)
                .unwrap()
                .into_iter()
                .map(|p| (p.name, p.line, p.column))
                .collect()
        };
        let at = |n: &str, l, c| vec![(n.to_string(), l, c)];
        assert_eq!(
            find("src/use.tsx", "total", false),
            at("src/price.ts", 2, 17)
        );
        assert_eq!(find("src/use.tsx", "Cart", false), at("src/price.ts", 6, 7));
        assert_eq!(find("src/use.tsx", "sum", false), at("src/price.ts", 7, 9));
        assert_eq!(
            find("src/price.ts", "add", false),
            at("src/price.ts", 10, 3)
        );
        assert_eq!(
            find("src/use.tsx", "card-big", false),
            at("style.css", 2, 2)
        );
        assert_eq!(find("a.py", "total", false), at("a.py", 1, 5));
        assert_eq!(find("a.py", "LIMIT", false), at("a.py", 4, 1));
        assert_eq!(find("lib.rs", "next", false), at("lib.rs", 3, 18));
        assert_eq!(find("m.go", "Sum", false), at("m.go", 1, 16));
        assert_eq!(find("m.c", "add_up", false), at("m.c", 1, 12));
        let uses = find("src/price.ts", "total", true);
        assert_eq!(
            uses,
            [
                ("src/price.ts".into(), 2, 17),
                ("src/price.ts".into(), 8, 12),
                ("src/use.tsx".into(), 1, 11)
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
