use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UploadSampleInput {
    pub samples_mbps: Vec<f64>,
    #[serde(default)]
    pub rtt_ms: Vec<f64>,
    #[serde(default)]
    pub multistream_extra_outputs: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UploadAnalysis {
    pub sample_count: usize,
    pub median_mbps: f64,
    pub p15_sustained_mbps: f64,
    pub jitter_pct: f64,
    pub avg_rtt_ms: f64,
    pub headroom_factor: f64,
    pub safe_total_upload_kbps: u32,
    pub safe_per_stream_kbps: u32,
    pub stability_label: String,
}

/// Splits total safe upload bandwidth across the main stream plus extra multistream outputs.
pub fn per_stream_upload_kbps(safe_total_kbps: u32, extra_outputs: u32) -> u32 {
    if extra_outputs == 0 {
        safe_total_kbps
    } else if extra_outputs == 1 {
        ((safe_total_kbps as f64) * 0.55).round() as u32
    } else {
        let divisor = (1 + extra_outputs) as f64;
        ((safe_total_kbps as f64) / divisor).round() as u32
    }
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let idx = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Analyzes short burst upload samples conservatively using the 15th-percentile floor
/// and jitter-scaled headroom (75% when steady, down to 62% when jittery).
pub fn analyze_upload_samples(
    samples_mbps: &[f64],
    rtt_ms: &[f64],
    multistream_extra_outputs: u32,
) -> Option<UploadAnalysis> {
    let mut valid: Vec<f64> = samples_mbps
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.1 && *v < 10_000.0)
        .collect();
    if valid.is_empty() {
        return None;
    }
    valid.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let median = percentile_sorted(&valid, 0.50);
    let p15 = percentile_sorted(&valid, 0.15);
    let p85 = percentile_sorted(&valid, 0.85);
    let jitter_pct = if median > 0.0 {
        (((p85 - p15) / median) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    // Reserve 25% headroom on steady connections (online gaming + Discord + TCP bursts),
    // ramping up to 38% headroom when jitter exceeds 45%.
    let headroom_factor = if jitter_pct <= 20.0 {
        0.75
    } else if jitter_pct >= 45.0 {
        0.62
    } else {
        let t = (jitter_pct - 20.0) / 25.0;
        0.75 - 0.13 * t
    };

    let valid_rtts: Vec<f64> = rtt_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0 && *v < 10_000.0)
        .collect();
    let avg_rtt_ms = if valid_rtts.is_empty() {
        0.0
    } else {
        valid_rtts.iter().sum::<f64>() / valid_rtts.len() as f64
    };

    let safe_total_kbps = ((p15 * headroom_factor) * 1000.0).round().max(0.0) as u32;
    let safe_per_stream_kbps = per_stream_upload_kbps(safe_total_kbps, multistream_extra_outputs);

    let stability_label = if jitter_pct <= 15.0 {
        "Rock-solid".to_string()
    } else if jitter_pct <= 30.0 {
        "Steady".to_string()
    } else {
        "Variable (extra headroom reserved)".to_string()
    };

    Some(UploadAnalysis {
        sample_count: valid.len(),
        median_mbps: median,
        p15_sustained_mbps: p15,
        jitter_pct,
        avg_rtt_ms,
        headroom_factor,
        safe_total_upload_kbps: safe_total_kbps,
        safe_per_stream_kbps,
        stability_label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_fiber_typical_and_jittery_connections() {
        let fiber =
            analyze_upload_samples(&[490.0, 510.0, 505.0, 495.0, 500.0], &[12.0, 14.0], 0).unwrap();
        assert_eq!(fiber.stability_label, "Rock-solid");
        assert!(fiber.headroom_factor > 0.74);
        assert!(fiber.safe_per_stream_kbps > 350_000);

        let jittery =
            analyze_upload_samples(&[14.0, 6.5, 13.5, 7.2, 12.0], &[45.0, 65.0], 0).unwrap();
        assert!(jittery.jitter_pct > 40.0);
        assert!(jittery.headroom_factor < 0.66);
        assert!(jittery.safe_per_stream_kbps < 5_000);

        let multi = analyze_upload_samples(&[20.0, 20.0, 20.0, 20.0], &[20.0], 1).unwrap();
        assert_eq!(multi.safe_total_upload_kbps, 15_000);
        assert_eq!(multi.safe_per_stream_kbps, 8_250);
    }
}
