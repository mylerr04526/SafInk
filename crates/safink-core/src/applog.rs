//! Kullanıcıdan hata almak için düz metin günlük: `<veri>/logs/setup.log` (model ve çalışma ortamı kurulumu).
//! Her kurulum bir başlık satırıyla (saat, sürüm, işletim sistemi, ekran kartı) başlar; komutların bütün çıktısı satır satır yazılır.
//! 2 MB'ı geçince `setup.old.log` olarak döndürülür. Arayüz "Günlüğü aç" ile dosyayı gösterir, kullanıcı gönderir.
use crate::paths::AppPaths;
use std::io::Write;

fn stamp() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // UTC takvim tarihi (Howard Hinnant, days_from_civil tersi)
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn setup_log(paths: &AppPaths) -> std::path::PathBuf { paths.logs().join("setup.log") }

fn write(paths: &AppPaths, text: &str) {
    let p = setup_log(paths);
    let _ = std::fs::create_dir_all(paths.logs());
    if std::fs::metadata(&p).map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&p, paths.logs().join("setup.old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Yeni bir kurulumun başlığı: saat, sürüm, sistem ve donanım.
pub fn header(paths: &AppPaths, title: &str) {
    let hw = crate::catalog::hardware();
    write(
        paths,
        &format!(
            "\n===== {} · {title} · SafInk {} · {} {} · GPU: {} ({}, {:.1} GB VRAM) · RAM {:.0} GB\n",
            stamp(),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            if hw.gpu_name.is_empty() { "yok" } else { &hw.gpu_name },
            hw.gpu_kind,
            hw.vram_gb,
            hw.ram_gb
        ),
    );
}

pub fn line(paths: &AppPaths, l: &str) { write(paths, &format!("{} {l}\n", &stamp()[11..19])); }
