"""SafInk balon worker: Koharu'nun sayfa düzeni modeli (mayocream/koharu-layout-highres, RF-DETR Seg 2XL, Apache-2.0) ile
sayfadaki konuşma balonlarının maskesi. stdin'den JSON satırları okur, stdout'a JSON satırları yazar.

  {"cmd": "load", "weights": "<model.safetensors>"}
  {"cmd": "run", "image": "<sayfa>", "out": "<balonlar.png>"}  -> 16 bit PNG: her balon ayrı etiket (1..), 0 = balon yok

Model yalnız 1920x1920 girişle çalışır (konum gömmeleri bu boyuta sabit). Uzun webtoon sayfaları genişliğin 1.4 katı
yüksekliğinde, %15 örtüşen şeritlerle işlenir; önce gelen şeridin balonu sonrakinin altında kalmaz (etiket ezilmez).
"""
import json
import sys
import traceback
import warnings

warnings.filterwarnings("ignore")

BUBBLE = 2          # sınıflar: 0 text, 1 onomatopoeia, 2 bubble, 3 panel
THRESHOLD = 0.4     # Koharu'nun balon eşiği (checkpoint 0.5 önerir; Koharu düşürmüş)
model = None


def load(weights):
    global model
    from rfdetr import RFDETRSeg2XLarge
    from safetensors.torch import load_file
    m = RFDETRSeg2XLarge(resolution=1920, num_classes=4, pretrain_weights=None)
    m.model.model.load_state_dict(load_file(weights))
    m.model.model.eval()
    model = m


def run(image, out):
    import numpy as np
    from PIL import Image
    rgb = np.array(Image.open(image).convert("RGB"))
    h, w = rgb.shape[:2]
    strip = int(w * 1.4)
    ys = [0] if h <= strip * 1.1 else list(range(0, max(1, h - strip), int(strip * 0.85))) + [h - strip]
    lab = np.zeros((h, w), np.uint16)
    n = 0
    for y0 in ys:
        tile = rgb[y0:y0 + strip]
        d = model.predict(Image.fromarray(tile), threshold=THRESHOLD)
        for cid, mk in zip(d.class_id, d.mask):
            if int(cid) != BUBBLE:
                continue
            n += 1
            sl = lab[y0:y0 + tile.shape[0]]
            sl[mk & (sl == 0)] = n
    Image.fromarray(lab).save(out)
    return n


for line in sys.stdin:
    try:
        msg = json.loads(line)
        cmd = msg.get("cmd")
        if cmd == "quit":
            break
        if cmd == "load":
            load(msg["weights"])
            print(json.dumps({"ok": True}), flush=True)
        elif cmd == "run":
            print(json.dumps({"ok": True, "bubbles": run(msg["image"], msg["out"])}), flush=True)
        else:
            print(json.dumps({"ok": False, "error": f"unknown cmd {cmd}"}), flush=True)
    except Exception as e:  # noqa: BLE001
        traceback.print_exc(file=sys.stderr)
        print(json.dumps({"ok": False, "error": str(e)}), flush=True)
