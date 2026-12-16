"""catalog.json üretici: HF API'den boyut/sha256 çeker, GitHub release'ten sd.cpp digest'leri alır.
Kullanım: python tools/gen_catalog.py > crates/safink-core/catalog.json"""
import json, urllib.request, sys


def get(u):
    return json.load(urllib.request.urlopen(urllib.request.Request(u, headers={"User-Agent": "safink"})))


def hf_file(repo, path, role, name=None, rev="main", only=""):
    d = get(f"https://huggingface.co/api/models/{repo}/tree/{rev}/{'/'.join(path.split('/')[:-1])}".rstrip("/"))
    for f in d:
        if f["path"] == path:
            return {"name": name or path.split("/")[-1], "role": role, "url": f"https://huggingface.co/{repo}/resolve/{rev}/{path}",
                    "sha256": (f.get("lfs") or {}).get("oid"), "size": f["size"], "only": only}
    raise SystemExit(f"yok: {repo}/{path}")


def hf_repo_all(repo):
    out = []

    def walk(p=""):
        for f in get(f"https://huggingface.co/api/models/{repo}/tree/main/{p}".rstrip("/")):
            if f["type"] == "directory":
                walk(f["path"])
            else:
                if f["path"] == ".gitattributes" or f["path"].endswith((".md", ".png", ".jpg")):
                    continue
                out.append({"name": f["path"], "role": "snapshot", "url": f"https://huggingface.co/{repo}/resolve/main/{f['path']}",
                            "sha256": (f.get("lfs") or {}).get("oid"), "size": f["size"], "only": ""})
    walk()
    return out


models = []


def add(**k):
    models.append(k)


# MangaTranslator (meangrinch, core/image/inpainting.py) komutu; "Japanese" sözcüğü çıkarıldı (İngilizce taramalarda orijinal
# sözcükle İngilizce yazı kalıyordu). Kırpıntı referans görüntü + sabit metin; maske yalnızca geri yazmada kullanılır.
EDIT_PROMPT = ("Erase only the lettering and sound effect characters. "
               "Do not remove or alter any other lines or marks in the artwork.")

# Redraw modelleri hep MangaTranslator bölge yolundan geçer (mtcrop.rs): bölge başına ham kırpıntı (yeşil boya yok, maske modele verilmez),
# ~1 MP'ye büyütülür, çıktı geri küçülür; boyutlar `multiple`'ın katı (Klein: 16).
PAGE = {"multiple": 16, "prompt": EDIT_PROMPT}

# ---- LaMa: NVIDIA'da PyTorch (GPU), diğerlerinde ONNX (CPU). Makine yalnızca kendi dosyasını indirir ("only"). ----
add(id="lama-manga", name="LaMa Manga", backend="lama", kind="inpaint", adapter="lama01", recommended=True,
    description="Hızlı, düz ve sade arka planlar için. Çoğu sayfa için en iyi başlangıç.", description_en="Fast, for plain and simple backgrounds. The best starting point for most pages.",
    license="MIT", license_url="https://huggingface.co/mayocream/lama-manga", min_vram_gb=1, min_ram_gb=4,
    params={"torch": "spandrel_prefixed"},
    files=[hf_file("mayocream/lama-manga-onnx", "lama-manga.onnx", "model", only="cpu"),
           hf_file("mayocream/lama-manga", "lama-manga.safetensors", "torch", only="cuda")])
add(id="lama-big", name="LaMa Genel", backend="lama", kind="inpaint", adapter="lama255",
    description="Karışık ve dokulu arka planlar için genel amaçlı sürüm.", description_en="General-purpose version for busy, textured backgrounds.",
    license="Apache-2.0", license_url="https://github.com/advimman/lama", min_vram_gb=1, min_ram_gb=4,
    params={"torch": "auto"},
    files=[hf_file("Carve/LaMa-ONNX", "lama_fp32.onnx", "model", only="cpu"),
           hf_file("fashn-ai/LaMa", "big-lama.pt", "torch", only="cuda")])

# ---- sd.cpp çalışma ortamları (kullanıcıdan gizli; donanıma göre otomatik) ----
# Sabit sürüm: test edilen derleme Güncellemek için etiketi değiştirip yeniden test edin.
SDCPP_TAG = "master-1198-c7e2aaa"
rel = get("https://api.github.com/repos/leejet/stable-diffusion.cpp/releases/tags/" + SDCPP_TAG)
tag = rel["tag_name"]


def asset(sub, os_):
    # os_: "windows" | "linux" (FileSpec.os; bkz. catalog.rs). Linux'ta yalnızca CPU ve Vulkan derlemeleri yayımlanıyor (CUDA yok:
    # NVIDIA da Linux'ta Vulkan kullanır).
    for a in rel["assets"]:
        if sub in a["name"]:
            return {"name": a["name"], "role": "archive", "url": a["browser_download_url"],
                    "sha256": (a.get("digest") or "").replace("sha256:", "") or None, "size": a["size"], "only": "", "os": os_}
    raise SystemExit("asset yok " + sub)


add(id="tool-sdcpp-vulkan", name=f"sd.cpp {tag} Vulkan", backend="tool", kind="runtime", variant="vulkan",
    description="NVIDIA dışı ekran kartları (AMD/Intel).", description_en="Non-NVIDIA graphics cards (AMD/Intel).", license="MIT", license_url="https://github.com/leejet/stable-diffusion.cpp",
    files=[asset("bin-win-vulkan-x64", "windows"), asset("bin-Linux-Ubuntu-26.04-x86_64-vulkan", "linux")])
add(id="tool-sdcpp-cuda12", name=f"sd.cpp {tag} CUDA 12", backend="tool", kind="runtime", variant="cuda12",
    description="NVIDIA ekran kartları.", description_en="NVIDIA graphics cards.", license="MIT", license_url="https://github.com/leejet/stable-diffusion.cpp",
    files=[asset("bin-win-cuda12-x64", "windows"), asset("cudart-sd-bin-win-cu12", "windows")])
add(id="tool-sdcpp-cpu", name=f"sd.cpp {tag} CPU", backend="tool", kind="runtime", variant="cpu",
    description="Ekran kartı yok.", description_en="No graphics card.", license="MIT", license_url="https://github.com/leejet/stable-diffusion.cpp",
    files=[asset("bin-win-cpu-x64", "windows"), asset("bin-Linux-Ubuntu-26.04-x86_64.zip", "linux")])
add(id="tool-sdnq-env", name="Python ortamı", backend="tool", kind="runtime", variant="python",
    description="uv ile yönetilen Python 3.12 + torch (CUDA) + diffusers + sdnq + spandrel.", description_en="Python 3.12 managed by uv + torch (CUDA) + diffusers + sdnq + spandrel.", license="BSD/Apache", license_url="https://github.com/Disty0/sdnq",
    files=[])
# Balon modeli (Koharu; Apache-2.0): Python ortamında worker, düz doldurma kararında balon maskesi. Sabit commit.
BUBBLE_REV = "68077eb09401a46e548190ff2786bd405113ea8b"
add(id="tool-bubble-koharu", name="Balon modeli (Koharu)", backend="bubble", kind="runtime", variant="bubble",
    description="Konuşma balonlarını bulur; düz balonlar model yerine doğrudan boyanır. Koharu'nun sayfa düzeni modeli (RF-DETR Seg 2XL).",
    description_en="Finds speech bubbles so plain bubbles are painted directly instead of going to the model. Koharu's page layout model (RF-DETR Seg 2XL).",
    license="Apache-2.0", license_url="https://huggingface.co/mayocream/koharu-layout-highres",
    files=[hf_file("mayocream/koharu-layout-highres", "model.safetensors", "weights", rev=BUBBLE_REV),
           hf_file("mayocream/koharu-layout-highres", "config.json", "config", rev=BUBBLE_REV)])

# Yerel maske modeli: sunucudaki YOLO26m-seg'in aynısı (ONNX), "Maske kaynağı: Bu bilgisayar" seçilince iner. Sabit commit.
SEG_REV = "cbc190753cc28637a2cd1b03bc1803a1ea8201db"
add(id="tool-seg-local", name="Yazı maskesi modeli (yerel)", backend="seg", kind="runtime", variant="seg",
    description="Yazı maskesini sunucu yerine bu bilgisayarda çıkarır (sunucudaki modelin aynısı).",
    description_en="Finds the text mask on this computer instead of the server (same model as the server).",
    license="CC-BY-NC-4.0", license_url="https://huggingface.co/edsseds/safink-text-seg",
    files=[hf_file("edsseds/safink-text-seg", "seg.onnx", "model", rev=SEG_REV)])

# ---- Yeniden çizim (MangaTranslator'ın Klein 4B ayarları: 4 adım, guidance 1.0, euler) ----
add(id="sdcpp-flux2-klein-4b", name="FLUX.2 Klein 4B", backend="sdcpp", kind="redraw", mode="edit", recommended=True,
    description="Desenli ve karmaşık arka planı yeniden çizerek yazıyı siler. Her ekran kartında çalışır.", description_en="Erases the text by redrawing patterned and complex backgrounds. Works on any graphics card.",
    license="Apache-2.0", license_url="https://huggingface.co/unsloth/FLUX.2-klein-4B-GGUF", min_vram_gb=6, min_ram_gb=16,
    params={"steps": 4, "cfg": 1.0, "guidance": 1.0, "sampler": "euler", "offload": True, "vae_tile": 512, "quant": "GGUF Q4_K_M",
            # dbcache adım önbelleği kapalı: 4 adımda 1. adımın çıktısını tekrar kullanıp çizgileri gereksizce uzatıyordu
            # sage attention yalnızca CUDA derlemesinde (sd.cpp >= 1198): ek ~%8-15 hız, görüntü eşdeğer; false yapınca kapanır
            "sage_attn": True, **PAGE},
    files=[hf_file("unsloth/FLUX.2-klein-4B-GGUF", "flux-2-klein-4b-Q4_K_M.gguf", "diffusion"),
           hf_file("unsloth/Qwen3-4B-GGUF", "Qwen3-4B-UD-Q4_K_XL.gguf", "llm"),
           hf_file("Comfy-Org/flux2-dev", "split_files/vae/flux2-vae.safetensors", "vae")])
MIN_VRAM_8BIT = 8  # ölçüm: normal kip ~6,5 GB tepe, düşük VRAM kipi ~2,6 GB
# Düşük VRAM kipinde (ardışık CPU boşaltma) SDNQ Klein ~2,6 GB tepe yapar (4-bit ve 8-bit, 0.6.2 ölçümü); kartta "düşük VRAM'de ≥ 4 GB" yazar.
LOW_VRAM_SDNQ = 4
repo = "Disty0/FLUX.2-klein-4B-SDNQ-4bit-dynamic"
add(id="sdnq-flux2-klein-4b", name="FLUX.2 Klein 4B (NVIDIA)", backend="sdnq", kind="redraw", mode="edit",
    description="Aynı model, NVIDIA kartlar için; ince ayrıntıda daha iyi olabilir.", description_en="Same model, for NVIDIA cards; may be better on fine detail.",
    license="Apache-2.0", license_url="https://huggingface.co/" + repo, min_vram_gb=6, min_ram_gb=16, hf_repo=repo,
    params={"pipeline": "Flux2KleinPipeline", "steps": 4, "guidance": 1.0, "quant": "4-bit dinamik", "low_vram_gb": LOW_VRAM_SDNQ, **PAGE},
    files=hf_repo_all(repo))
# 8-bit (MangaTranslator FLUX_SDNQ_QUANT_REPOS["flux_klein_4b"]["8bit"]): modular depo (model_index.json yok; bileşenler alt klasörlerde,
# worker bunları tek tek yükler). Metin kodlayıcı da 8-bit olduğundan indirme ~8.7 GB; çalışma VRAM'i 4-bit ile benzer.
repo8 = "SamuelTallet/FLUX.2-klein-4B-SDNQ-8bit-dynamic-hadamard256"
add(id="sdnq-flux2-klein-4b-8bit", name="FLUX.2 Klein 4B (NVIDIA, 8-bit)", backend="sdnq", kind="redraw", mode="edit",
    description="Aynı model, 8-bit nicemleme: 4-bit'ten daha az bozulma, daha büyük indirme (~8,7 GB). Yalnızca NVIDIA.", description_en="Same model with 8-bit quantization: less quantization loss than 4-bit, larger download (~8.7 GB). NVIDIA only.",
    license="Apache-2.0", license_url="https://huggingface.co/" + repo8, min_vram_gb=MIN_VRAM_8BIT, min_ram_gb=16, hf_repo=repo8,
    params={"pipeline": "Flux2KleinPipeline", "steps": 4, "guidance": 1.0, "quant": "8-bit dinamik", "low_vram_gb": LOW_VRAM_SDNQ, **PAGE},
    files=hf_repo_all(repo8))

json.dump({"version": 2, "sdcpp_tag": tag, "models": models}, sys.stdout, indent=1, ensure_ascii=False)
