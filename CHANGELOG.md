# Değişiklikler / Changelog

Her sürümün notları buradan alınır ve GitHub sürüm sayfasına ve uygulamadaki güncelleme bildirimine yazılır.
Yeni bir sürüm çıkmadan önce "Yayınlanmadı" bölümündekiler o sürümün başlığı altına taşınır.

## [Yayınlanmadı]

## [0.8.1] - 2026-12-16

- Yeniden çizme (Klein) sonrası ton eşleme MangaTranslator'ın yeni sürümüne güncellendi: renk farkı LAB'da ölçülüyor, aykırı pikseller atılıyor, koyu/orta/açık tonlar ayrı ayrı yerel düzeltiliyor ve düz kenarlardaki dikiş kapatılıyor. Referans, Koharu'daki gibi maskeden 8 px uzaktan okunuyor; harfin konturu ya da parlaması tonu bozmuyor.
- LaMa'dan önce maskenin hemen dışındaki silik JPEG haleleri düz tona sabitleniyor; düz kâğıtta deliğin içinde koyu kıvrık çizgiler çıkmıyor.
- Maske yalnız renkli harfi alıp kalın beyaz konturda duruyorsa kontur da maskeye katılıyor; LaMa beyaz leke bırakmıyor.

*English:* Tone matching after redraw (Klein) follows MangaTranslator's new version: colour difference is measured in LAB, outliers are dropped, dark/mid/light tones are corrected locally, and seams on flat edges are closed. As in Koharu, the reference is read 8 px away from the mask so a letter's outline or glow no longer skews the tone. Before LaMa, faint JPEG halos just outside the mask are snapped to the flat tone, so no dark curved strokes appear inside the hole on plain paper. When the mask only covers a coloured letter inside a thick white outline, the outline is added to the mask so LaMa no longer leaves a white blob.

## [0.8.0] - 2026-12-16

- Python ortamı ve balon modeli artık her bilgisayara kuruluyor (eksikse açılışta arka planda iner). NVIDIA olmayan bilgisayarlarda yalnız işlemci için olan, çok daha küçük torch iner; balon modeli işlemcide çalışır.
- Balondan taşan yazı: balon düz beyaz/siyahsa yazının balonun içindeki kısmı doğrudan o renkle boyanır, balon çizgisi ve dışarı taşan kısım modele gider. Önceden yazının tamamı modele gidiyordu.

*English:* The Python runtime and the bubble model are now installed on every computer (downloaded in the background at startup if missing). Computers without NVIDIA get a much smaller CPU-only torch and the bubble model runs on the CPU. Text that spills out of a balloon: if the balloon is plain white/black, the part inside the balloon is painted with that colour, and the balloon outline and the part outside go to the model. Before, the whole text went to the model.

## [0.7.9] - 2026-12-16

- Tercihler > Temizleme'ye "Maske kaynağı" eklendi: yazı maskesi artık istenirse sunucu yerine bu bilgisayarda çıkarılabiliyor. Sunucudaki maske modelinin aynısı (~85 MB, bir kez iner) Windows'ta ekran kartında (DirectML), olmazsa işlemcide çalışır. Varsayılan yine sunucu.

*English:* Preferences > Cleaning now has a "Mask source" option: the text mask can be made on this computer instead of the server. The same mask model as the server (~85 MB, downloaded once) runs on the graphics card on Windows (DirectML), otherwise on the CPU. The server stays the default.

## [0.7.8] - 2026-12-13

- Klein (yeniden çizme) modelinde adım önbelleği kapatıldı: bazı bölgelerde çizgileri gereksizce uzatan, kendini tekrarlayan bozulmalara yol açıyordu. Klein biraz yavaşlar (~%20), görüntü daha temiz olur.

*English:* The step cache is turned off for the Klein (redraw) model: in some regions it caused repeating artefacts such as lines being extended for no reason. Klein gets somewhat slower (~20%) but the output is cleaner.

## [0.7.7] - 2026-12-07

- Çalışma alanında seçilen model ile Tercihler'deki varsayılan model artık aynı: birinde değiştirince öteki de değişiyor.

*English:* The model picked in the workspace and the default model in Preferences now stay in sync: changing one changes the other.

## [0.7.6] - 2026-12-06

- Düz balon kararı artık balonları tanıyor (Koharu'nun sayfa düzeni modeli, Apache-2.0). Balon dışındaki yazılar her zaman seçili modele gider. Balon içindeki yazıda, balondan yazı çıkarılınca kalan zemin tamamen beyaz ya da siyahsa yazı o renkle boyanır; değilse modele gider.
- Balon modeli NVIDIA'da Python ortamıyla çalışır (~186 MB, Python ortamı kurulu olanlara otomatik iner). Python ortamı olmayan bilgisayarlarda önceki kural sürer.

*English:* Flat filling now recognises speech bubbles (Koharu's page layout model, Apache-2.0). Text outside bubbles always goes to the selected model. For text inside a bubble, the bubble minus the text is checked: if what remains is entirely white or black, the text is painted with that colour, otherwise it goes to the model. The bubble model runs in the Python runtime on NVIDIA (~186 MB, downloaded automatically where the Python runtime is installed); computers without it keep the previous rule.

## [0.7.5] - 2026-12-06

- Düz balon kararı yenilendi: bir yazı, çevresindeki ince şerit tamamen saf beyaz ya da saf siyahsa (ara ton yok) doğrudan boyanır; değilse modelle temizlenir. Sunucudaki sınıflandırıcıya artık bakılmıyor.
- Yanındaki kelimenin harfleri ve yazının yanından geçen balon çizgisi kararı bozmuyor; büyük puntolu webtoon yazısında kelimeler aynı balonun parçası olarak değerlendiriliyor.
- Sonuç: daha çok düz balon hızlıca boyanıyor, çizimin yanlışlıkla düz boyanması azaldı (1447 gerçek bölgede düz balon 687 → 740, yanlış boyama 10 → 4).

*English:* New flat-fill decision: text is painted directly only when the thin ring around it is entirely pure white or pure black (no in-between tones); otherwise it goes to the inpaint model. The server classifier is no longer used. Neighbouring words and balloon outlines running beside the text no longer spoil the decision, and large webtoon lettering is judged as one block. More plain balloons are filled quickly and art is wrongly flat-filled less often (on 1,447 real regions: plain balloons 687 → 740, wrong fills 10 → 4).

## [0.7.4] - 2026-12-06

- Kullanıcı klasörünün adında Türkçe harf varsa (ı, ş, ğ, …) Python modellerinin (SDNQ, PyTorch LaMa) dosya bulamayıp kapanması düzeltildi.
- Veri klasörü taşınınca Python ortamı bozuluyordu ("uv trampoline failed to spawn Python child process"); uygulama artık bunu fark edip ortamı yeniden kuruyor. Modeli bir kez daha indirmek yeterli; büyük paketler yeniden indirilmez.
- "Kurulum günlüğünü aç" klasör adında boşluk varken günlük yerine Belgeler'i açıyordu; düzeltildi.

*English:* Fixed Python models (SDNQ, PyTorch LaMa) failing to find files when the Windows user folder name contains non-ASCII letters; a moved data folder no longer leaves a broken Python environment ("uv trampoline failed to spawn Python child process"), the app rebuilds it on the next model download without re-downloading the large packages; "Open setup log" opened Documents instead of the log when the path contained a space.

## [0.7.1] - 2026-12-06

- FLUX.2 Klein 4B (sd.cpp) NVIDIA kartlarda bölge başına ~%10 daha hızlı: sage attention açıldı (görüntü farkı yok). Mevcut kurulumlar yeniden indirme yapmadan hızlanır; yeni kurulumlar stable-diffusion.cpp'nin daha yeni sürümünü (master-1198) alır.

*English:* FLUX.2 Klein 4B (sd.cpp) is ~10% faster per region on NVIDIA cards with sage attention (no visible change). Existing installs speed up without re-downloading; new installs get the newer stable-diffusion.cpp (master-1198).

## [0.7.0] - 2026-12-06

- Temizlik artık izleniyor: her yazı bölgesi bitince tuvalde daksil şeridiyle siliniyor, sıradaki bölgeler kırmızı çerçeveyle bekliyor, sayfa bitince TEMİZ mührü vuruyor.
- Kontakt baskı: "Bölümün tamamı" çalışırken bütün sayfalar siyah bir film tabakasında görünür; işlenen sayfa canlı silinir, biten sayfaya mühür, hatalıya ret damgası iner. Kareye tıklayınca o sayfa açılır, Esc masaya döner (iş sürer).
- Kütüphanede "Şu an masada" kartı: açık sayfa en üstte duruyor; masa karta küçülüp oradan büyüyerek geri açılıyor (Windows animasyonları açıksa). Köşedeki küçük X kalktı; aşağı kaydırınca sağ altta dönüş düğmesi çıkıyor.
- Sesler: sayfa temizlenince mühür sesi, bölüm bitince kısa bir zil. Çok kısık; Tercihler ▸ Arayüz'den kapatılır.
- Mürekkep çarkı (isteğe bağlı): Tercihler ▸ Arayüz ▸ Düzen. Sağ panel kalkar, tuvalde sağ tıklayınca eylemler ve ayarlar bir çarkta açılır.
- FLUX.2 Klein 4B (sd.cpp) bölge başına ~%17 daha hızlı: adım önbelleği gerçekten açıldı (önceden ayar vardı ama hiç devreye girmiyordu). Görüntü farkı yok.
- Model kartlarında düşük VRAM gereksinimi yazıyor (NVIDIA Klein: düşük VRAM'de ≥ 4 GB).
- Kurulum hataları artık okunabilir: model kurulumu `logs/setup.log` dosyasına yazılıyor, hata kutusunda düşen komutun son satırları ve "Günlüğü aç" düğmesi var (Yardım menüsünde de). Türkçe Windows'ta yerel karakterli çıktı yüzünden kurulumun yarıda kalabilmesi düzeltildi.

*English:* Watch cleaning happen: each text region is wiped on the canvas as it finishes, queued regions wait in red frames, a stamp lands when the page is done; contact sheet for whole-chapter runs (live page, stamps, click to open); "on the desk" card in the library with a zoom back to the page; quiet stamp and bell sounds (Preferences ▸ Interface); optional ink-wheel layout (right-click radial menu instead of the side panel); FLUX.2 Klein (sd.cpp) ~17% faster per region (step cache now actually enabled); low-VRAM requirement on model cards; readable install errors with `logs/setup.log` and an "Open log" button, plus a fix for installs dying on non-UTF-8 output.

## [0.6.2] - 2026-12-05

- FLUX.2 Klein (NVIDIA) daha hızlı: sabit istem model yüklenirken bir kez işlenip metin modeli bellekten atılıyor, model ekran kartında kalıyor. RTX 4060 Ti'de bölge başına ~15 sn → ~12,5 sn; düşük VRAM kipi artık neredeyse hiç yavaşlatmıyor (VRAM ~5 GB → ~2,6 GB).
- RTX 30 ve üstü NVIDIA kartlarda INT8 hızlandırması (Triton): bölge başına %25–30 daha hızlı. İlk kullanımda bir kerelik ~1–1,5 dk derleme; mevcut kurulumlara otomatik eklenir, sorun çıkarsa kendiliğinden kapanır.
- Eski NVIDIA kartlarda (GTX 16xx, RTX 20xx) Klein doğru veri tipiyle (float16) çalışıyor.
- Yeni model: FLUX.2 Klein 4B (NVIDIA, 8-bit), ~8,7 GB, en az 8 GB VRAM.
- Yazının altı ara tonlu ya da çizimliyken kalan maske biçimli gri lekeler ve koyu zemindeki yazı biçimli açık delikler düzeltildi.

*English:* Faster FLUX.2 Klein on NVIDIA (prompt encoded once, text encoder freed; ~15 s → ~12.5 s per region, low-VRAM mode now nearly free); INT8 acceleration via Triton on RTX 30+ (25–30% faster, one-time compile, auto-installed, falls back safely); correct fp16 path on older NVIDIA cards; new FLUX.2 Klein 4B 8-bit model; fixed mask-shaped grey patches on screentone/art and text-shaped holes on dark backgrounds.

## [0.6.1] - 2026-11-12

- Qwen-Image 2.1 Turbo kaldırıldı: 0.6.0'da sonuçları kayık ve lekeliydi. İndirilmiş Qwen dosyaları diskte kalır, Modeller sekmesinde artık görünmez.
- FLUX.2 Klein artık MangaTranslator'ın kullandığı yolla çalışıyor: yazının üstüne yeşil boya sürülmüyor; her yazı bölgesi çevresiyle birlikte kırpılıp yazısıyla birlikte modele gidiyor, ~1 MP'ye büyütülüp geri küçültülüyor, sonuç yalnızca maskeli piksellere yazılıyor. Çizgiler kaymıyor, ara tonlu ve çizimli zeminlerde sonuç çok daha temiz.
- Beyaz balonlarda kalan silik gri yazı izi ve koyu zeminlerdeki yazı biçimli lekeler düzeltildi.
- Not: Klein artık her yazı bölgesini ayrı işlediği için çok yazılı sayfalar daha uzun sürüyor (RTX 4060 Ti'de bölge başına ~11 sn).

*English:* Removed Qwen-Image 2.1 Turbo (its 0.6.0 results were shifted and blotchy). FLUX.2 Klein now follows MangaTranslator: no green paint, each text region is cropped with context and sent with its text, scaled to ~1 MP and back, and only masked pixels are written — no shifted lines, much cleaner results on screentone and art. Fixed faint grey text ghosts in white balloons and text-shaped blotches on dark backgrounds. Pages with many text regions take longer (~11 s per region on an RTX 4060 Ti).

## [0.6.0] - 2026-11-11

- Temizleme artık sayfanın tamamını değil, yalnızca yazılı yerleri işliyor (LaMa, FLUX.2 Klein, Qwen hepsinde): yazılar kümelenir, her küme çevresiyle birlikte küçültülmeden modele gider ve sonuç yalnızca maskeli piksellere yazılır. Maske dışında tek piksel bile değişmiyor; eskiden yeniden çizim modelleri sayfanın tamamını baştan çiziyordu (balon çizgileri kayabiliyor, ince çizgiler değişiyordu). 1115×1600 sayfada Qwen ~49 sn → ~28 sn, Klein ~17 → ~14 sn.
- Yeniden çizim (Klein/Qwen) çıktısına MangaTranslator'ın son işlemi eklendi: ışıklılık/renk eşleme, yazıya yakın piksellerin yapıştırılıp uzaktaki çizimin korunması ve ton eşleme.
- Düz renk doldurma artık düz beyaz/siyah yazı alanlarını sunucudaki bir sınıflandırıcıyla (kendi verimizle eğitildi) belirliyor: yalnızca zemini saf beyaz ya da siyah olan yazılar modele gitmeden doldurulur; sanat, ton ya da gri zemin üstündeki yazı her zaman modele gider. Sunucu bilgisi yoksa eski halka kuralı kullanılır.

*English:* Cleaning now processes only the text areas, at native resolution, and writes back only masked pixels — nothing outside the mask changes (Qwen ~49 s → ~28 s per page, much faster on long webtoon pages); MangaTranslator-style post-processing for Klein/Qwen; plain white/black text areas are now decided by a server-side classifier trained on our own data, text over art, tone or grey always goes to the model.

## [0.5.2] - 2026-11-11

- Düz renk doldurma artık yazının altından çizgi, şerit ya da tram geçen yerleri silmiyor; bu yazılar modele gidiyor (önceden beyaz zeminde ama arkasından çizgi geçen yazılar beyazla kapatılıp çizgiyi de siliyordu).
- Sayfalar arasında geçerken temizlenmiş sayfa doğrudan sonuçla açılıyor (her seferinde maskeden sonuca geçmek gerekmiyor).
- Yeni kurulum ekranı görseli ve GitHub sayfası afişi.

*English:* Plain-colour fill no longer wipes lines, stripes or screentone passing under the text (those go to the model); cleaned pages open in result view when switching pages; new installer artwork and README banner.

## [0.5.1] - 2026-11-11

- Yeni logo.
- Uygulama yeni sürüme artık her açılışta ve açık kaldıkça 6 saatte bir bakıyor (eskiden günde bir kezdi, aynı gün çıkan sürüm görünmüyordu).
- Dışa aktarma artık özgün dosyaların üzerine yazmıyor: çıktı klasörü özgün klasörle aynıysa uyarıp duruyor; aynı adlı iki bölüm birbirini ezmiyor ("Bölüm (2)").
- Quick Clean'e görüntü olmayan dosya bırakmak önceki sonuçları silmiyor; dışa aktarılmamış temiz sayfalar varken yeni Quick Clean önce soruyor.
- Temizlenmiş bir sayfanın maskesini düzenlemek onu dışa aktarmadan düşürmüyor; sayfa "Temiz (maske değişti)" olarak görünüyor ve eldeki temiz sonuç aktarılıyor.
- Günlük sınır, kimlik hatası veya sunucuya ulaşılamaması artık işi tek bir açık iletiyle durduruyor (her sayfada ayrı hata vermiyor).
- Modeller sekmesinde "Kullan"dan sonra başka sekmeden Kaydet'e basmak seçilen modeli eskisine döndürmüyor.
- Bir iş sürerken ayarları (model, düşük VRAM) değiştirmek artık çalışan sunucuyu kesmiyor; yeniden başlatma iş bitince yapılıyor. İş veya indirme sürerken model silme engelleniyor.

*English:* New logo; export never overwrites your original files; Quick Clean no longer deletes earlier results when you drop non-image files; pages stay exportable after a mask edit; daily limit / sign-in / connection errors stop the job with one message; model choice in Preferences no longer reverts; changing settings mid-job no longer breaks the running job; update check on every launch.

## [0.5.0] - 2026-11-11

- Linux desteği (deneysel): AppImage ve .deb. Ubuntu 24.04, Debian 13, Fedora 39 veya daha yeni gerekir.
- Flux ve Qwen'in çıktısı artık doğrudan temiz sayfa olarak kullanılıyor; tramlı zeminde yazının yerinde kalan açık dikdörtgenler ve kutu kenarları gitti.
- Düşük VRAM modu (Tercihler ▸ Temizleme): 12 GB'tan küçük kartlarda kendiliğinden açık. Qwen'in bellek ihtiyacı 14 GB'tan ~11 GB'a, Flux'ınki 6 GB'tan 5 GB'a iniyor; biraz daha yavaş.
- 4–6 GB NVIDIA kartlarda FLUX.2 Klein 4B (NVIDIA) artık çalışıyor (çok yavaş): Düşük VRAM modu MangaTranslator gibi ardışık işlemci boşaltma kullanıyor; sayfa başına GPU belleği ~7,8 GB yerine ~2,7 GB, çıktı aynı. Model kartı bu kartlarda "çok yavaş · düşük VRAM" diyor.
- Hangi modelin neye iyi olduğunu anlatan model rehberi (Türkçe ve İngilizce).
- README'nin İngilizce sürümü.

*English:* Linux support (experimental, AppImage/.deb); Flux and Qwen output is used directly (no more light boxes on screentone); Low VRAM mode, auto-on below 12 GB; FLUX.2 Klein (NVIDIA) now runs on 4–6 GB cards (very slow); model guide and English README.

## [0.4.1] - 2026-11-11

- Qwen-Image 2.1 Turbo ortalama %42 daha hızlı (16 GB ve üstü NVIDIA kartlarda int8 model + önbellek). Kalite değişmedi.
- Daha küçük kartlarda uygulama otomatik olarak eski model dosyalarını kullanıyor; daha önce kurulanlar yeniden indirilmiyor.

*English:* Qwen-Image 2.1 Turbo is about 42% faster on 16 GB+ NVIDIA cards with the same quality; smaller cards keep the previous files automatically.

## [0.4.0] - 2026-11-11

- Otomatik güncelleme: yeni sürüm çıkınca uygulama haber veriyor ve tek tıkla güncelleniyor. Yardım ▸ Güncellemeleri denetle.
- Önce | Sonra görünümünden çıkınca maske ve sonucun kaybolması düzeltildi.
- Maske alma ve temizleme sırasında anında geri bildirim: düğmede dönen simge, üst çubukta "3/12 · P.03 · temizleniyor" gibi ilerleme, biten sayfa hemen yenileniyor.

*English:* Automatic updates; fixed images disappearing after leaving the Before | After view; live progress while fetching masks and cleaning.

## [0.3.0] - 2026-11-11

- Flux ve Qwen modeli bir kez yüklenip açık tutuluyor; her sayfada yeniden yüklenmiyor (Qwen'de sayfa başına ~10 sn kazanç). Çıktı birebir aynı.

*English:* Flux and Qwen stay loaded between pages (about 10 s saved per page with Qwen); output is identical.

## [0.2.0] - 2026-11-11

- Düz balonlar (beyaz, siyah, gri) modele gitmeden anında dolduruluyor; temizlik süresi yarıya indi.
- Yeni model: Qwen-Image 2.1 Turbo.
- Flux ve Qwen'e sayfanın tamamı gidiyor; webtoonlar 2000 px'lik parçalara bölünüyor, küçültme yok.
- Yeşil yöntem: Flux ve Qwen artık silinen yazının yerine sahte yazı uydurmuyor.
- İngilizce arayüz (Tercihler ▸ Dil).
- Sayfaları sürükleyerek sıralama, sayfa silme, bölüm adını değiştirme.
- Önce | Sonra bölmeli görünüm, genişletilmiş maskenin önizlemesi, kısayollar penceresi (? / F1).
- Kütüphanede "kaldığın yerden devam", ilk açılışta model indirme rehberi, dışa aktarma bildirimi.

*English:* Plain balloons are filled instantly without a model; new Qwen-Image 2.1 Turbo; whole-page redraw; no more invented text; English UI; page reorder/delete, chapter rename, before/after split view, dilation preview, shortcuts, resume, export feedback.

## [0.1.0] - 2026-11-08

- İlk sürüm: kütüphane, hızlı temizlik, maske düzenleme, LaMa ve Flux ile temizleme, dışa aktarma.

*English:* First release.
