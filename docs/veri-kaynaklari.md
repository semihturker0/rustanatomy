# Veri kaynakları

Hangi 3D veri ve terim nereden alınır, lisansı ne. Durum: adresler 6 Aralık 2026'da
kaynak sayfalarından okundu; BodyParts3D dosyaları aynı gün indirilip incelendi (bkz. 1.1).

## 1. BodyParts3D 4.0 (ana kaynak)

- Lisans: **CC BY 4.0** (2025'ten beri; eski sürümler CC BY-SA 2.1 JP idi; yalnızca 4.0 kullan).
- Kimlik: `concept id` = **FMA** (Foundational Model of Anatomy) kimliği, `representation id` = 3D gösterim.
- OBJ dosya adı = **element file id** (`FJ...`), representation id (`BP...`) değil. Ayrıntı: 1.1.
- İsimler yalnızca **İngilizce**.
- **Tek bir erkek beden.** Kadın üreme organı yok (uterus, ovaryum, vajina, meme: 0 kayıt;
  testis, prostat, penis var; 7 Ara 2026'da parts list'ten sayıldı). Kadın anatomisi için ek
  kaynak gerekir (aday: Human Reference Atlas, bkz. 3.1).

| Dosya | Boyut | Ne işe yarar |
|---|---|---|
| `isa_BP3D_4.0_obj_99.zip` | 136 MB | IS-A ağacı, OBJ (%99 poligon azaltılmış, ~2234 dosya) |
| `partof_BP3D_4.0_obj_99.zip` | 62 MB | PART-OF ağacı, OBJ |
| `isa_parts_list_e.txt` / `partof_parts_list_e.txt` | 126 / 58 KB | concept id, representation id, İngilizce ad |
| `isa_inclusion_relation_list.txt` / `partof_inclusion_relation_list.txt` | 203 / 90 KB | ebeveyn-çocuk ilişkisi (sistem ağacı buradan) |
| `isa_element_parts.txt` / `partof_element_parts.txt` | 1.1 MB / 654 KB | bileşik organ -> hangi OBJ parçaları |

Taban adres: `https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST/`
README: `https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST/README_e.html`

### 1.1 Dosya biçimleri (6 Ara 2026'da dosyalara bakılarak doğrulandı)

Tüm `.txt` dosyaları: ASCII, **sekme ile ayrılmış**, LF satır sonu, ilk satır başlık.

| Dosya | Sütunlar | Satır (başlık hariç) |
|---|---|---|
| `*_parts_list_e.txt` | `concept id` · `representation id` · `en` | partof 1368, isa 2905 |
| `*_inclusion_relation_list.txt` | `parent id` · `parent name` · `child id` · `child name` | partof 1367, isa 2904 |
| `*_element_parts.txt` | `concept id` · `name` · `element file id` | partof 17943 |

Örnek: `FMA3734	BP10374	aorta` · `FMA3734	aorta	FMA3736	ascending aorta` · `FMA3734	aorta	FJ1931`

**Zip içeriği:**
- Tek klasör: `partof_BP3D_4.0_obj_99/` (1258 OBJ, açılınca 217 MB), `isa_BP3D_4.0_obj_99/` (2234 OBJ, 479 MB).
- Ad deseni: `FJ<sayı>.obj` veya `FJ<sayı>M.obj` (regex `^FJ[0-9]+M?\.obj$`; istisna yok).
- `M` eki: sol taraf parçası (ör. `FJ1423` right iliotibial tract, `FJ1423M` left). Ayna olduğu
  sınır kutularından çıkarım; README'de yazmıyor.
- partof OBJ'lerinin **hepsi** isa zip'inde de var ve geometri aynı (3 örnekte yorum dışı içerik
  1258 OBJ'nin tamamında yorum dışı içerik bayt bayt eşit). Yani isa zip'i partof'u kapsar;
  `fetch-data.sh` artık partof zip'ini indirmiyor.
- Her `*_element_parts.txt` ile kendi zip'i birebir eşleşir (partof: 1258 = 1258).

**Kavram - OBJ ilişkisi (isa zip, 2234 OBJ):** `Concept ID` tekil değil; 1659 kavramdan 231'i
birden çok OBJ'den oluşur (en çok 17). 17 OBJ'nin başlığında Concept ID, Representation ID ve ad
**boş** (`FJ1450`, `FJ1451` ...); kavramları `isa_element_parts`'ta onları içeren en dar kavramdan alınır.
Tüm yüzler üçgen, `f a//a b//b c//c` (konum ve normal indeksi aynı). Toplam 6 681 030 üçgen;
en büyük dosya `FJ2810` (skin) 102 467 köşe.

**OBJ içeriği:** 14 satırlık `#` başlığı, ardından `v`, `vn`, `f`, bir `g`, bir `usemtl`. Birim mm.
Başlıkta: `File ID`, `Representation ID`, `Build-up logic`, `Concept ID`, `English name`,
`Bounds(mm): (x,y,z)-(x,y,z)`, `Volume(cm3)`. Sınır kutusu buradan okunabilir.

### 1.2 Ağaç yapısı ve sistem eşlemesi (önemli)

- `inclusion_relation` **tek ebeveynli bir ağaç** (çoklu ebeveyn yok). partof kökü
  `FMA20394 human body`, isa kökü `FMA62955 anatomical entity`.
- `element_parts` ise FMA'nın **çok ebeveynli** yapısını yansıtır: her kavram için tüm alt OBJ'leri
  (geçişli) listeler. Örn. `FJ3153` (sternum parçası) hem `skeletal system` hem `thorax` hem
  `chest wall` altında geçer. `human body` 1258 OBJ'nin hepsini içerir.
- Sonuç: **Sistem ataması inclusion ağacından değil, `element_parts`'tan yapılmalı**
  (OBJ -> "bu OBJ'yi içeren kök kavram var mı").
- partof'ta `human body`'nin çocukları sistemler ve bölgeleri karışık içerir (head, right lower
  limb, body proper, nervous system ...).
- partof `FMA23881 skeletal system` yalnız 138 OBJ içerir ve **uzun kemikleri içermez** (femur,
  humerus, tibia yalnız uzuv dallarında); ayrıca `skull` altında göz küresi, lens, gözyaşı bezi var.
- isa `FMA5018 bone organ` 203 OBJ içerir; femur, humerus, patella, frontal, mandibula, hyoid dahil.
  Bunların 199'u partof zip'inde de var.

**Öneri (eski önerinin yerine):** Sistemleri isa + partof `element_parts` birlikte belirlesin;
iskelet için isa `bone organ`. Geometri için yalnız isa zip'i yeter.

## 2. Terimler (en / ja / tr)

| Dil | Kaynak | Durum |
|---|---|---|
| İngilizce | BodyParts3D parts list | hazır |
| Japonca | Aday: BodyParts3D Japonca sitesi (`/jp/bodyparts3d/`), Anatomography; ya da TA2 (Terminologia Anatomica 2) | **doğrulanmadı**, lisansı da bakılmalı |
| Türkçe | Aday: Türk Anatomi ve Klinik Anatomi Derneği terim listeleri, ders kitapları; elle derleme | **kaynak yok**; arkadaşların katkısıyla doldurulacak |
| Latince (ileride) | TA2 | sonra |

Terimler FMA kimliğine bağlanır; bkz. `data/terms/README.md`.

## 3. Sonra eklenebilecekler

| Kaynak | İçerik | Lisans | Not |
|---|---|---|---|
| Human Reference Atlas (NIH HuBMAP), CCF 3D Reference Library | ayrıntılı organlar, hazır GLB | CC BY 4.0 | `https://hubmapconsortium.github.io/ccf/pages/ccf-3d-reference-library.html` |
| Z-Anatomy | BodyParts3D'nin düzeltilmiş hâli, .blend | CC BY-SA 4.0; iç kulak (CC BY-NC-SA) ve böbrek (CC BY-NC) **ticari olmayan** | SA: türetilen dosyalar da CC BY-SA olur; NC parçaları ayrı tut |
| Open Anatomy (SPL atlasları) | beyin, karın, diz, baş-boyun | 3D Slicer License, bölüm B (metni okunmadı) | bölge modülü olarak |

### 3.1 Human Reference Atlas (HRA) incelemesi (7 Ara 2026)

Kaynak: ccf-3d-reference-library sayfası, `github.com/hubmapconsortium/ccf-releases` (v1.2, Haziran 2022),
4 örnek GLB indirilip içine bakıldı (VH_F_Uterus, VH_F_Ovary_L, VH_F_Pelvis, VH_M_Pelvis).

- Lisans **CC BY 4.0**. Atıf için sayfadaki sürüm alıntısı istenir (Browne vd. 2022, v1.2).
- Kaynak beden: Visible Human Project kadını (59 y, 171 cm) ve erkeği; **BodyParts3D'den farklı kişiler**.
- Kadın organları var: uterus, ovaryum (sol/sağ), fallop tüpü (sol/sağ), plasenta. **Meme ve vajina yok.**
  Kadın iskeleti yalnız pelvis ve diz; tam kadın iskeleti yok.
- Dosyalar organ başına GLB (VH_F_* / VH_M_*), Maya + babylon.js çıktısı. Ölçülen: uterus 37 bin üçgen
  (0,9 MB), pelvis 87 bin (1,6 MB), sol ovaryum 424 üçgen. Hepsi bir arada: VH_F_United.glb.zip 65 MB.
- Düğüm `extras`'ında ontoloji kimliği var: bazen **FMA** (ör. sol ovaryum FMA:7214), bazen **UBERON**.
  Bizim FMA anahtarımızla kısmen eşleşir; UBERON -> FMA eşlemesi gerekir.
- Birim metre gibi, ama örnek organlar ortak bir beden konumunda değil (pelvis Y 0,04-0,14 m).
  Organ başına yerel koordinat; United dosyasının ortak çerçevede olup olmadığı doğrulanmadı.

Sonuç: BodyParts3D erkek bedenine kadın organı "takmak" anatomik olarak yanlış olur (farklı beden,
ortak koordinat yok). Uygun kullanım: ayrı bir **"kadın organları"** görünümü (organları tek tek
inceleme), BodyParts3D bedeninden bağımsız.

### 3.2 Tam kadın beden araştırması (7 Ara 2026)

Açık lisanslı (yeniden dağıtılabilir) tam kadın iskelet + kas seti bulunamadı.
- Kullanılabilir: HRA kadın (CC BY 4.0; API 45 kadın organı, meme bezi dahil, kas/tam iskelet yok;
  `https://apps.humanatlas.io/api/v1/reference-organs`, ölçüler mm, yerleşim alanı yok);
  Andreassen vd. 2023 VHF alt ekstremite (CC BY 4.0; `https://digitalcommons.du.edu/visiblehuman/1`;
  15 kemik, 76 kas, sağ/sol ayrı; STL birimi yazmıyor, kenar uzunlukları mm).
- Engelli: ICRP 145 kadın fantomu (telif izni gerekir; kaslar 4 bloğa birleşik), IT'IS "Ella"
  (tescilli), XCAT (lisanslı), Visible Korean kadın (lisans belirtilmemiş), ticari heykel modeller.
- Emsal: github.com/slorksmo/Human-Atlas (CC BY) aynı kurguyu yapmış (HRA + Andreassen + BP3D kemikleri).

### 3.3 HRA güncel kadın seti: dosyalara bakılarak doğrulananlar (7 Ara 2026)

`data/raw/hra-female`, 44 GLB (plasenta bilerek yok), `scripts/fetch-data.sh` ile. Okuyucu: `anatomy-prep/src/hra.rs`.
- Hepsi ortak beden çerçevesinde: metre, Y yukarı, +Z ön, orijin pelviste (deri Y -0,79..0,87 m).
  v1.2'deki "organ başına yerel koordinat" gözlemi bu sette geçerli değil.
- Toplam ~7,4 milyon üçgen; ağır dosyalar: ağız 1,6 M, beyin 656 bin, diskler 605 bin, sağ meme bezi 585 bin,
  her göz 347 bin. Sadeleştirme sistem başına 500 bin bütçeye indirir; hepsi < 25 MB.
- Düğüm dönüşümü yalnız omentum ve epiploik ek dosyalarında (öteleme + ölçek 1,43). Uygulanınca omentum
  ince bağırsağın önüne oturur, uygulanmazsa karaciğer arkasında kalır: **uygulanır**.
- Aynı düğüm iki dosyada: `VH_F_renal_pelvis_L/R` hem renal-pelvis hem ureter dosyasında, mesh birebir aynı
  (tek kopya tutulur; farklı olsaydı okuma durur). Grup düğümleri de yinelenir (`VH_F_urinary_system` vb.).
- Pelvis kompakt ve süngerimsi kemik katmanlarını ayrı mesh olarak içerir; ikisi de tutulur (iç katman
  Gizle / X-ray ile görülür).
- Tek BIN tampon, u16/u32 indeks, yalnız üçgen; 1040 düğüm, 873 mesh.

### 3.4 VHF alt ekstremite (Andreassen vd. 2022): dosyalara bakılarak doğrulananlar (7 Ara 2026)

`data/raw/vhf-legs/final-stl.zip` (elle indirildi: site Cloudflare korumalı). Okuyucu: `stl.rs`, `vhf.rs`.
- 128 STL + README.txt (lisans CC BY 4.0, alıntılar: docs/lisans-atif.md). Sol: 15 kemik, 8 kıkırdak, 4 bağ, 38 kas;
  sağ: 13 kemik (sakrum, koksiks yalnız solda), 8 kıkırdak, 4 bağ, 38 kas.
- 126 binary STL (MATLAB stlwrite), 2 ASCII (sağ biceps femoris uzun/kısa baş, MeshLab). Köşeler paylaşılmaz.
- mm, RAS (+X kişinin sağı, +Y ön, +Z yukarı). Femur ~417 mm.
- Ad tutarsızlıkları (sağda `BicepsFemorisLongHead`, `QuadratisFemoris`, `Semitendonosus`; iki tarafta `Illiacus`,
  `Calcaneous`) tek yazıma çevrilir (`vhf::canonical`). `Phalanges` metatarsları da içeriyor (sınır kutusu orta
  ayağa uzanıyor; ayrı metatars dosyası yok).
- HRA ile aynı kadın: kemik kemiğe ICP'de ölçek ~1,00 (femur 1,002, tibia 1,017/1,001), RMS 2,2-3 mm.
  Ama HRA bacakları duruşça farklı: segmentler pelvise göre 8-13° dönmüş (yalnız pelvise hizalanınca femur
  ortanca 9-11 mm, %90 30-35 mm uzakta kalıyordu).

### 3.5 BoneHub VHF tam iskelet: dosyalara bakılarak doğrulananlar (7 Ara 2026)

`data/raw/bonehub-female/<BÖLGE>/<KEMİK>.stl` (143 dosya, 290 MB; `scripts/fetch-data.sh`, sürüm sabit). Okuyucu `bonehub.rs`.
- Binary STL (Rhino), mm, **LPS** (+X sol, +Y arka, +Z yukarı); Andreassen setiyle aynı BT (z aralıkları aynı).
- 6 lomber omur (L6) gerçek: README ve HRA diskleri (24 disk, C2-C3'ten L6-S1'e) doğruluyor.
- Kaynakta eksik: dirsek bölgesi (BT'nin dairesel görüş alanı dışına taşan dilim; humerus, radius, ulna, bkz. 3.7), hyoid ve kostal
  kıkırdaklar (BT'den çıkarıldı, 3.7);
  kafatası 2 parça (kafatası+maksilla, mandibula); parmak falanksları parmak başına tek parça; sakrum koksiksi içerir.
- HRA gövdesi BT'ye göre yukarı doğru artan duruş farkıyla modellenmiş: pelvise hizalıyken HRA diskleri omurlardan
  bel 1-3, sırt 2-7, boyun 10-15 mm, sternum 13-17 mm uzakta. Bu yüzden omur başına hizalama (çevredeki 4 disk):
  disk rms 0,4-0,9 mm; sternum 1,5 mm.
- Ücretsiz kadın kas verisi araştırması (7 Ara 2026, geniş tarama): açık lisanslı kadın üst gövde kas seti yok
  (adaylar NC lisanslı, ticari ya da yalnız birkaç kas). Ayrıntı ve bağlantılar oturum özetinde; en yakın yollar
  MuscleMap (lisansı doğrulanmadı) ve VHF kesitlerini kendimiz segmente etmek.

### 3.6 Eksik veri taraması (12 Ara 2026)

Amaç: kadın bedenindeki eksikler için açık lisanslı veri. Tarama 5 kaynak alanında yapıldı (Türkçe, İngilizce,
Latince, Japonca kaynaklar ve veri setleri); yalnız sayfa okundu, hiçbir şey indirilmedi. Durum etiketleri:
**birebir okundu** = lisans metni kaynağın kendi sayfasında okundu (aşağıda alıntı); **tarama** = taramada
görüldü, lisans birebir okunmadı, kullanmadan önce okunacak.

Eksikler: G1 kadın üst gövde kasları, G2 karın duvarı kasları, G3 dirsek/hyoid/kostal kıkırdak, G4 kas lif yönü,
G5 kas yapışma yerleri ve sütürler, G6 doku görünüşü, G7 terimler (tr/ja/la), G8 kadına özgü doğruluk kaynakları,
G9 araçlar.

**Birebir okunan lisanslar (12 Ara 2026):**
- Andreassen vd., Visible Human Female (`https://digitalcommons.du.edu/visiblehuman/1/`, DOI 10.56902/COB.vh.2022.1):
  "This work is licensed under a Creative Commons Attribution 4.0 International License". Lisans sayfanın tamamı
  için tek; indirilebilir öğeler: hizalı kriyosekşın DICOM (463 MB), hizalı BT DICOM (302 MB; "CT scans are full
  scans going from the head-to-toes"), hizalı görüntüler .mat/.tif (1,5 GB), segmentasyon maskeleri (MHD, .mat/.tif,
  3D Slicer; 1,3-2,6 GB), ham/yumuşatılmış/son STL (506/173/88 MB), metaveri. Kriyosekşın görüntülerinin kapsamı
  (baştan ayağa mı, çözünürlük) sayfada yazmıyor: doğrulanmadı. Sayfa yeni geometri katkısını açıkça davet ediyor:
  "Adding new geometries is encouraged and can be added to the dataset by contacting the authors."
- NLM Visible Human Project ham verisi (`https://www.nlm.nih.gov/research/visible/getting_data.html`): "As of July
  2019, the NLM Data License has been replaced by Terms and Conditions. No registration is required". Şartlar
  (`https://www.nlm.nih.gov/databases/download/terms_and_conditions.html`, son gözden geçirme 21 Mayıs 2019):
  kaynak olarak "Courtesy of the U.S. National Library of Medicine" ibaresi açık ve görünür biçimde yazılır;
  NLM'nin onayı ima edilmez; yeniden dağıtan, verinin en güncel sürümünü tutar ya da güncel olmadığını açıkça
  belirtir. Türev ürünü yasaklayan madde yok. CC lisansı değil; türev mesh'i CC BY ile dağıtmanın bu şartlarla
  çelişmediği yorumumuzdur, hukuki görüş değildir (danışmana sorulacak). Kadın verisi ~40 GB, 0,33 mm küp voksel,
  BT 1 mm, PNG önerilir.
  NLM telif politikası (`https://www.nlm.nih.gov/web_policies.html`, "Copyright"): "Works produced by the U.S.
  government are not subject to copyright protection in the United States. [...] Please acknowledge NLM as the
  source of the information by including the phrase “Courtesy of the National Library of Medicine” or “Source:
  National Library of Medicine.”" VHP görüntüleri sözleşmeli bir üniversitede (Colorado) üretildiği için "devlet
  eseri" sayılıp sayılmadığı doğrulanmadı; IDC sayfası "public-domain library", data.gov kaydı ODbL diyor
  (ikisi de birebir okunmadı). Her durumda atıf ibaresi yazılır.
- **Not:** HRA, Andreassen ve BoneHub verileri Visible Human Project'ten türetildiği için NLM ibaresi
  `docs/lisans-atif.md`'de olmalı; henüz yok.

**Eksik başına en iyi adaylar (tarama):**

| Eksik | Aday | Lisans (tarama) | Not |
|---|---|---|---|
| G1, G2, G3 | Andreassen hizalı BT/kriyosekşın + TotalSegmentator açık görevleri (`head_muscles`, `headneck_muscles`, `abdominal_muscles`, `total`) ya da MuscleMap | veri CC BY 4.0 (birebir okundu); TotalSegmentator kodu Apache-2.0; MuscleMap kodu MIT, ağırlıkları okunmadı | hazır kadın üst gövde kas seti yok; aynı kadından kendimiz segmente ederiz; Python/PyTorch gerekir |
| G2 | TotalSegmentator `abdominal_muscles` (rectus abdominis, dış/iç oblik, T4-L4) | Apache-2.0 | transversus abdominis yok; kalite ölçülmedi |
| G4 | açık 3B lif verisi yok; Ward 2009, Charles 2019 (DTI) tabloları | olgu, atıfla | araştırma konusu |
| G5 | Zenodo 3685622 el/omuz kas yapışma geometrisi | CC BY 4.0 | kısmi |
| G6 | Andreassen hizalı kriyosekşın görüntüleri (gerçek doku rengi); ambientCG, Poly Haven (CC0, anatomi dokusu yok) | CC BY 4.0 / CC0 | |
| G7 | Wikidata (FMA'lı 79.024 öğe; etiket la 2.015, ja 3.936, tr 1.164); BodyParts3D `isa_parts_list.txt` / `partof_parts_list.txt` (en, kanji, kana) | CC0 / CC BY 4.0 | Türkçe zayıf; karşılığı olmayan ja satırlarında İngilizce kopya var |
| G8 | Janssen 2000, Audenaert 2019, Türk örneklemli 3B BT pelvis çalışmaları, JAEA JPF fantomu (MIT) | yalnız atıf / referans | hoca incelemesi için |

**Kullanılamayanlar (tarama):** OrganUI muscles-3d (BodyParts3D 3.0 türevi, CC BY-SA 2.1 JP, yeni geometri yok);
TA2/FIPAT (CC BY-ND; yalnız atıf); TotalSegmentator MR veri seti, AbdomenAtlas, TLEM 2.0 (NC); CADS (kaynağa göre
karma, NC dahil); TotalSegmentator lisanslı görevleri (`thigh_shoulder_muscles`, `tissue_types` vb.); NICT
Taro/Hanako (sözleşme); JF-103 voksel (lisans yok); 解剖学用語 13版, TDK terim bankası (telif); SPL/Open Anatomy
(3D Slicer lisansı); SAROS (lisans uygun ama kaslar tek etiket); OpenSkeleton (CC BY-NC-ND).

**Açık doğrulamalar:** MuscleMap ağırlık lisansı; FMA ontoloji lisansı; BodyParts3D ja dosyasında gerçek Japonca
satır sayısı; Wikidata tr/ja etiketlerinin kaynağı; kadavra (VHF) ve hasta BT verisi için etik görüşü (danışman).

**2. ve 3. tarama turu (12 Ara 2026; veri depoları, 3B arşivler, tıbbi görüntü arşivleri, kod platformları,
hibeler; 3. turda engellenen siteler `veri-erisim-mcp` aracıyla API'ler üzerinden yeniden denendi):**

- **G1/G2 sonucu:** açık lisanslı (CC0/CC BY), taramaya dayalı bir kadın üst gövde ya da karın duvarı kas seti
  hiçbir alanda bulunamadı. NIH hibe çıktıları (U01AR072989 Andreassen/Shelburne, R01AR073831 Damon; RePORTER
  API, 39 yayın) gövde, üst ekstremite ya da tüm vücut DTI verisi yayımlamamış. Yol: Andreassen hizalı BT ve
  kriyosekşından kendi segmentasyonumuz.
- Kadın referansları (tarama): TotalSegmentator'dan üretilmiş 4 kadın gövde GLB'si (`codepawl/ct-anatomy-glb`,
  CC BY 4.0, kaslar kaba gruplar); kadın pelvik taban kas kompleksi istatistiksel şekil modeli (Mendeley
  `75vnsc24wk`, 48 kadın, CC BY 4.0); Çin Visible Human anal sfinkter 3B (figshare 1519992, 4 kadın, CC BY 4.0);
  Multimodal-HC (Hugging Face `DEPICT-RH/Multimodal-HC`, 100 sağlıklı kişi tüm vücut BT/MR, CC BY 4.0; etiketler
  otomatik TotalSegmentator çıktısı, ham DICOM sözleşmeyle kısıtlı).
- G3 (tarama): skapula ve humerus STL (Zenodo 18705106, CC BY 4.0, demografi CSV'de; distal humerus doğrulanmadı);
  4. kaburga BT yüzeyleri (Zenodo 23834517, 453 kişi, 228 kadın, CC BY 4.0, LICENSE.txt okunmadı); NAKO kaburga
  kafesi şekil modeli (Zenodo 22237859, MIT etiketi); CCSeg kostal kıkırdak (CC BY-SA 4.0, 6-35 yaş). Hyoid için
  kadın kaynağı yok. Not: Hugging Face `BoneHub/visible-human-3d-models` zaten kullandığımız settir (3.5); dirsek,
  hyoid, kostal kıkırdak orada da yok.
- G4: Alvar (Zenodo 14901199; erkek, 398 kas, Laplace vektör alanıyla simüle lif yönü, CC BY-SA 4.0). Veri
  kullanılmaz; yöntem kendi CC BY mesh'lerimize Rust'ta uygulanabilir.
- G5: Havelkova vd. el/omuz kas yolları ve yapışma alanları (Zenodo 3685622, 3954024, 4485931; CC BY 4.0;
  kadavra cinsiyeti yazmıyor).
- G9 (Rust): `dicom`, `nifti`, `fast-surface-nets`, `meshopt`, `kiddo`; segmentasyon modeli ONNX olarak `ort`
  ya da `tract` ile (çalıştığı doğrulanmadı). Olgun bir Rust kayıt (registration) ya da mesh onarım crate'i yok.
- Yeni ipucu: "Datasets for acquiring 3D bone shapes: a systematic review" (J Biomech 2026,
  doi 10.1016/j.jbiomech.2026.113288), G3 için dizin.
- **Kullanılamayanlar (yeni):** ortalama kadın OpenSim modeli (Stansfield 2026, CC BY-NC); Framingham üst gövde
  modelleri (CC BY-NC); SKEL, OSSO, SMPL ailesi (ticari olmayan araştırma lisansı); FeMMe (TU Delft, "all rights
  reserved", yalnız bacak); Scan-the-World gövde/kol kasları (CC BY-NC-SA); Deakin VHF kesitleri (CC BY-NC);
  Balgrist önkol zarı (Zenodo 3725911; metaveri CC BY, açıklama yeniden dağıtımı kısıtlıyor: çelişkili);
  BodyParts3D 4.3 tam çözünürlük (CC BY-SA 2.1 JP, belgesiz uç noktalardan); NIH 3D hyoid 3DPX-000718 ve
  aksiller kemikler 3DPX-016667 (CC BY-NC-SA); OrganUI, female-atlas, open-anatomy-3d (yeni geometri yok; kadın
  kasları erkekten deforme); MeshLib (ticari olmayan lisans).
- Elle açılacaklar (otomatik erişim engelli ya da robots.txt yasak): MorphoSource; nature.com; DyABD
  (Recherche Data Gouv); OSF `svwa7` (MyoSegmenTUM lisansı).
- 3. tur, depolar ve sayfalar (12 Ara 2026, `veri-erisim-mcp` ile):
  - Tam iskelet, hyoid ve kostal kıkırdak dahil: NIH 3D `3DPX-016838` (My Segmenter, "Licensing: CC-BY"; parçalar
    016835-016837, 016807, 016808, 016813) ve onun Sketchfab türevi (`911b9df7e7834175b69b4840ea15e054`, Terrie
    Simmons-Ehrhardt; API'de CC BY 4.0; hyoid BT'den ayrıca segmente, kostal kıkırdak kaburgadan düzenlenmiş; "noai"
    etiketi var). Kaynak BT'nin kim olduğu ve cinsiyeti okunamadı (NIH 3D "Source Data Details" bölümü kapalı).
    Kadın olduğu doğrulanmadıkça G3 için yalnız referans.
  - 4. kaburga (Zenodo 23834517): LICENSE.txt birebir okundu, CC BY 4.0; 228 kadın; kıkırdak yok.
  - Alvar (Zenodo 14901199): README birebir okundu, "licensed under Creative Commons Attribution-ShareAlike 4.0
    International"; erkek; voksel başına lif yönü.
  - CCSeg kostal kıkırdak (OSF `vf87b`): OSF'de lisans tanımlı değil (node_license boş) → kullanılamaz.
  - MorphoSource API'si (robots.txt izin veriyor): insan hyoid kayıtlarının hepsi "CommercialUseNotPermitted".
  - NIH 3D: "costal cartilage" ve "female skeleton" aramaları boş; dirsek girişleri patolojik.
  - FeMMe deposu: lisans "not yet been determined" (tüm hakları saklı).
  - Hâlâ elle açılacak: Smithsonian 3D, Embodi3D, Phenome10K (Cloudflare); Mendeley Data ve SimTK aramaları
    (sonuçlar JavaScript ile, araçla yakalanamadı); NIH 3D `3DPX-016838` kaynak verisi; Zenodo 18705106 README
    (PDF) ve demografi CSV'si (1 GB zip içinde).

**4. tur (13 Ara 2026, eksikler için; yalnız sayfa/API okundu, lisanslar kaynağından):** kadın kol/ön kol/el, karın
duvarı ve pelvik taban için hazır açık 3B kas ağı bulunamadı. Uygulanabilir araçlar: MuscleMap v1.4 ağırlıkları MIT
(Zenodo 10.5281/zenodo.21929873; sırt/omuz kasları; eğitim verisinin lisansı okunmadı); TotalSegmentator'ın
Apache-2.0 görevleri `abdominal_muscles` (rectus, oblikler; T4-L4), `oculomotor_muscles`, `headneck_muscles`,
`head_muscles` (README: "less robustly"; NC olanlar kullanılamaz). İkisi de Python: kullanmadan önce kullanıcıya
sorulacak. Dil iç kasları OSF `wt9fc` CC0 1.0 (Ribeiro vd. 2025, doi 10.1038/s41597-025-05092-8; voksel). Rotator
manşet ağları ve yapışma yerleri Zenodo 14063538 CC BY 4.0 (insan örnek sayısı/cinsiyeti doğrulanmadı). Yöntem
emsali: Otake vd. MICCAI 2018 (doi 10.1007/978-3-030-00928-1_79), kriyosekşın kas şablonunu hasta
segmentasyonuna esnek kaydetme. Türkçe terimler için açık lisanslı kaynak yine yok. Benzer proje: Anatomia Turcica
(github.com/mertuil/Anatomia-Turcica, CC BY-SA; Türkçe adları "tüm hakları saklıdır").

### 3.7 İndirilen yeni veriler: dosyalara bakılarak doğrulananlar (12 Ara 2026)

Hepsi `scripts/fetch-data.sh` ile, sürüm sabit, özet kontrollü (`check`).

**Kadının tam BT'si** (`data/raw/bonehub-female-ct/02_Female.nii.gz`; kemik STL klasöründen ayrı, çünkü `bonehub::read_dir` oradaki her klasörü bölge sayar, BoneHub, CC BY 4.0, 3.5 ile aynı sürüm `9cdfccf`)
- SHA-256 `638c569c…d979`; sabit sürümdeki ve `main`'deki LFS özetiyle aynı.
- NIfTI-1, uint16 (veri türü 512), 673 x 670 x 1727 voksel, 0,723 x 0,723 x 1,0 mm, slope 1 / intercept 0
  (HU'ya dönüşüm doğrulanmadı), qform ve sform tanımlı. Kapsam 486 x 484 x 1727 mm: baştan ayağa, ama **yatay görüş
  alanı kolları almıyor** (BoneHub'da dirseğin eksik olmasının sebebi). Hyoid ve kostal kıkırdak alanın içinde.
- Kişi (`CT/metadata.json`): kadın, 59 yaş, 1,57 m, 88 kg, BMI 35,7. Kaynak: Andreassen vd.'nin hizalı BT'si.
- sform `diag(-0,7227, -0,7227, 1)`, öteleme 0: LPS mm = voksel x aralık, BoneHub STL'leriyle **aynı çerçeve**
  (13 Ara 2026, mandibula ve C2-C5 sınırları BT'deki kemiklerle çakışıyor). Ham değer HU + 1024 gibi (hava ~0,
  yumuşak doku ~1000-1100); doğrulanmadı, eşikler ham değer.
- **Hyoid** (13 Ara 2026, `anatomy-prep/src/ct.rs`): C3 hizasında, mandibulanın altında net U (gövde + iki büyük
  boynuz, eklem yerlerinde ince boşluk). Altında kireçlenmiş tiroid kıkırdağı var (z 1480-1521 mm). Ham eşik
  1250'de hyoid tek bileşen ve tiroid kıkırdağından ayrı (1150-1300 arası ayrı kalıyor; 1300'de büyük boynuz uçları
  kopuyor). Arama kutusu x 195-280, y 165-220, z 1505-1540 mm; kutunun kenarına değmeyen en büyük bileşen. Sonuç:
  48 x 35 x 21 mm, voksel hacmi 1,19 cm³, yüzey (surface nets) 1,12 cm³. Uzman tarafından doğrulanmadı.
  Bir büyük boynuzun ucunda küçük ayrı adacık (eşik 1300'de ayrı bileşen): boynuz ucu tüberkülü ya da triticeous
  kıkırdak olabilir, doğrulanmadı. Yerinde görünüm: gövde epiglotun önünde, HRA tiroidinin üst boynuzları büyük
  boynuz uçlarına uzanıyor (ekran görüntüsüyle bakıldı).
- **Kostal kıkırdaklar 1-10** (13 Ara 2026, `anatomy-prep/src/costal.rs`): ham değerler (5x5x3 voksel ortalaması,
  z 1300): kıkırdak ~1130, kalp/kan ~1050, yağ ~920; gürültü ss ~20-30. 3x3x3 ortalamadan sonra eşik 1095; kaburga,
  sternum, köprücük ve 11-12. kaburgalar voksele çevrilip 2 voksel genişletilerek dışarıda bırakılır (kemiğin kısmi
  hacim halesi). Önce her kıkırdağın orta hattı: kaburga ucundan (başa en uzak köşe) aday vokseller içinde en kısa
  yol; 1-7 sternuma, 8-10 aynı taraftaki bir üstteki kıkırdağın orta hattına. Sonra orta hatlardan yarışmalı
  büyütme (en çok 30 adım). Düz koridor denendi, alt kıkırdakların kavsini kesiyordu; serbest büyütmede 6. kıkırdak
  7-8'in iç kısmını alıyordu (orta hat bunu çözdü). 20 orta hattın hepsi hedefe vardı. Hacimler 1,3-14,8 cm³
  (en büyük 7.). Yerleştirme köşe başına karışık dönüşüm (kaburga ucunda kaburganın, hedefte sternumun ya da üstteki
  kıkırdağın); iki dönüşüm hedefte 1-10 mm ayrışıyor. FMA: 1-7 BodyParts3D, 8-10 FMA 5.1.0 (EBI OLS):
  sağ/sol 8 FMA8302/FMA8329, 9 FMA8383/FMA8410, 10 FMA8464/FMA8491. Uzman tarafından doğrulanmadı; orta hat
  boyunca sınırlar (ör. 6-7 birleşimi, kondrokostal eklem yeri) yaklaşık. 11-12 uç kıkırdakları alınmadı.

**BodyParts3D Japonca ad listeleri** (`isa_parts_list.txt`, `partof_parts_list.txt`; CC BY 4.0, DBCLS lisans sayfası
`https://dbarchive.biosciencedbc.jp/jp/bodyparts3d/lic.html`)
- UTF-8, sekme ayrımlı, 5 sütun: `concept id` (FMA), `representation id`, `en`, `kanji`, `kana`. Eşanlamlılar `;`, bazen `|` ile.
- isa: 2905 kavram, **747'sinde gerçek Japonca** (kanji sütununda Japon karakteri); partof: 1368 kavramın 297'si.
  Karşılığı olmayan satırlarda kanji/kana sütununa İngilizce ad kopyalanmış: bu satırlar Japonca sayılmaz.
- İki liste birleşince 885 FMA kavramında gerçek Japonca var (isa önce; aynı FMA iki listede ise isa kazanır).
- Kullanım (13 Ara 2026, `anatomy-prep/src/ja.rs`): ana ad ilk kanji adı; diğer kanji adları ve kana okunuşlar
  eş anlamlı (arama). Sıra: `data/terms/ja.tsv` (elle) > aynı FMA (255 parça) > aynı İngilizce ad (124; BoneHub,
  HRA, VHF parçaları) > "left/right X" için 左/右 + X'in Japoncası (**1053, türetildi; kaynakta yok**).
  Toplam 1432 parça / grup; 1677 parçada Japonca yok. Türetilenler ve kapsam bir Japonca bilene gösterilmeli
  (doğrulanmadı). Kaynakta hatalı eş anlamlı var (ör. "kidney" için ネフロン; ana ad doğru, eş anlamlı yalnız
  aramada). Bazı adlar kaynağın ayırt edici ekiyle gelir (`舟状骨［手の］`, `環椎[C1]`): olduğu gibi bırakıldı.

**Utah omuz ve humerus modelleri v1.11** (Henninger vd., `https://doi.org/10.5281/zenodo.19077748`, 17 Mart 2026)
- Lisans: Zenodo kaydının metaverisi `cc-by-4.0` (12 Ara 2026'da API'den okundu). README lisans yazmıyor.
- v1.1'in (18705106) yerine: v1.11 paired_humeri tablosundaki kilo birimi hatasını düzeltir (lb → kg).
- MD5: zip `fd87208ea7484b27b6ce0ebfba6711fb`, README `445ba26b9ec5065d24d893d0395e000a` (Zenodo'daki değerlerle aynı).
- 700 STL, 7 CSV. Dosya adı `Grup_numara_cinsiyet_yaş_taraf_kemik.stl`; CSV'de **kadın = 0**, erkek = 1;
  "Whole Humerus 1/0", "Pathology", "Cadaver 1/0" sütunları. Koordinatlar BT'nin kendi sistemi, duruş rastgele.
- 425 satırın 135'i kadın; 81 kadın tam humerus; bunların 57'sinde patoloji `NA`. Dikkat: kadavralarda sağlık
  geçmişi yok, yalnız BT'ye bakılmış; `NA` "sağlıklı olduğu doğrulandı" demek değil (hoca listesine).
- Çoğu kadavra, bir kısmı yaşayan hasta; hepsi anonimleştirilmiş (README). Etik notu için danışmana.
- Dirsek ucu için adaylar (modelimiz 59 y, 157 cm, 88 kg): `paired_humerus_026_F_57` (57 y, 168 cm, 85,5 kg, sağ+sol
  aynı kişi), `paired_humerus_055_F_66` (66 y, 160 cm, 81,8 kg), `single_shoulder_122_F_58` (58 y, 160 cm, yalnız sağ).

**İndirilemeyenler:** Mendeley pelvik taban modeli (`10.17632/75vnsc24wk.1`, CC BY 4.0, DataCite'tan okundu)
tarayıcı dışı indirmeye 403 veriyor; Andreassen indirme bağlantıları Cloudflare doğrulamasına takılıyor
(`cf-mitigated: challenge`). İkisi elle indirilecek.

**Dirsek: BT görüş alanı ölçümü (12 Ara 2026).** BoneHub'daki kol kemiklerinin "eksiği" uç değil, eksenel
düzlemde dairesel görüş alanının dışına taşan dilim. BT görüntüsünden (1150/1230/1300. kesitler, dolgu değeri 0'ın
sınırına daire uydurma) merkez (245,45; 239,7) mm, yarıçap 239,4 mm (LPS). Yalnız sağ/sol humerus, radius, ulna bu
daireye değiyor (en uzak köşe 239,3-239,5 mm); başka kemik 8 mm'den fazla yaklaşmıyor. Kullanım: `bonehub::FOV_*`,
`arm::fill_outside`.

**Andreassen hizalı kriyosekşın DICOM'u** (`data/raw/vhf-cryo/aligned-cryosection-dicom.zip`, kullanıcı elle indirdi
12 Ara 2026; README birebir okundu: CC BY 4.0). 3533 kesit, 8 bit **gri** (MONOCHROME2), 666 x 434 piksel,
0,666 mm piksel, 0,333 mm kesit aralığı, JPEG 2000 (aktarım sözdizimi 1.2.840.10008.1.2.4.90; saf Rust
`hayro-jpeg2000` ile çözüldü). Kapsam 0-1176 mm: **ayaktan karın ortasına** (300. kesit ayak, 1800 baldır, 3400
karın); kollar görüntü kenarında kesik. Üst gövde ve renk için uygun değil; karın duvarı (G2) için kısmen.

**NLM Visible Human kadın renkli kesitleri** (`https://data.lhncbc.nlm.nih.gov/public/Visible-Human/Female-Images/`,
NLM Terms and Conditions, bkz. 3.6). `PNG_format/<bölge>/avfNNNN{a,b,c}.png`: 2048 x 1216 RGB, 0,33 mm aralık;
bölgeler head (855), thorax (681), abdomen (1434), pelvis (753), thighs (1794), legs (1589) dosya (bölgeler örtüşüyor).
Numara başın tepesinden (1001) ayağa (2730). İki örnek indirildi (`data/raw/nlm-vhf/ornek/`, ~3,4 MB): omuz (1300)
ve göğüs (1460) hizasında kollar kadrajın tamamen içinde, kaslar yağ katmanlarıyla ayrılıyor. Kadın üst gövde
kasları, dirsek, hyoid, kostal kıkırdak ve gerçek doku rengi için **aynı kadından** tek kaynak. BT'ye hizalama ve
segmentasyon bizim işimiz (Andreassen alt beden için yapmış).
- 13 Ara 2026: head, thorax, abdomen indirildi (`data/raw/nlm-vhf/PNG_format/<bölge>/`, 2970 dosya, 9,2 GB;
  `NLM_VHF=1 scripts/fetch-data.sh`). NLM özet değeri yayımlamıyor; tamlık dosya sayısı ve PNG başlığıyla denetlendi.
  abdomen `avf1492b`-`avf1497b` arası 16 dosya sunucuda birbirinin aynısı 7 KB'lık PNG (boş kesit olmalı,
  doğrulanmadı; kaynakta eksik).
- **BT'ye hizalama** (13 Ara 2026, `anatomy-prep/src/nlm.rs`, şimdilik yalnız test): her n için `a` kesiti, 4x4 piksel
  ortalaması; gövde dış yüzeyi (doku = kırmızı baskın, kenardan dolgu) ile BT gövde yüzeyi (ham > 600; BT görüş alanı
  sınırına 8 mm'den yakın noktalar atılır) arasında benzerlik ICP'si. Eksen yönleri görüntülerden: görüntü x =
  LPS +x, görüntü y = LPS -y, n = -z. Sonuç: rms 3,8 mm, ölçek 1,0138 (piksel **0,3345 mm**, NLM'nin 0,33'üne
  yakın; ölçek eşyönlü varsayıldı, kesit aralığı ayrıca ölçülmedi), başlangıca göre 1,8° dönme; k ~ 2752 - 1,014 n.
  BT kemiği kesitlerin üstüne bindirildi (n 1100 kafatası, 1300 omuz, 1550 göğüs, 1850 kalça): kemikler üst üste,
  sapma birkaç mm (ölçülmedi). Blok sınırı n ~1490 civarında (kesik çizgi + boş kesitler).
- Renk sınıfı denemesi: basit eşikle koyu kasların bir kısmı kaçıyor, karaciğer kas gibi kırmızı. Kas ayrımı için
  renk + doku dokusu + HRA organ maskeleri + erkekten uyarlanan kaslar (önbilgi) birlikte gerekecek.
- **Doku sınıfı hacmi** (13 Ara 2026, `nlm_tissue.rs`): NLM kesitleri bin 3 ızgarada (682x405x909, n 1001-1909) yağ /
  kas / kemik / organ / belirsiz olarak sınıflandı; çıktı `data/raw/nlm-vhf/derived/tissue.bin` (RAMV) ve kas
  olasılığı `tissue-prob.bin` (RAMP). Kendi kendini eğiten Naive Bayes: tohumlar BT (yağ <= 960, kemik >= 1300),
  erkekten uyarlanan kas atlası ve HRA organ çekirdekleri; özellikler kesit başına yağa göre düzeltilmiş renk, 5x5
  doku ve BT. Ağlar yerleştirilmiş çerçevede vokselleştirilip ızgaraya ileri dönüşüm kafesiyle (katlanan yerler
  atılarak) taşındı. Organ sınıfı büyük organların kesit dışbükey zarfı dışında baskılandı. Gövde içi: yağ %38, kas
  %25, kemik %7, organ %20, belirsiz %10,5. Bilinen kusurlar: kollarda BT kayık (kemik yalnız renkten), yerinde
  olmayan bağırsak kıvrımları ve pelvis organları (uterus, vajina) kısmen kas, diyaframın organa komşu şeridi organ.
- **Kaslara bölme** (`muscle_split.rs`, yarım): atlas -> BT -> ızgara, aşındırılmış atlas çekirdeklerinden çok
  etiketli Dijkstra (maliyet: solukluk = fasya/yağ çizgisi, renk farkı, atlas dışı ceza). Gerçek veri (13 Ara 2026,
  varsayılan parametreler, atlas dışında en çok 15 adım): kas vokselinin %57,6'sı etiketsiz, büyük kaslarda Dice
  ortanca 0,49; 148 büyük kastan 49'u atlasının 2 katından fazlasını alıyor (koksigeus 40x, lomber
  intertransversarii 14x, farinks konstriktörleri 14x, ön kol 10x): atlasta karşılığı olmayan doku en yakın kasa
  akıyor. Sınırı genişletmek (60, 250 adım) etiketsizi %34 / %2'ye indirdi ama şişmeyi artırdı (64 kas > 2x).
  Kalite kapısı (`quality_gate`): 0,5-2x ve Dice >= 0,3; 93/281 kas geçti. Hat ayrıca gerilmiş üçgeni (> 20 mm
  kenar) %1'i aşan kası reddeder (`nlm_muscles::drop_stretched`; sol ön kolda el/ön kol dönüşümü güvenilmez).
- **Bölgesel ince hizalama** (13 Ara 2026, `nlm.rs`: `refine`, `NlmToCt`; sonuç `nlm-ince.json`). Küresel
  benzerliğin üstüne rijit düzeltmeler: gövde blok sınırının (n 1495; `a` kesitlerinde 1493-1497 boş) üstü ve altı
  ayrı, sağ/sol üst kol (humerus) ve ön kol (radius + ulna + el) ayrı. Bölge ağırlığı, noktanın bölge kemiklerine
  (BoneHub, LPS) uzaklığından: 1 / (d + 10 mm)^4, normalize (kaba ızgarada uzaklık alanı); blok sınırında n
  boyunca ±8 kesit yumuşak geçiş. Ters yön (BT -> NLM) yinelemeyle.
  - Özellik: deri + yağ/yağsız doku sınırı (iki kaynakta da güçlü: renkli kesitte g/r < 0,62 koyu kırmızı,
    BT'de 3x3 ortalama ham 990-1250). Renkten kemik denendi (n 1550 tam çözünürlük, 5x5 ortalama): kemik
    (202, 158, 100) / (206, 173, 122), yağ (175, 157, 107) / (162, 132, 93); renkle ayrılmıyor, kullanılmadı.
    BT görüş alanı sınırına 8 mm'den yakın noktalar atılır (kollar orada kesik).
  - Yöntem: bölge başına iki sınıflı (deri-deri, sınır-sınır), %20 kırpılmış rijit ICP, eşleşme mesafesi
    25 -> 12 -> 6 mm; iki tur (ikinci turda kol kemik örnekleri düzeltmenin tersiyle NLM'deki yerlerine taşınır).
    40 mm ya da 20°'den büyük düzeltme reddedilir (olmadı).
  - Ölçüm (eşleşme kalıntısı ortanca/%90, mm, önce -> sonra; düzeltme): gövde blok üstü 2,9/9,7 -> 2,1/9,9
    (1,8°, 2,3 mm); blok altı 2,6/8,4 -> 2,3/7,4 (1,0°, 2,8 mm); sol üst kol 3,0/8,5 -> 2,9/8,5 (1,2°, 2,6 mm);
    sol ön kol 3,0/11,8 -> 2,4/9,9 (2,8°, 2,8 mm); sağ üst kol 2,7/7,6 -> 2,4/6,8 (3,4°, 3,8 mm); sağ ön kol
    3,5/10,5 -> 3,0/9,8 (1,5°, 3,8 mm). Kalıntı aynı noktalarla ölçüldü (bağımsız değil).
  - Bağımsız denetim (hizalamada kullanılmayan kemik): BT kortikal kemik vokseli (ham > 1300) renkli kesitte
    açık renkli dokuya (doku, yağsız değil) düşüyor mu: gövde %59,9 -> %65,7, sol üst kol %58,4 -> %60,2, sol ön kol
    %57,4 -> %58,4, sağ üst kol %65,9 -> %76,1, sağ ön kol %81,6 -> %82,3. Üst sınır %100 değil (kemik iliği
    kırmızı, kısmi hacim). Bindirme görüntülerinde (n 1400, 1550, 1700) omur gövdesi düzeltmeden sonra daha iyi
    oturuyor (gözle); sol dirsek hizasında (n 1550) BT kemiği renkli kesitteki kemikten gözle ~1 cm kaymış kalıyor
    (ölçülmedi; dirsek açısı farkı olabilir, rijit düzeltme gideremez). Sağ kol dirsek hizasında (n 1550) BT görüş
    alanı dışında: orada denetim yok.
- **Kas yüzeyleri** (13 Ara 2026, `nlm_muscles.rs`). Girdi: etiket hacmi (`labels.bin`, kas bölme adımının
  çıktısı; ızgara bin 3, n 1001-1909) + `nlm-ince.json`. Kas başına: tamamen boş kesitler (1493-1497) en yakın
  dolu komşudan kopyalanır; 6-komşu bileşenlerden en büyüğün %5'inden ya da 300 vokselden küçük adacıklar atılır;
  [0,2 0,6 0,2] ayrılabilir yumuşatma (kutu ortalaması tek voksel kalınlığındaki yaprakları siliyordu), 0,5 eş yüzeyi (`ct::surface_nets`); köşeler NLM mm -> LPS (`NlmToCt`) ->
  yerleştirilmiş (`frames.rs`); 40 000 üçgenden büyükse sadeleştirilir. 500 vokselden küçük kaslar yazılmaz.
  Hatta anahtar `NLM:<FMA>`, yaklaşık değil; o FMA'lar erkekten uyarlanmaz.
  Geçici etiketlerle denendi (önbellekteki 290 erkekten uyarlanan kas NLM ızgarasına voksele çevrildi; yalnız
  zinciri denemek için): 220 yüzey (kalanlar üst üste binmeyle ezildi ya da 500 vokselden küçük), 193 sn.
  Yüzey hacmi / voksel hacmi kalın kaslarda ~1,0 (ör. 264 / 264 cm³), ince yapraklarda ~0,7. Gerçek etiket
  hacmiyle tam hat ve ekran görüntüsü yapılmadı (doğrulanmadı).

**Kadın pelvik taban SSM** (Mendeley `10.17632/75vnsc24wk.1`, CC BY 4.0, DataCite'tan okundu; kullanıcı indirdi):
`data/raw/pelvic-floor-ssm/`, 4 ortalama VTK (48 kadın MR'ından) + PC skorları; SHA-256'lar Mendeley API'siyle aynı.

**NIH 3D iskeleti** (`3DPX-016838`, "Licensing: CC-BY"; kullanıcı indirdi): `data/raw/nih3d-skeleton/`
(glb/stl/obj/blend). Kaynak BT ve cinsiyet hâlâ bilinmiyor; kullanılmadı.

### 3.8 Başvuru kitapları (15 Ara 2026)
Yalnız okumak için (`data/raw/kitaplar/`, git dışı); görselleri uygulamaya ya da depoya girmez. Kaynak archive.org.
- Braune, *An Atlas of Topographical Anatomy after Plane Sections of Frozen Bodies*, 1877
  (`atlasoftopograph00brauuoft`, "NOT_IN_COPYRIGHT"; Braune ö. 1892): kol kesitleri levha XXVII-XXVIII.
- Gray, *Anatomy of the Human Body*, 1918 (`anatomyofhumanbo00grayrich`, "NOT_IN_COPYRIGHT"): üst kol ve ön kol
  kesitleri şekil 413 ve 417 (Eycleshymer ve Schoemaker'dan). ABD'de kamu malı; Türkiye'deki süresi doğrulanmadı.
- Berry, *A Clinical Atlas of Sectional and Topographical Anatomy*, 1911 (`cu31924024791646`): ABD'de 1929 öncesi;
  kayıtta telif bilgisi yok, Türkiye'deki süresi doğrulanmadı.

**MuscleMap tüm vücut kas segmentasyon modeli v1.4** (20 Ara 2026; Zenodo `10.5281/zenodo.21929873`, MIT, birebir okundu)
`data/raw/musclemap/`: `contrast_agnostic_wholebody_model.pth` (104 884 148 bayt), `contrast_agnostic_wholebody_model.json` (mimari ve 113
etiket), `LICENSE`, `zenodo-kayit.json`, `SHA256SUMS`. MD5'ler Zenodo'nun yayımladığıyla aynı (pth `910b722a…af97`). SHA-256 pth
`45dfa284…a16c`. Mimari (json'dan): 2B MONAI UNet, 1 giriş, 114 çıkış, kanallar 64-128-256-512-1024, adımlar 2, 2 artık birim, instance
norm, LeakyReLU; çıkarım dilim dilim, 256x256 pencere, düzlem içi 1 mm (z korunur), sıfır olmayan voksellerde yoğunluk normalizasyonu.
Kapsam: boyun, omuz (deltoid, supraspinatus, infraspinatus, subscapularis), sırt, karın, pelvis, uyluk, bacak; kol, ön kol, pectoralis YOK.
Eğitim verisi canlı hastalar (MR + BT); kadavra BT'sinde başarısı bilinmiyor. Rust'a taşınacak (kullanıcı kararı 20 Ara: bütün ortamlar Rust).
