# MouseTwist: Proje Planı

Fare tuşuna basınca imlecin etrafında açılan, tamamen özelleştirilebilir dairesel kısayol menüsü. Rust ile yazılır, Windows 10/11 üzerinde çalışır, GitHub'da açık kaynak yayınlanır.

Durum: ilk açık sürüm 0.1.0 (`cargo run --release`). Aşağıdaki v0.1-v0.5 adları, yayından önceki geliştirme aşamalarıdır. Sıradaki adım: v1.0.

## 1. Hedef

- Fare tuşu basılınca menü anında açılır, seçim tek hareketle yapılır.
- Dilimlere uygulama, dosya, klasör veya özellik sabitlenir.
- Dosya ve klasör dilimleri, çarkın dışında 3-4 sekmelik bir yay açar.
- Görünüm temalarla baştan aşağı değişir.
- Arka planda çalışırken fark edilmez: boşta %0'a yakın CPU, 30 MB altı RAM.

İlk sürümde olmayacaklar: macOS/Linux desteği, bulut senkronizasyonu, eklenti sistemi.

### Benzer projeler

| Proje | Ne yapıyor | MouseTwist'in farkı |
|---|---|---|
| [Kando](https://github.com/kando-menu/kando) | Çok platformlu, en olgun pasta menü | Küçük, yalnızca Windows'a odaklı native uygulama; dış yay |
| [AutoHotPie](https://github.com/dumbeau/AutoHotPie) | AutoHotkey tabanlı, Windows | Güncel görünüm, dosya odaklı kullanım |
| [radialsan](https://github.com/uboar/radialsan) | Tauri ve Svelte | WebView yok, daha hızlı açılış |

Öne çıkarılacak üç şey: **dış yay**, **tema kalitesi**, **hafiflik**.

## 2. Kullanıcı deneyimi

### Çarkın yapısı

```
              ╭── dış yay: 3-4 sekme ──╮
            ╭──────────────────────────╮
          ╱    dilim   │   dilim         ╲
         │  ─────── ╭───────╮ ───────     │
         │   dilim  │ merkez │   dilim    │
         │  ─────── ╰───────╯ ───────     │
          ╲    dilim   │   dilim         ╱
            ╰──────────────────────────╯
```

- **Merkez:** üstüne gelinen dilimin adını gösterir. Burada bırakmak iptal eder.
- **Ana halka:** 4-12 dilim, varsayılan 8.
- **Dış yay:** seçili dilimin hizasında açılan, tam daire olmayan ikinci katman.

| Ölçü (%100 DPI) | Değer |
|---|---|
| Merkez yarıçapı | 70 px |
| Ana halka | 74-190 px |
| Dış yay | 198-272 px |
| Yay sekmesi | 26°, 4 sekmede toplam 104° |

### Açma ve seçme

| Mod | Davranış |
|---|---|
| **Basılı tut** (varsayılan) | Tuşu tut, dilime git, bırak: çalışır |
| **Tıkla** | Tuşa bas, menü açık kalır, dilime tıkla |

- Varsayılan tetikleyici: yan tuş (XButton2, "İleri").
- Basılı tut modunda 150 ms'den kısa basış, tuşun normal işini yapar. Böylece "İleri" tuşu kaybolmaz.
- Orta tuş ve klavye kısayolu da seçilebilir. Sol ve sağ tuş yalnızca Ctrl/Alt/Shift ile birlikte seçilebilir.
- `Esc`, merkez veya boş alana tıklama iptal eder. Çark açık beklerken tetikleyici tuşa basmak da kapatır.
- Tıkla modunda tetikleyici tuş normal işini yapmaz.
- Menü açıkken çalışılan pencere odağı kaybetmez; kısayollar o pencereye gider.

### Dış yay

- **Basılı tut modunda** imleç dilimin dış kenarını geçince açılır.
- **Tıkla modunda** dosya, klasör ve grup dilimine tıklayınca açılır; ikinci tıklama varsayılan işi yapar. Uygulama tek tıkla çalışır, sekmeleri sağ tıkla açılır.
- Grup dilimi üstünde bırakmak yayı açık tutar.
- Yay açıkken komşu dilime hafif taşmak yayı kapatmaz (açısal tolerans).
- Alt ve sol dilimlerde sekme sırası ters döner; sekmeler soldan sağa, yanlarda yukarıdan aşağıya okunur.
- 4'ten fazla öğe varsa fare tekerleği sayfa değiştirir.

| Dilim türü | Varsayılan sekmeler |
|---|---|
| Dosya | Aç · Klasörde göster · Yolu kopyala · Birlikte aç |
| Klasör | Aç · Son dosyalar · Terminalde aç · Yolu kopyala |
| Uygulama | Aç · Yönetici olarak aç · Klasörde göster · Sabitli dosyalar (liste verilmişse) |
| Grup | Kullanıcının seçtiği 3-4 öğe |
| Ayarlar | Uygulamayı aç (ayarlar penceresi) · Tema değiştir · Açma modu |

Sekmeler dilim bazında değiştirilebilir. "Yeni pencere" sekmesi çıkarıldı, çünkü "Aç" ile aynı işi yapıyordu.

"Son dosyalar", "Sabitli dosyalar", "Tema değiştir" ve "Açma modu" aynı yayda yeni bir liste açar. Basılı tut modunda bunların üstünde bırakmak çarkı açık tutar, seçim tıklamayla yapılır.

**Ayarlar dilimi** her zaman son dilimdir. "Tema değiştir" ve "Açma modu" aynı yayda seçenekleri gösterir; seçim anında uygulanır ve çark açık kalır. Dilime tekrar tıklamak üç sekmeye döner.

### Dilimlere atanabilecekler

- **Uygulama, dosya, klasör, web adresi**
- **Klavye kısayolu:** örneğin `Ctrl+Shift+S`
- **Medya:** oynat/duraklat, sonraki, ses aç/kıs/kapat
- **Sistem:** ekran alıntısı, kilitle, masaüstünü göster, pencereyi küçült
- **Metin:** hazır metni kullanılan pencereye yazar. Tuş tuş yazıldığı için pano değişmez. Satır sonu `Shift+Enter` olarak gider; böylece sohbet uygulamasında mesaj yarıda gönderilmez
- **Komut:** PowerShell komutu. Görünmeden çalışır ve hata verirse bildirir; istenirse sonucu açık kalan bir pencerede gösterir
- **Grup:** dış yayda açılan alt öğeler

### Ayarlar penceresi

Solda dört sayfanın menüsü, ortada çarkın canlı önizlemesi, sağda seçili sayfanın ayarları var. Önizleme kullanıcının kendi masaüstü resminin üstünde durur; çark gerçekte nasıl görünecekse öyle görünür. Pencerenin kendisi koyu ve sakindir, renk çarkta kalır. Kaydet düğmesi yoktur: her değişiklik dosyaya yazılır, çalışan çark onu hemen uygular. `Ctrl+Z` geri alır.

1. **Çark:** eklenebilecek her şey (uygulama, web sitesi, klasör, dosya, hazır metin…) simgesi ve kısa açıklamasıyla listelenir; birine tıklayınca gereken tek şey sorulur ve dilim eklenir. Var olan dilime çarkta tıklayınca adı, simgesi, türü ve dış yay sekmeleri düzenlenir. Uygulama, yüklü programların aranabilir ve simgeli listesinden seçilir; Microsoft Store uygulamaları da listededir. "Dosyadan seç…" listede olmayanlar içindir.
2. **Mouse tuşu:** tuş, açma modu, bekleme süresi, çarkın kapalı kalacağı uygulamalar.
3. **Tema:** tema seçimi, kopyalayıp düzenleme, içe aktarma, animasyonları açma ve kapama.
4. **Genel:** Windows ile başlat, ayar dosyasını Not Defteri'nde aç.

Liste görünmüyorken önizlemenin altında "Çarka ekle" düğmesi durur; ekleme hiçbir sayfada gizli kalmaz.

| Hareket | Sonuç |
|---|---|
| Dilimi çarkta sürükle | Sırası değişir; çark sürüklerken yeni halini gösterir |
| Dosya, klasör, `.exe` veya kısayolu halkaya bırak | İmlecin altına yeni dilim eklenir |
| Aynısını bir grubun dış yayına bırak | Gruba öğe eklenir |
| Başka yere bırak | Sona eklenir |

`.lnk` kısayolu hedef programa ve parametrelerine, `.url` dosyası web adresine çevrilir. Dosya dışarıdan değişirse pencere onu yeniden okur ve üstüne yazmaz.

Sonraya kalanlar: tam ekranda otomatik duraklatma, dil seçimi (TR/EN), ayarları içe/dışa aktarma.

Sistem tepsisi menüsü: Ayarlar, Duraklat, Çıkış.

### Temalar

| Tema | Karakter |
|---|---|
| **Twist** | Projenin kendi imzası: kamera diyaframı gibi kıvrılan kanatlar, turuncudan mora dönen renk, krem merkez |
| **Onyx** | Tamamen siyah (#000), beyaz ikonlar; seçilen dilim beyaz çerçeve alır |
| **Glass** | Buzlu cam: arkadaki görüntü bulanık görünür, ince parlak kenar |

Her tema bir TOML dosyasıdır: renkler, kanat kıvrımı, dilim arası, köşe yuvarlaklığı, font, gölge, kenar süsü, buzlu cam ve animasyon. Biçim ve sınırlar [themes/twist.toml](themes/twist.toml) içinde açıklamalıdır.

- Hazır temalar programın içindedir ve değişmez. Kullanıcı temaları `%APPDATA%\MouseTwist\themes` klasöründe durur; dosyanın adı temanın kimliğidir.
- Klasöre atılan veya düzenlenen dosya hemen uygulanır; çark açıksa kapanınca. Hatalı dosyanın yanlışı ayarlar penceresinde yazar, çark son geçerli temayla çalışır.
- Tema dosyası yalnızca değer taşır; kod çalıştırmaz, başka dosya veya internet adresi açmaz.
- Fontlar Windows'ta kurulu olanlardan seçilir, pakete font konmaz.
- Buzlu cam için çark açılırken arkasındaki alanın görüntüsü alınır, küçültülüp bulanıklaştırılır. Yalnızca bellekte durur, çark kapanınca silinir.

**Animasyonlar:** açılış (belirme, büyüme, dönme), dilim seçimi ve dış yayın çıkışı. Seçim animasyonu beklemez, çark hareket ederken de seçilebilir. Kapanış anlıktır. Ayarlardan veya Windows'un "Animasyon efektleri" ayarından kapatılabilir.

**Program logoları:** uygulama dilimleri programın kendi logosunu gösterir; gruptakiler de öyle. Logo gri durur, dilim seçilince kendi renklerini alır. Gri tonlar temanın yazı rengine göre ayarlanır, böylece siyah logolar siyah temada kaybolmaz. Logosu zeminle aynı renkte olan program seçilince de gri kalır. Dilime elle simge seçilirse logo yerine o görünür.

Sonraya kalanlar: dilime özel renk.

## 3. Teknik mimari

### Teknoloji seçimi

| Parça | Seçim | Neden |
|---|---|---|
| Çark | `windows` crate, Direct2D, DirectComposition | Piksel bazlı saydamlık, GPU çizimi, hızlı açılış |
| Ayarlar | `egui`/`eframe` | Tamamen Rust, form ekranları için hızlı geliştirme |
| Girdi | `WH_MOUSE_LL` | Tuşun normal işini engelleyebilmek için hook şart |
| Yapılandırma | `serde`, `toml_edit` | Elle düzenlenebilir; program yazınca açıklamalar korunur |
| Tepsi | `windows` crate, `Shell_NotifyIcon` | Ek bağımlılık gerekmiyor; simge görev çubuğunun açık veya koyu olmasına uyar |

Çark için egui kullanılmayacak: Windows'ta saydam pencerenin siyah göründüğüne dair [raporlar](https://github.com/emilk/egui/issues/4451) var ve çarkın pencere davranışı üzerinde tam kontrol gerekiyor. WebView tabanlı çözüm de bellek hedefi nedeniyle elendi.

### Süreçler

- **`mousetwist.exe`:** sürekli çalışır. Hook, çark, eylemler, tepsi.
- **`mousetwist.exe --settings`:** aynı dosyanın ayrı süreci. Yalnızca ayarlar penceresi açıkken çalışır, kapanınca belleği boşalır.

Tek `.exe` olduğu için dağıtım kolaydır ve pencerenin dosyası eksik kalamaz. Önizleme, çarkın kendi Direct2D çizeriyle resme çizilir; bu yüzden gerçek çarkla aynıdır.

İkisi yapılandırma dosyası üzerinden haberleşir. Ayar kaydedilince ana süreç dosyayı yeniden yükler; dosya hatalıysa son geçerli ayarla devam eder.

### Klasör yapısı

```
MouseTwist/
├─ crates/
│  ├─ core/        # platformdan bağımsız: geometri, durum makinesi, config, tema
│  └─ app/         # hook, çark penceresi, çizim, eylemler, tepsi
│     └─ editor/   # egui ayarlar penceresi
├─ themes/         # hazır temalar
├─ docs/
└─ .github/workflows/
```

### Çalışma akışı

```
Hook thread ──olay──> UI thread (durum makinesi, çizim) ──eylem──> Worker thread
```

- **Hook thread** yalnızca karar verir ve olayı kuyruğa atar. Windows, [geç cevap veren hook'u haber vermeden kaldırıyor](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc); bu yüzden burada çizim veya disk işi yapılmaz.
- **Durum makinesi:** `Boşta → Basıldı → Açık → YayAçık → Çalıştır | İptal`
- **Seçim:** imlecin merkeze uzaklığı katmanı, açısı dilimi belirler.
- **Program logoları** arka planda okunur ve bellekte tutulur. Okunana kadar dilimde çizgi simge durur; açılış logoları beklemez.
- **MouseTwist logosu** (`mark.rs`): altı kanatlı halka, bir kanadı turuncu. Tepside, ayarlar penceresinde ve program dosyasında aynı koddan çizilir; `build.rs` simge dosyasını derleme sırasında üretir (`winresource`, Windows SDK gerekir).

### Yapılandırma dosyası

`%APPDATA%\MouseTwist\config.toml` ilk açılışta açıklamalı olarak oluşturulur. Başka dosya için `--config <dosya>` kullanılır.

```toml
version = 1
theme = "twist"          # hazır tema veya themes klasöründeki dosyanın adı
animations = true

[trigger]
button = "x2"            # x2 | x1 | middle
hold_ms = 150
excluded_apps = []       # örnek: ["oyun.exe"]

[[slices]]               # 3-11 dilim; Ayarlar kendiliğinden eklenir
label = "Projeler"
icon = "folder"          # isteğe bağlı
action = { type = "folder", path = 'D:\Projeler' }

[[slices]]
label = "Kaydet"
action = { type = "hotkey", keys = "Ctrl+S" }
```

Eylemler: `app`, `file`, `folder`, `url`, `hotkey`, `media`, `system`, `text`, `command`, `group`. `trigger.mode` "hold" veya "click" olur, `tabs` dış yaydaki sekmeleri seçer. Çarktan veya ayarlar penceresinden yapılan değişiklik dosyaya yazılır; açıklamalar korunur. Bilinmeyen alanlar hata sayılır, böylece yazım yanlışı sessizce geçmez.

`excluded_apps` listesindeki programlardan biri öndeyken tuşa dokunulmaz. Karar, tuşa basıldığı anda öndeki pencerenin programına bakılarak verilir.

Dosyasından başlatılamayan programlar ve Microsoft Store uygulamaları `path = 'shell:AppsFolder\<uygulama kimliği>'` olarak yazılır; uygulama listesi bunu kendisi yapar. Bunların parametresi, sabitli dosyası ve dış yay sekmeleri olmaz.

Metinler ve komutlar dosyada açık durur; şifre yazılmamalıdır.

Sonra eklenecek alan: dilim rengi.

## 4. Riskler

| Risk | Çözüm |
|---|---|
| Hook'un sessizce kaldırılması | Hook'u hafif tutmak, periyodik olarak yeniden kurmak |
| Yönetici olarak çalışan pencerelerde tuşun algılanmaması | Belgelemek; isteğe bağlı "yönetici olarak çalıştır" seçeneği |
| Oyunlarda istenmeden açılma | Hariç tutma listesi (v0.5); tam ekranda otomatik duraklatma sonra |
| Ekran kenarında çarkın taşması | Çark merkezini içeri kaydırmak, seçimi yeni merkeze göre hesaplamak, imleç 8 px oynamadan seçim yapmamak |
| Farklı DPI'lı çoklu monitör | Per-Monitor V2 DPI, ölçüleri imlecin olduğu monitöre göre hesaplamak |
| İmzasız `.exe` için SmartScreen veya antivirüs uyarısı | Açık kaynak derleme, SHA-256 özetleri, `winget` paketi |
| İçe aktarılan ayarda zararlı komut | Komut içeren dilimleri kapalı getirip kullanıcıya onaylatmak |

## 5. Yol haritası

| Aşama | İçerik | Bitti sayılma ölçütü |
|---|---|---|
| **0. Eskiz** | Etkileşimli HTML prototip: çark, dış yay, 5 tema | Görünüm ve his onaylandı |
| **1. Teknik deneme** | Yan tuşla saydam çark açma | Menü 50 ms içinde görünüyor, kısa basış normal çalışıyor |
| **2. v0.1** | Dilimler, uygulama/dosya/klasör/kısayol, config, tepsi | Günlük kullanılabiliyor |
| **3. v0.2** | Dış yay, Ayarlar sekmeleri, "Tıkla" modu, medya ve sistem eylemleri | Dosya sekmeleri iki modda da çalışıyor |
| **4. v0.3** | Ayarlar penceresi, sürükle-bırak | Dosya elle düzenlenmeden her şey ayarlanıyor |
| **5. v0.4** | Tema sistemi, animasyonlar | 5 tema hazır, kullanıcı teması yüklenebiliyor |
| **6. v0.5** | Metin ve komut eylemleri, hariç tutulan uygulamalar | Oyunda kapalı kalıyor, komut çalışıyor |
| **7. v1.0** | Kurulum paketi, belgeler, `winget` | Temiz bir Windows'ta sorunsuz kuruluyor |

Fikirler, önem sırasıyla:

1. **Uygulamaya göre çark:** Blender öndeyken Blender kısayolları, tarayıcıda sekme işlemleri.
2. **Çevirerek ayar:** ses diliminin üstünde tekerleği çevirince ses değişsin.
3. **Zincir:** tek dilim birkaç işi sırayla yapsın.
4. **Pencere yerleştirme:** sola, sağa yasla, öbür ekrana gönder.
5. **Pano geçmişi:** son kopyalananlar dış yayda.
6. Ayarları içe ve dışa aktarma, çoklu çark, kullanıcı tema galerisi.

### Teknik deneme sonucu

Simüle edilmiş yan tuşla, %125 ölçekli tek monitörde ölçüldü:

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Açılış (150 ms bekleme sonrası, ekranda görünene kadar) | 50 ms | 5-16 ms |
| Kısa basış | Tuş normal çalışır | Çalışıyor |
| Boşta CPU | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM (çalışma kümesi) | 30 MB altı | Onyx 29 MB, Twist 39 MB |

Twist RAM hedefini aşıyordu; v0.1 içinde çözüldü.

Denenmeyenler: gerçek yan tuş, ikinci monitör, tam ekran oyun, yönetici penceresi, uyku sonrası.

### v0.1 sonucu

Dilimler uygulama, dosya, klasör, web adresi ve kısayol çalıştırıyor. Ayar dosyası kaydedilince çark yenileniyor; hatalı dosyada bildirim çıkıyor ve son geçerli ayar kullanılıyor. Tepsi menüsü: Ayarlar, Duraklat, Çıkış.

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Açılış (bekleme sonrası) | 50 ms | 5-16 ms |
| Boşta CPU | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM, çark bir kez açıldıktan sonra | 30 MB altı | Onyx 27 MB, Twist 28 MB |

Eksikler: tam ekranda otomatik duraklatma, hariç tutulan uygulamalar, uygulamaların kendi ikonları.

### v0.2 sonucu

Dış yay basılı tut ve tıkla modlarında çalışıyor. Yay, dilimin dış kenarının ortasına hizalanır; Twist temasında bu, kanadın ucudur.

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Açılış (bekleme sonrası) | 50 ms | 6-17 ms |
| Boşta CPU | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM, çark bir kez açıldıktan sonra | 30 MB altı | 27-28 MB |

Bilgisayar meşgulken açılış bir ölçümde 41 ms'ye çıktı.

Denenmeyenler: "Yönetici olarak aç", "Kilitle" ve "Masaüstünü göster" eylemleri; ayrıca teknik denemedeki liste.

### v0.3 sonucu

Ayarlar penceresi, çarkta ve grupta sürükleyerek sıralama, dosya/klasör/uygulama bırakarak dilim ekleme ve geri alma çalışıyor.

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Çarkın açılışı (bekleme sonrası) | 50 ms | 7-20 ms |
| Boşta CPU | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM, çark bir kez açıldıktan sonra | 30 MB altı | 28,5-32 MB (sınırda; özel bellek 12-14 MB) |
| Ayarlar penceresinin açılışı | - | yaklaşık 0,25 saniye |
| Ayarlar penceresinin RAM'i | - | 122-126 MB, kapanınca boşalır |

Çok kullanımdan sonra çark sürecinin çalışma kümesi bir ölçümde 40 MB oldu. Pencere kütüphanesi aynı `.exe` içinde olduğu için dosya 5,2 MB'a çıktı.

Denenmeyenler: ayarlar penceresindeki "Windows ile başlat" kutusu (kayıt defteri kodu ayrı testle denendi), `.lnk` ve `.url` dosyalarını fareyle bırakmak, %100 dışındaki ölçeklerde ikinci monitör, uzun süreli kullanım.

### v0.4 sonucu

Beş hazır tema, kullanıcı temaları, tema düzenleme sayfası, canlı yenileme ve animasyonlar çalışıyor.

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Çarkın açılışı (bekleme sonrası) | 50 ms | 7-14 ms |
| Glass temasında açılış | 50 ms | 24-43 ms |
| Program başladıktan sonraki ilk açılış | - | 35-51 ms, Glass'ta 75 ms |
| Boşta CPU, animasyon bittikten sonra | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM, çark bir kez açıldıktan sonra | 30 MB altı | 30-37 MB (hedefin biraz üstünde; özel bellek 18-22 MB) |
| Ayarlar penceresinin RAM'i | - | 164-217 MB (v0.3: 122-126 MB), kapanınca boşalır |

Çok kullanımdan sonra çark sürecinin çalışma kümesi 42 MB oldu. Dosya 5,4 MB.

Pencere testleri gizli bir Windows masaüstünde, imlece ve odağa dokunmadan çalıştırılabiliyor.

Denenmeyenler: kısayol yakalama ve dosya seçme penceresi (bu sürümde yeniden denenmedi), Windows'un "Animasyon efektleri" kapalıyken açılış, tema dosyasını "İçe aktar" penceresinden seçmek, ikinci monitörde Glass; ayrıca önceki sürümlerdeki listeler.

### v0.5 sonucu

Metin ve komut eylemleri ile hariç tutulan uygulamalar eklendi. Testler gizli masaüstünde, imlece dokunmadan yapıldı.

| Ölçüm | Hedef | Sonuç |
|---|---|---|
| Çarkın açılışı (gizli masaüstünde) | 50 ms | 9-26 ms; ilk açılış 174 ms, Glass'a geçince ilk açılış 72 ms |
| Hariç tutma denetimi | Fark edilmez | Basma ve bırakma birlikte 0,4 ms |
| Boşta CPU | %0 civarı | 2 saniyede 0 ms |
| Boşta RAM | 30 MB altı | 30-33 MB (hedefin biraz üstünde) |

Uygulama eklerken yüklü programlar listeleniyor. Liste Windows'un başlat menüsünden okunur; web sayfaları, belgeler ve kaldırma programları gösterilmez. Arama büyük-küçük harf ve Türkçe harf ayırmaz ("isik", "Işık"ı bulur). Bu bilgisayarda liste yaklaşık 0,2 saniyede geliyor; simgeler arka planda ekleniyor.

Ayarlar penceresinde ekleme bir menüde saklıydı ve kullanıcı denemesinde bulunamadı. Menünün yerini seçenek listesi ve sürekli görünen "Çarka ekle" düğmesi aldı. Web sitesi eklerken adres sorulur, dilimin adı adresten çıkarılır.

Pencerenin görünümü yenilendi: koyu ve nötr yüzeyler, tek vurgu rengi, küçük çark resimleriyle tema seçimi, seçili tuşu gösteren mouse çizimi. Paper ve Terminal temaları kaldırıldı; Twist, Onyx ve Glass kaldı.

Program logoları eklendi. Sekiz gerçek programla açılış süresi değişmedi (ilk açılış dışında 5-13 ms); logoları okuyan Windows bileşenleri boştaki özel belleği yaklaşık 12 MB artırıyor (hata ayıklama derlemesinde 18 MB yerine 30 MB).

Windows 11 yeni programların tepsi simgesini ^ okunun içine saklıyor ve bunu değiştirecek bir işlev sunmuyor. Genel sayfasındaki "Simgeyi saatin yanında göster" anahtarı, Windows'un kendi ayar sayfasının yazdığı kayıt değerini değiştirir (`taskbar.rs`). Windows simgeyi tanımıyorsa anahtar görünmez.

Denenmeyenler: yeni simgenin gerçek görev çubuğundaki görünümü ve açık/koyu geçişi, listeden seçilen bir Store uygulamasının çarktan gerçekten açılması (testte Windows'un adı tanıdığına bakıldı), metnin gerçek bir pencereye yazılması (testler gizli masaüstünde koşuyor, oradan başka pencereye tuş gönderilemiyor), gerçek bir oyunda ve gerçek yan tuşla hariç tutma, "Dosyadan seç" penceresi.

## 6. Test

- **Birim testleri (`core`):** açıdan dilime çeviri, yay sınırları, sekme yerleri, ekran kenarı kaydırma, durum geçişleri, config okuma ve yazma.
- **Elle kontrol listesi:** %100/%150/%200 DPI, iki monitör, tam ekran uygulama, yönetici penceresi, uyku sonrası.
- **Ölçüm:** açılış süresi, boşta CPU ve RAM.

## 7. GitHub

- Lisans: MIT.
- README İngilizce, ayrıca `README.tr.md`. En üstte kısa bir kullanım GIF'i.
- CI: her push'ta `cargo fmt --check`, `clippy`, `test`.
- `v*` etiketi atılınca otomatik derleme ve sürüm yayını.
- Proje klasörü OneDrive içinde olduğu için derleme çıktısı (`target/`) OneDrive dışına yönlendirilecek; yoksa gigabaytlarca geçici dosya senkronize olur.

## 8. Varsayılan kabul edilen kararlar

Eskizden sonra değiştirilebilir:

1. Yalnızca Windows 10/11.
2. Tetikleyici yan tuş, mod "basılı tut".
3. 8 dilim, dış yayda en fazla 4 sekme.
4. İlk tema "Twist".
5. MIT lisansı.
