use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    #[default]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GpuTier {
    /// RTX 40 / 50 series — AV1 hardware encode + newest NVENC.
    NvidiaModernDualOrBlackwellAda,
    /// RTX 20 / 30 / GTX 1650 Super+ — strong Turing/Ampere NVENC (H.264/HEVC).
    NvidiaAmpereTuring,
    /// GTX 10-series / older / MX.
    NvidiaLegacy,
    /// RX 7000 / 9000 — AV1 + upgraded B-frame H.264/HEVC.
    AmdRdna3Plus,
    /// RX 6000 / 5000 / Polaris / Vega / Radeon iGPU.
    AmdRdna2OrOlder,
    /// Intel Arc A/B-series & Core Ultra — AV1 + top-tier QSV.
    IntelArcOrCoreUltra,
    /// 11th–14th Gen Intel iGPU QSV.
    IntelModernQsv,
    #[default]
    IntelLegacyOrOther,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstalledEncoderInfo {
    pub id: String,
    pub codec: String,
    pub display_name: String,
    pub is_hardware: bool,
    #[serde(default)]
    pub properties: Vec<String>,
    #[serde(default)]
    pub rate_controls: Vec<String>,
    #[serde(default)]
    pub presets: Vec<String>,
}

impl InstalledEncoderInfo {
    pub fn has_prop(&self, key: &str) -> bool {
        self.properties.iter().any(|p| p.eq_ignore_ascii_case(key))
    }

    pub fn has_rc(&self, rc: &str) -> bool {
        self.rate_controls
            .iter()
            .any(|r| r.eq_ignore_ascii_case(rc))
    }

    pub fn has_preset(&self, pr: &str) -> bool {
        self.presets.iter().any(|p| p.eq_ignore_ascii_case(pr))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemSnapshot {
    #[serde(default)]
    pub gpus: Vec<GpuAdapterInfo>,
    #[serde(default)]
    pub cpu_name: String,
    #[serde(default)]
    pub cpu_cores: u32,
    #[serde(default)]
    pub cpu_threads: u32,
    #[serde(default)]
    pub ram_mb: u64,
    #[serde(default)]
    pub monitor_width: u32,
    #[serde(default)]
    pub monitor_height: u32,
    #[serde(default)]
    pub monitor_hz: u32,
    #[serde(default)]
    pub encoders: Vec<InstalledEncoderInfo>,
}

fn vendor_from_adapter(a: &GpuAdapterInfo) -> GpuVendor {
    match a.vendor_id {
        0x10DE => GpuVendor::Nvidia,
        0x1002 | 0x1022 => GpuVendor::Amd,
        0x8086 => GpuVendor::Intel,
        _ => {
            let n = a.name.to_ascii_lowercase();
            if n.contains("nvidia")
                || n.contains("geforce")
                || n.contains("rtx")
                || n.contains("gtx")
            {
                GpuVendor::Nvidia
            } else if n.contains("amd") || n.contains("radeon") {
                GpuVendor::Amd
            } else if n.contains("intel") || n.contains("arc") || n.contains("iris") {
                GpuVendor::Intel
            } else {
                GpuVendor::Other
            }
        }
    }
}

fn is_likely_discrete(a: &GpuAdapterInfo) -> bool {
    let n = a.name.to_ascii_lowercase();
    if n.contains("intel(r) uhd")
        || n.contains("iris")
        || n.contains("radeon(tm) graphics")
        || n.contains("basic render")
    {
        return false;
    }
    a.vram_mb >= 2048
        || n.contains("rtx")
        || n.contains("gtx")
        || n.contains("arc")
        || n.contains("rx ")
}

/// Picks the strongest primary GPU (preferring discrete high-VRAM adapters over iGPUs)
/// and classifies vendor + generation tier for encoder tuning.
pub fn classify_primary_gpu(
    gpus: &[GpuAdapterInfo],
) -> (Option<GpuAdapterInfo>, GpuVendor, GpuTier) {
    let best = gpus.iter().max_by_key(|a| {
        let discrete = u64::from(is_likely_discrete(a));
        let v = vendor_from_adapter(a);
        let vendor_bonus = match v {
            GpuVendor::Nvidia => 3,
            GpuVendor::Intel if a.name.to_ascii_lowercase().contains("arc") => 2,
            GpuVendor::Amd => 2,
            GpuVendor::Intel => 1,
            GpuVendor::Other => 0,
        };
        (discrete, a.vram_mb / 256, vendor_bonus)
    });

    let Some(gpu) = best.cloned() else {
        return (None, GpuVendor::Other, GpuTier::IntelLegacyOrOther);
    };
    let vendor = vendor_from_adapter(&gpu);
    let n = gpu.name.to_ascii_lowercase();

    let tier = match vendor {
        GpuVendor::Nvidia => {
            if n.contains("rtx 50")
                || n.contains("rtx 40")
                || n.contains("rtx pro")
                || n.contains("rtx 6000 ada")
                || n.contains("rtx 5000 ada")
                || n.contains("rtx 4500 ada")
                || n.contains("rtx 4000 ada")
                || n.contains("l40")
                || n.contains("l4")
            {
                GpuTier::NvidiaModernDualOrBlackwellAda
            } else if n.contains("rtx 30")
                || n.contains("rtx 20")
                || n.contains("rtx a")
                || n.contains("gtx 16")
                || n.contains("quadro rtx")
                || n.contains("titan rtx")
            {
                GpuTier::NvidiaAmpereTuring
            } else {
                GpuTier::NvidiaLegacy
            }
        }
        GpuVendor::Amd => {
            if n.contains("rx 90")
                || n.contains("rx 7")
                || n.contains("7900")
                || n.contains("7800")
                || n.contains("7700")
                || n.contains("7600")
                || n.contains("w7")
                || n.contains("w8")
                || n.contains("890m")
                || n.contains("880m")
                || n.contains("8060s")
                || n.contains("8050s")
            {
                GpuTier::AmdRdna3Plus
            } else {
                GpuTier::AmdRdna2OrOlder
            }
        }
        GpuVendor::Intel => {
            if n.contains("arc") || n.contains("battlemage") || n.contains("ultra") {
                GpuTier::IntelArcOrCoreUltra
            } else if n.contains("iris") || n.contains("uhd graphics 7") {
                GpuTier::IntelModernQsv
            } else {
                GpuTier::IntelLegacyOrOther
            }
        }
        GpuVendor::Other => GpuTier::IntelLegacyOrOther,
    };

    (Some(gpu), vendor, tier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_discrete_rtx_over_igpu_and_classifies_tiers() {
        let gpus = vec![
            GpuAdapterInfo {
                name: "AMD Radeon(TM) Graphics".into(),
                vendor_id: 0x1002,
                device_id: 1,
                vram_mb: 512,
            },
            GpuAdapterInfo {
                name: "NVIDIA GeForce RTX 5060 Ti".into(),
                vendor_id: 0x10DE,
                device_id: 2,
                vram_mb: 16384,
            },
        ];
        let (primary, vendor, tier) = classify_primary_gpu(&gpus);
        assert_eq!(primary.unwrap().name, "NVIDIA GeForce RTX 5060 Ti");
        assert_eq!(vendor, GpuVendor::Nvidia);
        assert_eq!(tier, GpuTier::NvidiaModernDualOrBlackwellAda);

        let amd = vec![GpuAdapterInfo {
            name: "AMD Radeon RX 7800 XT".into(),
            vendor_id: 0x1002,
            device_id: 3,
            vram_mb: 16384,
        }];
        assert_eq!(classify_primary_gpu(&amd).2, GpuTier::AmdRdna3Plus);

        let intel = vec![GpuAdapterInfo {
            name: "Intel(R) Arc(TM) B580 Graphics".into(),
            vendor_id: 0x8086,
            device_id: 4,
            vram_mb: 12288,
        }];
        assert_eq!(classify_primary_gpu(&intel).2, GpuTier::IntelArcOrCoreUltra);
    }
}
