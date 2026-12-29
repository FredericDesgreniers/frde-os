//! JPEG, with a library that has no unsafe code. This decides how much of a file it may read, and turns
//! photos the way that the camera was held.
use crate::{kept, sane, turned, Damaged, Picture, Shrink, MOST_PIXELS, MOST_WHOLE};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::{DecoderOptions, JpegScale}};
use zune_jpeg::JpegDecoder;

/// The most passes over one picture, each with more detail. Cameras and sites make about ten.
const PASSES: usize = 20;
/// The most pixels to make of it, of which there are three bytes each. A photo with more has less detail when it's very large.
const MOST_MADE: usize = 10_000_000;
/// What may be written about it. Phones put a small copy of the picture in there.
const NOTES: usize = 1 << 20;

pub(crate) fn read(data: &[u8], room: (i32, i32)) -> Result<Picture, Damaged> {
    let options = DecoderOptions::default().set_max_width(crate::LONGEST).set_max_height(crate::LONGEST).jpeg_set_max_scans(PASSES).jpeg_set_max_metadata_size(NOTES).jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(data), options);
    d.decode_headers().map_err(|_| Damaged)?;
    let size = d.dimensions().ok_or(Damaged)?;
    sane(size.0, size.1, if d.buffers_all_coefficients() == Some(false) { MOST_PIXELS } else { MOST_WHOLE })?;
    let way = d.exif().and_then(|e| held(e)).unwrap_or(1);
    let room = if way >= 5 { (room.1, room.0) } else { room };
    let to = kept((size.0 as i32, size.1 as i32), room);
    // Detail that would only be averaged away needn't be made. A very large one can't have all of it.
    let least = |n: usize| size.0.div_ceil(n) >= to.0 as usize && size.1.div_ceil(n) >= to.1 as usize || size.0 * size.1 / (n * n / 4) > MOST_MADE;
    let scale = [(8, JpegScale::Eighth), (4, JpegScale::Quarter), (2, JpegScale::Half)].into_iter().find(|(n, _)| least(*n)).map(|(_, s)| s);
    d.set_options(options.jpeg_set_scale(scale));
    let bytes = d.decode().map_err(|_| Damaged)?;
    let (w, h) = d.output_dimensions().ok_or(Damaged)?;
    if w == 0 || h == 0 || bytes.len() < w * h * 3 {
        return Err(Damaged);
    }
    let mut out = Shrink::new((w, h), (to.0, to.1));
    bytes.chunks_exact(w * 3).for_each(|row| out.row(row.as_chunks::<3>().0.iter().map(|p| [p[0], p[1], p[2], 255])));
    Ok(turned(Picture { size: (size.0 as i32, size.1 as i32), ..out.done() }, way))
}

/// How the camera was held, from the notes of a photo: a list of numbered entries, of which this is 0x112.
fn held(notes: &[u8]) -> Option<u8> {
    let notes = notes.strip_prefix(b"Exif\0\0").unwrap_or(notes);
    let big = notes.starts_with(b"MM");
    let short = |at: usize| notes.get(at..at + 2).map(|b| if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) } as usize);
    let list = notes.get(4..8).map(|b| if big { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } as usize)?;
    // No longer than the notes can be, so that adding to it is safe.
    let list = Some(list).filter(|l| *l < notes.len())?;
    (0..short(list)?).map(|i| list + 2 + 12 * i).find(|at| short(*at) == Some(0x112)).and_then(|at| short(at + 8)).filter(|way| (1..=8).contains(way)).map(|way| way as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn how_a_camera_was_held() {
        let big: Vec<u8> = [&b"MM\0\x2a\0\0\0\x08\0\x02"[..], &[1, 0, 0, 3, 0, 0, 0, 1, 0, 9, 0, 0], &[1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]].concat();
        let little: Vec<u8> = [&b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0"[..], &[0x12, 1, 3, 0, 1, 0, 0, 0, 8, 0, 0, 0]].concat();
        assert_eq!((held(&big), held(&little)), (Some(6), Some(8)));
        for cut in 0..big.len() {
            held(&big[..cut]);
        }
        let odd = |way: u8| held(&[&big[..big.len() - 3], &[way, 0, 0]].concat());
        assert_eq!((odd(0), odd(8), odd(9)), (None, Some(8), None));
        assert_eq!(held(b"MM\0\x2a\xff\xff\xff\xff\xff\xff"), None);
    }
}
