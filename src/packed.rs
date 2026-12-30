//! Pictures made ready for the graphics card on the loader threads: smaller copies for afar
//! (mips) and, where the card reads them, block compressed (BC1, BC3), which takes a quarter or an eighth
//! of the memory. The interface's thread then only hands the bytes over.

use omsi_texture::Image;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the card in use reads block compressed pictures (computers' do, most phones' do not).
static BLOCKS: AtomicBool = AtomicBool::new(false);

pub fn set_blocks(on: bool) {
    BLOCKS.store(on, Ordering::Relaxed);
}

/// Below this many texels a picture stays as it is: nothing to gain.
const SMALL: u32 = 64 * 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Rgba,
    /// Colour only, half a byte a texel.
    Bc1,
    /// Colour and opacity, a byte a texel.
    Bc3,
}

#[derive(Debug, Clone)]
pub struct Packed {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    /// The picture, then each copy at half the size of the one before.
    pub levels: Vec<Vec<u8>>,
}

impl Packed {
    /// `squeeze`: may be block compressed (not data as a normal map, nor lettering).
    pub fn new(img: &Image, squeeze: bool) -> Packed {
        // (a compressed picture's sides are whole blocks of four texels)
        let blocks = squeeze && BLOCKS.load(Ordering::Relaxed) && img.width % 4 == 0 && img.height % 4 == 0 && img.width * img.height >= SMALL;
        let format = match blocks {
            false => Format::Rgba,
            true if img.rgba.chunks_exact(4).all(|q| q[3] == 255) => Format::Bc1,
            true => Format::Bc3,
        };
        Packed::of(img, format)
    }

    fn of(img: &Image, format: Format) -> Packed {
        let mut levels = vec![encode(img, format)];
        let mut last: Option<Image> = None;
        while levels.len() < 12 {
            let from = last.as_ref().unwrap_or(img);
            if from.width <= 1 && from.height <= 1 {
                break;
            }
            let next = crate::assets::half(from);
            levels.push(encode(&next, format));
            last = Some(next);
        }
        Packed { format, width: img.width, height: img.height, levels }
    }

    pub fn bytes(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }
}

fn codec(f: Format) -> Option<texpresso::Format> {
    match f {
        Format::Rgba => None,
        Format::Bc1 => Some(texpresso::Format::Bc1),
        Format::Bc3 => Some(texpresso::Format::Bc3),
    }
}

fn encode(img: &Image, format: Format) -> Vec<u8> {
    let Some(c) = codec(format) else { return img.rgba.clone() };
    let (w, h) = (img.width as usize, img.height as usize);
    let mut out = vec![0; c.compressed_size(w, h)];
    c.compress(&img.rgba, w, h, texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() }, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32, clear: bool) -> Image {
        let rgba = (0..h).flat_map(|y| (0..w).flat_map(move |x| [(x * 255 / w) as u8, (y * 255 / h) as u8, 90, if clear && x < w / 2 { 0 } else { 255 }])).collect();
        Image { width: w, height: h, rgba, has_alpha: clear }
    }

    #[test]
    fn a_compressed_picture_is_a_fraction_and_looks_the_same() {
        for (clear, format, share) in [(false, Format::Bc1, 8), (true, Format::Bc3, 4)] {
            let img = picture(256, 128, clear);
            let p = Packed::of(&img, format);
            assert_eq!(p.levels.len(), 9);
            assert_eq!(p.levels[0].len(), img.rgba.len() / share);
            // (down to one texel, still a whole block)
            assert_eq!(p.levels[8].len(), codec(format).unwrap().block_size());
            let mut back = vec![0; img.rgba.len()];
            codec(format).unwrap().decompress(&p.levels[0], 256, 128, &mut back);
            for (a, b) in img.rgba.chunks_exact(4).zip(back.chunks_exact(4)) {
                assert_eq!(a[3], b[3]);
                // (what is clear may be any colour)
                assert!(a[3] == 0 || (0..3).all(|c| a[c].abs_diff(b[c]) <= 12), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_picture_that_cannot_be_compressed_stays_as_it_is() {
        let p = Packed::new(&picture(130, 90, false), true);
        assert_eq!(p.format, Format::Rgba);
        assert_eq!(p.levels[0].len(), 130 * 90 * 4);
        assert_eq!(p.levels.len(), 8);
    }
}
