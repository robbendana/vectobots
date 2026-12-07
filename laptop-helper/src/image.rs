//! Screen pictures: black out protected areas, shrink, and encode as PNG.

pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// RGBA, row by row.
    pub rgba: Vec<u8>,
}

impl Frame {
    /// Paints a rectangle black (clipped to the picture). Used for protected windows.
    pub fn black_out(&mut self, l: i32, t: i32, r: i32, b: i32) {
        let (l, r) = (l.clamp(0, self.w as i32) as usize, r.clamp(0, self.w as i32) as usize);
        let (t, b) = (t.clamp(0, self.h as i32) as usize, b.clamp(0, self.h as i32) as usize);
        for y in t..b {
            for x in l..r {
                let i = (y * self.w as usize + x) * 4;
                self.rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
    }

    /// Shrinks so the width is at most `max_w`, averaging pixels. Returns the new picture.
    pub fn shrink(&self, max_w: u32) -> Frame {
        if self.w <= max_w {
            return Frame { w: self.w, h: self.h, rgba: self.rgba.clone() };
        }
        let nw = max_w;
        let nh = ((self.h as u64 * nw as u64) / self.w as u64).max(1) as u32;
        let mut out = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            let (y0, y1) = (y as u64 * self.h as u64 / nh as u64, ((y as u64 + 1) * self.h as u64 / nh as u64).max(y as u64 * self.h as u64 / nh as u64 + 1));
            for x in 0..nw {
                let (x0, x1) = (x as u64 * self.w as u64 / nw as u64, ((x as u64 + 1) * self.w as u64 / nw as u64).max(x as u64 * self.w as u64 / nw as u64 + 1));
                let mut sum = [0u64; 4];
                let mut n = 0u64;
                for sy in y0..y1.min(self.h as u64) {
                    for sx in x0..x1.min(self.w as u64) {
                        let i = ((sy * self.w as u64 + sx) * 4) as usize;
                        for c in 0..4 {
                            sum[c] += self.rgba[i + c] as u64;
                        }
                        n += 1;
                    }
                }
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    out[o + c] = (sum[c] / n.max(1)) as u8;
                }
            }
        }
        Frame { w: nw, h: nh, rgba: out }
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w, self.h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&self.rgba).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }
}

/// Standard base64 (the server decodes it).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(w: u32, h: u32, v: u8) -> Frame {
        Frame { w, h, rgba: (0..w * h).flat_map(|_| [v, v, v, 255]).collect() }
    }

    #[test]
    fn shrink_keeps_the_shape() {
        let f = grey(3000, 1500, 200).shrink(1000);
        assert_eq!((f.w, f.h), (1000, 500));
        assert_eq!(f.rgba[0], 200);
        assert_eq!(grey(800, 600, 1).shrink(1000).w, 800);
    }

    #[test]
    fn black_out_clips() {
        let mut f = grey(10, 10, 255);
        f.black_out(-5, 8, 4, 50);
        assert_eq!(&f.rgba[(9 * 10) * 4..(9 * 10) * 4 + 4], &[0, 0, 0, 255]);
        assert_eq!(f.rgba[(9 * 10 + 5) * 4], 255);
        assert_eq!(f.rgba[0], 255);
    }

    #[test]
    fn png_and_base64() {
        let p = grey(4, 4, 9).png().unwrap();
        assert_eq!(&p[1..4], b"PNG");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
