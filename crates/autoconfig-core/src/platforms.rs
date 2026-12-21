use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServiceSnapshot {
    #[serde(default)]
    pub service_type: String,
    #[serde(default)]
    pub service_name: String,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub custom_vod_enabled: bool,
    #[serde(default)]
    pub multistream_enabled_count: u32,
    #[serde(default)]
    pub multistream_needs_h264: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformConstraints {
    pub platform_id: String,
    pub display_name: String,
    pub protocol: String,
    pub allowed_codecs: Vec<String>,
    pub official_max_kbps: u32,
    pub safe_uncapped_max_kbps: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub max_fps: u32,
    pub keyint_sec: u32,
    pub supports_twitch_vod_track: bool,
}

fn codec_list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

/// Computes Twitch's safe uncapped video bitrate keeping total muxed RTMP traffic
/// (video + live/VOD audio tracks + CBR VBV spikes & FLV framing) safely under ~8,500 Kbps.
pub fn twitch_safe_uncapped_video_kbps(active_audio_tracks: u32, audio_bitrate_kbps: u32) -> u32 {
    let tracks = active_audio_tracks.clamp(1, 2);
    let audio_total = tracks.saturating_mul(audio_bitrate_kbps);
    let avail = 8_050u32.saturating_sub(audio_total);
    ((avail / 100) * 100).clamp(6_000, 7_900)
}

pub fn youtube_cap_kbps(height: u32, codec: &str, ignore_caps: bool) -> u32 {
    let eff = codec == "av1" || codec == "hevc";
    let base = if height >= 2000 {
        if eff {
            28_000
        } else {
            36_000
        }
    } else if height >= 1400 {
        if eff {
            16_000
        } else {
            22_000
        }
    } else if eff {
        10_000
    } else {
        12_000
    };
    if ignore_caps {
        (base + (base / 4)).min(40_000)
    } else {
        base
    }
}

pub fn detect_platform(svc: &ServiceSnapshot) -> PlatformConstraints {
    let name = svc.service_name.to_ascii_lowercase();
    let url = svc.server_url.to_ascii_lowercase();
    let proto_in = svc.protocol.to_ascii_uppercase();
    let svc_type = svc.service_type.to_ascii_lowercase();

    let protocol = if svc_type.contains("whip")
        || proto_in == "WHIP"
        || url.starts_with("http://")
        || url.starts_with("https://")
    {
        "WHIP".to_string()
    } else if proto_in == "SRT" || url.starts_with("srt://") {
        "SRT".to_string()
    } else if proto_in == "RIST" || url.starts_with("rist://") {
        "RIST".to_string()
    } else {
        "RTMP".to_string()
    };

    let matches = |keys: &[&str]| keys.iter().any(|k| name.contains(k) || url.contains(k));

    if matches(&["kick"]) {
        return PlatformConstraints {
            platform_id: "kick".into(),
            display_name: "Kick".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 8_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["ivs", "amazon ivs"]) {
        return PlatformConstraints {
            platform_id: "ivs".into(),
            display_name: "Amazon IVS".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 8_500,
            safe_uncapped_max_kbps: 8_500,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["twitch", "live-video.net"]) {
        return PlatformConstraints {
            platform_id: "twitch".into(),
            display_name: "Twitch".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 6_000,
            safe_uncapped_max_kbps: 7_800,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: true,
        };
    }
    if matches(&["youtube"]) {
        return PlatformConstraints {
            platform_id: "youtube".into(),
            display_name: "YouTube".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["av1", "hevc", "h264"]),
            official_max_kbps: 36_000,
            safe_uncapped_max_kbps: 40_000,
            max_width: 3840,
            max_height: 2160,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["velora"]) {
        return PlatformConstraints {
            platform_id: "velora".into(),
            display_name: "Velora".into(),
            protocol: "WHIP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 6_000,
            safe_uncapped_max_kbps: 8_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["cloudflare"]) {
        return PlatformConstraints {
            platform_id: "cloudflare".into(),
            display_name: "Cloudflare Stream".into(),
            protocol,
            allowed_codecs: codec_list(&["av1", "hevc", "h264"]),
            official_max_kbps: 10_000,
            safe_uncapped_max_kbps: 14_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["chzzk", "navercorp"]) {
        return PlatformConstraints {
            platform_id: "chzzk".into(),
            display_name: "CHZZK".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["hevc", "h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 9_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["bilibili", "bilivideo"]) {
        return PlatformConstraints {
            platform_id: "bilibili".into(),
            display_name: "Bilibili".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["hevc", "h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 10_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["rumble", "soop", "vkvideo", "vk.com"]) {
        let (id, disp) = if matches(&["rumble"]) {
            ("rumble", "Rumble")
        } else if matches(&["soop"]) {
            ("soop", "SOOP")
        } else {
            ("vk", "VK Video Live")
        };
        return PlatformConstraints {
            platform_id: id.into(),
            display_name: disp.into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 9_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["steam"]) {
        return PlatformConstraints {
            platform_id: "steam".into(),
            display_name: "Steam".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 7_000,
            safe_uncapped_max_kbps: 8_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["twitter", "pscp.tv"]) || name == "x" {
        return PlatformConstraints {
            platform_id: "x".into(),
            display_name: "X (Twitter)".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 9_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 30,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["linkedin"]) {
        return PlatformConstraints {
            platform_id: "linkedin".into(),
            display_name: "LinkedIn".into(),
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 6_000,
            safe_uncapped_max_kbps: 6_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 30,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }
    if matches(&["restream"]) {
        return PlatformConstraints {
            platform_id: "restream".into(),
            display_name: "Restream".into(),
            protocol,
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 8_000,
            safe_uncapped_max_kbps: 10_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: false,
        };
    }

    let named = [
        ("razo", "Razo"),
        ("parti", "Parti"),
        ("tiktok", "TikTok"),
        ("facebook", "Facebook"),
        ("instagram", "Instagram"),
        ("dlive", "DLive"),
        ("picarto", "Picarto"),
        ("mixcloud", "Mixcloud"),
        ("vimeo", "Vimeo"),
        ("odysee", "Odysee"),
        ("mux", "Mux"),
    ];
    for (needle, disp) in named {
        if matches(&[needle]) {
            return PlatformConstraints {
                platform_id: needle.into(),
                display_name: disp.into(),
                protocol,
                allowed_codecs: codec_list(&["h264"]),
                official_max_kbps: 6_000,
                safe_uncapped_max_kbps: 8_500,
                max_width: 1920,
                max_height: 1080,
                max_fps: 60,
                keyint_sec: 2,
                supports_twitch_vod_track: false,
            };
        }
    }

    match protocol.as_str() {
        "WHIP" => PlatformConstraints {
            platform_id: "custom_whip".into(),
            display_name: "Custom WHIP".into(),
            protocol,
            allowed_codecs: codec_list(&["h264", "av1", "hevc"]),
            official_max_kbps: 6_000,
            safe_uncapped_max_kbps: 10_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: svc.custom_vod_enabled,
        },
        "SRT" | "RIST" => PlatformConstraints {
            platform_id: if protocol == "SRT" {
                "custom_srt".into()
            } else {
                "custom_rist".into()
            },
            display_name: format!("Custom {protocol}"),
            protocol,
            allowed_codecs: codec_list(&["hevc", "h264"]),
            official_max_kbps: 10_000,
            safe_uncapped_max_kbps: 16_000,
            max_width: 3840,
            max_height: 2160,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: svc.custom_vod_enabled,
        },
        _ => PlatformConstraints {
            platform_id: "custom_rtmp".into(),
            display_name: if svc.service_name.trim().is_empty() {
                "Custom RTMP".into()
            } else {
                svc.service_name.clone()
            },
            protocol: "RTMP".into(),
            allowed_codecs: codec_list(&["h264"]),
            official_max_kbps: 6_000,
            safe_uncapped_max_kbps: 12_000,
            max_width: 1920,
            max_height: 1080,
            max_fps: 60,
            keyint_sec: 2,
            supports_twitch_vod_track: svc.custom_vod_enabled,
        },
    }
}
