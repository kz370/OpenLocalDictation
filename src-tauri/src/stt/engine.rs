//! Recognizer creation through sherpa-onnx. Whisper is the main family; the
//! catalog also has Moonshine, NVIDIA Parakeet and Qwen3-ASR, and models the
//! user adds can be a transducer or a single-file CTC / SenseVoice / Paraformer
//! / Dolphin / Omnilingual model. Also the Whisper-based spoken language
//! identifier used by mixed-language dictation.

use crate::errors::{AppError, AppResult};
use std::path::{Path, PathBuf};

/// What a model folder holds, found out from its file names (see `detect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Whisper,
    /// encoder + merged decoder (the 2026 Moonshine release, `.ort` files).
    MoonshineV2,
    /// preprocess + encode + uncached/cached decode.
    MoonshineV1,
    /// encoder + decoder + joiner (Zipformer, ...).
    Transducer,
    /// An NVIDIA NeMo transducer (Parakeet TDT): transducer files in a folder
    /// whose name says "parakeet" or "nemo".
    NemoTransducer,
    /// conv_frontend + encoder + decoder + a `tokenizer` folder (an LLM decoder
    /// that handles several languages within one sentence).
    Qwen3Asr,
    NemoCtc,
    Dolphin,
    SenseVoice,
    Paraformer,
    Omnilingual,
    ZipformerCtc,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Whisper => "Whisper",
            Kind::MoonshineV2 | Kind::MoonshineV1 => "Moonshine",
            Kind::Transducer => "Transducer",
            Kind::NemoTransducer => "Parakeet",
            Kind::Qwen3Asr => "Qwen3-ASR",
            Kind::NemoCtc => "NeMo CTC",
            Kind::Dolphin => "Dolphin",
            Kind::SenseVoice => "SenseVoice",
            Kind::Paraformer => "Paraformer",
            Kind::Omnilingual => "Omnilingual",
            Kind::ZipformerCtc => "Zipformer CTC",
        }
    }

    /// Only Whisper is told which language to decode.
    pub fn takes_language(self) -> bool {
        self == Kind::Whisper
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFiles {
    pub kind: Kind,
    /// tokens.txt (Qwen3-ASR: its `tokenizer` folder).
    pub tokens: PathBuf,
    /// The one model file of single-file models.
    pub model: Option<PathBuf>,
    pub encoder: Option<PathBuf>,
    /// Decoder (Moonshine: the merged or the uncached one).
    pub decoder: Option<PathBuf>,
    pub joiner: Option<PathBuf>,
    /// Moonshine v1: the preprocessor. Qwen3-ASR: the conv front end.
    pub preprocessor: Option<PathBuf>,
    pub cached_decoder: Option<PathBuf>,
}

impl ModelFiles {
    /// ONNX Runtime's `.ort` files are saved already optimized for the CPU
    /// (fused CPU-only operators); loading one on the CUDA provider makes the
    /// runtime abort the whole process, so those models always run on the CPU.
    pub fn cpu_only(&self) -> bool {
        [
            &self.model,
            &self.encoder,
            &self.decoder,
            &self.joiner,
            &self.preprocessor,
            &self.cached_decoder,
        ]
        .into_iter()
        .flatten()
        .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ort")))
    }
}

/// Inspects a model folder: which family it is and where its files are. The
/// int8 / quantized files are preferred when both exist. Single-file models
/// carry no hint in their files, so the folder's name decides (the names of the
/// sherpa-onnx downloads say what they are, e.g. `sherpa-onnx-dolphin-...`).
pub fn detect(dir: &Path) -> Option<ModelFiles> {
    let names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    let is_model = |n: &&String| {
        let l = n.to_ascii_lowercase();
        l.ends_with(".onnx") || l.ends_with(".ort")
    };
    // The best file whose name has `keyword` and none of the `not` words.
    let pick = |keyword: &str, not: &[&str]| -> Option<PathBuf> {
        let mut found: Vec<&String> = names
            .iter()
            .filter(is_model)
            .filter(|n| {
                let l = n.to_ascii_lowercase();
                l.contains(keyword) && !not.iter().any(|x| l.contains(x))
            })
            .collect();
        found.sort_by_key(|n| {
            let l = n.to_ascii_lowercase();
            (!l.contains(".int8."), !l.contains("quant"), l.len())
        });
        found.first().map(|n| dir.join(n.as_str()))
    };
    // Qwen3-ASR has no tokens.txt: a Hugging Face tokenizer folder instead.
    let tokenizer = dir.join("tokenizer");
    if tokenizer.join("vocab.json").is_file() {
        if let (Some(front), Some(e), Some(d)) = (
            pick("conv_frontend", &[]),
            pick("encoder", &[]),
            pick("decoder", &[]),
        ) {
            return Some(ModelFiles {
                kind: Kind::Qwen3Asr,
                tokens: tokenizer,
                model: None,
                encoder: Some(e),
                decoder: Some(d),
                joiner: None,
                preprocessor: Some(front),
                cached_decoder: None,
            });
        }
    }
    let tokens = names
        .iter()
        .find(|n| n.to_ascii_lowercase().ends_with("tokens.txt"))?;
    // The folder's name tells the families whose files look alike apart.
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let has = |w: &str| folder.contains(w);
    let files = |kind: Kind| ModelFiles {
        kind,
        tokens: dir.join(tokens),
        model: None,
        encoder: None,
        decoder: None,
        joiner: None,
        preprocessor: None,
        cached_decoder: None,
    };

    let (encoder, decoder, joiner) = (
        pick("encoder", &[]),
        pick("decoder", &[]),
        pick("joiner", &[]),
    );
    if let (Some(e), Some(d), Some(j)) = (&encoder, &decoder, &joiner) {
        return Some(ModelFiles {
            encoder: Some(e.clone()),
            decoder: Some(d.clone()),
            joiner: Some(j.clone()),
            ..files(if has("parakeet") || has("nemo") {
                Kind::NemoTransducer
            } else {
                Kind::Transducer
            })
        });
    }
    if let (Some(e), Some(d)) = (encoder, decoder) {
        let merged = d
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("merged"));
        return Some(ModelFiles {
            encoder: Some(e),
            decoder: Some(d),
            ..files(if merged {
                Kind::MoonshineV2
            } else {
                Kind::Whisper
            })
        });
    }
    if let (Some(p), Some(e), Some(u), Some(c)) = (
        pick("preprocess", &[]),
        pick("encode", &[]),
        pick("uncached_decode", &[]),
        pick("cached_decode", &["uncached"]),
    ) {
        return Some(ModelFiles {
            preprocessor: Some(p),
            encoder: Some(e),
            decoder: Some(u),
            cached_decoder: Some(c),
            ..files(Kind::MoonshineV1)
        });
    }
    // One model file: the folder's name says which family.
    let kind = if has("dolphin") {
        Kind::Dolphin
    } else if has("omnilingual") {
        Kind::Omnilingual
    } else if has("sense") {
        Kind::SenseVoice
    } else if has("paraformer") {
        Kind::Paraformer
    } else if has("zipformer") && has("ctc") {
        Kind::ZipformerCtc
    } else if has("nemo") || has("conformer") || has("citrinet") || has("ctc") {
        Kind::NemoCtc
    } else {
        return None;
    };
    let model = names
        .iter()
        .filter(is_model)
        .filter(|n| {
            let l = n.to_ascii_lowercase();
            ![
                "encoder",
                "decoder",
                "joiner",
                "vad",
                "decode",
                "preprocess",
            ]
            .iter()
            .any(|x| l.contains(x))
        })
        .min_by_key(|n| {
            let l = n.to_ascii_lowercase();
            (!l.contains(".int8."), l.len())
        })?;
    Some(ModelFiles {
        model: Some(dir.join(model)),
        ..files(kind)
    })
}

fn s(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().to_string())
}

/// A loaded recognizer (decodes complete utterances).
pub struct Recognizer(sherpa_onnx::OfflineRecognizer);

impl Recognizer {
    /// Decodes one utterance (16 kHz mono).
    pub fn transcribe(&self, samples: &[f32]) -> String {
        let stream = self.0.create_stream();
        stream.accept_waveform(16_000, samples);
        self.0.decode(&stream);
        stream.get_result().map(|x| x.text).unwrap_or_default()
    }
}

extern "C" {
    // Exported by the sherpa-onnx C library but not bound by the Rust crates.
    fn SherpaOnnxOfflineRecognizerSetConfig(
        recognizer: *const sherpa_onnx_sys::OfflineRecognizer,
        config: *const sherpa_onnx_sys::OfflineRecognizerConfig,
    );
}

// `set_language` reads the wrapper's private C pointer, which is its only
// field; fail the build if the wrapper ever grows.
const _: () = assert!(
    std::mem::size_of::<sherpa_onnx::OfflineRecognizer>()
        == std::mem::size_of::<*const sherpa_onnx_sys::OfflineRecognizer>()
);

pub struct EngineOptions {
    pub threads: i32,
    /// "" lets the model detect the language (Whisper only).
    pub language: String,
    /// "cuda" | "cpu"
    pub provider: &'static str,
}

/// Switches a loaded Whisper model to another language ("" = detect) in place,
/// in well under a millisecond, instead of loading it again. The caller must
/// make sure nothing decodes on `rec` meanwhile. Does nothing for other families.
pub fn set_language(rec: &Recognizer, files: &ModelFiles, opts: &EngineOptions) {
    let (Some(encoder), Some(decoder)) = (&files.encoder, &files.decoder) else {
        return;
    };
    if !files.kind.takes_language() {
        return;
    }
    let text = |v: String| std::ffi::CString::new(v).unwrap_or_default();
    let encoder = text(encoder.to_string_lossy().to_string());
    let decoder = text(decoder.to_string_lossy().to_string());
    let tokens = text(files.tokens.to_string_lossy().to_string());
    let language = text(opts.language.clone());
    let task = text("transcribe".into());
    let provider = text(opts.provider.into());
    let method = text("greedy_search".into());
    // SAFETY: the C API reads an all-zero config as "defaults", and every
    // string points into a CString that outlives the call. The pointer is the
    // wrapper's only field (checked above) and lives as long as `rec`.
    unsafe {
        let mut c: sherpa_onnx_sys::OfflineRecognizerConfig = std::mem::zeroed();
        c.model_config.whisper.encoder = encoder.as_ptr();
        c.model_config.whisper.decoder = decoder.as_ptr();
        c.model_config.whisper.language = language.as_ptr();
        c.model_config.whisper.task = task.as_ptr();
        c.model_config.whisper.tail_paddings = -1;
        c.model_config.tokens = tokens.as_ptr();
        c.model_config.num_threads = opts.threads;
        c.model_config.provider = provider.as_ptr();
        c.decoding_method = method.as_ptr();
        let ptr: *const sherpa_onnx_sys::OfflineRecognizer = std::mem::transmute_copy(&rec.0);
        SherpaOnnxOfflineRecognizerSetConfig(ptr, &c);
    }
}

pub fn create(files: &ModelFiles, opts: &EngineOptions) -> AppResult<Recognizer> {
    // Creating a recognizer proves the speech libraries loaded and ran.
    crate::gpu::mark_healthy();
    let mut config = sherpa_onnx::OfflineRecognizerConfig::default();
    config.model_config.tokens = s(&files.tokens);
    config.model_config.num_threads = opts.threads;
    config.model_config.provider = Some(opts.provider.into());
    config.decoding_method = Some("greedy_search".into());
    let p = |f: &Option<PathBuf>| f.as_deref().and_then(s);
    let m = &mut config.model_config;
    match files.kind {
        Kind::Whisper => {
            m.whisper = sherpa_onnx::OfflineWhisperModelConfig {
                encoder: p(&files.encoder),
                decoder: p(&files.decoder),
                language: Some(opts.language.clone()),
                task: Some("transcribe".into()),
                tail_paddings: -1,
                ..Default::default()
            }
        }
        Kind::MoonshineV2 => {
            m.moonshine = sherpa_onnx::OfflineMoonshineModelConfig {
                encoder: p(&files.encoder),
                merged_decoder: p(&files.decoder),
                ..Default::default()
            }
        }
        Kind::MoonshineV1 => {
            m.moonshine = sherpa_onnx::OfflineMoonshineModelConfig {
                preprocessor: p(&files.preprocessor),
                encoder: p(&files.encoder),
                uncached_decoder: p(&files.decoder),
                cached_decoder: p(&files.cached_decoder),
                ..Default::default()
            }
        }
        Kind::Transducer | Kind::NemoTransducer => {
            m.transducer = sherpa_onnx::OfflineTransducerModelConfig {
                encoder: p(&files.encoder),
                decoder: p(&files.decoder),
                joiner: p(&files.joiner),
            };
            if files.kind == Kind::NemoTransducer {
                m.model_type = Some("nemo_transducer".into());
            }
        }
        Kind::Qwen3Asr => {
            m.tokens = None;
            m.qwen3_asr = sherpa_onnx::OfflineQwen3ASRModelConfig {
                conv_frontend: p(&files.preprocessor),
                encoder: p(&files.encoder),
                decoder: p(&files.decoder),
                tokenizer: s(&files.tokens),
                // A VAD utterance is at most 20 s: room for its audio and text.
                max_total_len: 1024,
                max_new_tokens: 384,
                ..Default::default()
            }
        }
        Kind::NemoCtc => {
            m.nemo_ctc = sherpa_onnx::OfflineNemoEncDecCtcModelConfig {
                model: p(&files.model),
            }
        }
        Kind::Dolphin => {
            m.dolphin = sherpa_onnx::OfflineDolphinModelConfig {
                model: p(&files.model),
            }
        }
        Kind::SenseVoice => {
            m.sense_voice = sherpa_onnx::OfflineSenseVoiceModelConfig {
                model: p(&files.model),
                language: None,
                use_itn: true,
            }
        }
        Kind::Paraformer => {
            m.paraformer = sherpa_onnx::OfflineParaformerModelConfig {
                model: p(&files.model),
            }
        }
        Kind::Omnilingual => {
            m.omnilingual = sherpa_onnx::OfflineOmnilingualAsrCtcModelConfig {
                model: p(&files.model),
            }
        }
        Kind::ZipformerCtc => {
            m.zipformer_ctc = sherpa_onnx::OfflineZipformerCtcModelConfig {
                model: p(&files.model),
            }
        }
    }
    sherpa_onnx::OfflineRecognizer::create(&config)
        .map(Recognizer)
        .ok_or_else(|| {
            AppError::Stt(
                "the speech model could not be loaded; check that its folder is complete, or switch to CPU"
                    .into(),
            )
        })
}

pub const NEEDS_WHISPER: &str =
    "mixed languages need a Whisper model to tell the languages apart; download Whisper small in Settings";

/// Whisper's spoken language identification: one encoder pass and one decoder
/// step, far cheaper than a transcription.
pub struct LanguageId(sherpa_onnx::SpokenLanguageIdentification);

impl LanguageId {
    /// Builds the identifier from a Whisper folder's encoder and decoder.
    pub fn create(files: &ModelFiles, threads: i32, provider: &str) -> AppResult<Self> {
        let (Some(encoder), Some(decoder), Kind::Whisper) =
            (&files.encoder, &files.decoder, files.kind)
        else {
            return Err(AppError::Stt(NEEDS_WHISPER.into()));
        };
        let config = sherpa_onnx::SpokenLanguageIdentificationConfig {
            whisper: sherpa_onnx::SpokenLanguageIdentificationWhisperConfig {
                encoder: s(encoder),
                decoder: s(decoder),
                tail_paddings: -1,
            },
            num_threads: threads,
            debug: false,
            provider: Some(provider.into()),
        };
        sherpa_onnx::SpokenLanguageIdentification::create(&config)
            .map(LanguageId)
            .ok_or_else(|| {
                AppError::Stt(
                    "the language detector (a Whisper model) could not be loaded; download Whisper small again in Settings".into(),
                )
            })
    }

    /// The language code Whisper hears in `samples` (16 kHz mono), "" if none.
    pub fn identify(&self, samples: &[f32]) -> String {
        let stream = self.0.create_stream();
        stream.accept_waveform(16_000, samples);
        self.0
            .compute(&stream)
            .map(|r| r.lang.trim().to_ascii_lowercase())
            .unwrap_or_default()
    }
}

/// Languages Whisper easily mistakes for one another on short or accented
/// speech. When it names a language the user does not speak, a related one
/// they do speak is taken instead.
const RELATED: &[&[&str]] = &[
    &["ar", "fa", "ur", "ps", "he", "mt", "so"],
    &["en", "cy", "jw", "haw", "la"],
    &["de", "nl", "lb", "af", "yi"],
    &["es", "pt", "gl", "ca", "it"],
    &["fr", "ca", "oc", "br"],
    &["ru", "uk", "be", "bg", "sr", "mk", "kk"],
    &["hr", "sr", "bs", "sl"],
    &["no", "nn", "da", "sv"],
    &["hi", "ur", "mr", "ne", "pa"],
    &["zh", "yue", "ja"],
    &["ms", "id", "tl", "jw", "su"],
];

/// Picks which of `candidates` an utterance is in, from what Whisper heard:
/// the heard language when the user speaks it, else a related one they speak.
/// A guess matching neither is nearly never English, which Whisper names
/// reliably, so it goes to another of the user's languages: `fallback` (the
/// previous utterance's) if that is not English, else the first that is not.
/// With nothing heard at all: `fallback`, else the first candidate.
pub fn choose_language<'a>(
    heard: &str,
    candidates: &'a [String],
    fallback: Option<&'a str>,
) -> &'a str {
    if let Some(c) = candidates.iter().find(|c| c.as_str() == heard) {
        return c;
    }
    for group in RELATED.iter().filter(|g| g.contains(&heard)) {
        if let Some(c) = candidates.iter().find(|c| group.contains(&c.as_str())) {
            return c;
        }
    }
    let fallback = fallback.and_then(|f| candidates.iter().find(|c| *c == f));
    let other = (!heard.is_empty())
        .then(|| {
            fallback
                .filter(|f| *f != "en")
                .or_else(|| candidates.iter().find(|c| *c != "en"))
        })
        .flatten();
    other
        .or(fallback)
        .or(candidates.first())
        .map_or("", |c| c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for n in files {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        root
    }

    #[test]
    fn detects_and_prefers_int8() {
        let dir = tempfile::tempdir().unwrap();
        for n in [
            "encoder.onnx",
            "encoder.int8.onnx",
            "decoder.onnx",
            "decoder.int8.onnx",
            "tokens.txt",
        ] {
            std::fs::write(dir.path().join(n), b"x").unwrap();
        }
        let f = detect(dir.path()).unwrap();
        assert_eq!(f.kind, Kind::Whisper);
        assert!(f.encoder.unwrap().to_string_lossy().contains("int8"));
        assert!(f.decoder.unwrap().to_string_lossy().contains("int8"));
        let empty = tempfile::tempdir().unwrap();
        assert!(detect(empty.path()).is_none());
    }

    #[test]
    fn ort_files_are_cpu_only() {
        let v2 = folder(
            "moonshine-base-ar",
            &[
                "encoder_model.ort",
                "decoder_model_merged.ort",
                "tokens.txt",
            ],
        );
        assert!(detect(&v2.path().join("moonshine-base-ar"))
            .unwrap()
            .cpu_only());
        let w = folder("w", &["a-encoder.onnx", "a-decoder.onnx", "a-tokens.txt"]);
        assert!(!detect(&w.path().join("w")).unwrap().cpu_only());
    }

    #[test]
    fn tells_the_families_apart() {
        let v2 = folder(
            "moonshine-base-ar",
            &[
                "encoder_model.ort",
                "decoder_model_merged.ort",
                "tokens.txt",
            ],
        );
        let f = detect(&v2.path().join("moonshine-base-ar")).unwrap();
        assert_eq!(f.kind, Kind::MoonshineV2);

        let v1 = folder(
            "moonshine-tiny-en",
            &[
                "preprocess.onnx",
                "encode.int8.onnx",
                "uncached_decode.int8.onnx",
                "cached_decode.int8.onnx",
                "tokens.txt",
            ],
        );
        let f = detect(&v1.path().join("moonshine-tiny-en")).unwrap();
        assert_eq!(f.kind, Kind::MoonshineV1);
        assert!(f
            .cached_decoder
            .unwrap()
            .to_string_lossy()
            .contains("cached_decode.int8"));
        assert!(f
            .decoder
            .unwrap()
            .to_string_lossy()
            .contains("uncached_decode"));

        let tr = folder(
            "zipformer-en",
            &["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"],
        );
        assert_eq!(
            detect(&tr.path().join("zipformer-en")).unwrap().kind,
            Kind::Transducer
        );
    }

    #[test]
    fn parakeet_and_qwen3_are_recognised() {
        let p = folder(
            "parakeet-tdt-v3",
            &[
                "encoder.int8.onnx",
                "decoder.int8.onnx",
                "joiner.int8.onnx",
                "tokens.txt",
            ],
        );
        assert_eq!(
            detect(&p.path().join("parakeet-tdt-v3")).unwrap().kind,
            Kind::NemoTransducer
        );
        let q = folder(
            "qwen3-asr-0.6b",
            &[
                "conv_frontend.onnx",
                "encoder.int8.onnx",
                "decoder.int8.onnx",
            ],
        );
        let dir = q.path().join("qwen3-asr-0.6b");
        // Without its tokenizer it is not a model.
        assert!(detect(&dir).is_none());
        std::fs::create_dir_all(dir.join("tokenizer")).unwrap();
        std::fs::write(dir.join("tokenizer").join("vocab.json"), b"{}").unwrap();
        let f = detect(&dir).unwrap();
        assert_eq!(f.kind, Kind::Qwen3Asr);
        assert!(f.tokens.ends_with("tokenizer"));
        assert!(f.preprocessor.unwrap().ends_with("conv_frontend.onnx"));
        assert!(f.encoder.unwrap().ends_with("encoder.int8.onnx"));
    }

    #[test]
    fn chooses_among_the_spoken_languages() {
        let langs = vec!["en".to_string(), "ar".to_string()];
        assert_eq!(choose_language("ar", &langs, None), "ar");
        assert_eq!(choose_language("en", &langs, Some("ar")), "en");
        // Arabic heard as Persian or Urdu is still Arabic.
        assert_eq!(choose_language("fa", &langs, None), "ar");
        assert_eq!(choose_language("ur", &langs, Some("en")), "ar");
        // Arabic heard as something unrelated is not taken for English.
        assert_eq!(choose_language("tr", &langs, None), "ar");
        assert_eq!(choose_language("pt", &langs, Some("en")), "ar");
        let three = vec!["en".to_string(), "ar".to_string(), "de".to_string()];
        assert_eq!(choose_language("tr", &three, Some("de")), "de");
        assert_eq!(choose_language("tr", &three, Some("en")), "ar");
        assert_eq!(choose_language("", &langs, Some("de")), "en");
        assert_eq!(choose_language("", &langs, Some("ar")), "ar");
        assert_eq!(choose_language("ar", &[], None), "");
    }

    #[test]
    fn single_file_models_are_known_by_their_folder_name() {
        let d = folder(
            "sherpa-onnx-dolphin-base-ctc-multi-lang-int8",
            &["model.int8.onnx", "tokens.txt"],
        );
        let f = detect(
            &d.path()
                .join("sherpa-onnx-dolphin-base-ctc-multi-lang-int8"),
        )
        .unwrap();
        assert_eq!(f.kind, Kind::Dolphin);
        assert!(f.model.is_some());
        // Nothing says what a plainly named single-file folder is.
        let unknown = folder("my-model", &["model.onnx", "tokens.txt"]);
        assert!(detect(&unknown.path().join("my-model")).is_none());
        // No tokens file, no model.
        let bare = folder("whisper", &["encoder.onnx", "decoder.onnx"]);
        assert!(detect(&bare.path().join("whisper")).is_none());
    }

    /// Loads the model folder named by `LA_TEST_MODEL_DIR` (on the GPU when
    /// `LA_TEST_PROVIDER=cuda`) and decodes `LA_TEST_WAV` (16 kHz, 16-bit mono)
    /// or a second of silence: proves a real download is detected and runs.
    #[test]
    #[ignore = "needs a model folder: set LA_TEST_MODEL_DIR"]
    fn loads_a_real_model_folder() {
        let dir = std::path::PathBuf::from(
            std::env::var("LA_TEST_MODEL_DIR").expect("set LA_TEST_MODEL_DIR"),
        );
        let files = detect(&dir).expect("model folder not recognised");
        println!("kind: {}", files.kind.label());
        let provider = if std::env::var("LA_TEST_PROVIDER").as_deref() == Ok("cuda") {
            "cuda"
        } else {
            "cpu"
        };
        let opts = EngineOptions {
            threads: crate::hardware::detect().inference_threads(),
            language: String::new(),
            provider,
        };
        let started = std::time::Instant::now();
        let rec = create(&files, &opts).expect("model did not load");
        println!("{provider}: loaded in {:?}", started.elapsed());
        let samples: Vec<f32> = match std::env::var("LA_TEST_WAV") {
            Ok(wav) => {
                let bytes = std::fs::read(wav).unwrap();
                let (pairs, _) = bytes[44..].as_chunks::<2>();
                pairs
                    .iter()
                    .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
                    .collect()
            }
            Err(_) => vec![0.0; 16_000],
        };
        for round in 0..3 {
            let t = std::time::Instant::now();
            let text = rec.transcribe(&samples);
            println!("run {round}: {:?} in {:?}", text, t.elapsed());
        }
    }
}
