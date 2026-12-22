use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{MediaModel, Order, Tell};
use crate::domain::{MediaBase, MediaKind, MediaRequest, MediaShape, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;
use crate::state::AppState;
use crate::tools::guard::Roots;
use crate::tools::{Outcome, str_arg};

pub const NAME: &str = "create_image";
const MAX_START: u64 = 20 << 20;

pub struct Plan {
    pub path: PathBuf,
    pub display: String,
    pub shape: MediaShape,
    pub model: MediaModel,
    prompt: String,
    start: Option<PathBuf>,
}

pub fn spec_def() -> ToolSpec {
    crate::tools::spec(
        NAME,
        "Make a picture from a description and save it as a file in the project. Use it when the work needs an \
         illustration, icon, texture, photo or placeholder picture, not for charts or diagrams that code can draw. \
         Describe subject, style, colors and background in full sentences. It can take a minute.",
        json!({"type": "object", "required": ["prompt", "path"], "properties": {
            "prompt": {"type": "string", "description": "What the image should show."},
            "path": {"type": "string", "description": "Where to save it, like assets/hero.png."},
            "shape": {"type": "string", "enum": ["square", "wide", "tall"], "description": "Default square."},
            "source": {"type": "string", "description": "An image in the project to change instead of starting fresh."}
        }}),
    )
}

pub fn plan(state: &AppState, roots: &Roots, input: &Value) -> AppResult<Plan> {
    let need = |k: &str| {
        str_arg(input, k)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .ok_or_else(|| AppError::invalid(format!("{k} is required.")))
    };
    let prompt = need("prompt")?;
    let path = roots.resolve_write(&need("path")?)?;
    if path.is_dir() || path.file_name().is_none() {
        return Err(AppError::invalid(
            "path must name a file, like assets/hero.png.",
        ));
    }
    let start = match str_arg(input, "source").filter(|s| !s.trim().is_empty()) {
        Some(s) => {
            let p = roots.resolve_read(s)?;
            let size = std::fs::metadata(&p)
                .map_err(|_| AppError::not_found(format!("{s} doesn't exist.")))?
                .len();
            if size > MAX_START {
                return Err(AppError::invalid(format!("{s} is too large to work from.")));
            }
            Some(p)
        }
        None => None,
    };
    let model = super::usual(state, MediaKind::Image, start.is_some()).ok_or_else(|| {
        AppError::invalid(if start.is_some() {
            "No image model that can change images is set up. Make a new image instead."
        } else {
            "No image model is set up. The user can add one under Models, Images and video."
        })
    })?;
    Ok(Plan {
        display: roots.display(&path),
        path,
        shape: super::shape_named(str_arg(input, "shape")),
        model,
        prompt,
        start,
    })
}

impl Plan {
    pub fn meta(&self, file: Option<String>) -> ToolMeta {
        ToolMeta::Picture {
            path: self.display.clone(),
            model: self.model.name.clone(),
            cloud: !self.model.local,
            shape: self.shape,
            file,
        }
    }

    pub async fn make(
        &mut self,
        state: &Arc<AppState>,
        roots: &Roots,
        cancel: &CancellationToken,
        tell: Tell<'_>,
    ) -> AppResult<(Vec<u8>, Outcome)> {
        let start = match &self.start {
            Some(p) => {
                let bytes = tokio::fs::read(p).await?;
                let media_type = super::sniff(&bytes)
                    .filter(|t| t.starts_with("image/"))
                    .ok_or_else(|| {
                        AppError::invalid(format!("{} isn't an image.", roots.display(p)))
                    })?;
                Some(super::Start {
                    media_type: media_type.into(),
                    bytes,
                })
            }
            None => None,
        };
        let order = Order {
            request: MediaRequest {
                kind: MediaKind::Image,
                provider_id: self.model.provider_id.clone(),
                model_id: self.model.model_id.clone(),
                shape: self.shape,
                seconds: None,
            },
            prompt: self.prompt.clone(),
            start,
            base: MediaBase::Fresh,
            literal: None,
            previous: None,
        };
        let made = super::make(state, &order, cancel, tell).await?;
        let note = self.settle(roots, &made.media_type);
        let file = super::keep(state, &made, &self.prompt)?;
        Ok((
            made.bytes,
            Outcome {
                output: format!(
                    "Saved the image as {}.{note} The user can see it in the chat.",
                    self.display
                ),
                meta: Some(self.meta(Some(file))),
            },
        ))
    }

    fn settle(&mut self, roots: &Roots, media_type: &str) -> String {
        let real = super::extension(media_type);
        let asked = self
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if asked == real || (asked == "jpeg" && real == "jpg") {
            return String::new();
        }
        self.path.set_extension(real);
        self.display = roots.display(&self.path);
        format!(
            " This model makes {} files, so the ending was changed to match.",
            real.to_uppercase()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_ending_follows_the_real_type() {
        let dir = dunce::canonicalize(std::env::temp_dir()).unwrap();
        let roots = Roots {
            write: vec![dir.clone()],
            read: vec![],
        };
        let mut p = Plan {
            path: dir.join("art/boat.png"),
            display: "art/boat.png".into(),
            shape: MediaShape::Wide,
            model: MediaModel {
                provider_id: "g".into(),
                model_id: "m".into(),
                name: "M".into(),
                kind: MediaKind::Image,
                source: "G".into(),
                local: false,
                edits: true,
                price: None,
                seconds: None,
            },
            prompt: "x".into(),
            start: None,
        };
        assert_eq!(p.settle(&roots, "image/png"), "");
        assert!(p.settle(&roots, "image/jpeg").contains("JPG"));
        assert_eq!(p.display, "art/boat.jpg");
        assert!(matches!(
            p.meta(None),
            ToolMeta::Picture { cloud: true, .. }
        ));
    }
}
