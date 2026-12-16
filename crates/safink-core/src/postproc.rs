//! Difüzyon (Flux/Klein) kırpıntı çıktısı son işlemi: MangaTranslator'ın (meangrinch; ışıklılık eşleme b4a6420, JPEG halka bastırma cc2dbbe, beyaz kontur c733665)
//! "sanatı koru" glif kompoziti ve ton eşlemesinin Rust karşılığı. Sabitler ve adımlar kaynakla aynıdır; kaynak satırları yorumlardadır.
//! Fark: MT glif olasılık modeliyle (SAM-TS) glifleri bulur; burada model yok, glifler bileşenin çevresindeki zeminden
//! ayrılan "mürekkep" pikselleridir (`INK_DEVIATION`). LaMa çıktısına bu adımlar uygulanmaz (MT de uygulamaz).
//! Koharu (inpainting.rs `composite_generated`) ton eşleme/tüy yapmaz: sert yapıştırır; LaMa kutucukları öyle yapıştırılır.
use image::{GrayImage, RgbImage};

/// MT core/image/inpainting.py `_match_luminance(boundary_width=16)` (b4a6420; önceden 12).
pub const BOUNDARY_WIDTH: i32 = 16;
/// MT core/image/glyph_mask.py L12-L22.
pub const REFERENCE_SHORT_SIDE: f32 = 830.0;
pub const REFERENCE_DILATION: f32 = 7.0;
pub const MIN_DILATION: i32 = 2;
/// glyph_mask.py L28-L33.
pub const TONE_FLAT_RANGE: u8 = 12;
pub const TONE_FLAT_WINDOW: i32 = 7;
pub const TONE_MATCH_TOLERANCE: f32 = 24.0;
pub const TONE_MATCH_MIN_SAMPLES: f32 = 16.0;
pub const TONE_SIGMA_RADII: f32 = 3.0;
/// Glif türetme (MT'de glif modeli): zemin ortancasından en çok bir kanalda bu kadar uzak piksel mürekkeptir.
pub const INK_DEVIATION: i32 = 40;

/// Dev/ölçüm anahtarı `SAFINK_POST`: `none` (sert yapıştır), `lum` (yalnızca ışıklılık), varsayılan `full`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Post {
    None,
    Lum,
    Full,
}
impl Post {
    pub fn from_env() -> Post {
        match std::env::var("SAFINK_POST").as_deref() {
            Ok("none") => Post::None,
            Ok("lum") => Post::Lum,
            _ => Post::Full,
        }
    }
}

/// glyph_mask.py `glyph_dilation_radius`: max(MIN_DILATION, round(7 * kısa_kenar / 830)).
pub fn glyph_radius(page_w: u32, page_h: u32) -> i32 {
    ((REFERENCE_DILATION * page_w.min(page_h) as f32 / REFERENCE_SHORT_SIDE).round() as i32).max(MIN_DILATION)
}

// ---------------- OpenCV tarzı 8 bit LAB ----------------

fn lin(u: u8) -> f32 {
    let c = u as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn f_xyz(t: f32) -> f32 {
    if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 }
}
fn finv(t: f32) -> f32 {
    if t > 0.206893 { t * t * t } else { (t - 16.0 / 116.0) / 7.787 }
}
const XN: f32 = 0.950456;
const ZN: f32 = 1.088754;

/// RGB -> OpenCV 8 bit LAB (L*255/100, a+128, b+128), tam sayıya yuvarlanmış.
pub fn rgb_to_lab8(p: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / XN;
    let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
    let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / ZN;
    let (fx, fy, fz) = (f_xyz(x), f_xyz(y), f_xyz(z));
    let l = 116.0 * fy - 16.0;
    [(l * 255.0 / 100.0).round(), (500.0 * (fx - fy) + 128.0).round(), (200.0 * (fy - fz) + 128.0).round()]
}

pub fn lab8_to_rgb(l8: [u8; 3]) -> [u8; 3] {
    let l = l8[0] as f32 * 100.0 / 255.0;
    let (a, b) = (l8[1] as f32 - 128.0, l8[2] as f32 - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let (x, y, z) = (finv(fx) * XN, finv(fy), finv(fz) * ZN);
    let r = 3.240479 * x - 1.537150 * y - 0.498535 * z;
    let g = -0.969256 * x + 1.875991 * y + 0.041556 * z;
    let bl = 0.055648 * x - 0.204043 * y + 1.057311 * z;
    let gam = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [gam(r), gam(g), gam(bl)]
}

// ---------------- yardımcılar ----------------

/// Kare (Chebyshev) genişletme: cv2.dilate(MORPH_RECT, 2r+1), ayrık.
fn dilate_rect(m: &[bool], w: usize, h: usize, r: i32) -> Vec<bool> {
    let mut tmp = vec![false; m.len()];
    for y in 0..h {
        let mut last: i64 = i64::MIN / 2;
        // soldan: son görülen true konumu
        let mut near_l = vec![i64::MIN / 2; w];
        for x in 0..w {
            if m[y * w + x] {
                last = x as i64;
            }
            near_l[x] = last;
        }
        let mut next: i64 = i64::MAX / 2;
        for x in (0..w).rev() {
            if m[y * w + x] {
                next = x as i64;
            }
            tmp[y * w + x] = (x as i64 - near_l[x]) <= r as i64 || (next - x as i64) <= r as i64;
        }
    }
    let mut out = vec![false; m.len()];
    for x in 0..w {
        let mut near_u = vec![i64::MIN / 2; h];
        let mut last: i64 = i64::MIN / 2;
        for y in 0..h {
            if tmp[y * w + x] {
                last = y as i64;
            }
            near_u[y] = last;
        }
        let mut next: i64 = i64::MAX / 2;
        for y in (0..h).rev() {
            if tmp[y * w + x] {
                next = y as i64;
            }
            out[y * w + x] = (y as i64 - near_u[y]) <= r as i64 || (next - y as i64) <= r as i64;
        }
    }
    out
}

// ---------------- ışıklılık eşleme (MT b4a6420 `_match_luminance`, float32 CIE LAB) ----------------

/// MT inpainting.py L349-L364 sabitleri.
const MONO_MAX_MEAN_RGB_SPREAD: f32 = 1.5;
const MONO_MAX_P95_RGB_SPREAD: f32 = 3.0;
const RING_INLIER_DELTA_E: f32 = 15.0;
const RING_SIGMA: f32 = 16.0;
const RING_L_KNOTS: [f32; 3] = [10.0, 50.0, 90.0];
const RING_L_SIGMA: f32 = 28.0;
const SEAM_SIGMA: f32 = 10.0;
const SEAM_MAX_DELTA_E: f32 = 8.0;
const SEAM_MAX_SHIFT: f32 = 5.0;
const SEAM_DECAY_DIST: f32 = 20.0;
const SEAM_TONE_GATE: f32 = 20.0;
const SEAM_OUTER_L_STD_MAX: f32 = 3.0;
const SEAM_INNER_L_RANGE_MAX: f32 = 6.0;
/// Koharu e969de76 (`tone.rs` `CLEAR=8`): referans halka maskeden en az bu kadar uzaktan başlar. Maskenin hemen dışında harfin
/// konturu/parıltısı/gölgesi olabilir; onları "kaymış ton" sanıp silinen yazıyı bulanık geri getirmesin.
pub const TONE_CLEAR: i32 = 8;

/// cv2 float RGB->LAB (L 0..100, a/b ±127; sRGB gama dahil).
fn rgb_to_labf(p: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / XN;
    let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
    let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / ZN;
    let (fx, fy, fz) = (f_xyz(x), f_xyz(y), f_xyz(z));
    let l = if y > 0.008856 { 116.0 * fy - 16.0 } else { 903.3 * y };
    [l, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn labf_to_rgb(p: [f32; 3]) -> [u8; 3] {
    let (l, a, b) = (p[0].clamp(0.0, 100.0), p[1].clamp(-127.0, 127.0), p[2].clamp(-127.0, 127.0));
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let y = if l > 7.9996 { fy * fy * fy } else { l / 903.3 };
    let (x, z) = (finv(fx) * XN, finv(fz) * ZN);
    let r = 3.240479 * x - 1.537150 * y - 0.498535 * z;
    let g = -0.969256 * x + 1.875991 * y + 0.041556 * z;
    let bl = 0.055648 * x - 0.204043 * y + 1.057311 * z;
    let gam = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [gam(r), gam(g), gam(bl)]
}

/// MT `_is_monochrome_context`: referanstaki RGB yayılımı (kanallar arası en büyük fark) ortalaması ≤ 1.5 ve p95 ≤ 3.
fn is_monochrome(orig: &RgbImage, reference: &[bool]) -> bool {
    let mut s: Vec<f32> = orig
        .pixels()
        .zip(reference)
        .filter(|(_, &r)| r)
        .map(|(p, _)| {
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            (r - g).abs().max((g - b).abs()).max((r - b).abs()) as f32
        })
        .collect();
    if s.is_empty() {
        return false;
    }
    let mean = s.iter().sum::<f32>() / s.len() as f32;
    s.sort_by(|a, b| a.total_cmp(b));
    // np.percentile (doğrusal ara değer)
    let pos = 0.95 * (s.len() - 1) as f32;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    let p95 = s[lo] + (s[hi] - s[lo]) * (pos - lo as f32);
    mean <= MONO_MAX_MEAN_RGB_SPREAD && p95 <= MONO_MAX_P95_RGB_SPREAD
}

/// 3x3 genişletme/aşındırma (cv2 varsayılan kenar: genişletmede -inf, aşındırmada +inf, yani kenar dışı yok sayılır).
fn morph3(v: &[f32], w: usize, h: usize, max: bool) -> Vec<f32> {
    let mut out = vec![0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            let mut a = if max { f32::NEG_INFINITY } else { f32::INFINITY };
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let q = v[yy * w + xx];
                    a = if max { a.max(q) } else { a.min(q) };
                }
            }
            out[y * w + x] = a;
        }
    }
    out
}

/// cv2.filter2D(5x5 birler, BORDER_REPLICATE).
fn box5(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let cl = |i: i32, n: usize| i.clamp(0, n as i32 - 1) as usize;
    let mut tmp = vec![0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            tmp[y * w + x] = (-2..=2).map(|d| v[y * w + cl(x as i32 + d, w)]).sum();
        }
    }
    let mut out = vec![0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (-2..=2).map(|d| tmp[cl(y as i32 + d, h) * w + x]).sum();
        }
    }
    out
}

/// MT `_apply_flat_seam_correction` (inpainting.py L382-L461): yerel düz maske sınırlarında kalan ton sıçramasını yumuşakça kapatır.
/// Yalnız düz, küçük sıçramalı sınır çiftleri katkı verir; kayma maskenin içine ve ışıklılık farkı boyunca söner (çizgi sanatı korunur).
fn flat_seam_correction(ol: &[[f32; 3]], gl: &mut [[f32; 3]], mb: &[bool], w: usize, h: usize, mono: bool) {
    let n = w * h;
    let mf: Vec<f32> = mb.iter().map(|&m| if m { 1.0 } else { 0.0 }).collect();
    let er = morph3(&mf, w, h, false);
    let di = morph3(&mf, w, h, true);
    let inner: Vec<bool> = (0..n).map(|i| mb[i] && er[i] == 0.0).collect();
    let outer: Vec<bool> = (0..n).map(|i| !mb[i] && di[i] > 0.0).collect();
    if !inner.iter().any(|&v| v) || !outer.iter().any(|&v| v) {
        return;
    }
    let outer_f: Vec<f32> = outer.iter().map(|&v| if v { 1.0 } else { 0.0 }).collect();
    let outer_count = box5(&outer_f, w, h);
    let valid: Vec<bool> = (0..n).map(|i| inner[i] && outer_count[i] >= 3.0).collect();
    if !valid.iter().any(|&v| v) {
        return;
    }
    let denom: Vec<f32> = outer_count.iter().map(|&c| c.max(1e-6)).collect();
    let mut outer_mean = vec![[0f32; 3]; n];
    for ch in 0..3 {
        let s = box5(&(0..n).map(|i| ol[i][ch] * outer_f[i]).collect::<Vec<_>>(), w, h);
        for i in 0..n {
            outer_mean[i][ch] = s[i] / denom[i];
        }
    }
    let sq = box5(&(0..n).map(|i| ol[i][0] * ol[i][0] * outer_f[i]).collect::<Vec<_>>(), w, h);
    let gen_l: Vec<f32> = gl.iter().map(|p| p[0]).collect();
    let (lmax, lmin) = (morph3(&gen_l, w, h, true), morph3(&gen_l, w, h, false));
    let mut seam_diff = vec![[0f32; 3]; n];
    let mut weights = vec![0f32; n];
    let mut good = 0usize;
    for i in 0..n {
        let std = (sq[i] / denom[i] - outer_mean[i][0] * outer_mean[i][0]).max(0.0).sqrt();
        let d = [outer_mean[i][0] - gl[i][0], outer_mean[i][1] - gl[i][1], outer_mean[i][2] - gl[i][2]];
        seam_diff[i] = d;
        let de = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if valid[i] && std < SEAM_OUTER_L_STD_MAX && lmax[i] - lmin[i] < SEAM_INNER_L_RANGE_MAX && de < SEAM_MAX_DELTA_E {
            weights[i] = 1.0;
            good += 1;
        }
    }
    if good < 12 {
        return;
    }
    let density = gauss(&weights, w, h, SEAM_SIGMA);
    let notm: Vec<bool> = mb.iter().map(|&m| !m).collect();
    let dist_in = edt(&notm, w, h);
    let ref_l = gauss(&(0..n).map(|i| outer_mean[i][0] * weights[i]).collect::<Vec<_>>(), w, h, SEAM_SIGMA);
    let blend: Vec<f32> = (0..n)
        .map(|i| {
            let ds = density[i].max(1e-6);
            let trust = (density[i] / 0.02).clamp(0.0, 1.0);
            let decay = (-0.5 * (dist_in[i] / SEAM_DECAY_DIST).powi(2)).exp();
            let tone = (-0.5 * ((gl[i][0] - ref_l[i] / ds) / SEAM_TONE_GATE).powi(2)).exp();
            trust * decay * tone
        })
        .collect();
    let chans: &[usize] = if mono { &[0] } else { &[0, 1, 2] };
    for &ch in chans {
        let s = gauss(&(0..n).map(|i| seam_diff[i][ch] * weights[i]).collect::<Vec<_>>(), w, h, SEAM_SIGMA);
        for i in 0..n {
            if mb[i] {
                let sh = (s[i] / density[i].max(1e-6)).clamp(-SEAM_MAX_SHIFT, SEAM_MAX_SHIFT);
                gl[i][ch] += blend[i] * sh;
            }
        }
    }
}

/// MT b4a6420 `_match_luminance` (inpainting.py L464-L587): üretilen yamanın ışıklılığını ve rengini çevreye eşler.
/// - Referans: maskenin dışındaki şerit. Koharu'daki gibi maskeden `TONE_CLEAR` px uzaktan başlar, `BOUNDARY_WIDTH` px geniştir
///   (< 32 piksel kalırsa MT'nin 0..16 px şeridi, o da yoksa tüm maske dışı).
/// - (orijinal - üretilen) LAB farkının ortancasına göre ΔE < 15 olanlar "uyumlu" (< 24 kalırsa tüm referans).
/// - L kayması ton katmanlı ve yerel: L 10/50/90 düğümlerinde σ=16 Gauss ile yerel ortalama, örnek yoğunluğu düşükse düğümün genel değeri.
/// - Referans gerçekten gri ise a=b=0, değilse a/b de yerel kaydırılır. Ardından düz-dikiş düzeltmesi.
/// - Kayma maske + 16 px şeride uygulanır (şerit glif kompozitine örnek olur, sayfaya yazılmaz). `gen` kırpıntı boyutunda olmalı.
pub fn match_luminance(orig: &RgbImage, gen: &RgbImage, mask: &GrayImage) -> RgbImage {
    let (w, h) = (orig.width() as usize, orig.height() as usize);
    let n = w * h;
    let mb: Vec<bool> = mask.as_raw().iter().map(|&v| v >= 128).collect();
    if !mb.iter().any(|&v| v) {
        return gen.clone();
    }
    let dil = dilate_rect(&mb, w, h, BOUNDARY_WIDTH);
    let count = |v: &[bool]| v.iter().filter(|&&b| b).count();
    let clear = dilate_rect(&mb, w, h, TONE_CLEAR);
    let far = dilate_rect(&mb, w, h, TONE_CLEAR + BOUNDARY_WIDTH);
    let ring: Vec<bool> = (0..n).map(|i| far[i] && !clear[i]).collect();
    let band: Vec<bool> = (0..n).map(|i| dil[i] && !mb[i]).collect();
    let reference: Vec<bool> = if count(&ring) >= 32 {
        ring
    } else if count(&band) >= 32 {
        band
    } else {
        mb.iter().map(|&m| !m).collect()
    };
    if !reference.iter().any(|&v| v) {
        return gen.clone();
    }
    let ol: Vec<[f32; 3]> = orig.pixels().map(|p| rgb_to_labf(p.0)).collect();
    let mut gl: Vec<[f32; 3]> = gen.pixels().map(|p| rgb_to_labf(p.0)).collect();
    let mono = is_monochrome(orig, &reference);
    let diff: Vec<[f32; 3]> = (0..n).map(|i| [ol[i][0] - gl[i][0], ol[i][1] - gl[i][1], ol[i][2] - gl[i][2]]).collect();
    // ortanca halka kaymasına göre aykırı atma: gerçekten büyük kaymalar da uyumlu kalır
    let mut med = [0f32; 3];
    for (ch, m) in med.iter_mut().enumerate() {
        let mut v: Vec<f32> = (0..n).filter(|&i| reference[i]).map(|i| diff[i][ch]).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let k = v.len();
        *m = if k % 2 == 0 { (v[k / 2 - 1] + v[k / 2]) / 2.0 } else { v[k / 2] };
    }
    let mut inl: Vec<bool> = (0..n)
        .map(|i| {
            let d = [diff[i][0] - med[0], diff[i][1] - med[1], diff[i][2] - med[2]];
            reference[i] && (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() < RING_INLIER_DELTA_E
        })
        .collect();
    if count(&inl) < 24 {
        inl = reference.clone();
    }
    let inl_w: Vec<f32> = inl.iter().map(|&b| if b { 1.0 } else { 0.0 }).collect();
    let idx: Vec<usize> = (0..n).filter(|&i| inl[i]).collect();
    let global_l = idx.iter().map(|&i| diff[i][0]).sum::<f32>() / idx.len() as f32;
    // ton katmanlı yerel L kayması (koyu/açık kontrast sıkışmasını ayrı ayrı düzeltir)
    let mut num_acc = vec![0f32; n];
    let mut den_acc = vec![0f32; n];
    for &kl in &RING_L_KNOTS {
        let kw: Vec<f32> = gl.iter().map(|p| (-0.5 * ((p[0] - kl) / RING_L_SIGMA).powi(2)).exp()).collect();
        let weighted: Vec<f32> = (0..n).map(|i| kw[i] * inl_w[i]).collect();
        let dens = gauss(&weighted, w, h, RING_SIGMA);
        let num = gauss(&(0..n).map(|i| diff[i][0] * weighted[i]).collect::<Vec<_>>(), w, h, RING_SIGMA);
        let (mut ws, mut wd) = (0f32, 0f32);
        for &i in &idx {
            let r = (-0.5 * ((gl[i][0] - kl) / RING_L_SIGMA).powi(2)).exp();
            ws += r;
            wd += r * diff[i][0];
        }
        let knot_global = if ws >= 12.0 { wd / ws } else { global_l };
        for i in 0..n {
            let loc = num[i] / dens[i].max(1e-6);
            let trust = (dens[i] / 0.04).clamp(0.0, 1.0);
            num_acc[i] += kw[i] * (trust * loc + (1.0 - trust) * knot_global);
            den_acc[i] += kw[i];
        }
    }
    let apply: Vec<bool> = (0..n).map(|i| dil[i] || mb[i]).collect();
    for i in 0..n {
        if apply[i] {
            gl[i][0] += num_acc[i] / den_acc[i].max(1e-6);
        }
    }
    if mono {
        for i in 0..n {
            if apply[i] {
                gl[i][1] = 0.0;
                gl[i][2] = 0.0;
            }
        }
    } else {
        let density = gauss(&inl_w, w, h, RING_SIGMA);
        for ch in 1..3 {
            let global = idx.iter().map(|&i| diff[i][ch]).sum::<f32>() / idx.len() as f32;
            let loc = gauss(&(0..n).map(|i| diff[i][ch] * inl_w[i]).collect::<Vec<_>>(), w, h, RING_SIGMA);
            for i in 0..n {
                if apply[i] {
                    let trust = (density[i] / 0.05).clamp(0.0, 1.0);
                    gl[i][ch] += trust * (loc[i] / density[i].max(1e-6)) + (1.0 - trust) * global;
                }
            }
        }
    }
    flat_seam_correction(&ol, &mut gl, &mb, w, h, mono);
    let mut out = gen.clone();
    for (i, o) in out.pixels_mut().enumerate() {
        if apply[i] {
            o.0 = labf_to_rgb(gl[i]);
        }
    }
    out
}

// ---------------- LaMa öncesi JPEG halka bastırma (MT cc2dbbe `_suppress_lama_boundary_ringing`) ----------------

const LAMA_RING_BAND_RADIUS: u32 = 5;
const LAMA_RING_INNER_RADIUS: u32 = 2;
const LAMA_RING_FLAT_WINDOW: i32 = 5;
const LAMA_RING_FLAT_SPREAD: u8 = 6;
const LAMA_RING_TOLERANCE: f32 = 12.0;
const LAMA_RING_SIGMA: f32 = 8.0;
const LAMA_RING_MIN_DENSITY: f32 = 0.25;
const LAMA_RING_MIN_SAMPLES: f32 = 16.0;

/// Maskenin hemen dışındaki (5 px bant) silik JPEG halkalarını yerel düz tona sabitler. LaMa, düz kâğıtta 3 seviyelik 8x8 DCT
/// halelerini bile deliğin içinde koyu kıvrık çizgilere büyütür. Yalnız gerçekten düz, maskesiz komşuluğa yakın ve ondan en çok 12
/// sapan pikseller değişir; çizgi sanatı ve tram olduğu gibi kalır. Yalnız LaMa'nın GİRDİSİ değişir: çıktı maske içinde yapıştırılır.
pub fn suppress_lama_ringing(img: &RgbImage, mask: &GrayImage) -> RgbImage {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let n = w * h;
    let mraw = mask.as_raw();
    let bandm = crate::maskops::dilate(mask, LAMA_RING_BAND_RADIUS);
    let band: Vec<bool> = (0..n).map(|i| bandm.as_raw()[i] >= 128 && mraw[i] < 128).collect();
    if !band.iter().any(|&b| b) {
        return img.clone();
    }
    // düz örnekler maskeden ≥ 3 px uzakta: 5x5 yayılım penceresi mürekkebe ve hemen yanındaki haleye taşmasın
    let near = crate::maskops::dilate(mask, LAMA_RING_INNER_RADIUS);
    let r = LAMA_RING_FLAT_WINDOW / 2;
    let raw = img.as_raw();
    let mut flat = vec![0f32; n];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let i = (y as usize) * w + x as usize;
            if near.as_raw()[i] >= 128 {
                continue;
            }
            let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
            for yy in (y - r).max(0)..=(y + r).min(h as i32 - 1) {
                for xx in (x - r).max(0)..=(x + r).min(w as i32 - 1) {
                    let j = (yy as usize * w + xx as usize) * 3;
                    for c in 0..3 {
                        lo[c] = lo[c].min(raw[j + c]);
                        hi[c] = hi[c].max(raw[j + c]);
                    }
                }
            }
            if (0..3).all(|c| hi[c] - lo[c] <= LAMA_RING_FLAT_SPREAD) {
                flat[i] = 1.0;
            }
        }
    }
    if flat.iter().sum::<f32>() < LAMA_RING_MIN_SAMPLES {
        return img.clone();
    }
    let density = gauss(&flat, w, h, LAMA_RING_SIGMA);
    let refc: Vec<Vec<f32>> = (0..3).map(|c| gauss(&(0..n).map(|i| raw[i * 3 + c] as f32 * flat[i]).collect::<Vec<_>>(), w, h, LAMA_RING_SIGMA)).collect();
    let mut out = img.clone();
    let o = out.as_mut();
    for i in 0..n {
        if !band[i] || density[i] < LAMA_RING_MIN_DENSITY {
            continue;
        }
        let d = density[i].max(1e-6);
        let rc = [refc[0][i] / d, refc[1][i] / d, refc[2][i] / d];
        if (0..3).all(|c| (raw[i * 3 + c] as f32 - rc[c]).abs() <= LAMA_RING_TOLERANCE) {
            for c in 0..3 {
                o[i * 3 + c] = rc[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

// ---------------- kalın beyaz kontur yutma (MT c733665 `expand_mask_through_white_halo`) ----------------

const HALO_INNER_WHITE_MIN: f32 = 0.70;
const HALO_OUTER_WHITE_MAX: f32 = 0.60;
const HALO_MIN_LUM_DROP: f32 = 25.0;
const HALO_PURE_LUM: f32 = 232.0;
const HALO_PURE_CHROMA: i32 = 22;
const HALO_NEAR_LUM: f32 = 218.0;
const HALO_NEAR_CHROMA: i32 = 28;

/// Maskenin her bileşenini, maskelenmemiş kalın beyaz yazı konturunun içinden genişletir. Maske yalnız renkli harf çekirdeğini
/// alıp daha geniş beyaz konturun içinde durursa LaMa deliğin çevresinde saf beyaz görür ve onu düz beyazla doldurur.
/// Yalnız çevrenin hemen dışı çoğunlukla nötr beyazken daha geniş bağlam beyaz olmayan çizimse tetiklenir (düz beyaz kâğıtta asla):
/// iç halka (7x7) ≥ %70 saf beyaz, dış bant ≤ %60 beyaz, medyan ışıklılık farkı ≥ 25. Bileşenler ayrı ayrı denetlenir.
/// `radius`: MT'deki glif genişletme yarıçapı (`glyph_radius`).
pub fn expand_white_halo(img: &RgbImage, mask: &GrayImage, radius: i32) -> GrayImage {
    use crate::maskops::dilate;
    let (w, h) = (img.width() as i32, img.height() as i32);
    let m: Vec<bool> = mask.as_raw().iter().map(|&v| v >= 128).collect();
    if !m.iter().any(|&b| b) {
        return mask.clone();
    }
    let radius = radius.max(1);
    let max_extra = radius.max(6);
    let aa_r = (radius / 5).clamp(2, 4);
    let pad = max_extra + radius + aa_r + 2;
    // 8-bağlantılı bileşenler
    let mut lab = vec![0u32; m.len()];
    let mut comps: Vec<(i32, i32, i32, i32, usize)> = vec![(0, 0, 0, 0, 0)];
    let mut stack = Vec::new();
    for s in 0..m.len() {
        if !m[s] || lab[s] != 0 {
            continue;
        }
        let id = comps.len() as u32;
        let mut b = (i32::MAX, i32::MAX, -1, -1, 0usize);
        lab[s] = id;
        stack.push(s);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i as i32) % w, (i as i32) / w);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y), b.4 + 1);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < w && ny < h {
                        let j = (ny * w + nx) as usize;
                        if m[j] && lab[j] == 0 {
                            lab[j] = id;
                            stack.push(j);
                        }
                    }
                }
            }
        }
        comps.push(b);
    }
    let lum_at = |p: &image::Rgb<u8>| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
    let chroma_at = |p: &image::Rgb<u8>| {
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        r.max(g).max(b) - r.min(g).min(b)
    };
    let mut out = mask.clone();
    for (id, &(bx0, by0, bx1, by1, size)) in comps.iter().enumerate().skip(1) {
        if size < 40 {
            continue;
        }
        let (x0, y0) = ((bx0 - pad).max(0), (by0 - pad).max(0));
        let (x1, y1) = ((bx1 + pad + 1).min(w), (by1 + pad + 1).min(h));
        let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let gi = |x: u32, y: u32| ((y as i32 + y0) * w + x as i32 + x0) as usize;
        let mut comp = GrayImage::new(cw, ch);
        for y in 0..ch {
            for x in 0..cw {
                if lab[gi(x, y)] == id as u32 {
                    comp.put_pixel(x, y, image::Luma([255]));
                }
            }
        }
        let k3 = dilate(&comp, 3);
        let oin = dilate(&comp, max_extra as u32);
        let oout = dilate(&comp, (max_extra + radius) as u32);
        let (mut inner_n, mut inner_w, mut outer_n, mut outer_w) = (0usize, 0usize, 0usize, 0usize);
        let (mut inner_l, mut outer_l) = (Vec::new(), Vec::new());
        for y in 0..ch {
            for x in 0..cw {
                let g = gi(x, y);
                if m[g] {
                    continue;
                }
                let p = img.get_pixel(x + x0 as u32, y + y0 as u32);
                let (l, white) = (lum_at(p), lum_at(p) >= HALO_PURE_LUM && chroma_at(p) <= HALO_PURE_CHROMA);
                if k3.get_pixel(x, y)[0] >= 128 {
                    inner_n += 1;
                    inner_w += white as usize;
                    inner_l.push(l);
                }
                if oout.get_pixel(x, y)[0] >= 128 && oin.get_pixel(x, y)[0] < 128 {
                    outer_n += 1;
                    outer_w += white as usize;
                    outer_l.push(l);
                }
            }
        }
        if inner_n < 20 || outer_n < 30 {
            continue;
        }
        let median = |v: &mut Vec<f32>| {
            v.sort_by(|a, b| a.total_cmp(b));
            let k = v.len();
            if k % 2 == 0 { (v[k / 2 - 1] + v[k / 2]) / 2.0 } else { v[k / 2] }
        };
        if (inner_w as f32 / inner_n as f32) < HALO_INNER_WHITE_MIN
            || (outer_w as f32 / outer_n as f32) > HALO_OUTER_WHITE_MAX
            || median(&mut inner_l) - median(&mut outer_l) < HALO_MIN_LUM_DROP
        {
            continue;
        }
        // bileşenden başlayarak, erişim alanı içindeki beyaza yakın piksellerden geçen taşkın
        let idx = |x: u32, y: u32| (y * cw + x) as usize;
        let mut cand = vec![false; (cw * ch) as usize];
        let mut seen = vec![false; (cw * ch) as usize];
        let mut st: Vec<(u32, u32)> = Vec::new();
        for y in 0..ch {
            for x in 0..cw {
                if comp.get_pixel(x, y)[0] >= 128 {
                    seen[idx(x, y)] = true;
                    st.push((x, y));
                } else if oin.get_pixel(x, y)[0] >= 128 {
                    let p = img.get_pixel(x + x0 as u32, y + y0 as u32);
                    cand[idx(x, y)] = lum_at(p) >= HALO_NEAR_LUM && chroma_at(p) <= HALO_NEAR_CHROMA;
                }
            }
        }
        if !cand.iter().any(|&c| c) {
            continue;
        }
        let mut absorbed = GrayImage::new(cw, ch);
        while let Some((x, y)) = st.pop() {
            absorbed.put_pixel(x, y, image::Luma([255]));
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as u32) < cw && (ny as u32) < ch {
                        let j = idx(nx as u32, ny as u32);
                        if !seen[j] && cand[j] {
                            seen[j] = true;
                            st.push((nx as u32, ny as u32));
                        }
                    }
                }
            }
        }
        let grown = dilate(&absorbed, aa_r as u32);
        for y in 0..ch {
            for x in 0..cw {
                if grown.get_pixel(x, y)[0] >= 128 {
                    out.put_pixel(x + x0 as u32, y + y0 as u32, image::Luma([255]));
                }
            }
        }
    }
    out
}

/// Tam öklid uzaklık dönüşümü (Felzenszwalb): her pikselin en yakın `zero` (true) pikseline uzaklığı. Hiç sıfır yoksa büyük değer.
fn edt(zero: &[bool], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e12;
    let mut d: Vec<f32> = zero.iter().map(|&z| if z { 0.0 } else { INF }).collect();
    let pass = |f: &[f32], n: usize| -> Vec<f32> {
        let mut out = vec![0f32; n];
        let mut v = vec![0usize; n];
        let mut z = vec![0f32; n + 1];
        let mut k = 0usize;
        z[0] = -INF;
        z[1] = INF;
        for q in 1..n {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
                if s <= z[k] {
                    if k == 0 {
                        v[0] = q;
                        z[0] = -INF;
                        z[1] = INF;
                        break;
                    }
                    k -= 1;
                } else {
                    k += 1;
                    v[k] = q;
                    z[k] = s;
                    z[k + 1] = INF;
                    break;
                }
            }
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let p = v[k];
            out[q] = (q as f32 - p as f32).powi(2) + f[p];
        }
        out
    };
    for x in 0..w {
        let col: Vec<f32> = (0..h).map(|y| d[y * w + x]).collect();
        let r = pass(&col, h);
        for y in 0..h {
            d[y * w + x] = r[y];
        }
    }
    for y in 0..h {
        let r = pass(&d[y * w..(y + 1) * w].to_vec(), w);
        d[y * w..(y + 1) * w].copy_from_slice(&r);
    }
    d.iter().map(|v| v.sqrt()).collect()
}

/// Ayrık gauss (cv2.GaussianBlur(sigma), kenar: yansıma-101), tek kanal.
fn gauss(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil().max(1.0) as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    let refl = |i: i32, n: i32| -> usize {
        if n == 1 {
            return 0;
        }
        let mut i = i;
        loop {
            if i < 0 {
                i = -i;
            } else if i >= n {
                i = 2 * (n - 1) - i;
            } else {
                return i as usize;
            }
        }
    };
    let mut tmp = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut a = 0f32;
            for (j, kv) in k.iter().enumerate() {
                a += kv * src[y * w + refl(x as i32 + j as i32 - r, w as i32)];
            }
            tmp[y * w + x] = a / sum;
        }
    }
    let mut out = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut a = 0f32;
            for (j, kv) in k.iter().enumerate() {
                a += kv * tmp[refl(y as i32 + j as i32 - r, h as i32) * w + x];
            }
            out[y * w + x] = a / sum;
        }
    }
    out
}

/// glyph_mask.py L277-L289 `_is_flat`: 7x7 pencerede (max-min), kanallar üzerinde en büyük < 12.
fn is_flat(img: &[[u8; 3]], w: usize, h: usize) -> Vec<bool> {
    let r = TONE_FLAT_WINDOW / 2;
    let mut out = vec![true; w * h];
    for c in 0..3 {
        let mut mn = vec![255u8; w * h];
        let mut mx = vec![0u8; w * h];
        let mut tmn = vec![255u8; w * h];
        let mut tmx = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let (mut a, mut b) = (255u8, 0u8);
                for dx in -r..=r {
                    let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let v = img[y * w + xx][c];
                    a = a.min(v);
                    b = b.max(v);
                }
                tmn[y * w + x] = a;
                tmx[y * w + x] = b;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let (mut a, mut b) = (255u8, 0u8);
                for dy in -r..=r {
                    let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    a = a.min(tmn[yy * w + x]);
                    b = b.max(tmx[yy * w + x]);
                }
                mn[y * w + x] = a;
                mx[y * w + x] = b;
            }
        }
        for i in 0..w * h {
            if mx[i] - mn[i] >= TONE_FLAT_RANGE {
                out[i] = false;
            }
        }
    }
    out
}

/// glyph_mask.py L292-L313 `_match_tone`: `after`, `samples` üzerinde ölçülen yumuşatılmış before-after farkıyla kaydırılır.
fn match_tone(before: &[[u8; 3]], after: &[[u8; 3]], samples: &[bool], w: usize, h: usize, sigma: f32) -> Vec<[f32; 3]> {
    let (fb, fa) = (is_flat(before, w, h), is_flat(after, w, h));
    let n = w * h;
    let diff: Vec<[f32; 3]> = (0..n).map(|i| [0, 1, 2].map(|c| before[i][c] as f32 - after[i][c] as f32)).collect();
    let weight: Vec<f32> = (0..n)
        .map(|i| if samples[i] && fb[i] && fa[i] && diff[i].iter().map(|v| v.abs()).fold(0.0, f32::max) < TONE_MATCH_TOLERANCE { 1.0 } else { 0.0 })
        .collect();
    let wsum: f32 = weight.iter().sum();
    let after_f: Vec<[f32; 3]> = after.iter().map(|p| p.map(|v| v as f32)).collect();
    if wsum < TONE_MATCH_MIN_SAMPLES {
        return after_f;
    }
    // MT burada örneklerden uzakta genel ofsete (ortalama) yumuşar. MT'nin bölgesi kutu boyutlu ve sanat doludur; buradaki sıkı maskede örnekler
    // yalnızca 12 px şeritten gelir ve uzak/başka zeminden (ör. beyaz kağıt) ölçülen ofset koyu/dokulu bölgeye taşınıp hayalet yaratır. Bu yüzden
    // örnek yoğunluğu düştükçe ofset sıfıra iner (ışıklılık kayması zaten `match_luminance` ile yerel eşlendi).
    let density = gauss(&weight, w, h, sigma);
    let mut local: Vec<Vec<f32>> = Vec::new();
    for c in 0..3 {
        let ch: Vec<f32> = (0..n).map(|i| diff[i][c] * weight[i]).collect();
        local.push(gauss(&ch, w, h, sigma));
    }
    (0..n)
        .map(|i| {
            let trust = (density[i] / 0.05).clamp(0.0, 1.0);
            let dn = density[i].max(1e-6);
            [0, 1, 2].map(|c| after_f[i][c] + trust * (local[c][i] / dn))
        })
        .collect()
}

/// MT glyph_mask.py L316-L390 `composite_glyphs`, bileşen başına: `own` bu kutucuğun sahip olduğu bileşen pikselleri (etiket `labels`),
/// `before` kırpıntının mevcut hali, `after` ışıklılığı eşlenmiş model çıktısı, `crop_mask` kırpıntıdaki tüm bekleyen maske.
/// Dönen görüntüde yalnızca `own` pikselleri anlamlıdır. Bileşen dışı her şey özgün kalır.
pub fn composite_glyphs(before: &RgbImage, after: &RgbImage, crop_mask: &GrayImage, own: &[bool], labels: &[u32], radius: i32) -> RgbImage {
    let (w, h) = (before.width() as usize, before.height() as usize);
    let mut out = before.clone();
    let feather = ((radius / 2).max(1)) as f32;
    let mut ids: Vec<u32> = (0..w * h).filter(|&i| own[i]).map(|i| labels[i]).collect();
    ids.sort_unstable();
    ids.dedup();
    let cm: Vec<bool> = crop_mask.as_raw().iter().map(|&v| v >= 128).collect();
    for id in ids {
        // bileşenin sınır kutusu
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if own[y * w + x] && labels[y * w + x] == id {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 {
            continue;
        }
        // referans zemin: bileşenin 12 px dışındaki, hiçbir maskeye ait olmayan şerit (yoksa tüm maske dışı) -> kanal ortancası
        let region_full: Vec<bool> = (0..w * h).map(|i| own[i] && labels[i] == id).collect();
        let dil = dilate_rect(&region_full, w, h, BOUNDARY_WIDTH);
        let mut band: Vec<usize> = (0..w * h).filter(|&i| dil[i] && !cm[i]).collect();
        if band.len() < 32 {
            band = (0..w * h).filter(|&i| !cm[i]).collect();
        }
        let med: Option<[i32; 3]> = if band.is_empty() {
            None
        } else {
            let mut m = [0i32; 3];
            for c in 0..3 {
                let mut v: Vec<u8> = band.iter().map(|&i| before.as_raw()[i * 3 + c]).collect();
                v.sort_unstable();
                m[c] = v[v.len() / 2] as i32;
            }
            Some(m)
        };
        let (bw, bh) = (x1 - x0, y1 - y0);
        let at = |x: usize, y: usize| (y0 + y) * w + x0 + x;
        let region: Vec<bool> = (0..bw * bh).map(|k| region_full[at(k % bw, k / bw)]).collect();
        // glifler: zeminden ayrılan mürekkep, bileşen içinde (+ yarıçap kadar genişletilmiş); yoksa tüm bileşen
        let ink: Vec<bool> = (0..bw * bh)
            .map(|k| {
                let i = at(k % bw, k / bw);
                region[k] && med.map(|m| (0..3).any(|c| (before.as_raw()[i * 3 + c] as i32 - m[c]).abs() > INK_DEVIATION)).unwrap_or(false)
            })
            .collect();
        let ink_img = GrayImage::from_fn(bw as u32, bh as u32, |x, y| image::Luma([if ink[y as usize * bw + x as usize] { 255 } else { 0 }]));
        let gd = crate::maskops::dilate(&ink_img, radius as u32);
        let mut glyphs: Vec<bool> = (0..bw * bh).map(|k| gd.as_raw()[k] >= 128 && region[k]).collect();
        if !glyphs.iter().any(|&v| v) {
            glyphs = region.clone();
        }
        let b_crop: Vec<[u8; 3]> = (0..bw * bh).map(|k| {
            let i = at(k % bw, k / bw);
            [before.as_raw()[i * 3], before.as_raw()[i * 3 + 1], before.as_raw()[i * 3 + 2]]
        }).collect();
        let all_glyph = (0..bw * bh).all(|k| glyphs[k] == region[k]);
        // Ton eşleme örnekleri (MT `composite_glyphs`: `region & ~glyphs`, yani kutunun korunan sanatı). MT'nin bölgesi metinden büyük
        // bir kutudur; buradaki bölge sıkı bir metin maskesi olduğundan çoğu piksel glif sayılır ve örnek kalmaz: ışıklılık kayması
        // (bkz. `match_luminance`) düzeltilmeden sayfaya geçer ve balondaki / rozetteki "hayalet" olur. Bu yüzden maskenin hemen
        // dışındaki `BOUNDARY_WIDTH` şeridi (yazı dışı, bekleyen maske dışı, aynı düz-ve-uyumlu süzgeçten geçen pikseller) de örnektir.
        let mut samples = vec![false; w * h];
        for i in 0..w * h {
            samples[i] = dil[i] && !cm[i];
        }
        for k in 0..bw * bh {
            if region[k] && !glyphs[k] {
                samples[at(k % bw, k / bw)] = true;
            }
        }
        let b_full: Vec<[u8; 3]> = before.as_raw().chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let a_full: Vec<[u8; 3]> = after.as_raw().chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let tone = match_tone(&b_full, &a_full, &samples, w, h, TONE_SIGMA_RADII * radius as f32);
        let mut redraw: Vec<[f32; 3]> = (0..bw * bh).map(|k| tone[at(k % bw, k / bw)]).collect();
        {
            // Model yalnızca yazıyı silmedi, sanatı da değiştirdiyse (ör. koyu rozet açık disk oldu): sayfada korunan özgün pikseller
            // (`samples`: maskenin 12 px şeridi + glif dışı bölge) ile üretim yumuşatılmış ölçekte çok ayrışır. Orada glif pikselleri
            // üretimle değil, çevredeki korunan özgün zeminden doldurulur; aksi halde koyu zeminde açık, yazı biçimli delik kalır.
            // (MT'nin kutusu daha geniş olduğundan bu durum orada bu kadar belirgin değil.)
            let lumf = |v: &[[u8; 3]]| -> Vec<f32> { v.iter().map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0).collect() };
            let (sb, sa) = (gauss(&lumf(&b_full), w, h, 4.0), gauss(&lumf(&a_full), w, h, 4.0));
            let keepf: Vec<f32> = samples.iter().map(|&v| if v { 1.0 } else { 0.0 }).collect();
            let badf: Vec<f32> = (0..w * h).map(|i| if samples[i] && (sa[i] - sb[i]).abs() > INK_DEVIATION as f32 { 1.0 } else { 0.0 }).collect();
            let fsig = 2.0 * radius as f32;
            let dens = gauss(&keepf, w, h, fsig);
            let badd = gauss(&badf, w, h, fsig);
            let fill: Vec<Vec<f32>> = (0..3)
                .map(|c| {
                    let ch: Vec<f32> = (0..w * h).map(|i| b_full[i][c] as f32 * keepf[i]).collect();
                    gauss(&ch, w, h, fsig)
                })
                .collect();
            for k in 0..bw * bh {
                if !glyphs[k] {
                    continue;
                }
                let i = at(k % bw, k / bw);
                if dens[i] < 0.02 {
                    continue;
                }
                let t = ((badd[i] / dens[i] - 0.25) / 0.5).clamp(0.0, 1.0);
                if t > 0.0 {
                    for c in 0..3 {
                        redraw[k][c] = redraw[k][c] * (1.0 - t) + (fill[c][i] / dens[i]) * t;
                    }
                }
            }
        }
        let alpha: Vec<f32> = if all_glyph {
            region.iter().map(|&r| if r { 1.0 } else { 0.0 }).collect()
        } else {
            // korunan sanata uzaklık (kutu kenarında kesilen glifler tam çizilmiş kalır): sıfırlar = bölge & !glif
            let zeros: Vec<bool> = (0..bw * bh).map(|k| region[k] && !glyphs[k]).collect();
            let inside = edt(&zeros, bw, bh);
            (0..bw * bh).map(|k| if glyphs[k] { (inside[k] / feather).clamp(0.0, 1.0) } else { 0.0 }).collect()
        };
        for k in 0..bw * bh {
            if !region[k] {
                continue;
            }
            let i = at(k % bw, k / bw);
            let p = out.get_pixel_mut((i % w) as u32, (i / w) as u32);
            for c in 0..3 {
                let v = redraw[k][c] * alpha[k] + b_crop[k][c] as f32 * (1.0 - alpha[k]);
                p[c] = v.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn lab_roundtrip_is_close() {
        for p in [[0u8, 0, 0], [255, 255, 255], [200, 30, 90], [128, 128, 128], [10, 200, 250]] {
            let l = rgb_to_lab8(p);
            let r = lab8_to_rgb([l[0] as u8, l[1] as u8, l[2] as u8]);
            for c in 0..3 {
                assert!((r[c] as i32 - p[c] as i32).abs() <= 10, "{p:?} -> {l:?} -> {r:?}");
            }
        }
        // OpenCV: beyaz L=255, nötr a=b=128
        let w = rgb_to_lab8([255, 255, 255]);
        assert_eq!((w[0], w[1], w[2]), (255.0, 128.0, 128.0));
    }

    #[test]
    fn luminance_shift_is_local_light_halftone_not_darkened_by_dark_leg() {
        // sol yarı açık ekran tonu (230), sağ şerit koyu bacak (40); model çıktısı açık kısmı doğru (230) üretiyor, bacağı bozuk (120).
        let (w, h) = (200u32, 100u32);
        let orig = RgbImage::from_fn(w, h, |x, _| if x >= 150 { Rgb([40, 40, 40]) } else { Rgb([230, 230, 230]) });
        let gen = RgbImage::from_fn(w, h, |x, _| if x >= 150 { Rgb([120, 120, 120]) } else { Rgb([230, 230, 230]) });
        let mut mask = GrayImage::new(w, h);
        for y in 30..70 {
            for x in 60..140 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let out = match_luminance(&orig, &gen, &mask);
        let p = out.get_pixel(100, 50);
        assert!((p[0] as i32 - 230).abs() <= 3, "açık yama koyulaştı: {p:?}");
    }

    #[test]
    fn luminance_match_shifts_masked_pixels_and_neutralises_gray() {
        let orig = RgbImage::from_pixel(60, 60, Rgb([200, 200, 200]));
        let mut gen = RgbImage::from_pixel(60, 60, Rgb([170, 180, 170])); // koyu + yeşilimsi
        let mut mask = GrayImage::new(60, 60);
        for y in 20..40 {
            for x in 20..40 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let out = match_luminance(&orig, &gen, &mask);
        let p = out.get_pixel(30, 30);
        assert!((p[0] as i32 - 200).abs() <= 4 && p[0].abs_diff(p[1]) <= 2 && p[1].abs_diff(p[2]) <= 2, "{p:?}");
        assert_eq!(out.get_pixel(1, 1), gen.get_pixel(1, 1), "maske + 16 px şerit dışı değişmemeli");
        gen.put_pixel(0, 0, Rgb([0, 0, 0]));
    }

    #[test]
    fn edt_matches_brute_force() {
        let (w, h) = (23usize, 17usize);
        let zero: Vec<bool> = (0..w * h).map(|i| (i * 7919) % 31 == 0).collect();
        let d = edt(&zero, w, h);
        for y in 0..h {
            for x in 0..w {
                let mut best = f32::MAX;
                for yy in 0..h {
                    for xx in 0..w {
                        if zero[yy * w + xx] {
                            best = best.min((((x as i32 - xx as i32).pow(2) + (y as i32 - yy as i32).pow(2)) as f32).sqrt());
                        }
                    }
                }
                assert!((d[y * w + x] - best).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn composite_keeps_art_away_from_glyphs() {
        // gri zemin, bileşende ince yazı (koyu) + yazıdan uzak bir sanat çizgisi; model her şeyi (çizgi dahil) siler
        let mut before = RgbImage::from_pixel(200, 120, Rgb([220, 220, 220]));
        for x in 20..60 {
            for y in 20..26 {
                before.put_pixel(x, y, Rgb([10, 10, 10]));
            }
        }
        for y in 20..100 {
            before.put_pixel(150, y, Rgb([185, 185, 185]));
        } // uzak soluk sanat çizgisi (zeminden < 40 fark: mürekkep sayılmaz)
        let after = RgbImage::from_pixel(200, 120, Rgb([221, 221, 221]));
        let mut mask = GrayImage::new(200, 120);
        let mut own = vec![false; 200 * 120];
        let mut labels = vec![0u32; 200 * 120];
        for y in 15usize..105 {
            for x in 15usize..160 {
                mask.put_pixel(x as u32, y as u32, image::Luma([255]));
                own[y * 200 + x] = true;
                labels[y * 200 + x] = 1;
            }
        }
        let out = composite_glyphs(&before, &after, &mask, &own, &labels, 3);
        assert!(out.get_pixel(30, 22)[0] >= 215, "yazı silinmeli");
        assert_eq!(*out.get_pixel(150, 90), Rgb([185, 185, 185]), "uzak sanat korunmalı");
        assert_eq!(out.get_pixel(5, 5), before.get_pixel(5, 5));
    }

    #[test]
    fn model_repainted_dark_badge_light_leaves_no_light_text_hole() {
        // koyu rozet (60) üzerinde beyaz yazı; mask yazı biçimli. Model rozeti de açık (230) çizmiş. Sonuç koyu kalmalı.
        let (w, h) = (160usize, 160usize);
        let mut before = RgbImage::from_pixel(w as u32, h as u32, Rgb([225, 225, 225]));
        for y in 0..h {
            for x in 0..w {
                if (x as i32 - 80).pow(2) + (y as i32 - 80).pow(2) < 60 * 60 {
                    before.put_pixel(x as u32, y as u32, Rgb([60, 60, 60]));
                }
            }
        }
        let mut mask = GrayImage::new(w as u32, h as u32);
        let mut own = vec![false; w * h];
        let mut labels = vec![0u32; w * h];
        for y in 65..95usize {
            for x in 55..105usize {
                before.put_pixel(x as u32, y as u32, Rgb([255, 255, 255]));
                mask.put_pixel(x as u32, y as u32, image::Luma([255]));
                own[y * w + x] = true;
                labels[y * w + x] = 1;
            }
        }
        let after = RgbImage::from_pixel(w as u32, h as u32, Rgb([230, 230, 230]));
        let out = composite_glyphs(&before, &after, &mask, &own, &labels, 4);
        let p = out.get_pixel(80, 80);
        assert!(p[0] <= 100, "rozette açık delik kaldı: {p:?}");
    }

    #[test]
    fn tone_offset_is_not_extrapolated_from_distant_flat_samples() {
        // Geniş maske; şerit dokulu (düz değil) ve yalnızca maske kenarında küçük düz bir yama var (before 255, after 247).
        // Maske ortasında örnek yoğunluğu ~0: genel ofset (+8) taşınıp orta tonlu zemin (after doğru, 200) açılmamalı.
        let (w, h) = (300usize, 160usize);
        let tex = |x: usize, y: usize| if (x / 2 + y / 2) % 2 == 0 { 190u8 } else { 210u8 };
        let mut before = RgbImage::from_fn(w as u32, h as u32, |x, y| Rgb([tex(x as usize, y as usize); 3]));
        let mut after = before.clone();
        for y in 18..39usize {
            for x in 4..34usize {
                before.put_pixel(x as u32, y as u32, Rgb([255, 255, 255]));
                after.put_pixel(x as u32, y as u32, Rgb([247, 247, 247]));
            }
        }
        let mut mask = GrayImage::new(w as u32, h as u32);
        let mut own = vec![false; w * h];
        let mut labels = vec![0u32; w * h];
        for y in 40..120usize {
            for x in 20..260usize {
                before.put_pixel(x as u32, y as u32, Rgb([0, 0, 0]));
                after.put_pixel(x as u32, y as u32, Rgb([200, 200, 200]));
                mask.put_pixel(x as u32, y as u32, image::Luma([255]));
                own[y * w + x] = true;
                labels[y * w + x] = 1;
            }
        }
        let out = composite_glyphs(&before, &after, &mask, &own, &labels, 4);
        let p = out.get_pixel(140, 80);
        assert!((p[0] as i32 - 200).abs() <= 2, "uzak örnek ofseti taşındı: {p:?}");
    }

    #[test]
    fn tight_text_mask_in_white_balloon_leaves_no_grey_ghost() {
        // beyaz balon + yazı; maskenin 12 px şeridinde balon çizgisi var (ışıklılık kaymasını eksiye çeker); model tertemiz beyaz çizer
        let mut before = RgbImage::from_pixel(120, 80, Rgb([255, 255, 255]));
        for y in 0..80 {
            for x in 0..6 {
                before.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        let mut mask = GrayImage::new(120, 80);
        let mut own = vec![false; 120 * 80];
        let mut labels = vec![0u32; 120 * 80];
        for y in 30usize..50 {
            for x in 14usize..100 {
                before.put_pixel(x as u32, y as u32, Rgb([0, 0, 0]));
                mask.put_pixel(x as u32, y as u32, image::Luma([255]));
                own[y * 120 + x] = true;
                labels[y * 120 + x] = 1;
            }
        }
        let gen = RgbImage::from_pixel(120, 80, Rgb([255, 255, 255]));
        let lum = match_luminance(&before, &gen, &mask);
        // yerel kayma (ortanca, aykırılar atılır) şeritteki balon çizgisinden etkilenmez; eski sabit ortalama kayma balonu grileştirirdi
        let out = composite_glyphs(&before, &lum, &mask, &own, &labels, 9);
        let p = out.get_pixel(50, 40);
        assert!(p[0] >= 253, "hayalet kalmamalı: {p:?}");
    }
}
