//! Tanı: düz doldurma kararını sayfa sayfa ve bileşen bileşen gösterir (model çağrılmaz).
//! cargo run --release -p safink-core --example flatwhy -- <out dir> <genişletme px> < liste.txt
//! liste.txt satırı: `<sayfa görüntüsü>|<maske png>|<flat.json>`
//! Çıktı: `<ad>_why.png` (bileşenler renkli: yeşil = beyaz dolgu, mavi = siyah dolgu, kırmızı = sunucu olasılığı düşük,
//! turuncu = zemin saf beyaz/siyah değil, mor = zemin karışık (çizgi/tram/kenar), sarı = sunucu parçası yok, gri = az piksel;
//! ince çerçeveler sunucu parçaları: camgöbeği p ≥ 0.80, kırmızı p < 0.80) ve `<ad>_why.txt`.
use std::io::BufRead;
use std::path::PathBuf;

use image::{GrayImage, Rgb, RgbImage};
use safink_core::{api, maskops, pipeline};

fn components(m: &GrayImage) -> Vec<(Vec<(u32, u32)>, [u32; 4])> {
    let (w, h) = m.dimensions();
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for s in 0..w * h {
        if seen[s as usize] || m.as_raw()[s as usize] < 128 {
            continue;
        }
        let (mut px, mut st) = (Vec::new(), vec![s]);
        seen[s as usize] = true;
        let mut b = [u32::MAX, u32::MAX, 0, 0];
        while let Some(i) = st.pop() {
            let (x, y) = (i % w, i / w);
            px.push((x, y));
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ny * w + nx;
                    if !seen[j as usize] && m.as_raw()[j as usize] >= 128 {
                        seen[j as usize] = true;
                        st.push(j);
                    }
                }
            }
        }
        out.push((px, b));
    }
    out
}

fn rect(img: &mut RgbImage, b: [u32; 4], c: Rgb<u8>, t: u32) {
    let (w, h) = img.dimensions();
    for k in 0..t {
        for x in b[0]..b[2].min(w) {
            for y in [b[1] + k, b[3].saturating_sub(1 + k)] {
                if y < h { img.put_pixel(x, y, c); }
            }
        }
        for y in b[1]..b[3].min(h) {
            for x in [b[0] + k, b[2].saturating_sub(1 + k)] {
                if x < w { img.put_pixel(x, y, c); }
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(&a[0]);
    let dil: u32 = a[1].parse()?;
    std::fs::create_dir_all(&out)?;
    let mut total = std::collections::BTreeMap::<&str, usize>::new();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let f: Vec<&str> = line.trim().split('|').collect();
        if f.len() < 3 { continue; }
        // uzantı yanıltabilir (".png" adlı webp/jpg): biçim içerikten anlaşılır; okunamayan sayfa atlanır
        let open = |p: &str| image::ImageReader::open(p).and_then(|r| r.with_guessed_format()).map_err(anyhow::Error::from).and_then(|r| r.decode().map_err(anyhow::Error::from));
        let (img, mask) = match (open(f[0]), open(f[1])) {
            (Ok(i), Ok(m)) => (i.to_rgb8(), m.to_luma8()),
            (a, b) => { eprintln!("atlandı {}: {:?} {:?}", f[0], a.err(), b.err()); continue; }
        };
        let mask = if mask.dimensions() != img.dimensions() { image::imageops::resize(&mask, img.width(), img.height(), image::imageops::FilterType::Nearest) } else { mask };
        let parts = std::fs::read(f[2]).ok().and_then(|b| api::parse_flat_json(&b)).unwrap_or_default();
        let m = maskops::dilate(&mask, dil);
        let name = f.get(3).map(|s| s.to_string()).unwrap_or_else(|| PathBuf::from(f[0]).file_stem().unwrap().to_string_lossy().to_string());
        let mut vis = RgbImage::from_fn(img.width(), img.height(), |x, y| { let p = img.get_pixel(x, y); Rgb([p[0] / 2 + 110, p[1] / 2 + 110, p[2] / 2 + 110]) });
        let mut txt = String::new();
        // eski yerel halka kuralı (sunucusuz): bileşen dolduruldu mu?
        let ring = pipeline::flat_pass(&img, &m, 4, if parts.is_empty() { None } else { Some(&parts) }); // uygulamanın gerçek kuralı
        for (k, (px, b)) in components(&m).iter().enumerate() {
            let r = pipeline::server_flat_decide(&img, &m, *b, &parts);
            // uygulamanın gerçek sonucu (grup kararı dahil): bileşen dolduruldu mu
            let filled = !parts.is_empty() && px.iter().all(|&(x, y)| ring.remaining.get_pixel(x, y)[0] < 128);
            let (c, tag) = if filled {
                if ring.work.get_pixel(px[0].0, px[0].1)[0] > 127 { (Rgb([40, 170, 60]), "beyaz") } else { (Rgb([40, 90, 220]), "siyah") }
            } else if r.is_ok() {
                (Rgb([200, 200, 0]), "grup_modele")
            } else { match &r {
                Ok(c) if c[0] == 255 => (Rgb([40, 170, 60]), "beyaz"),
                Ok(_) => (Rgb([40, 90, 220]), "siyah"),
                Err(e @ (pipeline::FlatReject::LowP { .. } | pipeline::FlatReject::NoPart)) => {
                    let min_p = if let pipeline::FlatReject::LowP { min_p, .. } = e { *min_p } else { -1.0 };
                    // olasılık yok sayılsa piksel denetimi: sapma oranı (0 = tertemiz zemin); pembe = RING_FRAC ile geçerdi (tek renk dışı piksel oranı)
                    let frac = match pipeline::server_flat_pixels(&img, &m, *b, 1.01) { Err(pipeline::FlatReject::Busy { frac, .. }) => frac, Ok(_) => -1.0, _ => 9.0 };
                    let frac = if frac < 0.0 { (0..=100).map(|i| i as f64 / 100.0).find(|&t| pipeline::server_flat_pixels(&img, &m, *b, t).is_ok()).unwrap_or(1.0) as f32 } else { frac };
                    txt += &format!("    p={min_p:.3} sapma={frac:.3}\n");
                    let ring_fills = px.iter().all(|&(x, y)| ring.remaining.get_pixel(x, y)[0] < 128);
                    txt += &format!("    halka={}
", if ring_fills { "doldurur" } else { "modele" });
                    if ring_fills { (Rgb([255, 110, 190]), "dusuk_p_halka_doldurur") } else { (Rgb([225, 40, 30]), "dusuk_p_halka_modele") }
                }
                Err(pipeline::FlatReject::NotPure { .. }) => (Rgb([240, 140, 0]), "saf_degil"),
                Err(pipeline::FlatReject::Busy { .. }) => (Rgb([160, 40, 200]), "karisik"),
                Err(pipeline::FlatReject::FewPixels) => (Rgb([120, 120, 120]), "az_piksel"),
            } };
            *total.entry(tag).or_default() += 1;
            for &(x, y) in px { vis.put_pixel(x, y, c); }
            txt += &format!("{k:3} {tag:10} kutu={:?} {:?}\n", b, r);
        }
        for p in &parts {
            rect(&mut vis, [p.x0, p.y0, p.x1.min(img.width()), p.y1.min(img.height())], if p.p_flat >= pipeline::FLAT_P_MIN { Rgb([0, 190, 200]) } else { Rgb([225, 40, 30]) }, 2);
        }
        let sc = 1100.0 / img.width().max(1) as f32;
        let small = image::imageops::resize(&vis, 1100, (img.height() as f32 * sc) as u32, image::imageops::FilterType::Triangle);
        let orig = image::imageops::resize(&img, 1100, (img.height() as f32 * sc) as u32, image::imageops::FilterType::Triangle);
        let mut sbs = RgbImage::from_pixel(2208, small.height(), Rgb([255, 0, 255]));
        image::imageops::replace(&mut sbs, &orig, 0, 0);
        image::imageops::replace(&mut sbs, &small, 1108, 0);
        sbs.save(out.join(format!("{name}_why.png")))?;
        std::fs::write(out.join(format!("{name}_why.txt")), txt)?;
    }
    println!("{total:?}");
    Ok(())
}
