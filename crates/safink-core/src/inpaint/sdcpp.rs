//! stable-diffusion.cpp arka ucu. Varsayılan: model bir kez yüklenen `sd-server` (bkz. `sdserver.rs`);
//! sunucu başlamazsa / kapalıysa her karo için `sd-cli.exe` süreci (eski yol, aynı bayraklar, aynı tohum).
use super::{Ctx, Inpainter, TileSpec};
use crate::catalog::ModelSpec;
use crate::paths::AppPaths;
use crate::settings::Settings;
use anyhow::{anyhow, bail, Context, Result};
use image::{GrayImage, RgbImage};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

pub struct SdCppInpainter {
    exe: PathBuf,
    workdir: PathBuf,
    spec: ModelSpec,
    model_paths: Vec<(String, PathBuf)>,
    counter: u32,
    prompt: String,
    /// sd-server kullanılabilir (kurulu, açık ve başlatma başarısız olmadı).
    use_server: bool,
    low_vram: bool,
}

const SEED: i64 = 1;

/// Tohum; geliştirme için `SAFINK_SEED` ile değiştirilebilir.
fn seed() -> i64 {
    std::env::var("SAFINK_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(SEED)
}

/// sd.cpp komut satırı yürütülebilir adı.
pub const SDCLI: &str = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };

/// Linux: paylaşımlı kütüphaneler (libstable-diffusion.so, libggml*.so) yürütülebilirin yanındadır.
/// Bu sd.cpp ikilisi bayrağı tanıyor mu (`--help` çıktısında geçiyor mu)? İkili başına bir kez sorulur ve hatırlanır.
pub fn supports_flag(exe: &Path, flag: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static HELP: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    let mut g = HELP.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    let help = g.entry(exe.to_path_buf()).or_insert_with(|| {
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("--help").stdin(std::process::Stdio::null());
        if let Some(d) = exe.parent() {
            cmd.current_dir(d);
        }
        lib_path_env(&mut cmd, exe);
        crate::inpaint::pyworker::no_window(&mut cmd)
            .output()
            .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
            .unwrap_or_default()
    });
    help.contains(flag)
}

pub fn lib_path_env(cmd: &mut std::process::Command, exe: &Path) {
    #[cfg(target_os = "linux")]
    if let Some(d) = exe.parent() {
        let mut v = d.as_os_str().to_owned();
        if let Some(old) = std::env::var_os("LD_LIBRARY_PATH").filter(|s| !s.is_empty()) {
            v.push(":");
            v.push(old);
        }
        cmd.env("LD_LIBRARY_PATH", v);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (cmd, exe);
}

/// Donanıma uygun sd.cpp derlemesini bulur (NVIDIA: CUDA 12, diğer GPU: Vulkan, GPU yok: CPU); yoksa kurulu olan ilk derleme.
pub fn find_sdcli(paths: &AppPaths) -> Option<PathBuf> {
    let want = match crate::catalog::hardware().gpu_kind.as_str() {
        "nvidia" if cfg!(windows) => ["cuda12", "vulkan", "cpu"],
        // Linux'ta CUDA derlemesi yok: NVIDIA da Vulkan kullanır
        "nvidia" | "other" => ["vulkan", "cpu", "cuda12"],
        _ => ["cpu", "vulkan", "cuda12"],
    };
    want.into_iter().map(|v| paths.tools().join(v).join(SDCLI)).find(|p| p.exists())
}

impl SdCppInpainter {
    pub fn new(paths: &AppPaths, spec: &ModelSpec, settings: &Settings) -> Result<Self> {
        Self::new_with(paths, spec, settings, &std::sync::atomic::AtomicBool::new(false), &|_| {})
    }

    /// Modeli ilk kullanımdan önce yükler (sunucu yolu); ilerleme iletisi ve iptal desteklenir.
    pub fn new_with(paths: &AppPaths, spec: &ModelSpec, settings: &Settings, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(String)) -> Result<Self> {
        let exe = find_sdcli(paths).ok_or_else(|| anyhow!(crate::loc::pick("çalışma ortamı kurulu değil; modeli yeniden indirin", "runtime is not installed; download the model again")))?;
        let workdir = paths.work().join("sdcpp");
        std::fs::create_dir_all(&workdir)?;
        let model_paths = spec.active_files().into_iter().map(|f| (f.role.clone(), spec.dir(paths).join(&f.name))).collect();
        let prompt = super::prompt_of(spec);
        let use_server = super::sdserver::enabled() && super::sdserver::server_exe(&exe).is_some();
        let mut me = Self { exe, workdir, spec: spec.clone(), model_paths, counter: 0, prompt, use_server, low_vram: settings.low_vram };
        if me.use_server {
            if let Err(e) = me.server_port(cancel, progress) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(e);
                }
                tracing::warn!("sd-server başlamadı, sd-cli kullanılacak: {e}");
                me.use_server = false;
            }
        }
        Ok(me)
    }

    fn model_args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        for (role, p) in &self.model_paths {
            let flag = match role.as_str() {
                "diffusion" => "--diffusion-model",
                "model" => "-m",
                "vae" => "--vae",
                "clip_l" => "--clip_l",
                "t5xxl" => "--t5xxl",
                "llm" => "--llm",
                _ => continue,
            };
            a.push(flag.into());
            a.push(p.into());
        }
        a
    }

    /// Üretim bayrakları (sd-cli'de doğrudan, sd-server'da varsayılan değer olarak aynı bayraklar).
    fn gen_args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        let mut p = |k: &str, v: String| {
            a.push(k.into());
            a.push(v.into());
        };
        p("--steps", (self.pf("steps", 4.0) as u32).to_string());
        p("--cfg-scale", self.pf("cfg", 1.0).to_string());
        if self.spec.params.get("guidance").is_some() {
            p("--guidance", self.pf("guidance", 3.5).to_string());
        }
        p("--sampling-method", self.ps("sampler", "euler"));
        // adım önbelleği (örn. "dbcache": 8 adımda ~%20 hız, görüntü farkı ihmal edilebilir); eşik isteğe bağlı
        if let Some(mode) = self.spec.params.get("cache_mode").and_then(|v| v.as_str()) {
            p("--cache-mode", mode.to_string());
            // dbcache/spectrum varsayılan ısınması (8 adım) 4 adımlık Klein'da önbelleği hiç açmaz; bu yüzden ısınma da ayarlanır
            let mut opts: Vec<String> = Vec::new();
            if let Some(th) = self.spec.params.get("cache_threshold").and_then(|v| v.as_f64()) {
                opts.push(format!("threshold={th}"));
            }
            if let Some(w) = self.spec.params.get("cache_warmup").and_then(|v| v.as_f64()) {
                opts.push(format!("warmup={}", w as u32));
            }
            if !opts.is_empty() {
                p("--cache-option", opts.join(","));
            }
        }
        // 24 GB+ ekran kartında ağırlıklar VRAM'de kalır (daha hızlı); altında RAM'e boşaltılır. Düşük VRAM kipi her zaman boşaltır.
        if self.spec.params.get("offload").and_then(|v| v.as_bool()).unwrap_or(true) && (self.low_vram || crate::catalog::hardware().vram_gb < 23.5) {
            a.push("--offload-to-cpu".into());
        }
        // Düşük VRAM: döşemeli VAE (kodlama+çözme). Metin kodlayıcıyı/VAE'yi CPU'ya almak (--backend te=cpu / vae=cpu)
        // Klein'da 5 dk ekledi, bu yüzden kullanılmaz.
        if self.low_vram {
            a.push("--vae-tiling".into());
            a.push("--vae-tile-size".into());
            a.push((self.pf("vae_tile", 512.0) as u32).to_string().into());
        }
        a.push("--flash-attn".into());
        a.push("on".into());
        // sage attention: yalnızca CUDA derlemesi (sd.cpp >= 1198; Vulkan/CPU bayrağı kabul etmez); katalogdan "sage_attn": false ile kapatılır
        // Kurulu araç eski sürümse (sd-cli var sayıldığı için kendiliğinden güncellenmez) bayrağı tanımaz ve sunucu açılmaz:
        // yalnızca ikili dosyanın kendi --help çıktısında --sage-attn varsa gönderilir.
        let is_cuda = self.exe.parent().and_then(|d| d.file_name()).map_or(false, |n| n == "cuda12");
        if is_cuda && self.spec.params.get("sage_attn").and_then(|v| v.as_bool()).unwrap_or(false) && supports_flag(&self.exe, "--sage-attn") {
            a.push("--sage-attn".into());
        }
        a
    }

    fn server_port(&self, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(String)) -> Result<u16> {
        let server = super::sdserver::server_exe(&self.exe).ok_or_else(|| anyhow!("sd-server.exe yok"))?;
        let mut args = self.model_args();
        args.extend(self.gen_args());
        args.push("--eager-load".into());
        let key = format!("{}|{:?}", server.display(), args);
        super::sdserver::ensure(&server, &args, &key, &self.workdir.join("sd-server.log"), cancel, progress)
    }

    /// Sunucu yolu: `Ok(Some(çıktı))`; sunucu kullanılamıyorsa `Ok(None)` (sd-cli'ye düşülür). İptal hata döner.
    fn try_server(&mut self, padded: &RgbImage, ctx: &Ctx) -> Result<Option<RgbImage>> {
        if !self.use_server {
            return Ok(None);
        }
        let mut png = Vec::new();
        padded.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
        let (w, h) = padded.dimensions();
        let mut last: Option<anyhow::Error> = None;
        for attempt in 0..2 {
            let r = self.server_port(ctx.cancel, &|_| {}).and_then(|port| super::sdserver::img_gen(port, &self.prompt, w, h, seed(), &png, ctx.cancel));
            match r {
                Ok(bytes) => return Ok(Some(image::load_from_memory(&bytes)?.to_rgb8())),
                Err(e) => {
                    if ctx.cancel.load(Ordering::Relaxed) {
                        return Err(e);
                    }
                    tracing::warn!("sd-server hatası (deneme {}): {e}", attempt + 1);
                    super::sdserver::shutdown(); // çökmüş/takılmış süreç: yeniden başlat
                    last = Some(e);
                }
            }
        }
        tracing::warn!("sd-server kullanılamadı, sd-cli'ye dönülüyor: {}", last.map(|e| e.to_string()).unwrap_or_default());
        self.use_server = false;
        Ok(None)
    }

    fn pf(&self, key: &str, default: f64) -> f64 { self.spec.params.get(key).and_then(|v| v.as_f64()).unwrap_or(default) }
    fn ps(&self, key: &str, default: &str) -> String { self.spec.params.get(key).and_then(|v| v.as_str()).unwrap_or(default).to_string() }
}

impl Inpainter for SdCppInpainter {
    fn label(&self) -> String { format!("sd.cpp · {}", self.spec.name) }
    fn tile_spec(&self) -> TileSpec { TileSpec::redraw(super::multiple_of(&self.spec.params)) }

    /// MangaTranslator yolu: ham kırpıntı (maske modele verilmez; yalnızca geri yazmada kullanılır) ~1 MP'ye büyütülür,
    /// model o boyutta çalışır, çıktı kırpıntı boyutuna geri küçülür.
    fn inpaint(&mut self, img: &RgbImage, _mask: &GrayImage, ctx: &Ctx) -> Result<RgbImage> {
        self.counter += 1;
        let (w0, h0) = img.dimensions();
        let mult = super::multiple_of(&self.spec.params);
        let (sw, sh) = crate::mtcrop::inference_size(w0, h0, mult);
        let up = crate::mtcrop::scale_to(img, sw, sh);
        let out = if let Some(o) = self.try_server(&up, ctx)? { o } else { self.run_cli(&up, sw, sh, ctx)? };
        if out.dimensions() != (sw, sh) {
            bail!(crate::t!("model beklenmeyen boyut döndürdü: {}x{} (beklenen {}x{})", "model returned an unexpected size: {}x{} (expected {}x{})", out.width(), out.height(), sw, sh));
        }
        Ok(crate::mtcrop::scale_to(&out, w0, h0))
    }
}

impl SdCppInpainter {
    /// sd-cli ile tek görüntü (sunucu yoksa yedek yol).
    fn run_cli(&mut self, padded: &RgbImage, w: u32, h: u32, ctx: &Ctx) -> Result<RgbImage> {
        let inp = self.workdir.join(format!("in_{}.png", self.counter));
        let outp = self.workdir.join(format!("out_{}.png", self.counter));
        padded.save(&inp)?;
        let mut cmd = Command::new(&self.exe);
        cmd.current_dir(self.exe.parent().unwrap());
        lib_path_env(&mut cmd, &self.exe);
        cmd.args(self.model_args());
        cmd.args(self.gen_args());
        let prompt = self.prompt.clone();
        cmd.arg("-p").arg(&prompt).arg("-W").arg(w.to_string()).arg("-H").arg(h.to_string());
        cmd.arg("--seed").arg(seed().to_string());
        // MangaTranslator gibi: kırpıntı referans görüntü (-r) + sabit komut; maske yalnızca geri yazmada kullanılır.
        cmd.arg("-r").arg(&inp);
        cmd.arg("-o").arg(&outp);
        let log = self.workdir.join("sd-cli.log");
        let logf = std::fs::File::create(&log)?;
        cmd.stdin(Stdio::null()).stdout(Stdio::from(logf.try_clone()?)).stderr(Stdio::from(logf));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = crate::proc::spawn_tied(cmd).with_context(|| format!("sd-cli başlatılamadı: {}", self.exe.display()))?;
        // iptal edilebilir bekleme
        let status = loop {
            if ctx.cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                bail!(crate::loc::pick("iptal edildi", "cancelled"));
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        };
        if !status.success() || !outp.exists() {
            let err = std::fs::read_to_string(&log).unwrap_or_default();
            let tail: String = err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
            bail!(crate::t!("sd-cli başarısız ({}): {}", "sd-cli failed ({}): {}", status, tail));
        }
        let out = image::open(&outp)?.to_rgb8();
        for p in [&inp, &outp] {
            let _ = std::fs::remove_file(p);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod flag_tests {
    /// Kurulu sd.cpp ikilisi varsa: --help okunur, var olan bayrak bulunur, olmayan bulunmaz. Yoksa atlanır.
    /// (1063 de --sage-attn tanıyor; denetim daha eski kurulumları korur.)
    #[test]
    fn sage_attn_only_on_binaries_that_list_it() {
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let old = std::path::PathBuf::from(&appdata).join("com.safink.app/tools/cuda12").join(super::SDCLI);
        if old.exists() {
            assert!(super::supports_flag(&old, "--flash-attn"), "help okunamadı");
            assert!(!super::supports_flag(&old, "--no-such-flag-xyz"));
        }
    }
}
