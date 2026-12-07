use image::{codecs::png::PngEncoder, imageops::FilterType, ColorType, ImageEncoder};
use std::io::{self, Read, Write};

unsafe extern "C" {
    fn person_mask(jpeg: *const u8, len: usize, w: *mut u32, h: *mut u32) -> *mut u8;
    fn free(ptr: *mut std::ffi::c_void);
}

fn cutout(jpeg: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (mut mw, mut mh) = (0, 0);
    let ptr = unsafe { person_mask(jpeg.as_ptr(), jpeg.len(), &mut mw, &mut mh) };
    if ptr.is_null() || mw == 0 || mh == 0 {
        return Err("Vision person mask unavailable".into());
    }
    let mask = unsafe {
        let bytes = std::slice::from_raw_parts(ptr, mw as usize * mh as usize).to_vec();
        free(ptr.cast());
        image::GrayImage::from_raw(mw, mh, bytes).ok_or("invalid Vision mask")?
    };
    let frame = image::load_from_memory(jpeg)?.into_rgb8();
    let (w, h) = frame.dimensions();
    let mask = image::imageops::resize(&mask, w, h, FilterType::Triangle);
    let mut rgba = image::RgbaImage::new(w, h);
    for (dst, (rgb, alpha)) in rgba
        .pixels_mut()
        .zip(frame.pixels().zip(mask.pixels()))
    {
        let alpha = if alpha[0] <= 3 { 0 } else { alpha[0] };
        *dst = if alpha == 0 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([rgb[0], rgb[1], rgb[2], alpha])
        };
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png).write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())?;
    Ok(png)
}

fn main() -> io::Result<()> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    loop {
        let mut header = [0; 4];
        match input.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
        let size = u32::from_be_bytes(header) as usize;
        if size == 0 || size > 8_000_000 {
            return Err(io::Error::other("invalid JPEG frame length"));
        }
        let mut jpeg = vec![0; size];
        input.read_exact(&mut jpeg)?;
        let result = cutout(&jpeg);
        if let Err(error) = &result {
            eprintln!("person alpha: {error}");
        }
        let png = result.unwrap_or_default();
        output.write_all(&(png.len() as u32).to_be_bytes())?;
        output.write_all(&png)?;
        output.flush()?;
    }
}
