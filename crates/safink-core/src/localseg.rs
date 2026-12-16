//! Yerel yazı maskesi: sunucudaki YOLO26m-seg modelinin aynısı (ONNX), bu bilgisayarda ONNX Runtime ile.
//! Sunucu kodunun (`work/deploy/app/engine.py` Segmenter + `MASK_DILATE=4`) birebir karşılığı: uzun kenar 1280'e ölçek,
//! 32'nin katına 114 gri dolgu, güven eşiği + NMS (IoU 0.7), kutu içindeki prototip logit'lerinin birleşimi > 0,
//! uzun sayfada (yükseklik > 1.6 × genişlik) %20 örtüşmeli 1280 px şeritler, sonra 4 px elips genişletme.
//! Windows'ta önce DirectML (ekran kartı) denenir, olmazsa CPU.
use crate::catalog::ModelSpec;
use crate::paths::AppPaths;
use anyhow::{anyhow, Result};
use image::{GrayImage, RgbImage};
use ort::{ep, session::Session, value::Tensor};

pub const MODEL_ID: &str = "tool-seg-local";
const IMGSZ: u32 = 1280;
const IOU: f32 = 0.7;
const DILATE: u32 = 4;

pub struct LocalSeg {
    session: Session,
    path: std::path::PathBuf,
    pub provider: &'static str,
}

fn build(path: &std::path::Path, gpu: bool) -> Result<Session> {
    let env = crate::inpaint::ort_lama::env()?;
    let b = Session::builder(env).map_err(|e| anyhow!("{e}"))?;
    let mut eps = Vec::new();
    #[cfg(windows)]
    if gpu {
        eps.push(ep::DirectML::default().build());
    }
    let _ = gpu;
    eps.push(ep::CPU::default().build());
    let mut b = b.with_execution_providers(eps).map_err(|e| anyhow!("{e}"))?;
    b.commit_from_file(path).map_err(|e| anyhow!("{e}"))
}

impl LocalSeg {
    pub fn new(paths: &AppPaths, spec: &ModelSpec) -> Result<Self> {
        let path = spec.file_path(paths, "model").ok_or_else(|| anyhow!("maske modeli dosyası tanımsız"))?;
        let gpu = cfg!(windows);
        let session = match build(&path, gpu) {
            Ok(s) => s,
            Err(_) if gpu => build(&path, false)?,
            Err(e) => return Err(e),
        };
        Ok(Self { session, path, provider: if gpu { "directml" } else { "cpu" } })
    }

    /// Sayfa maskesi (0/255, genişletilmiş) ve tespit sayısı.
    pub fn segment(&mut self, rgb: &RgbImage, conf: f32) -> Result<(GrayImage, usize)> {
        match self.segment_inner(rgb, conf) {
            Ok(r) => Ok(r),
            // DirectML çalışma sırasında hata verirse bir kez CPU'ya geç
            Err(e) if self.provider != "cpu" => {
                eprintln!("[yerel maske] {} hatası, CPU'ya geçiliyor: {e:#}", self.provider);
                self.session = build(&self.path, false)?;
                self.provider = "cpu";
                self.segment_inner(rgb, conf)
            }
            Err(e) => Err(e),
        }
    }

    fn segment_inner(&mut self, rgb: &RgbImage, conf: f32) -> Result<(GrayImage, usize)> {
        let (w, h) = rgb.dimensions();
        let mut mask = GrayImage::new(w, h);
        let mut n = 0;
        let strips: Vec<(u32, u32)> = if h as f32 > 1.6 * w as f32 {
            let step = (IMGSZ as f32 * 0.8) as u32;
            let mut v = Vec::new();
            let mut y = 0;
            loop {
                let y2 = (y + IMGSZ).min(h);
                let y1 = y2.saturating_sub(IMGSZ);
                v.push((y1, y2 - y1));
                if y2 >= h {
                    break;
                }
                y += step;
            }
            v
        } else {
            vec![(0, h)]
        };
        for (y0, sh) in strips {
            let tile = if sh == h { rgb.clone() } else { image::imageops::crop_imm(rgb, 0, y0, w, sh).to_image() };
            let (lg, k) = self.run_tile(&tile, conf)?;
            n += k;
            for y in 0..sh {
                for x in 0..w {
                    if lg[(y * w + x) as usize] > 0.0 {
                        mask.put_pixel(x, y0 + y, image::Luma([255]));
                    }
                }
            }
        }
        Ok((dilate_ellipse(&mask, DILATE), n))
    }

    /// Bir karo: karo boyutunda logit haritası (> 0 yazı) ve tespit sayısı.
    fn run_tile(&mut self, rgb: &RgbImage, conf: f32) -> Result<(Vec<f32>, usize)> {
        let (w, h) = rgb.dimensions();
        let r = IMGSZ as f32 / w.max(h) as f32;
        let nw = ((w as f32 * r).round() as u32).max(1);
        let nh = ((h as f32 * r).round() as u32).max(1);
        let small = image::imageops::resize(rgb, nw, nh, image::imageops::FilterType::Triangle);
        let (cw, ch) = (nw + (32 - nw % 32) % 32, nh + (32 - nh % 32) % 32);
        let (left, top) = ((cw - nw) / 2, (ch - nh) / 2);
        let plane = (cw * ch) as usize;
        let mut x = vec![114.0f32 / 255.0; 3 * plane];
        for (px, py, p) in small.enumerate_pixels() {
            let i = ((py + top) * cw + px + left) as usize;
            for c in 0..3 {
                x[c * plane + i] = p[c] as f32 / 255.0;
            }
        }
        let t = Tensor::from_array(([1usize, 3, ch as usize, cw as usize], x)).map_err(|e| anyhow!("{e}"))?;
        let outs = self.session.run(ort::inputs![t]).map_err(|e| anyhow!("{e}"))?;
        let (s0, d) = outs[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (s1, p) = outs[1].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (nf, na) = (s0[1] as usize, s0[2] as usize); // (1, 4+1+32, anchors)
        let (np, mh, mw) = (s1[1] as usize, s1[2] as usize, s1[3] as usize); // (1, 32, mh, mw)
        if nf < 5 + np {
            return Err(anyhow!("beklenmeyen maske modeli çıktısı {:?}", s0));
        }
        // aday kutular (x1,y1,x2,y2) + skor + çapa indisi
        let mut cand: Vec<([f32; 4], f32, usize)> = Vec::new();
        for a in 0..na {
            let s = d[4 * na + a];
            if s < conf {
                continue;
            }
            let (cx, cy, bw, bh) = (d[a], d[na + a], d[2 * na + a], d[3 * na + a]);
            cand.push(([cx - bw / 2.0, cy - bh / 2.0, cx + bw / 2.0, cy + bh / 2.0], s, a));
        }
        cand.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut keep: Vec<([f32; 4], f32, usize)> = Vec::new();
        for c in cand {
            if keep.iter().all(|k| iou(&k.0, &c.0) <= IOU) {
                keep.push(c);
            }
        }
        // kutu içindeki örnek logit'lerinin birleşimi (prototip çözünürlüğünde)
        let mut un = vec![-20.0f32; mh * mw];
        let (kx, ky) = (mw as f32 / cw as f32, mh as f32 / ch as f32);
        let mut coef = vec![0f32; np];
        for (b, _, a) in &keep {
            for (j, c) in coef.iter_mut().enumerate() {
                *c = d[(5 + j) * na + a];
            }
            let (x1, x2, y1, y2) = (b[0] * kx, b[2] * kx, b[1] * ky, b[3] * ky);
            let i0 = (y1 - 0.5).floor().max(0.0) as usize;
            let i1 = (y2.ceil() as usize).min(mh - 1);
            let j0 = (x1 - 0.5).floor().max(0.0) as usize;
            let j1 = (x2.ceil() as usize).min(mw - 1);
            for yi in i0..=i1 {
                let yc = yi as f32 + 0.5;
                if yc < y1 || yc > y2 {
                    continue;
                }
                for xi in j0..=j1 {
                    let xc = xi as f32 + 0.5;
                    if xc < x1 || xc > x2 {
                        continue;
                    }
                    let off = yi * mw + xi;
                    let mut v = 0f32;
                    for (j, c) in coef.iter().enumerate() {
                        v += c * p[j * mh * mw + off];
                    }
                    if v > un[off] {
                        un[off] = v;
                    }
                }
            }
        }
        // karo piksellerine çift doğrusal örnekleme
        let mut res = vec![-20.0f32; (w * h) as usize];
        if keep.is_empty() {
            return Ok((res, 0));
        }
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * r + top as f32) * ky - 0.5;
            let y0 = (fy.floor().max(0.0) as usize).min(mh - 1);
            let y1 = (y0 + 1).min(mh - 1);
            let ty = (fy - y0 as f32).clamp(0.0, 1.0);
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * r + left as f32) * kx - 0.5;
                let x0 = (fx.floor().max(0.0) as usize).min(mw - 1);
                let x1 = (x0 + 1).min(mw - 1);
                let tx = (fx - x0 as f32).clamp(0.0, 1.0);
                let a = un[y0 * mw + x0] * (1.0 - tx) + un[y0 * mw + x1] * tx;
                let b = un[y1 * mw + x0] * (1.0 - tx) + un[y1 * mw + x1] * tx;
                res[(y * w + x) as usize] = a * (1.0 - ty) + b * ty;
            }
        }
        Ok((res, keep.len()))
    }
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let ix = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let iy = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let u = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - ix * iy;
    if u > 0.0 { ix * iy / u } else { 0.0 }
}

/// cv2.getStructuringElement(MORPH_ELLIPSE, (2r+1, 2r+1)) ile genişletme.
fn dilate_ellipse(m: &GrayImage, r: u32) -> GrayImage {
    let (w, h) = m.dimensions();
    let ri = r as i32;
    // cv2 elips çekirdeği: her satırdaki yarım genişlik
    let mut half = Vec::new();
    for dy in -ri..=ri {
        let t = dy as f32 / (ri as f32 + 0.5);
        let hw = if t.abs() > 1.0 { -1 } else { ((ri as f32 + 0.5) * (1.0 - t * t).sqrt()).floor() as i32 };
        half.push((dy, hw.min(ri)));
    }
    let mut out = GrayImage::new(w, h);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if m.get_pixel(x as u32, y as u32)[0] == 0 {
                continue;
            }
            for &(dy, hw) in &half {
                let yy = y + dy;
                if hw < 0 || yy < 0 || yy >= h as i32 {
                    continue;
                }
                for xx in (x - hw).max(0)..=(x + hw).min(w as i32 - 1) {
                    out.put_pixel(xx as u32, yy as u32, image::Luma([255]));
                }
            }
        }
    }
    out
}
