/// 10 hardware-independent 5-band EQ preset curves (in dB).
const EQ_CURVES: [[f32; 5]; 10] = [
    [0.0, 0.0, 0.0, 0.0, 0.0],     // Flat
    [6.0, 4.0, 0.0, 0.0, 0.0],     // Bass boost
    [0.0, 0.0, 0.0, 4.0, 6.0],     // Treble boost
    [-2.0, 0.0, 4.0, 3.0, 0.0],    // Vocal
    [5.0, 3.0, -1.0, 3.0, 5.0],    // Rock
    [-1.0, 3.0, 4.0, 2.0, -1.0],   // Pop
    [3.0, 2.0, -2.0, 2.0, 4.0],    // Jazz
    [6.0, 4.0, 0.0, 1.0, 3.0],     // Hip-hop
    [5.0, 3.0, 0.0, 3.0, 5.0],     // Electronic
    [3.0, 2.0, 0.0, 2.0, 3.0],     // Classical
];

/// Linearly interpolates a 5-band preset to `num_bands` hardware bands in millibels.
pub fn interpolate_eq(preset_idx: usize, num_bands: usize, min_mb: i32, max_mb: i32) -> Vec<i32> {
    if num_bands == 0 {
        return Vec::new();
    }
    let curve = &EQ_CURVES[preset_idx.min(EQ_CURVES.len() - 1)];
    let mut out = Vec::with_capacity(num_bands);
    for b in 0..num_bands {
        let t = if num_bands <= 1 {
            0.0
        } else {
            (b as f32) / ((num_bands - 1) as f32) * ((curve.len() - 1) as f32)
        };
        let lo = (t as usize).min(curve.len() - 2);
        let db = curve[lo] + (curve[lo + 1] - curve[lo]) * (t - lo as f32);
        let mb = ((db * 100.0) as i32).clamp(min_mb, max_mb);
        out.push(mb);
    }
    out
}

/// Computes 32 log-spaced FFT magnitude bars with peak-hold decay.
pub fn process_fft(fft: &[i8], smooth: &mut [f32]) -> Vec<f32> {
    let n = 32usize;
    let mut out = vec![0.0f32; n];
    let bins = fft.len() / 2;
    if bins < 2 {
        return out;
    }
    let usable = ((bins as f32 * 0.6) as usize).max(n + 2);
    for i in 0..n {
        let t0 = (i as f32) / (n as f32);
        let t1 = ((i + 1) as f32) / (n as f32);
        let lo = 1 + (((usable - 1) as f32) * t0 * t0) as usize;
        let hi = (1 + (((usable - 1) as f32) * t1 * t1) as usize).max(lo + 1);
        let end = hi.min(bins);
        let mut sum = 0.0f32;
        let mut cnt = 0usize;
        for k in lo..end {
            let re = fft[2 * k] as f32;
            let im = fft[2 * k + 1] as f32;
            sum += re.hypot(im);
            cnt += 1;
        }
        let mag = if cnt > 0 { sum / (cnt as f32) } else { 0.0 };
        let lvl = (mag / 70.0).clamp(0.0, 1.0).sqrt();
        let prev = smooth.get(i).copied().unwrap_or(0.0);
        let val = lvl.max(prev * 0.82);
        if let Some(slot) = smooth.get_mut(i) {
            *slot = val;
        }
        out[i] = val;
    }
    out
}

/// Computes target playback volume for track fade-in/out and 8-second sleep timer fade-out.
pub fn compute_volume(
    pos_ms: i64,
    dur_ms: i64,
    fade_ms: i64,
    sleep_left_ms: i64,
    is_playing: bool,
) -> f32 {
    let mut v = 1.0f32;
    if fade_ms > 0 && is_playing {
        if pos_ms < fade_ms {
            v = v.min(((pos_ms as f32) / (fade_ms as f32)).clamp(0.0, 1.0));
        }
        if dur_ms > 0 && dur_ms - pos_ms < fade_ms {
            v = v.min((((dur_ms - pos_ms) as f32) / (fade_ms as f32)).clamp(0.0, 1.0));
        }
    }
    if sleep_left_ms > 0 && sleep_left_ms < 8_000 {
        v = v.min(((sleep_left_ms as f32) / 8_000.0).clamp(0.0, 1.0));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_clamps_to_hardware_range() {
        let bands = interpolate_eq(1, 5, -1500, 1500);
        assert_eq!(bands, vec![600, 400, 0, 0, 0]);
    }

    #[test]
    fn sleep_fade_ramps_down() {
        let v = compute_volume(10_000, 60_000, 0, 4_000, true);
        assert!((v - 0.5).abs() < 0.01);
    }
}
