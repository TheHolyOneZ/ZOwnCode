use serde::Serialize;
use ts_rs::TS;

use crate::domain::{MediaKind, MediaShape};
use crate::local::hardware::{Fit, Hardware};

const WORK: u64 = 2_300 << 20;
const VIDEO_WORK: u64 = 4_300 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Main,
    Words,
    Decoder,
}

#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub role: Role,
    pub repo: &'static str,
    pub path: &'static str,
    pub size: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Version {
    pub name: &'static str,
    pub main: Piece,
    pub words: Option<Piece>,
}

#[derive(Debug, Clone, Copy)]
pub struct Recipe {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: MediaKind,
    pub about: &'static str,
    pub maker: &'static str,
    pub license: &'static str,
    pub page: &'static str,
    pub edits: bool,
    pub versions: &'static [Version],
    pub decoder: Option<Piece>,
    pub main_flag: &'static str,
    pub words_flag: &'static str,
    pub start_flag: &'static str,
    pub flags: &'static [&'static str],
    pub square: (u32, u32),
    pub wide: (u32, u32),
    pub steps: u32,
}

const fn main(repo: &'static str, path: &'static str, size: u64) -> Piece {
    Piece {
        role: Role::Main,
        repo,
        path,
        size,
    }
}

const fn words(repo: &'static str, path: &'static str, size: u64) -> Piece {
    Piece {
        role: Role::Words,
        repo,
        path,
        size,
    }
}

const fn decoder(repo: &'static str, path: &'static str, size: u64) -> Piece {
    Piece {
        role: Role::Decoder,
        repo,
        path,
        size,
    }
}

const Z_WORDS: Option<Piece> = Some(words(
    "unsloth/Qwen3-4B-Instruct-2507-GGUF",
    "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    2_497_281_120,
));
const KLEIN_WORDS: Option<Piece> = Some(words(
    "unsloth/Qwen3-4B-GGUF",
    "Qwen3-4B-Q4_K_M.gguf",
    2_497_281_312,
));
const KLEIN3_WORDS: Option<Piece> = Some(words(
    "Qwen/Qwen3-VL-4B-Instruct-GGUF",
    "Qwen3VL-4B-Instruct-Q4_K_M.gguf",
    2_497_281_664,
));
const FLUX2_DECODER: Option<Piece> = Some(decoder(
    "Comfy-Org/flux2-klein-4B",
    "split_files/vae/flux2-vae.safetensors",
    336_211_292,
));

pub const ALL: &[Recipe] = &[
    Recipe {
        id: "z-image-turbo",
        name: "Z-Image Turbo",
        kind: MediaKind::Image,
        about: "Photos and drawings with a lot of detail. Writes text in images well.",
        maker: "Tongyi",
        license: "Apache 2.0",
        page: "https://huggingface.co/Tongyi-MAI/Z-Image-Turbo",
        edits: false,
        versions: &[
            Version {
                name: "Best",
                main: main(
                    "leejet/Z-Image-Turbo-GGUF",
                    "z_image_turbo-Q8_0.gguf",
                    6_577_440_704,
                ),
                words: Z_WORDS,
            },
            Version {
                name: "Smaller",
                main: main(
                    "leejet/Z-Image-Turbo-GGUF",
                    "z_image_turbo-Q4_K.gguf",
                    3_864_250_304,
                ),
                words: Z_WORDS,
            },
        ],
        decoder: Some(decoder(
            "Comfy-Org/z_image_turbo",
            "split_files/vae/ae.safetensors",
            335_304_388,
        )),
        main_flag: "--diffusion-model",
        words_flag: "--llm",
        start_flag: "",
        flags: &["--cfg-scale", "1.0"],
        square: (1024, 1024),
        wide: (1344, 768),
        steps: 8,
    },
    Recipe {
        id: "flux-2-klein-4b",
        name: "FLUX.2 Klein 4B",
        kind: MediaKind::Image,
        about: "Quick, and it can also change an image you give it.",
        maker: "Black Forest Labs",
        license: "Apache 2.0",
        page: "https://huggingface.co/black-forest-labs/FLUX.2-klein-4B",
        edits: true,
        versions: &[
            Version {
                name: "Best",
                main: main(
                    "leejet/FLUX.2-klein-4B-GGUF",
                    "flux-2-klein-4b-Q8_0.gguf",
                    4_300_629_440,
                ),
                words: KLEIN_WORDS,
            },
            Version {
                name: "Smaller",
                main: main(
                    "leejet/FLUX.2-klein-4B-GGUF",
                    "flux-2-klein-4b-Q4_0.gguf",
                    2_460_378_560,
                ),
                words: KLEIN_WORDS,
            },
        ],
        decoder: FLUX2_DECODER,
        main_flag: "--diffusion-model",
        words_flag: "--llm",
        start_flag: "-r",
        flags: &["--cfg-scale", "1.0", "--sampling-method", "euler"],
        square: (1024, 1024),
        wide: (1344, 768),
        steps: 4,
    },
    Recipe {
        id: "flux-3-image-klein",
        name: "FLUX.3 Image Klein",
        kind: MediaKind::Image,
        about: "The newest here. Better at long descriptions, takes longer, can change images.",
        maker: "Black Forest Labs",
        license: "FLUX community licence",
        page: "https://huggingface.co/black-forest-labs/flux-3-image-klein",
        edits: true,
        versions: &[
            Version {
                name: "Best",
                main: main(
                    "leejet/flux-3-image-klein-GGUF",
                    "flux3-image-klein-Q8_0.gguf",
                    6_151_716_032,
                ),
                words: KLEIN3_WORDS,
            },
            Version {
                name: "Smaller",
                main: main(
                    "leejet/flux-3-image-klein-GGUF",
                    "flux3-image-klein-Q4_K.gguf",
                    3_514_023_104,
                ),
                words: KLEIN3_WORDS,
            },
        ],
        decoder: FLUX2_DECODER,
        main_flag: "--diffusion-model",
        words_flag: "--llm",
        start_flag: "-r",
        flags: &["--cfg-scale", "1.0", "--sampling-method", "euler"],
        square: (1024, 1024),
        wide: (1344, 768),
        steps: 16,
    },
    Recipe {
        id: "sd-turbo",
        name: "SD Turbo",
        kind: MediaKind::Image,
        about: "Small and very quick, for sketches and weaker computers. Simple images only.",
        maker: "Stability AI",
        license: "Stability AI community licence",
        page: "https://huggingface.co/stabilityai/sd-turbo",
        edits: false,
        versions: &[Version {
            name: "Best",
            main: main(
                "Green-Sky/SD-Turbo-GGUF",
                "sd_turbo-f16-q8_0.gguf",
                2_023_745_376,
            ),
            words: None,
        }],
        decoder: None,
        main_flag: "-m",
        words_flag: "",
        start_flag: "",
        flags: &["--cfg-scale", "1.0", "--sampling-method", "euler_a"],
        square: (512, 512),
        wide: (768, 512),
        steps: 4,
    },
    Recipe {
        id: "fastwan-2.2-5b",
        name: "FastWan 2.2 5B",
        kind: MediaKind::Video,
        about: "Short clips without sound, from a description or from an image.",
        maker: "FastVideo",
        license: "Apache 2.0",
        page: "https://huggingface.co/FastVideo/FastWan2.2-TI2V-5B-FullAttn-Diffusers",
        edits: true,
        versions: &[
            Version {
                name: "Best",
                main: main(
                    "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF",
                    "FastWan2.2-TI2V-5B-q8_0.gguf",
                    5_412_844_128,
                ),
                words: Some(words(
                    "city96/umt5-xxl-encoder-gguf",
                    "umt5-xxl-encoder-Q8_0.gguf",
                    6_043_068_256,
                )),
            },
            Version {
                name: "Smaller",
                main: main(
                    "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF",
                    "FastWan2.2-TI2V-5B-q6_k.gguf",
                    4_210_247_200,
                ),
                words: Some(words(
                    "city96/umt5-xxl-encoder-gguf",
                    "umt5-xxl-encoder-Q5_K_M.gguf",
                    4_145_878_880,
                )),
            },
        ],
        decoder: Some(decoder(
            "Comfy-Org/Wan_2.2_ComfyUI_Repackaged",
            "split_files/vae/wan2.2_vae.safetensors",
            1_409_400_960,
        )),
        main_flag: "--diffusion-model",
        words_flag: "--t5xxl",
        start_flag: "-i",
        flags: &[
            "-M",
            "vid_gen",
            "--sampling-method",
            "lcm",
            "--cfg-scale",
            "1",
            "--sigmas",
            "1,0.757,0.522,0",
            "--fps",
            "16",
            "--vae-tiling",
            "--vae-tile-size",
            "256x256",
        ],
        square: (640, 640),
        wide: (832, 480),
        steps: 3,
    },
];

pub fn find(id: &str) -> Option<&'static Recipe> {
    ALL.iter().find(|r| r.id == id)
}

impl Version {
    pub fn needs(&self, kind: MediaKind) -> u64 {
        self.main.size
            + match kind {
                MediaKind::Image => WORK,
                MediaKind::Video => VIDEO_WORK,
            }
    }
}

impl Recipe {
    pub fn pieces(&self, v: &Version) -> Vec<Piece> {
        std::iter::once(v.main)
            .chain(v.words)
            .chain(self.decoder)
            .collect()
    }

    pub fn canvas(&self, shape: MediaShape) -> (u32, u32) {
        match shape {
            MediaShape::Square => self.square,
            MediaShape::Wide => self.wide,
            MediaShape::Tall => (self.wide.1, self.wide.0),
        }
    }

    pub fn best(&self, hw: &Hardware) -> &'static Version {
        self.versions
            .iter()
            .find(|v| hw.fit(v.needs(self.kind)) == Fit::Fast)
            .unwrap_or(&self.versions[self.versions.len() - 1])
    }

    pub fn view(&self, hw: &Hardware) -> RecipeView {
        let best = self.best(hw).name;
        RecipeView {
            id: self.id.into(),
            name: self.name.into(),
            kind: self.kind,
            about: self.about.into(),
            maker: self.maker.into(),
            license: self.license.into(),
            page: self.page.into(),
            edits: self.edits,
            versions: self
                .versions
                .iter()
                .map(|v| RecipeVersion {
                    name: v.name.into(),
                    size: self.pieces(v).iter().map(|p| p.size).sum(),
                    needs: v.needs(self.kind),
                    fit: hw.fit(v.needs(self.kind)),
                    best: v.name == best,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecipeVersion {
    pub name: String,
    pub size: u64,
    pub needs: u64,
    pub fit: Fit,
    pub best: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecipeView {
    pub id: String,
    pub name: String,
    pub kind: MediaKind,
    pub about: String,
    pub maker: String,
    pub license: String,
    pub page: String,
    pub edits: bool,
    pub versions: Vec<RecipeVersion>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::hardware::tests::card;
    use crate::local::jobs::file_name;

    #[test]
    fn every_recipe_can_be_saved_and_run() {
        let mut ids = std::collections::HashSet::new();
        for r in ALL {
            assert!(ids.insert(r.id), "{} twice", r.id);
            assert!(!r.versions.is_empty() && r.page.starts_with("https://huggingface.co/"));
            assert_eq!(r.edits, !r.start_flag.is_empty(), "{}", r.id);
            for v in r.versions {
                assert_eq!(v.words.is_some(), !r.words_flag.is_empty(), "{}", r.id);
                let pieces = r.pieces(v);
                let names: std::collections::HashSet<String> =
                    pieces.iter().map(|p| file_name(p.path).unwrap()).collect();
                assert_eq!(names.len(), pieces.len(), "{} {}", r.id, v.name);
            }
            for shape in [MediaShape::Square, MediaShape::Wide, MediaShape::Tall] {
                let (w, h) = r.canvas(shape);
                assert!(w % 16 == 0 && h % 16 == 0, "{} {w}x{h}", r.id);
            }
        }
    }

    #[test]
    fn a_big_card_gets_the_best_version_and_a_small_one_the_smaller() {
        let z = find("z-image-turbo").unwrap();
        assert_eq!(z.best(&card(12, 32)).name, "Best");
        assert_eq!(z.best(&card(8, 32)).name, "Smaller");
        assert_eq!(z.canvas(MediaShape::Tall), (768, 1344));
    }
}
