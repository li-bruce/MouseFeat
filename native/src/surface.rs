//! Retain scratch storage across frames in both software renderers.
//! Every pixel written by the previous draw is inside its projected
//! rectangle. Clear it using the *old* stride before resizing so that
//! cropping or changing the preview scale cannot leave a ghost image.

pub(crate) fn prepare<T: Copy>(
    pixels: &mut Vec<T>,
    stride: usize,
    [l, t, r, b]: [usize; 4],
    len: usize,
    empty: T,
) {
    for y in t..b {
        let row = y * stride;
        pixels[row + l..row + r].fill(empty);
    }
    if len > pixels.capacity() {
        pixels.reserve_exact(len - pixels.len());
    }
    pixels.resize(len, empty);
}

/// Convert tiny-skia premultiplied RGBA to Windows' premultiplied BGRA. At
/// the same time collect conservative non-empty bounds [l,t,r,b). Don't
/// touch empty blocks: they dominate both the desktop and preview surfaces.
pub(crate) fn windows_pixels(bytes: &mut [u8], width: usize) -> [usize; 4] {
    debug_assert!(width > 0 && bytes.len() % (width * 4) == 0);
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("ssse3") {
        // The only caller of the SIMD variant gates the actual CPU feature.
        return unsafe { windows_simd(bytes, width) };
    }
    let mut bounds = [width, bytes.len() / (4 * width), 0, 0];
    for (y, row) in bytes.chunks_exact_mut(4 * width).enumerate() {
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            if px != [0; 4] {
                px.swap(0, 2);
                extend(&mut bounds, x, y, x + 1);
            }
        }
    }
    bounds
}

#[inline]
fn extend(b: &mut [usize; 4], l: usize, y: usize, r: usize) {
    b[0] = b[0].min(l);
    b[1] = b[1].min(y);
    b[2] = b[2].max(r);
    b[3] = y + 1;
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "ssse3")]
unsafe fn windows_simd(bytes: &mut [u8], width: usize) -> [usize; 4] {
    use std::arch::x86_64::*;
    let shuffle = _mm_setr_epi8(2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15);
    let zero = _mm_setzero_si128();
    let mut b = [width, bytes.len() / (width * 4), 0, 0];
    for (y, row) in bytes.chunks_exact_mut(width * 4).enumerate() {
        let mut l = width;
        let mut r = 0;
        let mut blocks = row.chunks_exact_mut(32);
        for (i, block) in blocks.by_ref().enumerate() {
            // Both unaligned loads and both stores are inside this 32-byte block.
            let ptr = block.as_mut_ptr().cast::<__m128i>();
            let a = _mm_loadu_si128(ptr);
            let d = _mm_loadu_si128(ptr.add(1));
            if _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_or_si128(a, d), zero)) == 0xffff {
                continue;
            }
            _mm_storeu_si128(ptr, _mm_shuffle_epi8(a, shuffle));
            _mm_storeu_si128(ptr.add(1), _mm_shuffle_epi8(d, shuffle));
            l = l.min(i * 8);
            r = i * 8 + 8;
        }
        for px in blocks.into_remainder().chunks_exact_mut(4) {
            if px != [0; 4] {
                px.swap(0, 2);
                l = l.min(width / 8 * 8);
                r = width;
            }
        }
        if l < r {
            extend(&mut b, l, y, r);
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bgra_matches_scalar_including_translucent_edges_and_odd_strides() {
        for w in [1, 2, 7, 8, 9, 21, 217, 964] {
            let mut pixels = vec![0; w * 19 * 4];
            assert_eq!(windows_pixels(&mut pixels, w)[2], 0);
            for i in (w + 1..w * 18).step_by(11) {
                pixels[i * 4..i * 4 + 4].copy_from_slice(&[1, 0, 0, 1]);
            }
            pixels[4 * w * 11 - 4..4 * w * 11].copy_from_slice(&[143, 25, 207, 209]);
            let mut expected = pixels.clone();
            for px in expected.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            let [l, t, r, b] = windows_pixels(&mut pixels, w);
            assert_eq!(pixels, expected);
            for (i, px) in pixels.chunks_exact(4).enumerate() {
                if px[3] != 0 {
                    assert!((l..r).contains(&(i % w)) && (t..b).contains(&(i / w)));
                }
            }
        }
    }
}
