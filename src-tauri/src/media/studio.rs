use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, BufReader};
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::recipes::{self, Recipe, Role};
use super::{Made, Order, Progress, Tell};
use crate::db::Db;
use crate::domain::MediaKind;
use crate::error::{AppError, AppResult};
use crate::local::download::stopped;
use crate::local::engine::{self, Asset, Backend, Source};
use crate::local::hardware::Hardware;
use crate::providers::claude_code as cc;
use crate::state::AppState;

const MODELS: &str = "media.models";
const FPS: u32 = 16;
pub const FOLDER: &str = "Pictures and video";

const ENGINE: Source = Source {
    setting: "media.engine",
    releases: "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases?per_page=3",
    prefix: "sd",
    program: "sd-cli",
    pick,
};

static TURN: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StudioModel {
    pub id: String,
    pub label: String,
    pub kind: MediaKind,
    pub version: String,
    pub folder: String,
    pub files: Vec<String>,
    pub size: u64,
    pub added_at: i64,
}

impl StudioModel {
    pub fn check(&self) -> AppResult<()> {
        if self
            .files
            .iter()
            .all(|f| Path::new(&self.folder).join(f).is_file())
        {
            return Ok(());
        }
        Err(AppError::not_found(format!(
            "{} can't be found in {}. If it is on another disk, connect the disk and try again.",
            self.label, self.folder
        )))
    }
}

pub fn list(db: &Db) -> Vec<StudioModel> {
    db.get_setting(MODELS).ok().flatten().unwrap_or_default()
}

pub fn find(db: &Db, id: &str) -> AppResult<StudioModel> {
    list(db)
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::not_found("This model isn't installed anymore."))
}

pub fn add(db: &Db, model: StudioModel) -> AppResult<()> {
    let mut all = list(db);
    all.retain(|m| m.id != model.id);
    all.push(model);
    db.set_setting(MODELS, &all)
}

pub fn shared(db: &Db, folder: &str, file: &str, except: &str) -> bool {
    list(db)
        .iter()
        .any(|m| m.id != except && m.folder == folder && m.files.iter().any(|f| f == file))
}

pub fn remove(db: &Db, id: &str) -> AppResult<()> {
    let model = find(db, id)?;
    for name in &model.files {
        let file = Path::new(&model.folder).join(name);
        if file.is_file() && !shared(db, &model.folder, name, id) {
            std::fs::remove_file(&file).map_err(|e| {
                AppError::denied(format!("Couldn't delete {}: {e}", file.display()))
            })?;
        }
    }
    let _ = std::fs::remove_dir(&model.folder);
    let mut all = list(db);
    all.retain(|m| m.id != id);
    db.set_setting(MODELS, &all)
}

pub fn rediscover(db: &Db, root: &Path) -> AppResult<()> {
    for dir in [root.to_path_buf(), root.join(FOLDER)] {
        for recipe in recipes::ALL {
            if find(db, recipe.id).is_ok_and(|m| m.check().is_ok()) {
                continue;
            }
            let whole = recipe.versions.iter().find(|v| {
                recipe.pieces(v).iter().all(|p| {
                    crate::local::jobs::file_name(p.path)
                        .ok()
                        .and_then(|n| std::fs::metadata(dir.join(n)).ok())
                        .is_some_and(|m| m.len() == p.size)
                })
            });
            if let Some(v) = whole {
                let pieces = recipe.pieces(v);
                add(
                    db,
                    StudioModel {
                        id: recipe.id.into(),
                        label: recipe.name.into(),
                        kind: recipe.kind,
                        version: v.name.into(),
                        folder: dir.to_string_lossy().into_owned(),
                        files: pieces
                            .iter()
                            .filter_map(|p| crate::local::jobs::file_name(p.path).ok())
                            .collect(),
                        size: pieces.iter().map(|p| p.size).sum(),
                        added_at: crate::util::now_ms(),
                    },
                )?;
            }
        }
    }
    Ok(())
}

pub fn pick(assets: &[Asset], backend: Backend, os: &str, arch: &str) -> Option<Vec<Asset>> {
    let fits = |name: &str| match (os, arch, backend) {
        ("macos", "aarch64", _) => name.contains("-bin-Darwin-") && name.ends_with("-arm64.zip"),
        ("windows", "x86_64", Backend::Cpu) => name.ends_with("-bin-win-cpu-x64.zip"),
        ("windows", "x86_64", _) => name.ends_with("-bin-win-vulkan-x64.zip"),
        ("linux", "x86_64", Backend::Cpu) => {
            name.contains("-bin-Linux-") && name.ends_with("-x86_64.zip")
        }
        ("linux", "x86_64", _) => {
            name.contains("-bin-Linux-") && name.ends_with("-x86_64-vulkan.zip")
        }
        _ => false,
    };
    assets
        .iter()
        .find(|a| a.name.starts_with("sd-") && fits(&a.name))
        .map(|a| vec![a.clone()])
}

pub fn backend(hw: &Hardware) -> Backend {
    if cfg!(target_os = "macos") {
        Backend::Metal
    } else if hw.gpu.is_some() {
        Backend::Vulkan
    } else {
        Backend::Cpu
    }
}

pub fn supported() -> bool {
    matches!(
        (std::env::consts::OS, std::env::consts::ARCH),
        ("linux" | "windows", "x86_64") | ("macos", "aarch64")
    )
}

pub async fn install_engine(
    state: &Arc<AppState>,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> AppResult<()> {
    let hw = crate::local::hardware::look();
    engine::install_from(state, &ENGINE, backend(&hw), false, cancel, progress).await
}

struct Paths<'a> {
    prompt: &'a Path,
    out: &'a Path,
    start: Option<&'a Path>,
    preview: Option<&'a Path>,
}

fn args(
    recipe: &Recipe,
    model: &StudioModel,
    order: &Order,
    seed: u32,
    paths: &Paths,
) -> AppResult<Vec<String>> {
    let version = recipe
        .versions
        .iter()
        .find(|v| v.name == model.version)
        .ok_or_else(|| AppError::not_found("This model needs to be installed again."))?;
    let folder = Path::new(&model.folder);
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let mut out: Vec<String> = recipe.flags.iter().map(|f| (*f).to_string()).collect();
    let mut set = |flag: &str, value: String| out.extend([flag.to_string(), value]);
    for piece in recipe.pieces(version) {
        let flag = match piece.role {
            Role::Main => recipe.main_flag,
            Role::Words => recipe.words_flag,
            Role::Decoder => "--vae",
        };
        set(
            flag,
            text(&folder.join(crate::local::jobs::file_name(piece.path)?)),
        );
    }
    let (width, height) = recipe.canvas(order.request.shape);
    set("--width", width.to_string());
    set("--height", height.to_string());
    set("--steps", recipe.steps.to_string());
    set("--seed", seed.to_string());
    set("--prompt-file", text(paths.prompt));
    set("--output", text(paths.out));
    if recipe.kind == MediaKind::Video {
        let seconds = order.request.seconds.unwrap_or(3).clamp(1, 5);
        set("--video-frames", (seconds * FPS + 1).to_string());
    }
    if let Some(start) = paths.start {
        if recipe.start_flag.is_empty() {
            return Err(AppError::invalid(format!(
                "{} can't work from an image. Choose another model, or remove the image.",
                recipe.name
            )));
        }
        set(recipe.start_flag, text(start));
    }
    if let Some(preview) = paths.preview {
        set("--preview", "proj".into());
        set("--preview-path", text(preview));
        set("--preview-interval", "1".into());
    }
    out.extend(["--offload-to-cpu".into(), "--disable-image-metadata".into()]);
    Ok(out)
}

#[derive(Debug, Default, PartialEq, Clone, Copy)]
enum Stage {
    #[default]
    Loading,
    Drawing,
    Finishing,
}

#[derive(Default)]
struct Reader {
    stage: Stage,
    errors: Vec<String>,
}

impl Reader {
    fn read(&mut self, raw: &str, word: &str) -> Option<Progress> {
        static COLOR: LazyLock<regex::Regex> =
            LazyLock::new(|| regex::Regex::new("\u{1b}\\[[0-9;]*[A-Za-z]").unwrap());
        static STEP: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"\|\s*(\d+)/(\d+)\s*-\s*[\d.]+\s*(?:it/s|s/it)").unwrap()
        });
        let clean = COLOR.replace_all(raw, "");
        let line = clean.trim();
        if line.contains("sampling started") {
            self.stage = Stage::Drawing;
            return Some(Progress {
                text: format!("Making the {word}"),
                share: Some(0.0),
                preview: None,
            });
        }
        if line.contains("sample completed") {
            self.stage = Stage::Finishing;
            return Some(Progress {
                text: format!("Finishing the {word}"),
                share: Some(1.0),
                preview: None,
            });
        }
        if line.starts_with("[E]") || line.contains("OutOfDeviceMemory") {
            let said = line.trim_start_matches("[E]");
            let said = said.split(" --- ").next().unwrap_or(said).trim();
            self.errors.push(said.to_string());
        }
        if self.stage != Stage::Drawing {
            return None;
        }
        let m = STEP.captures(line)?;
        let (at, of): (u32, u32) = (m[1].parse().ok()?, m[2].parse().ok()?);
        (of > 0 && at <= of).then(|| Progress {
            text: format!("Step {at} of {of}"),
            share: Some(f64::from(at) / f64::from(of)),
            preview: None,
        })
    }

    fn why(&self, kind: MediaKind) -> AppError {
        let all = self.errors.join("\n").to_ascii_lowercase();
        if all.contains("memory") || all.contains("alloc") {
            return AppError::provider(format!(
                "There wasn't enough graphics memory for this {}. Close other programs that use the graphics card, \
                 or choose a smaller model.",
                kind.word()
            ));
        }
        AppError::provider(match self.errors.last() {
            Some(e) => format!("The {} couldn't be made: {e}", kind.word()),
            None => format!("The {} couldn't be made. The engine stopped.", kind.word()),
        })
    }
}

async fn lines(from: impl AsyncRead + Unpin, to: mpsc::UnboundedSender<String>) {
    let mut from = BufReader::new(from);
    let mut buf = [0u8; 4096];
    let mut line = Vec::new();
    while let Ok(n) = from.read(&mut buf).await {
        if n == 0 {
            break;
        }
        for b in &buf[..n] {
            if matches!(b, b'\n' | b'\r') {
                if !line.is_empty()
                    && to
                        .send(String::from_utf8_lossy(&line).into_owned())
                        .is_err()
                {
                    return;
                }
                line.clear();
            } else if line.len() < 8_192 {
                line.push(*b);
            }
        }
    }
    let _ = to.send(String::from_utf8_lossy(&line).into_owned());
}

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub async fn make(
    state: &Arc<AppState>,
    order: &Order,
    cancel: &CancellationToken,
    tell: Tell<'_>,
) -> AppResult<Made> {
    let model = find(&state.db, &order.request.model_id)?;
    model.check()?;
    let recipe = recipes::find(&model.id)
        .ok_or_else(|| AppError::not_found("This model isn't supported anymore."))?;
    let kind = recipe.kind;
    let say = |text: String| tell(Progress::said(text));
    let _turn = match TURN.try_lock() {
        Ok(t) => t,
        Err(_) => {
            say("Waiting for another one to finish".into());
            tokio::select! {
                t = TURN.lock() => t,
                () = cancel.cancelled() => return Err(stopped()),
            }
        }
    };
    say(format!("Getting {} ready", model.label));
    install_engine(state, cancel, &mut |_, _| {}).await?;
    let program = engine::installed_from(state, &ENGINE)
        .ok_or_else(|| AppError::provider("The engine for images isn't installed."))?;
    engine::make_room().await;

    let desk = Desk(
        state
            .data_dir
            .join("engines")
            .join(format!("work-{}", uuid::Uuid::new_v4().simple())),
    );
    std::fs::create_dir_all(&desk.0)?;
    let prompt = desk.0.join("prompt.txt");
    std::fs::write(&prompt, &order.prompt)?;
    let start = match &order.start {
        Some(s) => {
            let file = desk
                .0
                .join(format!("start.{}", super::extension(&s.media_type)));
            std::fs::write(&file, &s.bytes)?;
            Some(file)
        }
        None => None,
    };
    let (name, media_type) = match kind {
        MediaKind::Image => ("out.png", "image/png"),
        MediaKind::Video => ("out.webm", "video/webm"),
    };
    let out = desk.0.join(name);
    let sketch = desk.0.join("preview.png");
    let seed = (uuid::Uuid::new_v4().as_u128() as u32) & 0x7fff_ffff;
    let mut args = args(
        recipe,
        &model,
        order,
        seed,
        &Paths {
            prompt: &prompt,
            out: &out,
            start: start.as_deref(),
            preview: (kind == MediaKind::Image).then_some(sketch.as_path()),
        },
    )?;
    let backend = engine::backend_from(state, &ENGINE);
    args.extend(lean(kind, backend).iter().map(|f| (*f).to_string()));
    say(format!("Loading {}", model.label));
    let job = Job {
        program: &program,
        args,
        folder: &desk.0,
        out: &out,
        sketch: &sketch,
        kind,
        cancel,
        tell,
    };
    Ok(Made {
        bytes: job.finish().await?,
        media_type: media_type.into(),
        remote: None,
    })
}

struct Job<'a> {
    program: &'a Path,
    args: Vec<String>,
    folder: &'a Path,
    out: &'a Path,
    sketch: &'a Path,
    kind: MediaKind,
    cancel: &'a CancellationToken,
    tell: Tell<'a>,
}

impl Job<'_> {
    async fn finish(&self) -> AppResult<Vec<u8>> {
        let first = self.run(&[]).await?;
        if self.kind != MediaKind::Image || !burnt(&first) {
            return Ok(first);
        }
        log::warn!("the engine gave an image with broken colours, making it again in tiles");
        (self.tell)(Progress::said(
            "The colours came out wrong, making it again",
        ));
        std::fs::remove_file(self.out)?;
        self.run(IN_TILES).await
    }

    async fn run(&self, more: &[&str]) -> AppResult<Vec<u8>> {
        let (kind, tell) = (self.kind, self.tell);
        let mut child = cc::command(self.program)
            .args(&self.args)
            .args(more)
            .current_dir(self.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AppError::provider(format!("The engine couldn't be started: {e}")))?;
        let (tx, mut rx) = mpsc::unbounded_channel();
        if let Some(o) = child.stdout.take() {
            tokio::spawn(lines(o, tx.clone()));
        }
        if let Some(e) = child.stderr.take() {
            tokio::spawn(lines(e, tx));
        }
        let mut reader = Reader::default();
        let mut look = tokio::time::interval(Duration::from_millis(180));
        let mut seen = None;
        let mut now = Progress::default();
        loop {
            tokio::select! {
                line = rx.recv() => match line {
                    Some(l) => {
                        log::debug!("sd: {l}");
                        if let Some(p) = reader.read(&l, kind.word()) {
                            now = p.clone();
                            tell(p);
                        }
                    }
                    None => break,
                },
                _ = look.tick(), if reader.stage != Stage::Loading => {
                    let written = std::fs::metadata(self.sketch).and_then(|m| m.modified()).ok();
                    if written.is_some() && written != seen
                        && let Ok(bytes) = tokio::fs::read(self.sketch).await
                        && let Some(preview) = super::follow::preview_url(&bytes)
                    {
                        seen = written;
                        tell(Progress { preview: Some(preview), ..now.clone() });
                    }
                }
                () = self.cancel.cancelled() => {
                    let _ = child.kill().await;
                    return Err(stopped());
                }
            }
        }
        let status = child.wait().await?;
        if !status.success() || !self.out.is_file() {
            return Err(reader.why(kind));
        }
        Ok(tokio::fs::read(self.out).await?)
    }
}

const IN_TILES: &[&str] = &["--vae-tiling"];

fn lean(kind: MediaKind, backend: Option<Backend>) -> &'static [&'static str] {
    if kind == MediaKind::Image && backend == Some(Backend::Vulkan) {
        &["--conv-direct", "auto,vae=on"]
    } else {
        &[]
    }
}

fn burnt(bytes: &[u8]) -> bool {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let Ok(info) = reader.next_frame(&mut pixels) else {
        return false;
    };
    let samples = info.color_type.samples();
    if samples < 3 {
        return false;
    }
    let (mut all, mut hard, mut loud) = (0_usize, 0_usize, 0_usize);
    for p in pixels[..info.buffer_size()]
        .chunks_exact(samples)
        .step_by(7)
    {
        all += 1;
        if p[..3].iter().all(|v| *v <= 2 || *v >= 253) {
            hard += 1;
            loud += usize::from(p[0] != p[1] || p[1] != p[2]);
        }
    }
    hard * 10 > all * 9 && loud * 3 > all
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::domain::{MediaRequest, MediaShape};
    #[cfg(unix)]
    use crate::media::Start;

    pub fn order(model: &str, kind: MediaKind, shape: MediaShape) -> Order {
        Order {
            request: MediaRequest {
                kind,
                provider_id: super::super::STUDIO_ID.into(),
                model_id: model.into(),
                shape,
                seconds: None,
            },
            prompt: "a small red paper boat".into(),
            start: None,
            base: Default::default(),
            literal: None,
            previous: None,
        }
    }

    pub fn model(id: &str, version: &str, folder: &Path) -> StudioModel {
        let recipe = recipes::find(id).unwrap();
        let v = recipe.versions.iter().find(|v| v.name == version).unwrap();
        StudioModel {
            id: id.into(),
            label: recipe.name.into(),
            kind: recipe.kind,
            version: version.into(),
            folder: folder.to_string_lossy().into_owned(),
            files: recipe
                .pieces(v)
                .iter()
                .map(|p| crate::local::jobs::file_name(p.path).unwrap())
                .collect(),
            size: 1,
            added_at: 0,
        }
    }

    #[cfg(unix)]
    fn line(id: &str, order: &Order, start: Option<&Path>) -> AppResult<String> {
        let m = model(id, "Best", Path::new("/m"));
        args(
            recipes::find(id).unwrap(),
            &m,
            order,
            7,
            &Paths {
                prompt: Path::new("/d/p.txt"),
                out: Path::new("/d/o"),
                start,
                preview: Some(Path::new("/d/preview.png")),
            },
        )
        .map(|a| a.join(" "))
    }

    #[cfg(unix)]
    #[test]
    fn each_kind_gets_its_own_command_line() {
        let z = line(
            "z-image-turbo",
            &order("z-image-turbo", MediaKind::Image, MediaShape::Tall),
            None,
        )
        .unwrap();
        for want in [
            "--diffusion-model /m/z_image_turbo-Q8_0.gguf",
            "--llm /m/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
            "--vae /m/ae.safetensors",
            "--width 768 --height 1344 --steps 8 --seed 7",
            "--prompt-file /d/p.txt",
            "--preview proj --preview-path /d/preview.png --preview-interval 1",
        ] {
            assert!(z.contains(want), "{want} missing in {z}");
        }
        assert!(!z.contains("paper boat") && !z.contains("--video-frames"));
        let mut o = order("fastwan-2.2-5b", MediaKind::Video, MediaShape::Wide);
        o.request.seconds = Some(5);
        let v = line("fastwan-2.2-5b", &o, Some(Path::new("/d/start.png"))).unwrap();
        for want in [
            "-M vid_gen",
            "--t5xxl /m/umt5",
            "--video-frames 81",
            "-i /d/start.png",
        ] {
            assert!(v.contains(want), "{want} missing in {v}");
        }
        o.start = Some(Start {
            media_type: "image/png".into(),
            bytes: vec![],
        });
        assert!(line("sd-turbo", &o, Some(Path::new("/d/start.png"))).is_err());
    }

    fn png_of(color: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 64, 64);
        e.set_color(png::ColorType::Rgb);
        let pixels: Vec<u8> = (0..64 * 64).flat_map(|i| color(i % 64, i / 64)).collect();
        e.write_header().unwrap().write_image_data(&pixels).unwrap();
        out
    }

    fn broken_colours() -> Vec<u8> {
        png_of(|x, y| match (x + y) % 16 {
            0 => [0, 0, 0],
            1 => [255, 0, 0],
            _ => [0, 0, 255],
        })
    }

    #[test]
    fn only_broken_colours_count_as_broken() {
        assert!(burnt(&broken_colours()));
        let photo = png_of(|x, y| [(x * 4) as u8, (y * 4) as u8, 90]);
        let drawing = png_of(|x, y| if x > y { [255; 3] } else { [0; 3] });
        let poster = png_of(|x, _| if x < 12 { [255, 0, 0] } else { [255; 3] });
        for fine in [photo, drawing, poster, b"no image".to_vec()] {
            assert!(!burnt(&fine));
        }
    }

    #[test]
    fn images_are_unpacked_the_lean_way_on_vulkan() {
        let flags = |k, b| lean(k, Some(b)).join(" ");
        assert_eq!(
            flags(MediaKind::Image, Backend::Vulkan),
            "--conv-direct auto,vae=on"
        );
        assert_eq!(flags(MediaKind::Image, Backend::Metal), "");
        assert_eq!(flags(MediaKind::Video, Backend::Vulkan), "");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_image_with_broken_colours_is_made_again() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("zown-burnt-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fine = png_of(|x, y| [(x * 4) as u8, (y * 4) as u8, 90]);
        std::fs::write(dir.join("bad.png"), broken_colours()).unwrap();
        std::fs::write(dir.join("fine.png"), &fine).unwrap();
        let program = dir.join("engine.sh");
        std::fs::write(
            &program,
            "#!/bin/sh\necho run >> runs\ncase \"$*\" in *--vae-tiling*) cp fine.png out.png;; *) cp \"$1\" out.png;; esac\n",
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (out, sketch) = (dir.join("out.png"), dir.join("preview.png"));
        let cancel = CancellationToken::new();
        for (first, runs) in [("bad.png", 2), ("fine.png", 1)] {
            let _ = std::fs::remove_file(dir.join("runs"));
            let job = Job {
                program: &program,
                args: vec![first.into()],
                folder: &dir,
                out: &out,
                sketch: &sketch,
                kind: MediaKind::Image,
                cancel: &cancel,
                tell: &|_| {},
            };
            assert_eq!(job.finish().await.unwrap(), fine);
            let count = std::fs::read_to_string(dir.join("runs")).unwrap();
            assert_eq!(count.lines().count(), runs, "{first}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn progress_is_read_from_the_engine() {
        let mut r = Reader::default();
        assert!(r.read("  |##    | 12/372 -  20.57MB/s", "image").is_none());
        let p = r
            .read(
                "\u{1b}[32m[I] sampling started: method=euler_a, steps=2 --- sampling.cpp:59",
                "image",
            )
            .unwrap();
        assert_eq!(p.text, "Making the image");
        let p = r.read("  |=====>     | 1/2 -   1.82it/s", "image").unwrap();
        assert_eq!((p.text.as_str(), p.share), ("Step 1 of 2", Some(0.5)));
        let p = r.read("|===| 2/2 - 3.10s/it\u{1b}[K", "image").unwrap();
        assert_eq!(p.share, Some(1.0));
        let p = r
            .read("[I] sample completed in 680.23 ms", "video")
            .unwrap();
        assert_eq!(p.text, "Finishing the video");
        assert!(r.read("|=| 1/9 - 1.0it/s", "video").is_none());
        r.read("[E] failed to allocate buffer --- x.cpp:1", "video");
        assert!(
            r.why(MediaKind::Video)
                .message
                .contains("enough graphics memory")
        );
    }

    #[test]
    fn the_right_download_is_chosen() {
        let names = [
            "cudart-sd-bin-win-cu12-x64.zip",
            "sd-master-96eeca1-bin-Darwin-macOS-26.7.3-arm64.zip",
            "sd-master-96eeca1-bin-Linux-Ubuntu-24.04-x86_64-rocm-10.1.0.zip",
            "sd-master-96eeca1-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
            "sd-master-96eeca1-bin-Linux-Ubuntu-24.04-x86_64.zip",
            "sd-master-96eeca1-bin-win-cpu-x64.zip",
            "sd-master-96eeca1-bin-win-vulkan-x64.zip",
        ];
        let assets: Vec<Asset> = names
            .iter()
            .map(|n| Asset {
                name: (*n).into(),
                url: String::new(),
                size: 1,
                sha256: None,
            })
            .collect();
        let got = |b, os, arch| pick(&assets, b, os, arch).map(|v| v[0].name.clone());
        assert_eq!(
            got(Backend::Vulkan, "linux", "x86_64").as_deref(),
            Some(names[3])
        );
        assert_eq!(
            got(Backend::Cpu, "linux", "x86_64").as_deref(),
            Some(names[4])
        );
        assert_eq!(
            got(Backend::Vulkan, "windows", "x86_64").as_deref(),
            Some(names[6])
        );
        assert_eq!(
            got(Backend::Metal, "macos", "aarch64").as_deref(),
            Some(names[1])
        );
        assert_eq!(got(Backend::Vulkan, "linux", "aarch64"), None);
    }

    #[test]
    fn a_shared_file_stays_until_the_last_model_goes() {
        let dir = std::env::temp_dir().join(format!("zown-studio-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::memory().unwrap();
        for id in ["flux-2-klein-4b", "flux-3-image-klein"] {
            let m = model(id, "Best", &dir);
            for f in &m.files {
                std::fs::write(dir.join(f), b"x").unwrap();
            }
            add(&db, m).unwrap();
        }
        let shared_file = dir.join("flux2-vae.safetensors");
        remove(&db, "flux-2-klein-4b").unwrap();
        assert!(shared_file.is_file());
        assert!(!dir.join("flux-2-klein-4b-Q8_0.gguf").exists());
        find(&db, "flux-3-image-klein").unwrap().check().unwrap();
        remove(&db, "flux-3-image-klein").unwrap();
        assert!(!dir.exists());
    }
}
