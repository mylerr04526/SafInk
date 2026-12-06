//! Konuşma balonu maskesi: Koharu'nun sayfa düzeni modeli (RF-DETR Seg 2XL, Apache-2.0), yönetilen Python ortamında kalıcı
//! worker. Düz doldurma kararında kullanılır (bkz. `pipeline::flat_pass_bubbles`).
use super::pyworker::PyWorker;
use crate::catalog::ModelSpec;
use crate::paths::AppPaths;
use anyhow::{anyhow, bail, Result};
use image::{ImageBuffer, Luma};
use std::path::Path;

const WORKER_PY: &str = include_str!("bubble_worker.py");
pub const MODEL_ID: &str = "tool-bubble-koharu";

/// Balon etiketleri: her balon ayrı sayı (1..), 0 = balon yok.
pub type Bubbles = ImageBuffer<Luma<u16>, Vec<u16>>;

pub struct BubbleModel {
    w: PyWorker,
}

impl BubbleModel {
    pub fn new(paths: &AppPaths, spec: &ModelSpec) -> Result<Self> {
        let weights = spec.file_path(paths, "weights").ok_or_else(|| anyhow!("balon modeli ağırlığı tanımsız"))?;
        // eski (v2/v3) ortama rfdetr eklenir; zaten varsa hızlıca geçer
        crate::inpaint::pyworker::upgrade_env(paths, &|l| eprintln!("[python env] {l}"), &std::sync::atomic::AtomicBool::new(false));
        let mut w = PyWorker::spawn(paths, "bubble", "bubble_worker.py", WORKER_PY)?;
        let r = w.call(&serde_json::json!({"cmd": "load", "weights": weights.to_string_lossy()}))?;
        if r["ok"] != true {
            bail!(crate::t!("balon modeli yüklenemedi: {}", "could not load the bubble model: {}", r["error"]));
        }
        Ok(Self { w })
    }

    /// `image` sayfasının balon etiketlerini `out` (16 bit PNG) dosyasına yazar ve okur.
    pub fn detect(&mut self, image: &Path, out: &Path) -> Result<Bubbles> {
        let r = self.w.call(&serde_json::json!({"cmd": "run", "image": image.to_string_lossy(), "out": out.to_string_lossy()}))?;
        if r["ok"] != true {
            bail!(crate::t!("balon modeli hatası: {}", "bubble model error: {}", r["error"]));
        }
        load(out)
    }
}

pub fn load(p: &Path) -> Result<Bubbles> { Ok(image::open(p)?.to_luma16()) }
