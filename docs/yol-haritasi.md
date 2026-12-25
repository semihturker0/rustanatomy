# Yol haritası

Her faz sonunda çalışan bir şey olur. Durum: taslak.

## Faz 0 - İskelet (bu taslak)
- [x] Workspace, crate'ler, belgeler, indirme betiği
- [x] `bash scripts/fetch-data.sh`, zip içeriğini incele, OBJ dosya adı desenini `docs/veri-kaynaklari.md`'ye yaz
  (6 Ara 2026: desen `FJ<n>[M].obj`; sistem ataması `element_parts`'tan yapılmalı, bkz. veri-kaynaklari 1.2)

## Faz 1 - Veri hazırlama (`anatomy-prep`)
- [x] parts list + element parts okuma (`bp3d.rs`; inclusion ağacı sistem için kullanılmıyor)
- [x] sistem eşlemesi (`systems.rs`, 50 kök, 12 sistem): 2234 OBJ'den 71'i (%3) `other`
- [x] OBJ okuma (`obj.rs`, `tobj`) -> sistem başına `.glb` (`glb.rs`, `gltf-json`; düğüm = FMA id)
- [x] `parts.json` (1659 kavram) ve `terms.json` üretimi
- [x] boyut raporu: ham hâli 140 MB, 6,68 M üçgen (muscular 56 MB, cardiovascular 39 MB > 25 MB)
- [x] boyut küçültme, saf Rust (`simplify.rs`): weld + QEM kenar daraltma, sistem başına 500 bin üçgen,
  sistem içinde tek hata eşiği. Sonuç: **55 MB, 3,03 M üçgen, en büyük dosya 9,3 MB**;
  ortalama sapma ≤ 0,15 mm; hacim değişimi ortanca %0,65, %95'lik %4,9

Faz 1 bitti (6 Ara 2026). İskelet tarayıcıda doğru göründü (Faz 2).

## Faz 2 - Görüntüleyici (MVP; görsel kontrol web üzerinden)
- [x] Bevy 0.20.1 + bevy_egui 0.43.1, `skeletal.glb` yükle (tarayıcıda görüldü, 6 Ara 2026)
- [x] orbit kamera (fare + dokunmatik, `camera.rs`; farede çalışıyor, dokunmatik denenmedi)
- [x] web derlemesi: trunk, `wasm-release` profili; wasm 27 MB (sıkıştırmasız)
- [x] tıkla -> parça adı (en/ja/tr, eksik çeviri işaretli), vurgula, "Odakla" (`picking.rs`, `data.rs`; tarayıcıda çalıştı, hızlı)
- [x] izole et ("Gizle"), X-ray (yarı saydam, `picking.rs`; tarayıcıda denenmedi)

Faz 2 tamam (6 Ara 2026), kullanıcının tarayıcı denemesi bekleniyor. Açık: dokunmatik denenmedi,
Japonca font yok (düğme "Japanese"; 13 Ara 2026 eklendi, Faz 3), wasm 27 MB sıkıştırmasız.

## Faz 3 - Terimler ve arama
- [x] dil seçimi, eksik çeviri işareti (Faz 2'de yapıldı)
- [x] arama -> seç + odakla (`anatomy-core::search`: tüm diller + eş anlamlılar, Türkçe karakter
  duyarsız; kapalı sistemdeki sonuç sistemi açar; tarayıcıda denenmedi)
- [x] tembel sistem yükleme (`layers.rs`: ilk açılışta yükle, kapatınca gizle; tarayıcıda denenmedi)
- [x] Japonca font (13 Ara 2026): Noto Sans JP Regular (OFL 1.1), `anatomy-prep/src/font.rs` yalnız kullanılan
  karakterleri `skera` ile ayıklar (4,4 MB -> 176 KB, `assets/fonts/ja.otf` + `OFL.txt`); görüntüleyici yedek font
  olarak yükler (`font.rs`). Dil düğmesi "日本語". Sistem adları Japonca'da hâlâ İngilizce.
- [x] Japonca adlar BodyParts3D listelerinden (13 Ara 2026, `ja.rs`; 1432 parça, 1053'ü 左/右 kuralıyla türetildi;
  ayrıntı docs/veri-kaynaklari.md 3.7).
- [ ] Türkçe terim tablosu (karar 13 Ara 2026: adlar uzman anatomist onayıyla girilecek)
- [x] kadın üreme organları, ayrı beden (HRA v1.2: uterus, ovaryum, fallop tüpü, pelvis; `hra.rs`;
  "Beden: Erkek / Kadın üreme"; tarayıcıda denenmedi)
- [x] web ışığı: WebGL2'de Bevy yalnız 1 yönlü ışık çiziyor (tarayıcı günlüğü); web'de tek ana ışık + güçlü ortam
  ışığı, masaüstünde üç noktalı. AO gücü 0,35. Başsız Chrome ile tarayıcıda doğrulandı (7 Ara 2026).
- [x] görüntü: renkler sRGB->doğrusal düzeltildi, açılı üç noktalı ışık, sistem başına 5 ton, sisteme göre
  pürüzlülük, "Deri saydam" düğmesi; ekran görüntüsüyle (lavapipe) doğrulandı. Gölge çalışmıyor, panelden kalktı.
- [x] "Diğer" 63 -> 20 kavram (tendon/fasya kasa, gırtlak zarları solunuma, bağlar iskelete)
- [x] aşil tendonu iskeletten kasa (FMA'da "skeletal ligament" alt türü; iskelet görünümünde bilek arkasında
  havada asılı yelpaze gibi duruyordu; ekran görüntüsüyle doğrulandı)
- [x] `--snapshot` modu + `scripts/snapshot.sh`: ekransız sunucuda görsel denetim (Mesa lavapipe)
- [ ] **tam kadın beden (karar: seçenek 1, karma, 7 Ara 2026)** — bkz. aşağıdaki "Kadın beden planı"
  - [x] adım 1: HRA güncel kadın seti (44 GLB) 11 sisteme dağıtıldı, `models/female/<sistem>.glb`;
    `anatomy-core::Body`, panelde "Beden: Erkek / Kadın" iki bedende aynı katman paneli; düğüm dönüşümü
    desteği; ekran görüntüsüyle doğrulandı, tarayıcıda denenmedi
  - [x] adım 2: VHF bacak seti (Andreassen vd., 128 STL; `stl.rs`, `icp.rs`, `vhf.rs`). Karar (kullanıcı,
    7 Ara 2026): segment başına katı hizalama (pelvis / uyluk / baldır+ayak / patella; HRA bacakları
    eklem başına 8-13° farklı duruşta), femur/tibia/fibula/patella VHF'den (HRA'dakiler çıkarıldı), pelvis
    HRA'dan. Kas/kıkırdak/bağ: köşe çoğunluğu en yakın segment. Kadında 76 kas. Segment RMS 2,3-2,7 mm.
    Ekran görüntüsüyle doğrulandı; bilinen sorunlar aşağıda "Revizyon".
  - [x] adım 3a: üst gövde iskeleti BoneHub'dan (aynı kadın, 143 kemik; erkekten uyarlama gereksiz kaldı):
    omur başına HRA disklerine, kaburgalar omurla, sternum kendi HRA karşılığına, kafatası C2 ile, ayaklar BoneHub
    (Andreassen ayakları çıktı). Kollar deri eksenlerine (`arm.rs`, ileri kinematik). Dirsek boşluğu erkekten
    (`MALE:` anahtarı, `approx`, panelde "yaklaşık"). Ekran görüntüsüyle doğrulandı.
  - [x] adım 3b: üst gövde kasları erkekten (BodyParts3D) kadının gerçek kemiklerine (`adapt.rs`): 103 çapa kemik
    (ölçekli ICP, hepsi rms < 4 mm), kas köşeleri en yakın 3 çapanın ağırlıklı karışımıyla (skinning). 290 kas +
    15 kostal kıkırdak/hyoid, `MALE:<FMA>`, `approx`; ja/tr terimleri erkekten kopyalanır. Bacak/kalça kasları
    (122) erkekten alınmaz (VHF gerçek). BodyParts3D'da karın duvarı kasları yok: kadında da yok.
  - [x] hyoid kadının kendi BT'sinden (13 Ara 2026; `ct.rs`): eşik + bağlı bileşen + surface nets, C3 ile
    taşınır; `CT:FMA52749`, yaklaşık değil, panelde "kaynak: bu kadının BT'sinden". Erkek hyoid artık alınmaz.
    Açık soru (hocalara): bir büyük boynuzun ucunda ayrı küçük adacık var; boynuz ucu tüberkülü mü, triticeous
    kıkırdak mı, doğrulanmadı.
  - [ ] adım 3c: üst gövde kasları kadının kendi renkli kesitlerinden (NLM). Plan: (1) kesitleri BT'ye hizala
    **YAPILDI** (13 Ara 2026, `nlm.rs`, dış yüzey ICP, rms 3,8 mm; kemik bindirmesiyle bakıldı); (2) kas dokusu
    maskesi (renk + doku + HRA organlarını dışla); (3) erkekten uyarlanan kasları önbilgi alıp kas dokusunu kaslara
    böl (yarışmalı büyütme, fasya/yağ çizgileri sınır); (4) yüzey, `CT:`/`NLM:` anahtarı, yaklaşık değil ama
    sınırlar uzman kontrolü ister.
    Bölgesel ince hizalama YAPILDI (13 Ara 2026, `nlm.rs` `NlmToCt`, `nlm-ince.json`): gövde blok sınırının (n 1495)
    üstü/altı ve dört kol parçası ayrı rijit düzeltme; özellik deri + yağ/yağsız doku sınırı; düzeltmeler 2-4 mm,
    1-3°; BT kemiğinin renkli kesitte açık dokuya düşme oranı gövdede %60 -> %66, sağ üst kolda %66 -> %76.
    Yüzey ve hat bağlantısı YAPILDI (`nlm_muscles.rs`, `NLM:<FMA>`, panelde "kaynak: bu kadının renkli
    kesitlerinden"; o kaslar erkekten alınmaz). Girdi `data/raw/nlm-vhf/derived/{labels.bin,nlm-ince.json}` ya da
    `RUSTANATOMY_NLM_DIR`; yoksa hat eskisi gibi.
    Kas dokusu maskesi YAPILDI (13 Ara 2026, `nlm_tissue.rs`): kendi kendini eğiten Naive Bayes (tohumlar BT, atlas,
    HRA organları); çıktı `derived/tissue.bin` + `tissue-prob.bin`; gövde içi kas %25, belirsiz %10,5.
    Kaslara bölme İLK SÜRÜM (13 Ara 2026, `muscle_split.rs`): A'nın maskesiyle; kalite kapısı (etiket hacmi atlasın
    0,5-2 katı ve Dice >= 0,3) 281 kastan 93'ünü geçirdi; hatta 88 kas `NLM:` olarak girdi (3'ü küçük, 2 sol ön kol
    kası gerilmiş üçgen > %1 yüzünden reddedildi), kalanlar erkekten uyarlanmış. Ekran görüntüsüyle bakıldı (önden,
    arkadan): bütünlük var, NLM kaslarının yüzeyi pürüzlü. **Kalınan yer / sıradaki:** (a) atlasta karşılığı olmayan
    doku (VHF kalça/uyluk kasları, eksik karın duvarı kasları, baş-boyun) için "boşaltım" etiketleri: şişen kaslar
    düzelir, kapıdan geçen sayısı artar; (b) yüzey yumuşatma (Taubin); (c) kollarda dönüşüm (el/ön kol frames).
    Şablon uydurma YAPILDI (13 Ara 2026, `fit_template.rs`): kapıdan geçen kasın erkek hali şablon, kadının NLM
    yüzeyi hedef; benzerlik ICP + esnek ICP (iki yönlü, normal uyumlu eşleşme, Laplace düzgünleştirilmiş yer değiştirme,
    sertlik 30 -> 4 tur), sonda Taubin. Kabul: ileri <= 2,5 mm, geri <= 5 mm, hacim oranı 0,5-2. 90 adaydan 44 kas
    `NLM:` oldu (kabul edilenlerde hacim oranı ortanca 0,95; normal uyumu olmadan yaprak kaslar çöküyordu, 34 kas);
    46 ret (27 ileri uyum: çoğu ön kol/el; 13 geri kapsama; 15 hacim). Yüzey artık şablon ağı: pürüzsüz, tek parça
    (ekran görüntüsüyle bakıldı). Kalan: trapez gibi geniş yapraklarda kırışıklık, komşu kaslarla bindirme; ön kol.
    Boşaltım etiketleri YAPILDI (13 Ara 2026, `muscle_split.rs` `is_sink`, `far_sink`): bölmede yarışan ama çıktıya
    girmeyen etiketler. (1) Bu kadının VHF kalça/uyluk kasları (47'si ızgarada): coccygeus düzeldi, kapı 93 -> 94.
    (2) Genel boşaltım: her atlas kasına >= 12 voksel (şehir bloğu) uzak kas dokusu; ön kol/el kaslarının 20 voksel
    çevresine konmaz (`frames` orada güvenilmez). Etiketsiz kas %57,6 -> %2,5; kapı 94 -> 105 (13 yeni: deltoid
    parçaları, trapez transvers, genioglossus, interkostaller; 1 düşen: sağ triceps uzun başı, hacim 0,41, Dice
    arttı); hatta `NLM:` kas 44 -> 56 (46 ret). Ekran görüntüsüyle bakıldı (önden, arkadan). Kalan: geniş
    yapraklarda kırışıklık, bindirme; ön kol; baş-boyunda hâlâ şişen küçük kaslar (farinks konstriktörü 4,8 kat).
    Kırışıklık teşhisi ve düzeltmesi YAPILDI (13 Ara 2026): ölçüler `fit_template.rs` (ters dönen üçgen, keskin
    kenar; keskin kenar şablonun kaba ağını ölçtüğü için kapıda kullanılmaz) ve `overlap.rs` (komşu kaslarla çakışan
    hacim, 1 mm voksel). Teşhis çizicisi `nlm_fit_view` testi (hedef | şablon | uydurulmuş, üç yönden): kırışıklık ve
    trapez ucundaki testere dişi yırtık uydurmadan değil, erkekten uyarlamadan (`adapt.rs`) geliyordu; erkeğin özgün
    kası pürüzsüz. Laplace koruma denendi, şablonun katlanmasını koruduğu için işe yaramadı, silindi. Düzeltme:
    `adapt.rs` kayma alanı (kadın - erkek konumu) kas ağı üzerinde 20 tur yumuşatılır (dikişler kaynak); yumuşatılmış
    hâl ham hâlden bozuksa ham kalır (52 parça, çoğu el içi). Özgün erkek kasına göre ters üçgen ortanca %4,7 -> %1,5,
    %90'lık %16,6 -> %12,7; gerilmiş %90'lık %23,4 -> %21,6; sağ trapez ters %10,8 -> %1,1. `NLM:` kas 56 -> 63
    (39 ret). Ekran görüntüsüyle bakıldı. Kalan: trapezde hafif katlanma çizgisi; binme (uydurmadan sonra ortanca %11;
    çoğu erkek derin sırt kaslarıyla); el içi kasları; ön kol; baş-boyunda şişen küçük kaslar.
    Önbellek (`assets/debug`) artık NLM uydurmasından önce yazılır (saf erkek şablonlar; `nlm_fit_real` testi).
    Ortak temel YAPILDI (13 Ara 2026): `frames.rs` (BT <-> yerleştirilmiş, en yakın kemik dönüşümlerinin harmanı;
    kemikte %95 1,7 mm, kasların %96,7'si gidiş-dönüşte < 2 mm; pelvis altı ve el içinde güvenilmez) ve `cache.rs`
    (`assets/debug/`: sadeleştirilmemiş kadın parçaları + `frames.json`; hat her çalıştığında yazılır).
    Kol ve dirsek düzeltmeleri YAPILDI (14 Ara 2026; `adapt.rs`, `arm.rs`, `frames.rs`):
    - Uyarlama çapaları: ölçek kapısı (gövdeye göre ±%15, 7 değer taranır; sağ kol kemikleri 0,44-0,53'e
      çöküyordu), iki yönlü uzaklık, görüş alanı dışı dolgular hedefe eklenir, uzun kemikte proksimal uç hizalı
      başlangıç (sağ ulna 17,2 -> 5,6 mm) ve 30°'lik dönme taraması.
    - Çift kuaterniyon (DQS) harmanı varsayılan (`ADAPT_DQS=0` doğrusal).
    - `arm::fit`: dirsek yalnız menteşe ekseninde bükülür, eklem humerusun eklem yüzünde (önce ~3 cm aşağıdaydı,
      dirsek yerinden çıkıktı); omuzda kendi ekseninde dönme, inceltmede menteşe + humerus dönmesi. Sağ
      humerus/ulna göreli dönmesi 68° -> 17°.
    - `frames.rs`: dolgular kendi kemiğinin dönüşümüyle. Bölme atlası v5 (`atlas-v5.bin`); kemik yerleşimi
      değişince atlas eskir, yeniden kurulmalı.
    - Deri içine çekme (`SkinField::pull_inside`): kas köşeleri derinin 1 mm içine, itme komşulara yayılır;
      deri dışı %10'u aşan kas 43 -> 0. Kas başına deri dışı ölçüsü hatta yazılır.
    - Sonuç (14 Ara): erkek kas binmesi ortanca %12,5, `NLM:` 65 kas, ön kolda 8/42.
    Omuz kuşağı (15 Ara 2026, `bonehub.rs` adım 5a): kemiklerin deri dışı ölçüsü
    (`bone_skin_audit`) yalnız BoneHub omuz kuşağı ve ellerin taştığını gösterdi (CT/HRA/VHF kemikleri içeride);
    kuşak yukarı-öne 2-3 cm taşıyordu (`shoulder_skin_dir`; BT'de omuzlar öne alınmış). Clavicula + scapula +
    humerus başı sternoklavikular eklem etrafında deri içine döner: sol 22°, sağ 18°, deri dışı %27/%20 -> %0;
    deltoidler kendiliğinden içeride. **Ama sağ kol bozuldu** (`arm_change_diag`): sağ humerus kendi ekseninde
    ~90° başka çözüme atladı, dirsek dolguları %9 -> %89 deri dışı (olecranon yana-arkaya taşıyor); `NLM:` 65 -> 54
    (eski atlas), binme %12,5 -> %15,5. Neden: `arm::fit` dolguları görmüyor (dolgular yerleştirmeden sonra
    üretiliyor; sağ ulnanın %75'i görüş alanı dışında), humerus dönmesi zayıf belirleniyor.
    Asıl neden bulundu (15 Ara 2026): **NLM kesitleri ile BT yanlış hizalıydı.** Hizalama deri/yağ dış hattına
    bakıyordu; kemikler kesite tek tek oturtulunca (kemik içi/dışı parlaklık farkı) gövdede ~1 cm, sağ ön kolda
    10 mm, sol kolda 16-17 mm kayma çıktı, kafada 1,5 mm. Beden n 1495'te iki bloğa ayrılmış, humerus iki parça.
    - `nlm-ince.json` v2: 48 kemik/kemik grubu, her biri rijit (eskisi `nlm-ince-v1.json`). Sağlama: ayrı ayrı
      hizalanan humerus, ulna ve radius dirsek noktasında 1-3 mm içinde buluşuyor. Sol 3., sağ 12. kaburga ve
      sternum güvenilmez, dosyada yok. Doku maskesi ve bölme atlası (v6) artık bu hizalamayı kullanıyor
      (`NlmToCt::lattice`); önce yalnız küresel dönüşümü kullanıyorlardı.
    - Sağ humerus, ulna, radius tam: BT'nin kestiği dirsek renkli kesitlerden bölütlendi, Blender'da BT kemiğiyle
      birleştirildi (`data/raw/bonehub-female-tam/*.stl`, varsa `bonehub.rs` onu okur, dolgu yapılmaz). Sağ kolun
      bozukluğu düzeldi (ön kol deri dışı %0).
    - Sonuç: `NLM:` 54 -> 78 kas (önceki en yüksek 65), NLM binme ortanca %11,0 -> %7,5, çekmeden önce deri dışı
      %10'u aşan 36 -> 19. Bölme kapısı 115 -> 118, ama ön kol/elde 30 -> 23: erkek şablonun şekli yetmiyor.
    - Hizalama ve birleştirme betikleri (Python/Blender) henüz depoda değil, `derived/` altında (git dışı).
    Sağ ön kol kasları şablonsuz YAPILDI (15 Ara 2026): tam çözünürlüklü kesitte (0,33 mm) zar çizgileri sınır,
    kas başına elle verilen başlangıç noktaları (Gray 1918 şekil 417 ve Braune levha XXVIII'deki dizilişe göre), 3B
    havza büyütmesi. Yüzeyler `derived/nlm-yuzey/<FMA>.stl` (NLM mm); şablon uydurma reddedilince `main.rs`
    `direct_surface` bunu koyar. `NLM:` 78 -> 92 kas, sağ ön kolda 2 -> 18; binme ortanca %7,4.
    - Adlandırma ve sınırlar uzman onayı BEKLİYOR. Zarı görünmeyen, tahmini yerler: FDS/FCR ve PT/FCR üst ucu,
      ECRL/ECRB. EPB, APL'nin; EIP, EPL'nin; FCU'nun iki başı tek kütlenin içinde (EPB, EIP, FCU humeral başı erkekten).
    - Doğrudan yüzeylerde yalnız kas gövdesi var, tendonlar yok (bilekte n 1708'de biter).
    - Dirsek önünde FCR/PT çevresinde girinti var.
    Sol dirsek ve sol ön kol YAPILDI (15 Ara 2026): sol humerus, ulna, radius da kesitlerden tam
    (`bonehub-female-tam/*_LEFT.stl`); iki kolda da bağışçı/erkek kemik kalmadı. Sol kasların başlangıç noktaları
    sağdan aynalandı (kemik hizasıyla), elle düzeltildi. Sağda düzeltme: dirsek önündeki oval kas FCR değil PT
    (iki kolda radiusa kadar izlendi). `NLM:` 92 -> 102 kas; sol ön kolda 16, sağda 18; binme ortanca %8,0.
    - Sol FCR ve PL erkekten kaldı (gerilmiş üçgen elemesi, hat günlüğü). Sağ ön yüzde yüzey hâlâ yamalı.
    Kol duruşu ve eller YAPILDI (15 Ara 2026, `pose.rs`; eski `arm::fit` silindi): sol el 180° tersti (avuç yönü
    işaretsiz normalden bulunuyordu) ve radius ulnaya göre hiç dönmüyordu. Şimdi gerçek eklemler: dirsek ekseni
    epikondillerden, radius ulna etrafında (sağ +82°, sol -81°; iki kol ayrı çözüldü), bilek, boğumlarından açılan
    parmaklar; hedef derideki beş parmak ucu. Kol ölçeği 1,008 / 1,015 (HRA derisinin kolu biraz uzun). Falanks boy
    oranları genel, bu kadında ölçülmedi.
    - `frames.rs`: çift kuaterniyon; ön kol dokusu dirsekten bileğe giderek burulur (`Forearm`).
    - Sonuç: erkek kas binmesi ortanca %15,0 -> %11,7, ham kalan parça 76 -> 69, deri dışı el %47 -> %0, parmak
      %14-15. `NLM:` 102 -> 98 (4 ön kol kası yeni burulmada elendi), NLM binme %8,1.
    Dirsek, tendonlar, üst kol YAPILDI (16 Ara 2026, hat10): `NLM:` 98 -> 112 kas, NLM binme ortanca %8,1 (aynı).
    - Dirsekteki dağınıklığın nedeni `Frames::weights`: gövdeye yaslı ön kol 9-11. kaburgalardan ağırlık alıyordu. Ön kol
      dokusu artık gövde kemiklerinden ağırlık almaz, dirsek geçiş bandı genişledi; kaslar humerustaki başlangıçlarına uzatıldı.
    - Tendonlar kesitlerde görüldükleri yere kadar (iki elde bileği geçer); parmak dalları, EPL ucu, PL tendonu yok.
    - Üst kol: biceps, brachialis, triceps, coracobrachialis kadının kesitinden doğrudan yüzeyle. Deltoidde doğrudan yüzey
      parçalı çıktı, kullanılmadı: klavikular parça şablonla uydurulmuş, akromiyal ve spinal parçalar erkekten.
    - Eski "PL" etiketi FCR'nin bir parçasıydı, düzeltildi. Doğrudan yüzey varsa şablondan önce o kullanılır.
    - Hat ~13 dk -> ~4 dk (`icp.rs`, `par.rs`); hızlandırma tek başına hat8 ile bayt bayt aynı çıktıyı verdi.
    - Yukarıdaki "4 ön kol kası elendi" notu yanlıştı: hat6-hat8 farkı gövde, omuz ve el kaslarındaydı.
    - Uzman onayı bekleyen: bütün kas adları, özellikle FCR/PL/FDS; olası üçüncü biceps başı (brachialise katıldı).
    - Açık: yerleştirme kasları ortanca 1,18 kat şişiriyor, deri içine çekme bazılarını eziyor; n 1600 birleşiminde alan
      basamağı; n 1488-1499 ara değerleme, sağ BR n 1468-1490 yapay köprü.
    Atölye (16 Ara 2026, `scripts/atolye/`): tek kas denemesi (`dene.rs`, önbellekten; 112/112 kas tam hatla bayt bayt aynı),
    tek komutla tam hat + simetri + karne + çizim, kesit inceleme sayfası.
    **Kalınan yer / sıradaki:** (1) deltoid yüzeyi; (2) yerleştirme/çekme hacim hatası; (3) boyun ve sırt kaslarında sol-sağ
    hacim farkı; (4) uzman denetimi; (5) kesit bölütleme betiklerini (Python) derleyip depoya almak.
  - [x] kostal kıkırdaklar 1-10 kadının kendi BT'sinden (13 Ara 2026; `costal.rs`): eşik + orta hat + yarışmalı
    büyütme; `CT:<FMA>`. Erkekten kıkırdak artık alınmaz. HRA sternum/manubrium kopyası kaldırıldı (BoneHub
    sternumuyla üst üste biniyordu).

## Faz 4 - Öğrenme
- [ ] quiz: "göster, adını bul" / "adı ver, parçayı bul"
  - Fikir notu (25 Ara 2026, karar değil; örnek: [Anatomy-Atlas](https://github.com/SampleSize1/Anatomy-Atlas), kod MIT):
    üç kip (Keşfet / Öğren / Test); Öğren'de yanlış bilinen parça birkaç soru sonra yeniden sorulur; tekrar
    zamanlaması FSRS (aralıklı tekrar, Anki'de de var); ilerleme tarayıcıda saklanır, hesap yok.
  - Modelleri (Z-Anatomy, CC BY-SA 4.0) ve Türkçe adları alınmaz. Koddan parça alınırsa MIT bildirimi eklenir.
- [ ] kas soyma (fikir, aynı örnek): tıklanan kas gizlenir, altı görünür; kaslar katman katman açılır (tümü / orta / derin / en derin)
- [ ] kesit düzlemi
- [ ] favoriler (yerel depolama)

## Faz 5 - Dağıtım
- [ ] web (WASM, `trunk`), statik barındırma
- [ ] Windows / Linux paketleri (GitHub Actions)
- [ ] Android

## Kadın beden planı (karar 7 Ara 2026: karma, "birebir yapmaya çalış")

Açık lisanslı tam kadın iskelet + kas seti yok (araştırma: docs/veri-kaynaklari.md 3.2). Kurgu:
1. HRA güncel kadın seti (CC BY 4.0, 45 GLB, ~336 MB ham): deri (meme şekli), **meme bezleri**, iç organlar,
   damarlar, omurilik, gırtlak/trakea, sternum/manubrium, omurlar arası diskler, pelvis, dizler.
2. Andreassen vd. 2023 Visible Human Female alt ekstremite (CC BY 4.0, "Final STL" 88 MB): pelvisten ayağa
   15 kemik, 76 kas, bağlar. HRA ile **aynı kadından** (VHF): iki pelvis üst üste oturtularak (ICP) hizalanır.
3. Üst gövde iskeleti ve kasları (kafatası, kaburga, omuz, kol): açık kadın kaynağı yok. BodyParts3D erkek
   yapıları kadın derisine uydurulur (yaklaşık); panelde "yaklaşık (erkek modelden uyarlandı)" diye işaretlenir.
4. Doğruluk: okuldaki tıp hocalarına danışılacak (anatomik hata listesi tutulacak).

## Yapılacaklar (kullanıcı notları, 7 Ara 2026)

- **Doku kalitesi en üst seviyeye** (öncelikli). Plan:
  1. Köşe başına ortam gölgelemesi (AO) anatomy-prep'te önceden hesaplanır (saf Rust ışın izleme):
     girintiler kararır, en büyük gerçekçilik kazancı, çalışma anında bedava. **YAPILDI** (`ao.rs`: BVH, 32 ışın, 4 cm;
     tüm veri ~25 sn, +6 MB; ekran görüntüsüyle doğrulandı)
  2. Doku türüne göre (kemik gözeneği, kas lifi, deri) üç yönlü (triplanar) ayrıntı dokusu: özel WGSL
     materyal. Doku görselleri CC0 kaynaklardan (doğrulanacak) ya da yordamsal.
  3. Kas yapışma yerleri, sütürler gibi işaretli bölgeler (veri kaynağı araştırılacak).
  Not: ticari atlasların görselleri/dokuları kullanılmaz; yalnız fikir olarak alınır.
- **Quiz:** "hangi yerde ne var", eşleştirme vb. (Faz 4).
- **Hata bildirme / not alma:** kullanıcı (ve tıp hocaları) yanlışlık gördüğü parçayı işaretleyip not alabilsin.
- **Daha kullanıcı dostu, anlaşılır arayüz** (sonda elden geçirilecek).

## Revizyon (kod bitince ele alınacak; kullanıcı kararı 7 Ara 2026)

- **Kadın ayakları deriden taşıyor:** VHF ayak kemikleri baldır dönüşümüyle taşınıyor; HRA'da ayak kemiği yok,
  HRA derisinde ayak düz basıyor, VHF'de (kadavra) aşağı bükülü. Öneri: ayağı ayak bileği ekseni etrafında
  deri içinde kalacak şekilde döndürmek (ayrı segment, referansı deri).
- **İki segmente yayılan yapılar:** diz bağları, adduktorlar, grasilis, pektineus, gluteus maksimus, kuadratus
  femoris tek segmentle taşınıyor; segment sınırındaki uçta duruş farkı kadar kayma olabilir (prep raporu
  listeler). Gerekirse yumuşak deformasyon (eklem çevresinde dönüşüm karışımı).
- **Dizde çift yüzey:** HRA diz dosyasının kondil/kıkırdak/entez yamaları VHF femurunun üstünde (~2-3 mm) yer yer
  çift görünüyor. Seçenek: VHF kıkırdağı varken HRA yamalarını gizlemek ya da VHF femuruna izdüşürmek.
- **Dirsek dolgusu (12 Ara 2026'da yeniden yapıldı):** eksik olan uç değil, BT'nin dairesel görüş alanı dışına
  taşan dilimdi (`bonehub::FOV_*`). Artık bağışçı kemiğin yalnız görüş alanı dışına düşen kısmı alınıyor (3 mm
  bindirmeyle; kesik yüz bağışçının içinde kalıyor). Humerus: Utah kadın humerusu (`DONOR:`, rms 1,1-1,4 mm,
  ölçek 0,97-1,00); radius/ulna: hâlâ erkek model (`MALE:`, rms 1,1-3,7 mm). Ekran görüntüsüyle doğrulandı. Kalan:
  bağışçı parçanın sınırında tırtıklı birleşme çizgisi; ön kol için kadın kaynağı NLM renkli kesitleri olabilir.
- **Kafatası konumu:** C2 ile taşınıyor; baş derisine göre birkaç mm yana kaymış görünüyor (ölçülmedi); beyin
  kutusu kafatası kutusuna tam sığmıyor (beyin sapı olabilir, doğrulanmadı).
- **Ayak parmakları** deriden hafif taşıyor (BoneHub ayakları da BT'deki aşağı bükülü duruşta).
- **Temsili dış yüzey seçeneği** (kullanıcı isteği 7 Ara 2026): gerçek deri varsayılan kalır; kaslar bitince
  kas katmanının üstüne sarılmış, daha düzgün modellenmiş ince bir dış yüzey, panelde "temsili" işaretli.
  Karar bekliyor.
- **Parmaklar:** her parmak metakarp başında deri içine döndürülüyor; işaret parmakları (%53-66) ve sol orta parmak
  (%56) hâlâ deri dışında (BT'de kıvrık, HRA derisinde açık; tek eklemli dönme yetmiyor, falanks başına gerekir).
- **Üst kol** %11-14 deri dışı (obez kolda omuz/koltuk altı).
- **Kafatası** artık HRA üst dişleri + beyin kabuğuna (rms 2,0 mm), mandibula alt dişlere (1,6 mm); beynin bir kısmı
  kafatası iç yüzeyine ~1 cm uzak (beyin sapı olabilir, doğrulanmadı).
- **Kadın atıf satırı:** panelde yalnız HRA yazıyor; Andreassen ve BoneHub da eklenmeli (docs/lisans-atif.md).
- **Kadın kamera kadrajı:** beden ekranda küçük kalıyor.
- **Uyarlanan kaslar** (3b) erkek anatomisi: kadının kemiklerine oturur ama kas hacmi/şekli erkek; tıp hocalarına
  sorulacak listeye. Karın duvarı kasları (rectus abdominis, eğik kaslar) hiç yok.
- **Veri hattı süresi** ~33 dk (sunucu yüklüyken); uyarlama ~5 dk. Hızlandırma: kadın sistemleri AO/sadeleştirme.
