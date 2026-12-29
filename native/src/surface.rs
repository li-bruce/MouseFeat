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
