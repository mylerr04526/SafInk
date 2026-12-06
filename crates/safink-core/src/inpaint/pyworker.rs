//! Yönetilen Python ortamı (uv + Python 3.12 + torch/diffusers/sdnq/spandrel) ve kalıcı worker süreci (JSON satırları).
//! SDNQ redraw modelleri ve NVIDIA'da PyTorch LaMa aynı ortamı ve aynı süreç yardımcısını kullanır.
use crate::catalog::FileSpec;
use crate::paths::AppPaths;
use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

/// Ortam sürümü: paket listesi değişince artırılır; eski ortam artımlı olarak yeniden kurulur (uv önbellekli, hızlı).
/// v3: Windows + NVIDIA'da triton-windows eklendi (mevcut ortamlara da kurulsun diye artırıldı).
/// v4: rfdetr (Koharu'nun balon modeli; düz doldurma kararında balon maskesi).
const ENV_VERSION: &str = "v4";
/// Balon modeli (RF-DETR Seg 2XL) için; Koharu'nun checkpoint'i bu sürümle üretildi.
const RFDETR: &str = "rfdetr==1.7.0";
/// torch 2.10/2.11 (cu128) ile uyumlu Triton ailesi (triton-windows README tablosu; 2.11 ile denendi). Paket kendi ptxas + TinyCC'sini getirir.
const TRITON_WINDOWS: &str = "triton-windows>=3.6,<3.7";

fn marker(paths: &AppPaths) -> PathBuf { paths.python_env().join(".safink_ready") }
pub fn python_exe(paths: &AppPaths) -> PathBuf { if cfg!(windows) { paths.python_env().join("Scripts").join("python.exe") } else { paths.python_env().join("bin").join("python") } }
/// v2 ortamlar da hazır sayılır (yalnızca isteğe bağlı Triton eksik); `upgrade_env` onları yerinde v3'e taşır.
const COMPATIBLE_ENV_VERSIONS: &[&str] = &["v2", "v3", ENV_VERSION];

pub fn env_ready(paths: &AppPaths) -> bool {
    python_exe(paths).exists() && venv_base_ok(paths) && std::fs::read_to_string(marker(paths)).map(|t| COMPATIBLE_ENV_VERSIONS.contains(&t.trim())).unwrap_or(false)
}

/// uv sanal ortamındaki python.exe yalnız bir başlatıcıdır: `pyvenv.cfg` içindeki `home` klasöründeki asıl Python'u çalıştırır.
/// Veri klasörü taşınınca (ya da uv'nin `cpython-3.12-…` bağlantısı kopyalamada bozulunca) bu klasör kaybolur ve worker
/// "uv trampoline failed to spawn Python child process" ile kapanır. Böyle bir ortam hazır sayılmaz; kurulum onu yeniden oluşturur.
fn venv_base_ok(paths: &AppPaths) -> bool {
    let Ok(cfg) = std::fs::read_to_string(paths.python_env().join("pyvenv.cfg")) else { return false };
    cfg.lines()
        .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == "home").map(|(_, v)| PathBuf::from(v.trim())))
        .map(|home| home.join(if cfg!(windows) { "python.exe" } else { "python3" }).exists())
        .unwrap_or(false)
}

/// Python'u UTF-8 kipinde başlatır (`-X utf8`): `-I` ortam değişkenlerini (PYTHONUTF8) yok saydığı için bayrak olarak verilir.
/// Olmazsa Türkçe Windows'ta stdin cp1254 okunur ve worker'a giden JSON'daki yollar bozulur ("Kullanıcı" -> "KullanÄ±cÄ±").
fn python_cmd(py: &Path) -> Command {
    let mut c = Command::new(py);
    c.args(["-X", "utf8"]);
    c
}

/// Eski (v2/v3) ortamı yerinde günceller: rfdetr (balon modeli) ve Windows + NVIDIA'da triton-windows kurar (en iyi çaba;
/// triton başarısızsa worker INT8'siz çalışır; rfdetr başarısızsa balon modeli kullanılmaz, düz doldurma halka kuralına döner).
/// Tam yeniden kurulum yapmaz; uv bulunamazsa ya da kurulum başarısızsa bir dahaki açılışta yeniden dener.
pub fn upgrade_env(paths: &AppPaths, log: &(dyn Fn(&str) + Send + Sync), cancel: &AtomicBool) {
    let current = std::fs::read_to_string(marker(paths)).map(|t| t.trim().to_string()).unwrap_or_default();
    if !python_exe(paths).exists() || current == ENV_VERSION || !COMPATIBLE_ENV_VERSIONS.contains(&current.as_str()) {
        return;
    }
    let Some(uv) = find_uv(paths) else { return };
    {
        log("rfdetr kuruluyor (balon modeli, bir kerelik)…");
        let mut c = Command::new(&uv);
        c.env("UV_PYTHON_INSTALL_DIR", paths.tools().join("uvpython")).env("UV_CACHE_DIR", paths.tools().join("uvcache")).env("UV_PYTHON_PREFERENCE", "only-managed").env("UV_PYTHON_INSTALL_BIN", "0");
        c.args(["pip", "install", "--python"]).arg(python_exe(paths)).arg(RFDETR);
        if let Err(e) = run_logged(&mut c, log, cancel) {
            log(&format!("rfdetr kurulamadı: {e}"));
            return;
        }
    }
    if current == "v2" && cfg!(windows) && crate::catalog::hardware().nvidia() {
        log("triton-windows kuruluyor (INT8 hızlandırması, bir kerelik)…");
        let mut c = Command::new(&uv);
        c.env("UV_PYTHON_INSTALL_DIR", paths.tools().join("uvpython")).env("UV_CACHE_DIR", paths.tools().join("uvcache")).env("UV_PYTHON_PREFERENCE", "only-managed").env("UV_PYTHON_INSTALL_BIN", "0");
        c.args(["pip", "install", "--python"]).arg(python_exe(paths)).arg(TRITON_WINDOWS);
        if let Err(e) = run_logged(&mut c, log, cancel) {
            log(&format!("triton-windows kurulamadı (isteğe bağlı, atlandı): {e}"));
            return;
        }
    }
    let _ = std::fs::write(marker(paths), ENV_VERSION);
}

pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// uv'yi bulur: tools/uv/uv(.exe), sonra PATH.
pub fn find_uv(paths: &AppPaths) -> Option<PathBuf> {
    let local = paths.tools().join("uv").join(if cfg!(windows) { "uv.exe" } else { "uv" });
    if local.exists() {
        return Some(local);
    }
    let mut c = Command::new("uv");
    c.arg("--version").stdout(Stdio::null()).stderr(Stdio::null());
    if no_window(&mut c).status().map(|s| s.success()).unwrap_or(false) {
        return Some(PathBuf::from("uv"));
    }
    None
}

/// uv yoksa resmi GitHub sürümünden (astral-sh/uv) indirir (digest doğrulamalı).
pub async fn ensure_uv(client: &reqwest::Client, paths: &AppPaths, cancel: &AtomicBool) -> Result<PathBuf> {
    if let Some(p) = find_uv(paths) {
        return Ok(p);
    }
    let rel: serde_json::Value = client.get("https://api.github.com/repos/astral-sh/uv/releases/latest").header("User-Agent", "safink").send().await?.json().await?;
    let want = if cfg!(windows) { "uv-x86_64-pc-windows-msvc.zip" } else { "uv-x86_64-unknown-linux-gnu.tar.gz" };
    let asset = rel["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == want)).ok_or_else(|| anyhow!("uv sürümü bulunamadı"))?;
    let spec = FileSpec {
        name: want.into(),
        role: "archive".into(),
        url: asset["browser_download_url"].as_str().unwrap_or_default().to_string(),
        sha256: asset["digest"].as_str().map(|d| d.trim_start_matches("sha256:").to_string()),
        size: asset["size"].as_u64().unwrap_or(0),
        only: String::new(),
        os: String::new(),
    };
    let dir = paths.tools().join("uv");
    let arc = dir.join(want);
    crate::download::download_file(client, &spec, &arc, "", cancel, &|_, _| {}, &|_| {}).await?;
    if cfg!(windows) {
        crate::download::extract_zip(&arc, &dir)?;
    } else {
        crate::download::extract_tar_gz(&arc, &dir, 1)?; // uv-x86_64-unknown-linux-gnu/uv -> uv
    }
    find_uv(paths).ok_or_else(|| anyhow!("uv çıkarılamadı"))
}

fn run_logged(cmd: &mut Command, log: &(dyn Fn(&str) + Send + Sync), cancel: &AtomicBool) -> Result<()> {
    // Python çıktısı UTF-8 olsun (Türkçe Windows'ta yerel kod sayfası yerine)
    cmd.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let what = format!("{} {}", Path::new(cmd.get_program()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        cmd.get_args().take(3).map(|a| a.to_string_lossy().to_string()).collect::<Vec<_>>().join(" "));
    log(&format!("$ {what}"));
    let mut child = no_window(cmd).spawn().with_context(|| format!("{what}: başlatılamadı"))?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    // son satırlar hata iletisine eklenir (kullanıcı yalnızca "exit code" görmesin)
    let tail = std::sync::Mutex::new(std::collections::VecDeque::<String>::new());
    let push = |l: String| {
        log(&l);
        let mut t = tail.lock().unwrap();
        if t.len() == 12 { t.pop_front(); }
        t.push_back(l);
    };
    // Satırlar bayt olarak okunur: UTF-8 olmayan bir satır okumayı DURDURMAZ (eskiden durduruyordu; boru kapanınca
    // alt süreç sonraki yazışında ölüyordu — Python bunu "exit code: 120" olarak bildirir).
    let pump = |r: Box<dyn std::io::Read + Send>| {
        let mut br = BufReader::new(r);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => push(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
            }
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| pump(Box::new(out)));
        s.spawn(|| pump(Box::new(err)));
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            }
        }
    });
    let st = child.wait()?;
    if cancel.load(Ordering::Relaxed) {
        bail!(crate::loc::pick("iptal edildi", "cancelled"));
    }
    if !st.success() {
        let t: Vec<String> = tail.into_inner().unwrap().into_iter().filter(|l| !l.trim().is_empty()).collect();
        let last = t.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n");
        log(&format!("! {what}: {st}"));
        bail!(crate::t!("komut başarısız ({}): {}\n{}", "command failed ({}): {}\n{}", what, st, last));
    }
    Ok(())
}

/// Python ortamını kurar: python 3.12, venv, torch (CUDA 12.8), diffusers, sdnq.
pub fn setup_env(paths: &AppPaths, uv: &Path, cuda_index: &str, log: &(dyn Fn(&str) + Send + Sync), cancel: &AtomicBool) -> Result<()> {
    let pydir = paths.tools().join("uvpython");
    let cache = paths.tools().join("uvcache");
    let env = paths.python_env();
    let uv_cmd = || {
        let mut c = Command::new(uv);
        // UV_PYTHON_INSTALL_BIN=0: kullanıcının ~/.local/bin klasörüne python3.12.exe koymasın (yalnız kendi klasörümüz)
        c.env("UV_PYTHON_INSTALL_DIR", &pydir).env("UV_CACHE_DIR", &cache).env("UV_PYTHON_PREFERENCE", "only-managed").env("UV_PYTHON_INSTALL_BIN", "0");
        c
    };
    log("[1/4] Python 3.12 kuruluyor (uv)…");
    run_logged(uv_cmd().args(["python", "install", "3.12"]), log, cancel)?;
    if python_exe(paths).exists() && !venv_base_ok(paths) {
        // taşınmış/bozuk ortam: paketler uv önbelleğinden yeniden kurulur (indirme gerekmez)
        log("sanal ortamın Python'u bulunamadı (klasör taşınmış olabilir); ortam yeniden oluşturuluyor…");
        std::fs::remove_dir_all(&env).with_context(|| format!("{} silinemedi", env.display()))?;
    }
    if !python_exe(paths).exists() {
        log("[2/4] sanal ortam oluşturuluyor…");
        run_logged(uv_cmd().args(["venv", "--python", "3.12"]).arg(&env), log, cancel)?;
    }
    let py = python_exe(paths);
    log("[3/4] torch + torchvision indiriliyor (büyük)…");
    run_logged(uv_cmd().args(["pip", "install", "--python"]).arg(&py).args(["torch", "torchvision", "--index-url", cuda_index]), log, cancel)?;
    log("[4/4] diffusers, sdnq, spandrel kuruluyor…");
    run_logged(
        uv_cmd().args(["pip", "install", "--python"]).arg(&py).args(["diffusers>=0.42", "transformers", "accelerate", "sdnq", "pillow", "safetensors", "sentencepiece", "protobuf", "numpy", "spandrel", RFDETR]),
        log,
        cancel,
    )?;
    // INT8 matmul (sdnq_worker.py): yalnızca Windows + NVIDIA'da Triton gerekir (Linux'ta torch kendi triton'unu getirir).
    // Ampere öncesi GPU'da kullanılmaz (worker kapatır); kurulum başarısız olursa önemli değil (worker INT8'siz çalışır).
    if cfg!(windows) && crate::catalog::hardware().nvidia() {
        log("[+] triton-windows (INT8 matmul hızlandırması, isteğe bağlı)…");
        if let Err(e) = run_logged(uv_cmd().args(["pip", "install", "--python"]).arg(&py).arg(TRITON_WINDOWS), log, cancel) {
            if cancel.load(Ordering::Relaxed) {
                return Err(e);
            }
            log(&format!("triton-windows kurulamadı (isteğe bağlı, atlandı): {e}"));
        }
    }
    let mut c = python_cmd(&py);
    c.args(["-I", "-c", "import torch, diffusers, sdnq; print('torch', torch.__version__, 'cuda', torch.cuda.is_available())"]);
    run_logged(&mut c, log, cancel)?;
    std::fs::write(marker(paths), ENV_VERSION)?;
    Ok(())
}

/// Kalıcı Python worker: stdin'e JSON satırı yazar, stdout'tan JSON satırı okur.
pub struct PyWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pub workdir: PathBuf,
}

impl PyWorker {
    /// `script_name` workdir'e `source` içeriğiyle yazılır ve `python -I -u` ile başlatılır.
    pub fn spawn(paths: &AppPaths, sub: &str, script_name: &str, source: &str) -> Result<Self> {
        if !env_ready(paths) {
            bail!(crate::loc::pick("çalışma ortamı kurulu değil; modeli yeniden indirin", "runtime is not installed; download the model again"));
        }
        let workdir = paths.work().join(sub);
        std::fs::create_dir_all(&workdir)?;
        let script = workdir.join(script_name);
        std::fs::write(&script, source)?;
        let mut cmd = python_cmd(&python_exe(paths));
        cmd.args(["-I", "-u"]).arg(&script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(std::fs::File::create(workdir.join("worker.log"))?));
        no_window(&mut cmd);
        let mut child = crate::proc::spawn_tied(cmd).context("python worker başlatılamadı")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, stdin, stdout, workdir })
    }

    pub fn call(&mut self, v: &serde_json::Value) -> Result<serde_json::Value> {
        writeln!(self.stdin, "{}", v)?;
        self.stdin.flush()?;
        let mut line = String::new();
        loop {
            line.clear();
            if self.stdout.read_line(&mut line)? == 0 {
                bail!(crate::loc::pick("python worker beklenmedik şekilde kapandı (work/*/worker.log'a bakın)", "the python worker exited unexpectedly (see work/*/worker.log)"));
            }
            if line.starts_with('{') {
                return Ok(serde_json::from_str(line.trim())?);
            }
        }
    }
}

impl Drop for PyWorker {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "{{\"cmd\":\"quit\"}}");
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;
    /// UTF-8 olmayan bir satır okumayı durdurmaz; başarısız komutun hata iletisi son çıktı satırlarını taşır.
    #[test]
    fn run_logged_survives_non_utf8_and_reports_tail() {
        if Command::new("python").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
            eprintln!("python yok, atlandı");
            return;
        }
        let lines = std::sync::Mutex::new(Vec::<String>::new());
        let log = |l: &str| lines.lock().unwrap().push(l.to_string());
        let ok = "import sys,time\nsys.stdout.buffer.write(bytes([254, 253]) + b' yerel kod sayfasi\\n'); sys.stdout.flush()\ntime.sleep(0.3)\nfor i in range(2000): print('satir', i)\n";
        run_logged(Command::new("python").args(["-c", ok]), &log, &AtomicBool::new(false)).unwrap();
        assert!(lines.lock().unwrap().iter().any(|l| l == "satir 1999"));
        let bad = "import sys\nprint('ERROR: No matching distribution found for torch', file=sys.stderr)\nsys.exit(3)\n";
        let e = run_logged(Command::new("python").args(["-c", bad]), &log, &AtomicBool::new(false)).unwrap_err().to_string();
        assert!(e.contains("No matching distribution found for torch"), "{e}");
        assert!(e.contains("python"), "{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_venv_is_not_ready() {
        // Türkçe karakterli kök: yol işlemleri bayt değil Unicode olmalı
        let root = std::env::temp_dir().join(format!("safink_venv_Kullanıcı_Öğ_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::new(&root).unwrap();
        let env = paths.python_env();
        std::fs::create_dir_all(env.join(if cfg!(windows) { "Scripts" } else { "bin" })).unwrap();
        std::fs::write(python_exe(&paths), b"").unwrap();
        std::fs::write(marker(&paths), ENV_VERSION).unwrap();
        let base = root.join("tools").join("uvpython").join("cpython-3.12");
        std::fs::write(env.join("pyvenv.cfg"), format!("home = {}\nversion_info = 3.12\n", base.display())).unwrap();
        // asıl Python yok (taşınmış / bağlantı bozuk) -> hazır değil
        assert!(!env_ready(&paths));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join(if cfg!(windows) { "python.exe" } else { "python3" }), b"").unwrap();
        assert!(env_ready(&paths));
        let _ = std::fs::remove_dir_all(&root);
    }
}
