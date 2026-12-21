use crate::hardware::{
    classify_primary_gpu, GpuTier, GpuVendor, InstalledEncoderInfo, SystemSnapshot,
};
use crate::network::{per_stream_upload_kbps, UploadAnalysis};
use crate::platforms::{
    detect_platform, twitch_safe_uncapped_video_kbps, youtube_cap_kbps, ServiceSnapshot,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ContentStyle {
    #[default]
    BalancedGaming,
    FastPacedFps,
    ChillJustChatting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OptimizeTarget {
    #[default]
    StreamAndRecording,
    StreamingOnly,
    RecordingOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RecordingMode {
    #[default]
    QualityCqp,
    ShareStreamEncoder,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserIntent {
    #[serde(default)]
    pub content_style: ContentStyle,
    #[serde(default)]
    pub optimize_target: OptimizeTarget,
    #[serde(default)]
    pub recording_mode: RecordingMode,
    #[serde(default)]
    pub ignore_platform_caps: bool,
    #[serde(default = "default_true")]
    pub enable_vod_track: bool,
    #[serde(default)]
    pub vod_track_index: Option<u32>,
    #[serde(default = "default_true")]
    pub multistream_compat: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FineTuneOverrides {
    pub stream_encoder_id: Option<String>,
    pub stream_width: Option<u32>,
    pub stream_height: Option<u32>,
    pub fps: Option<u32>,
    pub stream_bitrate_kbps: Option<u32>,
    pub audio_bitrate_kbps: Option<u32>,
    pub stream_track_index: Option<u32>,
    pub rec_encoder_id: Option<String>,
    pub rec_cqp: Option<u32>,
    pub rec_format: Option<String>,
    pub rec_tracks_mask: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EncoderBenchSample {
    pub encoder_id: String,
    pub preset: String,
    pub fps_achieved: f64,
    pub skipped_pct: f64,
    pub avg_frame_ms: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BenchmarkResults {
    pub upload: Option<UploadAnalysis>,
    pub manual_upload_mbps: Option<f64>,
    #[serde(default)]
    pub encoder_tests: Vec<EncoderBenchSample>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CurrentProfileSnapshot {
    pub profile_name: String,
    pub mode: String,
    pub base_cx: u32,
    pub base_cy: u32,
    pub output_cx: u32,
    pub output_cy: u32,
    pub fps: u32,
    pub scale_type: String,
    pub stream_encoder: String,
    pub stream_bitrate_kbps: u32,
    pub stream_rate_control: String,
    pub apply_service_settings: bool,
    pub ignore_recommended: bool,
    pub vod_track_enabled: bool,
    pub vod_track_index: u32,
    pub track_index: u32,
    pub rec_encoder: String,
    pub rec_format: String,
    pub rec_tracks_mask: u32,
    pub audio_sample_rate: u32,
    pub audio_channels: String,
    pub track1_bitrate_kbps: u32,
    #[serde(default)]
    pub service: ServiceSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecommendRequest {
    pub system: SystemSnapshot,
    pub current: CurrentProfileSnapshot,
    #[serde(default)]
    pub intent: UserIntent,
    #[serde(default)]
    pub benchmark: BenchmarkResults,
    #[serde(default)]
    pub overrides: FineTuneOverrides,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedVideo {
    pub output_cx: u32,
    pub output_cy: u32,
    pub fps: u32,
    pub scale_type: String,
    pub use_stream_rescale: bool,
    pub stream_cx: u32,
    pub stream_cy: u32,
    pub stream_rescale_filter: u32, // 4 = OBS_SCALE_LANCZOS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedAudio {
    pub sample_rate: u32,
    pub stream_audio_encoder: String,
    pub rec_audio_encoder: String,
    pub track_index: u32,
    pub vod_track_enabled: bool,
    pub vod_track_index: u32,
    pub track_bitrate_kbps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedConfig {
    pub output_mode: String,
    pub apply_stream: bool,
    pub apply_recording: bool,
    pub ignore_recommended: bool,
    pub apply_service_settings: bool,
    pub stream_encoder_id: String,
    pub stream_encoder_settings: Value,
    pub rec_encoder_id: String,
    pub rec_encoder_settings: Value,
    pub rec_format: String,
    pub rec_tracks_mask: u32,
    pub video: PlannedVideo,
    pub audio: PlannedAudio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffRow {
    pub category: String,
    pub setting: String,
    pub before: String,
    pub after: String,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub platform_name: String,
    pub protocol: String,
    pub gpu_summary: String,
    pub stream_codec: String,
    pub stream_bitrate_kbps: u32,
    pub effective_bpp: f64,
    pub raw_bpp: f64,
    pub quality_label: String,
    pub plan: PlannedConfig,
    pub diff: Vec<DiffRow>,
    pub reasons: Vec<String>,
    pub warnings: Vec<String>,
}

fn codec_efficiency_mult(codec: &str) -> f64 {
    match codec {
        "av1" => 1.42,
        "hevc" => 1.30,
        _ => 1.0,
    }
}

fn encoder_vendor_score(enc: &InstalledEncoderInfo, preferred_vendor: GpuVendor) -> i32 {
    let id = enc.id.to_ascii_lowercase();
    if !enc.is_hardware {
        return 10;
    }
    let is_nv = id.contains("nvenc");
    let is_amd = id.contains("amf");
    let is_qsv = id.contains("qsv");
    let match_bonus = match preferred_vendor {
        GpuVendor::Nvidia if is_nv => 40,
        GpuVendor::Amd if is_amd => 40,
        GpuVendor::Intel if is_qsv => 40,
        _ => 0,
    };
    let tex_bonus = if id.contains("tex") || id.contains("texture") || id.contains("v2") {
        15
    } else if id.contains("fallback") {
        -10
    } else {
        5
    };
    50 + match_bonus + tex_bonus
}

fn select_best_encoder<'a>(
    encoders: &'a [InstalledEncoderInfo],
    allowed_codecs: &[String],
    preferred_vendor: GpuVendor,
    bench: &[EncoderBenchSample],
) -> Option<&'a InstalledEncoderInfo> {
    let codec_rank = |c: &str| match c {
        "av1" => 3,
        "hevc" => 2,
        "h264" => 1,
        _ => 0,
    };

    encoders
        .iter()
        .filter(|e| {
            allowed_codecs
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&e.codec))
        })
        .filter(|e| {
            // Skip any encoder that explicitly failed a benchmark unless nothing else exists.
            !bench.iter().any(|b| b.encoder_id == e.id && !b.passed)
        })
        .max_by_key(|e| {
            let hw_first = i32::from(e.is_hardware);
            (
                hw_first,
                codec_rank(&e.codec),
                encoder_vendor_score(e, preferred_vendor),
            )
        })
        .or_else(|| {
            encoders
                .iter()
                .filter(|e| {
                    allowed_codecs
                        .iter()
                        .any(|c| c.eq_ignore_ascii_case(&e.codec))
                })
                .max_by_key(|e| {
                    (
                        i32::from(e.is_hardware),
                        encoder_vendor_score(e, preferred_vendor),
                    )
                })
        })
}

fn select_audio_encoder(encoders: &[InstalledEncoderInfo], protocol: &str) -> String {
    if protocol == "WHIP" {
        return "ffmpeg_opus".to_string();
    }
    if encoders.iter().any(|e| e.id == "CoreAudio_AAC") {
        "CoreAudio_AAC".to_string()
    } else {
        "ffmpeg_aac".to_string()
    }
}

fn aspect_matched_dim(base_w: u32, base_h: u32, target_h: u32) -> (u32, u32) {
    let h = target_h.min(base_h).max(360);
    let h_aligned = ((h + 4) / 8) * 8;
    let w_raw = ((base_w as f64) * (h_aligned as f64) / (base_h.max(1) as f64)).round() as u32;
    let w_aligned = (((w_raw + 4) / 8) * 8).clamp(640, base_w.max(640));
    let h_clamped = h_aligned.clamp(360, base_h.max(360));
    (w_aligned, h_clamped)
}

#[allow(clippy::too_many_arguments)]
fn build_stream_encoder_json(
    enc: &InstalledEncoderInfo,
    codec: &str,
    bitrate_kbps: u32,
    keyint_sec: u32,
    protocol: &str,
    tier: GpuTier,
    style: ContentStyle,
    cpu_cores: u32,
    bench_tight: bool,
) -> Value {
    let id = enc.id.to_ascii_lowercase();
    let is_whip = protocol == "WHIP";

    if id.contains("nvenc") {
        let preset_val = if is_whip || bench_tight || tier == GpuTier::NvidiaLegacy {
            "p4"
        } else if style == ContentStyle::FastPacedFps {
            "p5"
        } else {
            "p6"
        };
        let preset_key = if enc.has_prop("preset2") || enc.properties.is_empty() {
            "preset2"
        } else {
            "preset"
        };
        let lookahead = !is_whip
            && !bench_tight
            && style != ContentStyle::FastPacedFps
            && matches!(
                tier,
                GpuTier::NvidiaModernDualOrBlackwellAda | GpuTier::NvidiaAmpereTuring
            )
            && (style == ContentStyle::ChillJustChatting
                || tier == GpuTier::NvidiaModernDualOrBlackwellAda);
        let profile = if codec == "h264" { "high" } else { "main" };
        let bf_key = if !enc.properties.is_empty() && enc.has_prop("bframes") && !enc.has_prop("bf")
        {
            "bframes"
        } else {
            "bf"
        };
        let mut obj = json!({
            "rate_control": "CBR",
            "bitrate": bitrate_kbps,
            "keyint_sec": keyint_sec,
            "tune": if is_whip { "ll" } else { "hq" },
            "multipass": if is_whip || bench_tight { "disabled" } else { "qres" },
            "profile": profile,
            "lookahead": lookahead,
        });
        obj[preset_key] = json!(preset_val);
        obj[bf_key] = json!(if is_whip { 0 } else { 2 });
        if enc.properties.is_empty() {
            obj["adaptive_quantization"] = json!(true);
            obj["psycho_aq"] = json!(true);
        } else {
            if enc.has_prop("adaptive_quantization") {
                obj["adaptive_quantization"] = json!(true);
            }
            if enc.has_prop("psycho_aq") {
                obj["psycho_aq"] = json!(true);
            }
        }
        obj
    } else if id.contains("amf") {
        let rc = if !is_whip && tier == GpuTier::AmdRdna3Plus && enc.has_rc("HQCBR") {
            "HQCBR"
        } else {
            "CBR"
        };
        let preset = if is_whip
            || bench_tight
            || (style == ContentStyle::FastPacedFps && tier != GpuTier::AmdRdna3Plus)
        {
            "balanced"
        } else {
            "quality"
        };
        let bf = if is_whip || tier != GpuTier::AmdRdna3Plus {
            0
        } else {
            2
        };
        let mut obj = json!({
            "rate_control": rc,
            "bitrate": bitrate_kbps,
            "keyint_sec": keyint_sec,
            "preset": preset,
            "profile": if codec == "h264" { "high" } else { "main" },
            "bf": bf
        });
        if !is_whip && rc == "CBR" {
            obj["ffmpeg_opts"] =
                json!("FillerDataEnable=true HighMotionQualityBoostEnable=true EnableVBAQ=true");
        }
        obj
    } else if id.contains("qsv") {
        let tu = if is_whip || bench_tight || tier == GpuTier::IntelLegacyOrOther {
            "TU5"
        } else if tier == GpuTier::IntelArcOrCoreUltra {
            "TU3"
        } else {
            "TU4"
        };
        let bf_key = if enc.properties.is_empty() || enc.has_prop("bframes") {
            "bframes"
        } else {
            "bf"
        };
        let mut obj = json!({
            "rate_control": "CBR",
            "bitrate": bitrate_kbps,
            "keyint_sec": keyint_sec,
            "target_usage": tu,
            "profile": if codec == "h264" { "high" } else { "main" },
            "async_depth": 4,
            "latency": if is_whip { "ultra-low" } else { "normal" }
        });
        obj[bf_key] = json!(if is_whip { 0 } else { 2 });
        obj
    } else {
        // Software x264
        let preset =
            if is_whip || bench_tight || cpu_cores < 12 || style == ContentStyle::FastPacedFps {
                "veryfast"
            } else {
                "fast"
            };
        let mut obj = json!({
            "rate_control": "CBR",
            "bitrate": bitrate_kbps,
            "keyint_sec": keyint_sec,
            "preset": preset,
            "profile": "high"
        });
        if is_whip {
            obj["tune"] = json!("zerolatency");
        }
        obj
    }
}

fn build_record_encoder_json(
    enc: &InstalledEncoderInfo,
    codec: &str,
    cqp: u32,
    tier: GpuTier,
) -> Value {
    let id = enc.id.to_ascii_lowercase();
    if id.contains("nvenc") {
        let preset_key = if enc.has_prop("preset2") || enc.properties.is_empty() {
            "preset2"
        } else {
            "preset"
        };
        let bf_key = if !enc.properties.is_empty() && enc.has_prop("bframes") && !enc.has_prop("bf")
        {
            "bframes"
        } else {
            "bf"
        };
        let mut obj = json!({
            "rate_control": "CQP",
            "cqp": cqp,
            "keyint_sec": 2,
            "tune": "hq",
            "multipass": "qres",
            "profile": if codec == "h264" { "high" } else { "main" },
            "lookahead": false,
        });
        obj[preset_key] = json!("p5");
        obj[bf_key] = json!(2);
        if enc.properties.is_empty() {
            obj["adaptive_quantization"] = json!(true);
            obj["psycho_aq"] = json!(true);
        } else {
            if enc.has_prop("adaptive_quantization") {
                obj["adaptive_quantization"] = json!(true);
            }
            if enc.has_prop("psycho_aq") {
                obj["psycho_aq"] = json!(true);
            }
        }
        obj
    } else if id.contains("amf") {
        let preset = if enc.has_preset("highQuality") {
            "highQuality"
        } else {
            "quality"
        };
        json!({
            "rate_control": "CQP",
            "cqp": cqp,
            "keyint_sec": 2,
            "preset": preset,
            "profile": if codec == "h264" { "high" } else { "main" },
            "bf": if tier == GpuTier::AmdRdna3Plus { 2 } else { 0 }
        })
    } else if id.contains("qsv") {
        let use_icq = enc.properties.is_empty() || enc.has_rc("ICQ");
        let bf_key = if enc.properties.is_empty() || enc.has_prop("bframes") {
            "bframes"
        } else {
            "bf"
        };
        let mut obj = if use_icq {
            json!({
                "rate_control": "ICQ",
                "icq_quality": cqp,
                "keyint_sec": 2,
                "target_usage": "TU4",
                "profile": if codec == "h264" { "high" } else { "main" },
            })
        } else {
            json!({
                "rate_control": "CQP",
                "cqp": cqp,
                "keyint_sec": 2,
                "target_usage": "TU4",
                "profile": if codec == "h264" { "high" } else { "main" },
            })
        };
        obj[bf_key] = json!(2);
        obj
    } else {
        json!({
            "rate_control": "CRF",
            "crf": cqp,
            "keyint_sec": 2,
            "preset": "veryfast",
            "profile": "high"
        })
    }
}

fn format_tracks_mask(mask: u32) -> String {
    let m = mask & 0x3F;
    if m == 0x3F {
        return "Tracks 1-6".to_string();
    }
    let tracks: Vec<String> = (1..=6u32)
        .filter(|t| (m & (1 << (t - 1))) != 0)
        .map(|t| t.to_string())
        .collect();
    match tracks.len() {
        0 => "None".to_string(),
        1 => format!("Track {}", tracks[0]),
        _ => format!("Tracks {}", tracks.join(", ")),
    }
}

fn push_diff(diff: &mut Vec<DiffRow>, cat: &str, setting: &str, before: String, after: String) {
    let changed = before != after;
    diff.push(DiffRow {
        category: cat.to_string(),
        setting: setting.to_string(),
        before,
        after,
        changed,
    });
}

pub fn recommend(req: &RecommendRequest) -> Recommendation {
    let (primary_gpu, vendor, tier) = classify_primary_gpu(&req.system.gpus);
    let gpu_summary = match &primary_gpu {
        Some(g) => format!("{} ({:.1} GB VRAM)", g.name, g.vram_mb as f64 / 1024.0),
        None => "Software (no hardware GPU detected)".to_string(),
    };

    let apply_stream = req.intent.optimize_target != OptimizeTarget::RecordingOnly;
    let apply_recording = req.intent.optimize_target != OptimizeTarget::StreamingOnly;

    let plat = detect_platform(&req.current.service);
    let base_cx = req.current.base_cx.max(1280);
    let base_cy = req.current.base_cy.max(720);
    let mut reasons = Vec::new();
    let mut warnings = Vec::new();

    if req.current.mode != "Advanced" {
        reasons.push(
            "Switched Output Mode from Simple to Advanced so multipass, B-frames, audio tracks, and CQP recording are unlocked."
                .to_string(),
        );
    }

    // Audio & VOD track resolution (before bitrate math so dual-track VOD audio is accounted for)
    let track_index = req
        .overrides
        .stream_track_index
        .unwrap_or(req.current.track_index)
        .clamp(1, 6);
    let enable_vod = apply_stream && req.intent.enable_vod_track && plat.supports_twitch_vod_track;
    let requested_vod = req
        .intent
        .vod_track_index
        .unwrap_or(req.current.vod_track_index);
    let vod_track_index = if (1..=6).contains(&requested_vod) && requested_vod != track_index {
        requested_vod
    } else if track_index == 2 {
        1
    } else {
        2
    };
    if enable_vod && req.intent.vod_track_index == Some(track_index) {
        warnings.push(format!(
            "VOD Track cannot share Track {track_index} with Live Stream Audio — shifted VOD Track to Track {vod_track_index}."
        ));
    }
    let active_audio_tracks: u32 = if enable_vod { 2 } else { 1 };
    let base_audio_kbps = req.overrides.audio_bitrate_kbps.unwrap_or(
        if req.intent.content_style == ContentStyle::ChillJustChatting {
            192
        } else {
            160
        },
    );

    // Effective allowed codecs (respect OBS Multistream zero-copy H.264 compatibility if requested)
    let mut allowed_codecs = plat.allowed_codecs.clone();
    let ms_active = req.current.service.multistream_enabled_count > 0;
    if apply_stream
        && ms_active
        && req.intent.multistream_compat
        && req.current.service.multistream_needs_h264
    {
        allowed_codecs = vec!["h264".to_string()];
        reasons.push(format!(
            "Kept H.264 for zero-copy compatibility with {} enabled OBS Multistream destination(s).",
            req.current.service.multistream_enabled_count
        ));
    }

    // Stream encoder
    let fallback_sw = InstalledEncoderInfo {
        id: "obs_x264".into(),
        codec: "h264".into(),
        display_name: "x264".into(),
        is_hardware: false,
        properties: vec![],
        rate_controls: vec!["CBR".into()],
        presets: vec!["veryfast".into()],
    };
    let chosen_stream_enc = if let Some(ref ovr_id) = req.overrides.stream_encoder_id {
        req.system
            .encoders
            .iter()
            .find(|e| &e.id == ovr_id)
            .cloned()
            .unwrap_or_else(|| {
                select_best_encoder(
                    &req.system.encoders,
                    &allowed_codecs,
                    vendor,
                    &req.benchmark.encoder_tests,
                )
                .cloned()
                .unwrap_or_else(|| fallback_sw.clone())
            })
    } else {
        select_best_encoder(
            &req.system.encoders,
            &allowed_codecs,
            vendor,
            &req.benchmark.encoder_tests,
        )
        .cloned()
        .unwrap_or_else(|| fallback_sw.clone())
    };
    let stream_codec = chosen_stream_enc.codec.to_ascii_lowercase();
    let codec_mult = codec_efficiency_mult(&stream_codec);

    // Determine network available video bitrate (never recommend insane gigabit numbers!)
    let extra = if ms_active && req.intent.multistream_compat {
        req.current.service.multistream_enabled_count
    } else {
        0
    };
    let total_audio_kbps_est = active_audio_tracks.saturating_mul(base_audio_kbps);
    let mut upload_source_note = String::new();
    let network_video_cap: u32 = if !apply_stream {
        u32::MAX
    } else if let Some(ref up) = req.benchmark.upload {
        let avail_kbps = per_stream_upload_kbps(up.safe_total_upload_kbps, extra);
        upload_source_note = format!(
            "Measured {:.1} Mbps sustained ({} · {}% headroom reserved)",
            up.p15_sustained_mbps,
            up.stability_label,
            ((1.0 - up.headroom_factor) * 100.0).round() as u32
        );
        avail_kbps.saturating_sub(total_audio_kbps_est).max(1_500)
    } else if let Some(manual) = req.benchmark.manual_upload_mbps {
        let total_safe = (manual.max(1.0) * 1000.0 * 0.75).round() as u32;
        let safe_kbps = per_stream_upload_kbps(total_safe, extra);
        upload_source_note = format!("Manual {:.1} Mbps upload (25% headroom reserved)", manual);
        safe_kbps.saturating_sub(total_audio_kbps_est).max(1_500)
    } else {
        warnings.push(
            "Upload speed not measured yet — run the ~6s benchmark (or enter upload Mbps) to verify headroom."
                .to_string(),
        );
        u32::MAX
    };

    // Determine platform bitrate cap
    let platform_cap = if plat.platform_id == "youtube" {
        let eff_h = base_cy.min(plat.max_height);
        youtube_cap_kbps(eff_h, &stream_codec, req.intent.ignore_platform_caps)
    } else if plat.platform_id == "twitch" && req.intent.ignore_platform_caps {
        twitch_safe_uncapped_video_kbps(active_audio_tracks, base_audio_kbps)
    } else if req.intent.ignore_platform_caps {
        plat.safe_uncapped_max_kbps
    } else {
        plat.official_max_kbps
    };

    let mut target_kbps = platform_cap.min(network_video_cap).clamp(1_500, 40_000);
    // Round cleanly to nearest 100 Kbps.
    target_kbps = ((target_kbps + 50) / 100) * 100;
    if let Some(ovr_br) = req.overrides.stream_bitrate_kbps {
        target_kbps = ovr_br.clamp(1_500, 40_000);
    }

    // Refine audio bitrate for high-bitrate or chill streams
    let final_audio_kbps = req.overrides.audio_bitrate_kbps.unwrap_or_else(|| {
        if apply_stream
            && (target_kbps >= 10_000
                || (req.intent.content_style == ContentStyle::ChillJustChatting
                    && target_kbps >= 6_500))
        {
            192
        } else {
            160
        }
    });

    // Re-clamp Twitch uncapped video bitrate against the finalized audio bitrate
    if apply_stream
        && plat.platform_id == "twitch"
        && req.intent.ignore_platform_caps
        && req.overrides.stream_bitrate_kbps.is_none()
    {
        target_kbps = target_kbps.min(twitch_safe_uncapped_video_kbps(
            active_audio_tracks,
            final_audio_kbps,
        ));
    }

    if apply_stream && !upload_source_note.is_empty() {
        reasons.push(format!(
            "{upload_source_note} → clamped safely to {} Kbps for {}.",
            target_kbps, plat.display_name
        ));
    }
    if apply_stream
        && req.intent.ignore_platform_caps
        && plat.platform_id == "twitch"
        && req.overrides.stream_bitrate_kbps.is_none()
    {
        let muxed = target_kbps + active_audio_tracks * final_audio_kbps;
        reasons.push(format!(
            "Ignore Platform Caps is ON — set video to {} Kbps (+ {}×{} Kbps audio = {} Kbps muxed, keeping CBR spikes safely under Twitch's ~8,500 Kbps black-screen cutoff).",
            target_kbps, active_audio_tracks, final_audio_kbps, muxed
        ));
    }
    if apply_stream && plat.platform_id == "twitch" {
        let muxed = target_kbps + active_audio_tracks * final_audio_kbps;
        if muxed > 8_150 {
            warnings.push(format!(
                "Total muxed bitrate ({} Kbps video + {}×{} Kbps audio = {} Kbps) risks tripping Twitch's ~8,500 Kbps black-screen cutoff on high-motion CBR spikes.",
                target_kbps, active_audio_tracks, final_audio_kbps, muxed
            ));
        }
    }

    // Check if benchmark detected frame drops on the chosen encoder
    let bench_sample = req
        .benchmark
        .encoder_tests
        .iter()
        .find(|b| b.encoder_id == chosen_stream_enc.id);
    let bench_tight = bench_sample
        .map(|b| !b.passed || b.skipped_pct > 1.0)
        .unwrap_or(false);

    // Resolution & FPS ladder based on BPP motion target
    let min_eff_bpp = match req.intent.content_style {
        ContentStyle::FastPacedFps => 0.060,
        ContentStyle::BalancedGaming => 0.052,
        ContentStyle::ChillJustChatting => 0.040,
    };
    let max_fps = plat
        .max_fps
        .min(if req.system.monitor_hz >= 50 || req.current.fps >= 50 {
            60
        } else {
            30
        });
    let mut fps = if target_kbps < 3_200 { 30 } else { max_fps };
    if bench_sample.map(|b| b.skipped_pct > 3.5).unwrap_or(false) {
        fps = 30;
        warnings.push(
            "Encoder benchmark saw >3.5% skipped frames — stepped FPS to 30 for stability."
                .to_string(),
        );
    }
    if let Some(ovr_fps) = req.overrides.fps {
        fps = ovr_fps.clamp(24, 60);
    }

    let ladder_heights = [2160u32, 1440, 1080, 936, 864, 720];
    let mut picked = aspect_matched_dim(base_cx, base_cy, 720);
    for &h in &ladder_heights {
        if h > base_cy || h > plat.max_height {
            continue;
        }
        let (cw, ch) = aspect_matched_dim(base_cx, base_cy, h);
        if cw > plat.max_width {
            continue;
        }
        // Recalculate YouTube per-tier cap when exploring higher resolutions
        let tier_cap =
            if plat.platform_id == "youtube" && req.overrides.stream_bitrate_kbps.is_none() {
                youtube_cap_kbps(ch, &stream_codec, req.intent.ignore_platform_caps)
                    .min(network_video_cap)
            } else {
                target_kbps
            };
        let eff_bpp =
            ((tier_cap as f64) * 1000.0) / ((cw as f64) * (ch as f64) * (fps as f64)) * codec_mult;
        if eff_bpp >= min_eff_bpp {
            picked = (cw, ch);
            if plat.platform_id == "youtube" && req.overrides.stream_bitrate_kbps.is_none() {
                target_kbps = ((tier_cap.clamp(1_500, 40_000) + 50) / 100) * 100;
            }
            break;
        }
    }
    if let (Some(ow), Some(oh)) = (req.overrides.stream_width, req.overrides.stream_height) {
        if ow >= 640 && oh >= 360 {
            picked = (ow & !1, oh & !1);
        }
    }
    let (stream_w, stream_h) = picked;

    let raw_bpp =
        ((target_kbps as f64) * 1000.0) / ((stream_w as f64) * (stream_h as f64) * (fps as f64));
    let effective_bpp = raw_bpp * codec_mult;
    let quality_label = if effective_bpp >= 0.080 {
        "Ultra Crisp"
    } else if effective_bpp >= 0.060 {
        "Crisp High-Motion"
    } else if effective_bpp >= 0.048 {
        "Balanced"
    } else {
        "Soft in Fast Motion"
    }
    .to_string();

    if apply_stream
        && (stream_w < base_cx || stream_h < base_cy)
        && req.intent.content_style != ContentStyle::ChillJustChatting
    {
        reasons.push(format!(
            "Picked {}x{} @ {}fps ({:.3} eff. BPP, Lanczos) instead of native {}x{} so fast motion stays sharp inside {} Kbps.",
            stream_w, stream_h, fps, effective_bpp, base_cx, base_cy, target_kbps
        ));
    }

    // Recording encoder (prefer AV1 > HEVC > H.264 on same GPU when QualityCqp)
    let use_share_rec = apply_stream
        && apply_recording
        && req.intent.recording_mode == RecordingMode::ShareStreamEncoder;
    let rec_codecs = vec!["av1".to_string(), "hevc".to_string(), "h264".to_string()];
    let chosen_rec_enc = if let Some(ref ovr_id) = req.overrides.rec_encoder_id {
        req.system
            .encoders
            .iter()
            .find(|e| &e.id == ovr_id)
            .cloned()
            .unwrap_or_else(|| chosen_stream_enc.clone())
    } else {
        select_best_encoder(&req.system.encoders, &rec_codecs, vendor, &[])
            .cloned()
            .unwrap_or_else(|| chosen_stream_enc.clone())
    };
    let rec_cqp = req.overrides.rec_cqp.unwrap_or_else(|| {
        if chosen_rec_enc.codec == "av1" {
            22
        } else if req.intent.content_style == ContentStyle::FastPacedFps {
            21
        } else {
            20
        }
    });
    let rec_format = req
        .overrides
        .rec_format
        .clone()
        .unwrap_or_else(|| "mkv".to_string());

    // Keep native recording canvas via [AdvOut] UseRescale when stream is downscaled,
    // or directly at native base resolution for RecordingOnly!
    let (output_cx, output_cy, use_rescale, fps) = if !apply_stream {
        let rec_fps = req
            .overrides
            .fps
            .unwrap_or(if req.system.monitor_hz >= 50 || req.current.fps >= 50 {
                60
            } else {
                30
            })
            .clamp(24, 60);
        (base_cx, base_cy, false, rec_fps)
    } else if apply_recording && !use_share_rec && (stream_w < base_cx || stream_h < base_cy) {
        reasons.push(format!(
            "Kept [Video] Output at native {}x{} for {} CQP recordings while downscaling only the stream via Lanczos.",
            base_cx,
            base_cy,
            chosen_rec_enc.codec.to_uppercase()
        ));
        (base_cx, base_cy, true, fps)
    } else {
        (stream_w, stream_h, false, fps)
    };

    // Recording track bitmask includes live track + VOD track (when enabled)
    let live_bit = 1u32 << (track_index - 1);
    let vod_bit = if enable_vod {
        1u32 << (vod_track_index - 1)
    } else {
        0
    };
    let rec_tracks_mask =
        req.overrides
            .rec_tracks_mask
            .unwrap_or(if req.current.rec_tracks_mask > 1 {
                (req.current.rec_tracks_mask | live_bit | vod_bit) & 0x3F
            } else {
                (live_bit | vod_bit) & 0x3F
            });

    let stream_settings = build_stream_encoder_json(
        &chosen_stream_enc,
        &stream_codec,
        target_kbps,
        plat.keyint_sec,
        &plat.protocol,
        tier,
        req.intent.content_style,
        req.system.cpu_cores,
        bench_tight,
    );
    let rec_settings = if use_share_rec {
        json!({})
    } else {
        build_record_encoder_json(&chosen_rec_enc, &chosen_rec_enc.codec, rec_cqp, tier)
    };
    let rec_encoder_id = if use_share_rec {
        "none".to_string()
    } else {
        chosen_rec_enc.id.clone()
    };

    let stream_audio_enc = select_audio_encoder(&req.system.encoders, &plat.protocol);
    let rec_audio_enc = select_audio_encoder(&req.system.encoders, "RTMP");
    let sample_rate = if req.current.audio_sample_rate == 44_100 {
        44_100
    } else {
        48_000
    };

    // Build crisp Before -> After diff
    let mut diff = Vec::new();
    push_diff(
        &mut diff,
        "Output",
        "Output Mode",
        req.current.mode.clone(),
        "Advanced".to_string(),
    );
    if apply_stream {
        push_diff(
            &mut diff,
            "Stream",
            "Service Caps",
            if req.current.ignore_recommended {
                "Ignored (uncapped)"
            } else {
                "Enforced"
            }
            .to_string(),
            if req.intent.ignore_platform_caps {
                "Ignored (safe ceiling)"
            } else {
                "Enforced"
            }
            .to_string(),
        );
        push_diff(
            &mut diff,
            "Stream",
            "Video Encoder",
            req.current.stream_encoder.clone(),
            chosen_stream_enc.id.clone(),
        );
        push_diff(
            &mut diff,
            "Stream",
            "Resolution @ FPS",
            format!(
                "{}x{} @ {} fps",
                req.current.output_cx, req.current.output_cy, req.current.fps
            ),
            format!("{stream_w}x{stream_h} @ {fps} fps"),
        );
        push_diff(
            &mut diff,
            "Stream",
            "Rate Control / Bitrate",
            format!(
                "{} {} Kbps",
                req.current.stream_rate_control, req.current.stream_bitrate_kbps
            ),
            format!(
                "{} {target_kbps} Kbps",
                stream_settings
                    .get("rate_control")
                    .and_then(Value::as_str)
                    .unwrap_or("CBR")
            ),
        );
        let lower_id = chosen_stream_enc.id.to_ascii_lowercase();
        let tuning = if lower_id.contains("nvenc") {
            let p = stream_settings
                .get("preset2")
                .or_else(|| stream_settings.get("preset"))
                .and_then(Value::as_str)
                .unwrap_or("p5");
            let la = stream_settings
                .get("lookahead")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some(format!(
                "{} · {} · AQ on · Look-ahead {}",
                p.to_uppercase(),
                stream_settings
                    .get("multipass")
                    .and_then(Value::as_str)
                    .unwrap_or("qres"),
                if la { "on" } else { "off" }
            ))
        } else if lower_id.contains("amf") {
            let p = stream_settings
                .get("preset")
                .and_then(Value::as_str)
                .unwrap_or("quality");
            let bf = stream_settings
                .get("bf")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let opts = if stream_settings.get("ffmpeg_opts").is_some() {
                " · VBAQ/Filler"
            } else {
                ""
            };
            Some(format!("{p} · B-frames {bf}{opts}"))
        } else if lower_id.contains("qsv") {
            let tu = stream_settings
                .get("target_usage")
                .and_then(Value::as_str)
                .unwrap_or("TU4");
            let bf = stream_settings
                .get("bframes")
                .or_else(|| stream_settings.get("bf"))
                .and_then(Value::as_i64)
                .unwrap_or(2);
            Some(format!("{tu} · B-frames {bf}"))
        } else {
            stream_settings
                .get("preset")
                .and_then(Value::as_str)
                .map(|p| format!("x264 {p}"))
        };
        if let Some(t_str) = tuning {
            push_diff(
                &mut diff,
                "Stream",
                "Encoder Tuning",
                "OBS default".to_string(),
                t_str,
            );
        }
    }
    push_diff(
        &mut diff,
        "Video",
        "Output Canvas",
        format!(
            "{}x{} @ {} fps ({})",
            req.current.output_cx, req.current.output_cy, req.current.fps, req.current.scale_type
        ),
        format!(
            "{output_cx}x{output_cy} @ {fps} fps (lanczos){}",
            if use_rescale { " + stream rescale" } else { "" }
        ),
    );
    if apply_recording {
        push_diff(
            &mut diff,
            "Record",
            "Encoder / Quality",
            req.current.rec_encoder.clone(),
            if use_share_rec {
                "Same as stream (0% extra load)".to_string()
            } else {
                format!(
                    "{} ({} {})",
                    chosen_rec_enc.id,
                    rec_settings
                        .get("rate_control")
                        .and_then(Value::as_str)
                        .unwrap_or("CQP"),
                    rec_cqp
                )
            },
        );
        push_diff(
            &mut diff,
            "Record",
            "Format / Tracks",
            format!(
                "{} ({})",
                req.current.rec_format,
                format_tracks_mask(req.current.rec_tracks_mask)
            ),
            format!("{rec_format} ({})", format_tracks_mask(rec_tracks_mask)),
        );
    }
    if apply_stream {
        push_diff(
            &mut diff,
            "Audio",
            "Live / VOD Track",
            format!(
                "Track {} ({} Kbps) · VOD {}",
                req.current.track_index.clamp(1, 6),
                req.current.track1_bitrate_kbps,
                if req.current.vod_track_enabled {
                    format!("Track {}", req.current.vod_track_index.clamp(1, 6))
                } else {
                    "off".to_string()
                }
            ),
            format!(
                "Track {track_index} ({final_audio_kbps} Kbps) · VOD {}",
                if enable_vod {
                    format!("Track {vod_track_index}")
                } else {
                    "off".to_string()
                }
            ),
        );
    }

    Recommendation {
        platform_name: plat.display_name,
        protocol: plat.protocol,
        gpu_summary,
        stream_codec: stream_codec.to_uppercase(),
        stream_bitrate_kbps: target_kbps,
        effective_bpp,
        raw_bpp,
        quality_label,
        plan: PlannedConfig {
            output_mode: "Advanced".to_string(),
            apply_stream,
            apply_recording,
            ignore_recommended: req.intent.ignore_platform_caps,
            apply_service_settings: !req.intent.ignore_platform_caps,
            stream_encoder_id: chosen_stream_enc.id,
            stream_encoder_settings: stream_settings,
            rec_encoder_id,
            rec_encoder_settings: rec_settings,
            rec_format,
            rec_tracks_mask,
            video: PlannedVideo {
                output_cx,
                output_cy,
                fps,
                scale_type: "lanczos".to_string(),
                use_stream_rescale: use_rescale,
                stream_cx: stream_w,
                stream_cy: stream_h,
                stream_rescale_filter: 4,
            },
            audio: PlannedAudio {
                sample_rate,
                stream_audio_encoder: stream_audio_enc,
                rec_audio_encoder: rec_audio_enc,
                track_index,
                vod_track_enabled: enable_vod,
                vod_track_index,
                track_bitrate_kbps: final_audio_kbps,
            },
        },
        diff,
        reasons,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::GpuAdapterInfo;
    use crate::network::analyze_upload_samples;

    fn rtx_5060_ti_system() -> SystemSnapshot {
        SystemSnapshot {
            gpus: vec![GpuAdapterInfo {
                name: "NVIDIA GeForce RTX 5060 Ti".into(),
                vendor_id: 0x10DE,
                device_id: 0x2D04,
                vram_mb: 16384,
            }],
            cpu_name: "AMD Ryzen 9 9900X".into(),
            cpu_cores: 12,
            cpu_threads: 24,
            ram_mb: 32768,
            monitor_width: 1920,
            monitor_height: 1080,
            monitor_hz: 165,
            encoders: vec![
                InstalledEncoderInfo {
                    id: "obs_nvenc_h264_tex".into(),
                    codec: "h264".into(),
                    display_name: "NVIDIA NVENC H.264".into(),
                    is_hardware: true,
                    ..Default::default()
                },
                InstalledEncoderInfo {
                    id: "obs_nvenc_hevc_tex".into(),
                    codec: "hevc".into(),
                    display_name: "NVIDIA NVENC HEVC".into(),
                    is_hardware: true,
                    ..Default::default()
                },
                InstalledEncoderInfo {
                    id: "obs_nvenc_av1_tex".into(),
                    codec: "av1".into(),
                    display_name: "NVIDIA NVENC AV1".into(),
                    is_hardware: true,
                    ..Default::default()
                },
                InstalledEncoderInfo {
                    id: "obs_x264".into(),
                    codec: "h264".into(),
                    display_name: "x264".into(),
                    is_hardware: false,
                    ..Default::default()
                },
            ],
        }
    }

    fn base_profile(service_name: &str, url: &str) -> CurrentProfileSnapshot {
        CurrentProfileSnapshot {
            profile_name: "Main".into(),
            mode: "Simple".into(),
            base_cx: 1920,
            base_cy: 1080,
            output_cx: 1920,
            output_cy: 1080,
            fps: 60,
            scale_type: "bicubic".into(),
            stream_encoder: "obs_x264".into(),
            stream_bitrate_kbps: 6000,
            stream_rate_control: "CBR".into(),
            apply_service_settings: true,
            ignore_recommended: false,
            vod_track_enabled: false,
            track_index: 1,
            vod_track_index: 2,
            rec_encoder: "none".into(),
            rec_format: "mkv".into(),
            rec_tracks_mask: 1,
            audio_sample_rate: 48000,
            audio_channels: "Stereo".into(),
            track1_bitrate_kbps: 160,
            service: ServiceSnapshot {
                service_type: "rtmp_common".into(),
                service_name: service_name.into(),
                server_url: url.into(),
                protocol: "RTMP".into(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn twitch_fast_fps_picks_936p60_stream_and_native_1080p_av1_cqp_rec() {
        let req = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: base_profile("Twitch", "auto"),
            intent: UserIntent {
                content_style: ContentStyle::FastPacedFps,
                optimize_target: OptimizeTarget::StreamAndRecording,
                recording_mode: RecordingMode::QualityCqp,
                ignore_platform_caps: false,
                enable_vod_track: true,
                vod_track_index: None,
                multistream_compat: false,
            },
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[40.0, 39.0, 41.0], &[15.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert_eq!(r.plan.output_mode, "Advanced");
        assert_eq!(r.plan.stream_encoder_id, "obs_nvenc_h264_tex");
        assert_eq!(r.stream_bitrate_kbps, 6000);
        assert_eq!(
            (r.plan.video.stream_cx, r.plan.video.stream_cy),
            (1664, 936)
        );
        assert!(r.plan.video.use_stream_rescale);
        assert_eq!(r.plan.video.stream_rescale_filter, 4);
        assert_eq!(
            (r.plan.video.output_cx, r.plan.video.output_cy),
            (1920, 1080)
        );
        assert_eq!(r.plan.rec_encoder_id, "obs_nvenc_av1_tex");
        assert_eq!(r.plan.stream_encoder_settings["lookahead"], false);
        assert!(r.plan.audio.vod_track_enabled);
    }

    #[test]
    fn twitch_ignore_caps_accounts_for_muxed_vod_audio() {
        // Dual-track VOD ON (2 × 160 = 320 Kbps audio) -> 7,700 Kbps video (8,020 Kbps muxed avg)
        let req_vod = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: base_profile("Twitch", "auto"),
            intent: UserIntent {
                content_style: ContentStyle::FastPacedFps,
                ignore_platform_caps: true,
                enable_vod_track: true,
                ..Default::default()
            },
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[500.0, 495.0, 510.0], &[10.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r_vod = recommend(&req_vod);
        assert_eq!(r_vod.stream_bitrate_kbps, 7700);
        assert!(r_vod.plan.ignore_recommended);
        assert!(!r_vod.plan.apply_service_settings);
        assert_eq!(
            (r_vod.plan.video.stream_cx, r_vod.plan.video.stream_cy),
            (1920, 1080)
        );

        // VOD OFF (1 × 160 Kbps audio) -> 7,800 Kbps video (7,960 Kbps muxed avg)
        let mut req_no_vod = req_vod.clone();
        req_no_vod.intent.enable_vod_track = false;
        assert_eq!(recommend(&req_no_vod).stream_bitrate_kbps, 7800);

        // Dual-track VOD ON + 320 Kbps audio (640 Kbps total audio) -> 7,400 Kbps video
        let mut req_hi_audio = req_vod;
        req_hi_audio.overrides.audio_bitrate_kbps = Some(320);
        assert_eq!(recommend(&req_hi_audio).stream_bitrate_kbps, 7400);
    }

    #[test]
    fn custom_vod_track_6_updates_plan_mask_and_diff() {
        let req = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: base_profile("Twitch", "auto"),
            intent: UserIntent {
                enable_vod_track: true,
                vod_track_index: Some(6),
                ..Default::default()
            },
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[40.0, 40.0], &[15.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert!(r.plan.audio.vod_track_enabled);
        assert_eq!(r.plan.audio.vod_track_index, 6);
        assert_eq!(r.plan.rec_tracks_mask, 33); // Track 1 (1) | Track 6 (32)
        assert!(r
            .diff
            .iter()
            .any(|d| d.setting == "Format / Tracks" && d.after.contains("Tracks 1, 6")));
        assert!(r
            .diff
            .iter()
            .any(|d| d.setting == "Live / VOD Track" && d.after.contains("VOD Track 6")));
    }

    #[test]
    fn streaming_only_and_recording_only_isolate_subsystems() {
        let req_stream = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: base_profile("Twitch", "auto"),
            intent: UserIntent {
                optimize_target: OptimizeTarget::StreamingOnly,
                ..Default::default()
            },
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[40.0, 40.0], &[15.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let rs = recommend(&req_stream);
        assert!(rs.plan.apply_stream);
        assert!(!rs.plan.apply_recording);
        assert!(!rs.diff.iter().any(|d| d.category == "Record"));

        let mut req_rec = req_stream;
        req_rec.intent.optimize_target = OptimizeTarget::RecordingOnly;
        req_rec.benchmark = BenchmarkResults::default();
        let rr = recommend(&req_rec);
        assert!(!rr.plan.apply_stream);
        assert!(rr.plan.apply_recording);
        assert!(!rr.plan.video.use_stream_rescale);
        assert_eq!(
            (rr.plan.video.output_cx, rr.plan.video.output_cy),
            (1920, 1080)
        );
        assert!(!rr.diff.iter().any(|d| d.category == "Stream"));
        assert!(rr.diff.iter().any(|d| d.category == "Record"));
        assert!(rr.warnings.is_empty());
    }

    #[test]
    fn youtube_1440p_prefers_av1_at_16000_kbps() {
        let mut cur = base_profile("YouTube - RTMPS", "rtmps://a.rtmps.youtube.com:443/live2");
        cur.base_cx = 2560;
        cur.base_cy = 1440;
        let req = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: cur,
            intent: UserIntent::default(),
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[40.0, 38.0, 42.0], &[18.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert_eq!(r.plan.stream_encoder_id, "obs_nvenc_av1_tex");
        assert_eq!(
            (r.plan.video.stream_cx, r.plan.video.stream_cy),
            (2560, 1440)
        );
        assert_eq!(r.stream_bitrate_kbps, 16000);
    }

    #[test]
    fn amd_rx_7800_xt_kick_uses_amf_quality_and_8000_kbps() {
        let mut sys = rtx_5060_ti_system();
        sys.gpus = vec![GpuAdapterInfo {
            name: "AMD Radeon RX 7800 XT".into(),
            vendor_id: 0x1002,
            device_id: 1,
            vram_mb: 16384,
        }];
        sys.encoders = vec![InstalledEncoderInfo {
            id: "h264_texture_amf".into(),
            codec: "h264".into(),
            display_name: "AMD HW H.264".into(),
            is_hardware: true,
            ..Default::default()
        }];
        let req = RecommendRequest {
            system: sys,
            current: base_profile(
                "Kick",
                "rtmps://fa723fc1b171.global-contribute.live-video.net/app/",
            ),
            intent: UserIntent::default(),
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[25.0, 26.0, 25.0], &[20.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert_eq!(r.platform_name, "Kick");
        assert_eq!(r.plan.stream_encoder_id, "h264_texture_amf");
        assert_eq!(r.stream_bitrate_kbps, 8000);
        assert_eq!(r.plan.stream_encoder_settings["preset"], "quality");
        assert!(r.plan.stream_encoder_settings["ffmpeg_opts"]
            .as_str()
            .unwrap()
            .contains("FillerDataEnable=true"));

        // When OBS 33 AMF exposes HQCBR, prefer HQCBR on RDNA3+
        let mut req_hqcbr = req;
        req_hqcbr.system.encoders[0].rate_controls = vec!["CBR".into(), "HQCBR".into()];
        let rh = recommend(&req_hqcbr);
        assert_eq!(rh.plan.stream_encoder_settings["rate_control"], "HQCBR");
        assert!(rh.plan.stream_encoder_settings.get("ffmpeg_opts").is_none());
    }

    #[test]
    fn intel_arc_razo_uses_tu3_and_icq_recording() {
        let mut sys = rtx_5060_ti_system();
        sys.gpus = vec![GpuAdapterInfo {
            name: "Intel(R) Arc(TM) A770 Graphics".into(),
            vendor_id: 0x8086,
            device_id: 1,
            vram_mb: 16384,
        }];
        sys.encoders = vec![InstalledEncoderInfo {
            id: "obs_qsv11_v2".into(),
            codec: "h264".into(),
            display_name: "QuickSync H.264".into(),
            is_hardware: true,
            ..Default::default()
        }];
        let req = RecommendRequest {
            system: sys,
            current: base_profile("Razo", "rtmp://ingest.razo.tv/live/"),
            intent: UserIntent::default(),
            benchmark: BenchmarkResults {
                upload: analyze_upload_samples(&[30.0, 30.0], &[15.0], 0),
                ..Default::default()
            },
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert_eq!(r.platform_name, "Razo");
        assert_eq!(r.plan.stream_encoder_id, "obs_qsv11_v2");
        assert_eq!(r.plan.stream_encoder_settings["target_usage"], "TU3");
        assert_eq!(r.plan.rec_encoder_settings["rate_control"], "ICQ");
    }

    #[test]
    fn whip_velora_disables_bframes_and_uses_opus() {
        let mut cur = base_profile(
            "Velora",
            "https://publish.velora.tv/live/tok?direction=whip",
        );
        cur.service.service_type = "whip_custom".into();
        cur.service.protocol = "WHIP".into();
        let req = RecommendRequest {
            system: rtx_5060_ti_system(),
            current: cur,
            intent: UserIntent::default(),
            benchmark: BenchmarkResults::default(),
            overrides: Default::default(),
        };
        let r = recommend(&req);
        assert_eq!(r.protocol, "WHIP");
        assert_eq!(r.plan.audio.stream_audio_encoder, "ffmpeg_opus");
        assert_eq!(r.plan.stream_encoder_settings["bf"], 0);
        assert_eq!(r.plan.stream_encoder_settings["multipass"], "disabled");
        assert_eq!(r.plan.stream_encoder_settings["lookahead"], false);
    }
}
