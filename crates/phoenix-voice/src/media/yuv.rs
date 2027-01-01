//! Color-space conversion and scaling helpers shared by native video backends.

/// Computes output dimensions that fit within `max` while preserving aspect ratio,
/// never upscaling, and forcing even width/height (`>= 2`).
pub fn scaled_dims(src_w: u32, src_h: u32, max: (u32, u32)) -> (u32, u32) {
    let sw = src_w.max(2);
    let sh = src_h.max(2);
    let mw = max.0.max(2);
    let mh = max.1.max(2);
    if sw <= mw && sh <= mh {
        return ((sw & !1).max(2), (sh & !1).max(2));
    }
    let scale = (f64::from(mw) / f64::from(sw)).min(f64::from(mh) / f64::from(sh));
    let dw = (((f64::from(sw) * scale).round() as u32).min(mw) & !1).max(2);
    let dh = (((f64::from(sh) * scale).round() as u32).min(mh) & !1).max(2);
    (dw, dh)
}

/// Converts packed top-down RGBA pixels into packed BT.601 limited-range NV12 (`Y` + interleaved `UV`).
pub fn rgba_to_nv12(rgba: &[u8], width: u32, height: u32, dst: &mut Vec<u8>) {
    let w = (width as usize) & !1;
    let h = (height as usize) & !1;
    let y_len = w * h;
    let uv_len = y_len / 2;
    dst.clear();
    dst.resize(y_len + uv_len, 0);
    if w == 0 || h == 0 || rgba.len() < (width as usize) * (height as usize) * 4 {
        return;
    }
    let src_stride = (width as usize) * 4;
    let (y_plane, uv_plane) = dst.split_at_mut(y_len);

    for row in 0..h {
        let srow = &rgba[row * src_stride..row * src_stride + w * 4];
        let yrow = &mut y_plane[row * w..row * w + w];
        for (y, px) in yrow.iter_mut().zip(srow.as_chunks::<4>().0) {
            let r = i32::from(px[0]);
            let g = i32::from(px[1]);
            let b = i32::from(px[2]);
            *y = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(0, 255) as u8;
        }
    }

    for row in (0..h).step_by(2) {
        let s0 = &rgba[row * src_stride..row * src_stride + w * 4];
        let s1 = &rgba[(row + 1) * src_stride..(row + 1) * src_stride + w * 4];
        let uvrow = &mut uv_plane[(row / 2) * w..(row / 2) * w + w];
        for col in (0..w).step_by(2) {
            let p0 = col * 4;
            let p1 = (col + 1) * 4;
            let r = (i32::from(s0[p0]) + i32::from(s0[p1]) + i32::from(s1[p0]) + i32::from(s1[p1]) + 2) >> 2;
            let g = (i32::from(s0[p0 + 1]) + i32::from(s0[p1 + 1]) + i32::from(s1[p0 + 1]) + i32::from(s1[p1 + 1]) + 2) >> 2;
            let b = (i32::from(s0[p0 + 2]) + i32::from(s0[p1 + 2]) + i32::from(s1[p0 + 2]) + i32::from(s1[p1 + 2]) + 2) >> 2;
            uvrow[col] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
            uvrow[col + 1] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
        }
    }
}

/// Converts BT.601 limited-range NV12 (with arbitrary row stride and display aperture crop)
/// into top-down BGRA (the pixel layout expected by GPUI `RenderImage`), downscaling if needed.
pub fn nv12_to_bgra(
    nv12: &[u8],
    src_stride: usize,
    src_h: usize,
    crop: (usize, usize, usize, usize),
    max: (u32, u32),
) -> (u32, u32, Vec<u8>) {
    let (left, top, cw, ch) = crop;
    if src_stride == 0 || src_h < 2 || cw < 2 || ch < 2 {
        return (0, 0, Vec::new());
    }
    let y_plane_len = src_stride.saturating_mul(src_h);
    let uv_plane_len = src_stride.saturating_mul(src_h / 2);
    if nv12.len() < y_plane_len.saturating_add(uv_plane_len) {
        return (0, 0, Vec::new());
    }
    let cw = cw.min(src_stride.saturating_sub(left));
    let ch = ch.min(src_h.saturating_sub(top));
    if cw < 2 || ch < 2 {
        return (0, 0, Vec::new());
    }
    let (dw, dh) = scaled_dims(cw as u32, ch as u32, max);
    let (dw_u, dh_u) = (dw as usize, dh as usize);
    let mut out = vec![0u8; dw_u * dh_u * 4];
    let y_plane = &nv12[..y_plane_len];
    let uv_plane = &nv12[y_plane_len..y_plane_len + uv_plane_len];
    let max_sx = cw - 1;
    let max_sy = ch - 1;

    for dy in 0..dh_u {
        let sy = if dh_u == ch {
            top + dy
        } else {
            top + (((2 * dy + 1) * ch) / (2 * dh_u)).min(max_sy)
        };
        let y_row = &y_plane[sy * src_stride..sy * src_stride + src_stride];
        let uv_row = &uv_plane[(sy / 2) * src_stride..(sy / 2) * src_stride + src_stride];
        let dst_row = &mut out[dy * dw_u * 4..(dy + 1) * dw_u * 4];

        for dx in 0..dw_u {
            let sx = if dw_u == cw {
                left + dx
            } else {
                left + (((2 * dx + 1) * cw) / (2 * dw_u)).min(max_sx)
            };
            let y = (i32::from(y_row[sx]) - 16).max(0);
            let uv_x = sx & !1;
            let u = i32::from(uv_row[uv_x]) - 128;
            let v = i32::from(uv_row[uv_x + 1]) - 128;
            let c = 298 * y;
            let r = ((c + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            let g = ((c - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            let b = ((c + 516 * u + 128) >> 8).clamp(0, 255) as u8;
            let p = dx * 4;
            dst_row[p] = b;
            dst_row[p + 1] = g;
            dst_row[p + 2] = r;
            dst_row[p + 3] = 255;
        }
    }
    (dw, dh, out)
}

/// Converts a Media Foundation `RGB32` (BGRX, possibly strided or bottom-up when `stride < 0`)
/// buffer into top-down opaque BGRA, downscaling proportionally to fit `max`.
pub fn copy_strided_bgrx_to_bgra_scaled(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    stride: i32,
    max: (u32, u32),
) -> (u32, u32, Vec<u8>) {
    if src_w == 0 || src_h == 0 || stride == 0 {
        return (0, 0, Vec::new());
    }
    let abs_stride = stride.unsigned_abs() as usize;
    if abs_stride < src_w * 4 || src.len() < abs_stride.saturating_mul(src_h) {
        return (0, 0, Vec::new());
    }
    let bottom_up = stride < 0;
    let (dw, dh) = scaled_dims(src_w as u32, src_h as u32, max);
    let (dw_u, dh_u) = (dw as usize, dh as usize);
    let mut out = vec![0u8; dw_u * dh_u * 4];
    let max_sx = src_w - 1;
    let max_sy = src_h - 1;

    for dy in 0..dh_u {
        let sy = if dh_u == src_h {
            dy
        } else {
            (((2 * dy + 1) * src_h) / (2 * dh_u)).min(max_sy)
        };
        let row_idx = if bottom_up { src_h - 1 - sy } else { sy };
        let srow = &src[row_idx * abs_stride..row_idx * abs_stride + src_w * 4];
        let drow = &mut out[dy * dw_u * 4..(dy + 1) * dw_u * 4];
        if dw_u == src_w {
            drow.copy_from_slice(srow);
            for px in drow.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        } else {
            for dx in 0..dw_u {
                let sx = (((2 * dx + 1) * src_w) / (2 * dw_u)).min(max_sx);
                let sp = sx * 4;
                let dp = dx * 4;
                drow[dp] = srow[sp];
                drow[dp + 1] = srow[sp + 1];
                drow[dp + 2] = srow[sp + 2];
                drow[dp + 3] = 255;
            }
        }
    }
    (dw, dh, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_solid_primary_colors_rgba_nv12_bgra() {
        let cases: [([u8; 4], [u8; 4]); 4] = [
            ([255, 0, 0, 255], [0, 0, 255, 255]),     // red
            ([0, 255, 0, 255], [0, 255, 0, 255]),     // green
            ([0, 0, 255, 255], [255, 0, 0, 255]),     // blue
            ([255, 255, 255, 255], [255, 255, 255, 255]), // white
        ];
        let mut nv12 = Vec::new();
        for (rgba_px, expected_bgra) in cases {
            let rgba: Vec<u8> = rgba_px.iter().copied().cycle().take(16 * 8 * 4).collect();
            rgba_to_nv12(&rgba, 16, 8, &mut nv12);
            assert_eq!(nv12.len(), 16 * 8 * 3 / 2);
            let (w, h, bgra) = nv12_to_bgra(&nv12, 16, 8, (0, 0, 16, 8), (1280, 720));
            assert_eq!((w, h), (16, 8));
            let px = &bgra[0..4];
            for c in 0..4 {
                assert!(
                    px[c].abs_diff(expected_bgra[c]) <= 6,
                    "color {rgba_px:?} channel {c}: got {px:?}, expected {expected_bgra:?}"
                );
            }
        }
    }

    #[test]
    fn nv12_to_bgra_respects_stride_crop_and_downscale() {
        // Coded 16x16 with padded stride 24, display crop (4, 2, 8, 8).
        let stride = 24usize;
        let coded_h = 16usize;
        let mut nv12 = vec![16u8; stride * coded_h + stride * (coded_h / 2)];
        // Fill UV plane with neutral 128.
        nv12[stride * coded_h..].fill(128);
        // Inside crop: bright white (Y=235); outside: black (Y=16).
        for y in 2..10 {
            for x in 4..12 {
                nv12[y * stride + x] = 235;
            }
        }
        let (w, h, bgra) = nv12_to_bgra(&nv12, stride, coded_h, (4, 2, 8, 8), (4, 4));
        assert_eq!((w, h), (4, 4));
        for px in bgra.as_chunks::<4>().0 {
            assert!(px[0] > 240 && px[1] > 240 && px[2] > 240 && px[3] == 255, "{px:?}");
        }
    }

    #[test]
    fn bgrx_handles_bottom_up_negative_stride_and_scaling() {
        // 4x2 image: top row red (BGRX = 0,0,255,0), bottom row blue (BGRX = 255,0,0,0).
        // Stored bottom-up with stride = -20 (padded from 16 to 20).
        let mut buf = vec![0u8; 20 * 2];
        // Memory row 0 = bottom image row (blue)
        for x in 0..4 {
            buf[x * 4..x * 4 + 4].copy_from_slice(&[255, 0, 0, 12]);
        }
        // Memory row 1 = top image row (red)
        for x in 0..4 {
            buf[20 + x * 4..20 + x * 4 + 4].copy_from_slice(&[0, 0, 255, 34]);
        }
        let (w, h, out) = copy_strided_bgrx_to_bgra_scaled(&buf, 4, 2, -20, (80, 80));
        assert_eq!((w, h), (4, 2));
        assert_eq!(&out[0..4], &[0, 0, 255, 255]); // top row is red in BGRA
        assert_eq!(&out[16..20], &[255, 0, 0, 255]); // bottom row is blue in BGRA

        assert_eq!(scaled_dims(160, 90, (80, 80)), (80, 44));
        assert_eq!(scaled_dims(64, 36, (80, 80)), (64, 36));
    }
}
