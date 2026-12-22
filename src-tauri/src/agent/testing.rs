use std::path::Path;

use serde_json::Value;

const SCRIPTS: [&str; 8] = [
    "test",
    "test:ci",
    "test:run",
    "test:unit",
    "check",
    "typecheck",
    "lint",
    "build",
];

fn runner(dir: &Path, manifest: &Value) -> &'static str {
    let named = manifest["packageManager"].as_str().unwrap_or_default();
    let has = |f: &str| dir.join(f).is_file();
    if named.starts_with("pnpm") || has("pnpm-lock.yaml") {
        "pnpm"
    } else if named.starts_with("yarn") || has("yarn.lock") {
        "yarn"
    } else if named.starts_with("bun") || has("bun.lock") || has("bun.lockb") {
        "bun"
    } else {
        "npm"
    }
}

fn node(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let manifest: Value = serde_json::from_str(&raw).ok()?;
    let run = runner(dir, &manifest);
    for name in SCRIPTS {
        let Some(script) = manifest["scripts"][name].as_str() else {
            continue;
        };
        if script.contains("no test specified") {
            continue;
        }
        let once = if script.contains("react-scripts test") {
            Some("--watchAll=false")
        } else if script.starts_with("ng test") {
            Some("--watch=false")
        } else if script.contains("--watch") {
            continue;
        } else {
            None
        };
        let base = format!("{run} run {name}");
        return Some(match once {
            Some(flag) if run == "npm" => format!("{base} -- {flag}"),
            Some(flag) => format!("{base} {flag}"),
            None => base,
        });
    }
    None
}

fn python(dir: &Path) -> Option<String> {
    let has = |f: &str| dir.join(f).exists();
    let project = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap_or_default();
    let tested = has("pytest.ini")
        || has("conftest.py")
        || project.contains("pytest")
        || ((has("tests") || has("test"))
            && (!project.is_empty() || has("setup.py") || has("requirements.txt")));
    if !tested {
        return None;
    }
    let own = if cfg!(windows) {
        ".venv\\Scripts\\python.exe"
    } else {
        ".venv/bin/python"
    };
    Some(if has("uv.lock") {
        "uv run pytest".into()
    } else if has("poetry.lock") {
        "poetry run pytest".into()
    } else if has(own) {
        format!("{own} -m pytest")
    } else if cfg!(windows) {
        "python -m pytest".into()
    } else {
        "python3 -m pytest".into()
    })
}

fn makefile(dir: &Path) -> Option<String> {
    let find = |file: &str, tool: &str| {
        let text = std::fs::read_to_string(dir.join(file)).ok()?;
        ["test", "check"]
            .iter()
            .find(|t| text.lines().any(|l| l.starts_with(&format!("{t}:"))))
            .map(|t| format!("{tool} {t}"))
    };
    find("justfile", "just")
        .or_else(|| find("Makefile", "make"))
        .or_else(|| find("makefile", "make"))
}

fn has_file(dir: &Path, ends: &[&str]) -> bool {
    std::fs::read_dir(dir).is_ok_and(|d| {
        d.filter_map(Result::ok).any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            ends.iter().any(|x| name.ends_with(x))
        })
    })
}

pub fn find(dir: &Path) -> Option<String> {
    let has = |f: &str| dir.join(f).is_file();
    let wrapper = |unix: &str, windows: &str, plain: &str| {
        let own = if cfg!(windows) { windows } else { unix };
        if has(own.trim_start_matches("./").trim_start_matches(".\\")) {
            own.to_string()
        } else {
            plain.to_string()
        }
    };
    if let Some(found) = node(dir) {
        return Some(found);
    }
    if has("Cargo.toml") {
        return Some("cargo test".into());
    }
    if has("go.mod") {
        return Some("go test ./...".into());
    }
    if let Some(found) = python(dir) {
        return Some(found);
    }
    if has("deno.json") || has("deno.jsonc") {
        return Some("deno test".into());
    }
    if has_file(dir, &[".sln", ".slnx", ".csproj", ".fsproj"]) {
        return Some("dotnet test".into());
    }
    if has("pom.xml") {
        return Some(format!(
            "{} -q test",
            wrapper("./mvnw", ".\\mvnw.cmd", "mvn")
        ));
    }
    if has("build.gradle") || has("build.gradle.kts") {
        return Some(format!(
            "{} test",
            wrapper("./gradlew", ".\\gradlew.bat", "gradle")
        ));
    }
    if has("mix.exs") {
        return Some("mix test".into());
    }
    if has("Gemfile") && dir.join("spec").is_dir() {
        return Some("bundle exec rspec".into());
    }
    if has("Package.swift") {
        return Some("swift test".into());
    }
    if has("pubspec.yaml") {
        let flutter = std::fs::read_to_string(dir.join("pubspec.yaml"))
            .is_ok_and(|t| t.contains("sdk: flutter"));
        return Some(if flutter { "flutter test" } else { "dart test" }.into());
    }
    if let Ok(raw) = std::fs::read_to_string(dir.join("composer.json"))
        && serde_json::from_str::<Value>(&raw).is_ok_and(|v| v["scripts"].get("test").is_some())
    {
        return Some("composer test".into());
    }
    makefile(dir).or_else(|| {
        has("src-tauri/Cargo.toml")
            .then(|| "cargo test --manifest-path src-tauri/Cargo.toml".to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(files: &[(&str, &str)]) -> Option<String> {
        let dir = std::env::temp_dir().join(format!("zown-tests-{}", crate::util::new_id()));
        for (name, text) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        let out = find(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    #[test]
    fn finds_the_usual_test_commands() {
        let node = |scripts: &str| format!("{{\"scripts\":{{{scripts}}}}}");
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            found(&[
                ("package.json", &node("\"test\":\"vitest run\"")),
                ("pnpm-lock.yaml", "")
            ]),
            some("pnpm run test")
        );
        assert_eq!(
            found(&[(
                "package.json",
                &node(
                    "\"test\":\"echo \\\"Error: no test specified\\\" && exit 1\",\"lint\":\"eslint\""
                )
            )]),
            some("npm run lint")
        );
        assert_eq!(
            found(&[(
                "package.json",
                &node("\"test\":\"vitest --watch\",\"test:run\":\"vitest run\"")
            )]),
            some("npm run test:run")
        );
        assert_eq!(
            found(&[("package.json", &node("\"test\":\"react-scripts test\""))]),
            some("npm run test -- --watchAll=false")
        );
        assert_eq!(
            found(&[("package.json", "{}"), ("Cargo.toml", "")]),
            some("cargo test")
        );
        assert_eq!(
            found(&[("pyproject.toml", "[tool.pytest]"), ("uv.lock", "")]),
            some("uv run pytest")
        );
        assert_eq!(
            found(&[("Makefile", "all:\n\ntest: all\n")]),
            some("make test")
        );
        assert_eq!(found(&[("readme.md", "")]), None);
    }
}
