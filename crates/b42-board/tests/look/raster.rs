//! Pixel images: the reference PNG and our own render are both an `Img` of 2x pixels.
//! The font and the drawing of cells are in `pixels.rs`; the comparison is in `score.rs`.

use std::path::Path;

pub type Rgb = [u8; 3];

/// A plain RGB image, row-major.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgb>,
}

impl Img {
    pub fn new(w: usize, h: usize, fill: Rgb) -> Img {
        Img {
            w,
            h,
            px: vec![fill; w * h],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> Rgb {
        self.px[y * self.w + x]
    }
}

/// Read an RGB(A) PNG.
pub fn read_png(path: &Path) -> Img {
    let mut r = png::Decoder::new(std::fs::File::open(path).expect("reference png"))
        .read_info()
        .expect("png header");
    let mut data = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut data).expect("png frame");
    let ch = info.color_type.samples();
    let px = data
        .chunks_exact(ch)
        .map(|p| [p[0], p[1], p[2]])
        .take(info.width as usize * info.height as usize)
        .collect();
    Img {
        w: info.width as usize,
        h: info.height as usize,
        px,
    }
}

pub fn write_png(path: &Path, img: &Img) {
    let mut out = Vec::with_capacity(img.px.len() * 3);
    for p in &img.px {
        out.extend_from_slice(p);
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(path).unwrap()),
        img.w as u32,
        img.h as u32,
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header().unwrap().write_image_data(&out).unwrap();
}

/// `bg` blended with `fg` by `share` (0..1).
pub fn blend(bg: Rgb, fg: Rgb, share: f64) -> Rgb {
    let mix = |b: u8, f: u8| (f64::from(b) * (1.0 - share) + f64::from(f) * share).round() as u8;
    [mix(bg[0], fg[0]), mix(bg[1], fg[1]), mix(bg[2], fg[2])]
}
