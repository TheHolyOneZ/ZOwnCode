use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use ts_rs::TS;

use crate::error::{AppError, AppResult};

const MAX_IMAGE: u64 = 5 * 1024 * 1024;
const MAX_TEXT: usize = 200 * 1024;
const DROP_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Attachment {
    Image {
        name: String,
        #[serde(rename = "mediaType")]
        media_type: String,
        data: String,
        #[ts(type = "number")]
        size: u64,
    },
    File {
        name: String,
        content: String,
        #[ts(type = "number")]
        size: u64,
        truncated: bool,
    },
    Folder {
        name: String,
        path: String,
    },
    Skipped {
        name: String,
        reason: String,
    },
}

#[derive(Default)]
pub struct Dropped(Mutex<HashMap<PathBuf, Instant>>);

impl Dropped {
    pub fn record(&self, paths: &[PathBuf]) {
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        map.retain(|_, at| at.elapsed() < DROP_TTL);
        let now = Instant::now();
        for p in paths {
            map.insert(p.clone(), now);
        }
    }

    fn take(&self, path: &Path) -> bool {
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        map.remove(path).is_some_and(|at| at.elapsed() < DROP_TTL)
    }
}

fn media_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    })
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub fn load(path: &Path) -> Attachment {
    let name = name_of(path);
    let skipped = |reason: &str| Attachment::Skipped {
        name: name.clone(),
        reason: reason.into(),
    };
    let Ok(meta) = std::fs::metadata(path) else {
        return skipped("It couldn't be read.");
    };
    if meta.is_dir() {
        return Attachment::Folder {
            name: name.clone(),
            path: path.to_string_lossy().into_owned(),
        };
    }
    if let Some(mt) = media_type(path) {
        if meta.len() > MAX_IMAGE {
            return skipped("Images can be at most 5 MB.");
        }
        return match std::fs::read(path) {
            Ok(bytes) => Attachment::Image {
                name,
                media_type: mt.into(),
                data: base64::engine::general_purpose::STANDARD.encode(bytes),
                size: meta.len(),
            },
            Err(_) => skipped("It couldn't be read."),
        };
    }
    let Ok(file) = std::fs::File::open(path) else {
        return skipped("It couldn't be read.");
    };
    let mut bytes = Vec::new();
    if std::io::Read::read_to_end(
        &mut std::io::Read::take(file, MAX_TEXT as u64 + 1),
        &mut bytes,
    )
    .is_err()
    {
        return skipped("It couldn't be read.");
    }
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return skipped("Only images and text files can be attached.");
    }
    let truncated = meta.len() > MAX_TEXT as u64;
    bytes.truncate(MAX_TEXT);
    let mut content = String::from_utf8_lossy(&bytes).into_owned();
    if truncated {
        if content.ends_with('\u{FFFD}') {
            content.pop();
        }
        content.push_str("\n… [truncated: the file is longer than 200 KB]");
    }
    Attachment::File {
        name,
        content,
        size: meta.len(),
        truncated,
    }
}

#[tauri::command]
pub async fn pick_attachments(app: AppHandle) -> AppResult<Vec<Attachment>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Attach files")
        .blocking_pick_files()
        .unwrap_or_default();
    Ok(picked
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .map(|p| load(&p))
        .collect())
}

#[tauri::command]
pub async fn read_dropped(
    dropped: tauri::State<'_, Dropped>,
    paths: Vec<String>,
) -> AppResult<Vec<Attachment>> {
    let mut out = Vec::new();
    for raw in paths {
        let path = PathBuf::from(&raw);
        let mut ok = dropped.take(&path);
        for _ in 0..5 {
            if ok {
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
            ok = dropped.take(&path);
        }
        if !ok {
            return Err(AppError::denied(format!(
                "{raw} wasn't dropped onto the window."
            )));
        }
        out.push(load(&path));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_images_and_refuses_binary() {
        let dir = std::env::temp_dir().join(format!("zown-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let txt = dir.join("notes.md");
        std::fs::write(&txt, "# Notes\nhello").unwrap();
        let png = dir.join("dot.PNG");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0, 1, 2]).unwrap();
        let bin = dir.join("blob.bin");
        std::fs::write(&bin, [1u8, 0, 2, 3]).unwrap();

        assert!(
            matches!(load(&txt), Attachment::File { ref content, .. } if content.contains("hello"))
        );
        assert!(
            matches!(load(&png), Attachment::Image { ref media_type, .. } if media_type == "image/png")
        );
        assert!(matches!(load(&bin), Attachment::Skipped { .. }));
        assert!(matches!(load(&dir), Attachment::Folder { .. }));

        let big = dir.join("big.log");
        std::fs::write(&big, "x".repeat(MAX_TEXT + 50_000)).unwrap();
        match load(&big) {
            Attachment::File {
                content,
                truncated,
                size,
                ..
            } => {
                assert!(truncated);
                assert_eq!(size, (MAX_TEXT + 50_000) as u64);
                assert!(content.len() < MAX_TEXT + 100);
            }
            other => panic!("expected a file, got {other:?}"),
        }

        let dropped = Dropped::default();
        dropped.record(std::slice::from_ref(&txt));
        assert!(dropped.take(&txt));
        assert!(!dropped.take(&txt), "a drop is readable once");
        assert!(!dropped.take(&bin));
    }
}
