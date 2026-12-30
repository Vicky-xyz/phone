/// Vivid-pixel HSV-weighted dominant color extraction from ARGB pixels.
pub fn dominant_color(pixels: &[i32]) -> i32 {
    let mut r_acc = 0.0f64;
    let mut g_acc = 0.0f64;
    let mut b_acc = 0.0f64;
    let mut total = 0.0f64;

    for &px in pixels {
        let r = ((px >> 16) & 0xFF) as f64;
        let g = ((px >> 8) & 0xFF) as f64;
        let b = (px & 0xFF) as f64;

        let rf = r / 255.0;
        let gf = g / 255.0;
        let bf = b / 255.0;
        let max_c = rf.max(gf).max(bf);
        let min_c = rf.min(gf).min(bf);
        let v = max_c;
        let s = if max_c > 0.0 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };

        let w = 0.05 + s * v;
        r_acc += r * w;
        g_acc += g * w;
        b_acc += b * w;
        total += w;
    }

    if total <= 0.0 {
        return 0xFF888888u32 as i32;
    }
    let r = (r_acc / total).round().clamp(0.0, 255.0) as u32;
    let g = (g_acc / total).round().clamp(0.0, 255.0) as u32;
    let b = (b_acc / total).round().clamp(0.0, 255.0) as u32;
    (0xFF000000u32 | (r << 16) | (g << 8) | b) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_vivid_color() {
        let red = 0xFFFF0000u32 as i32;
        assert_eq!(dominant_color(&[red, red]), red);
    }
}
