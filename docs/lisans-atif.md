# Lisans ve atıf

Uygulamada ("Hakkında" ekranı) ve dağıtılan her pakette gösterilecek atıflar.

## BodyParts3D

> BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International

- Lisans: https://creativecommons.org/licenses/by/4.0/
- Veri DOI (IS-A OBJ): https://doi.org/10.18908/lsdba.nbdc00837-007
- Yayın: Mitsuhashi N, Fujieda K, Tamura T, Kawamoto S, Takagi T, Okubo K.
  BodyParts3D: 3D structure database for anatomical concepts. Nucleic Acids Res. 2008. PMID: 18835852
- CC BY 4.0 değişiklik belirtilmesini ister: "Modeller sistemlere ayrılmış, glTF'ye
  dönüştürülmüş ve sadeleştirilmiştir." notu eklenecek.
- Sürüm 3.0 (2011-09-15; dbarchive.biosciencedbc.jp, README_e.html'de CC BY 4.0 okundu, 28 Ara 2026): 4.0'da bulunmayan 14 erkek gövde kası
  (latissimus dorsi, rectus abdominis, internal oblique, transversus abdominis, quadratus lumborum, multifidus, pyramidalis). Atıf aynı; 4.0 bedenine taşındı, kadına da uyarlandı ve değiştirildi.

## Eklenirse

- Human Reference Atlas: CC BY 4.0, atıf metni o sayfadan alınacak.
- Z-Anatomy: CC BY-SA 4.0; bu veriden türetilen .glb dosyaları da CC BY-SA olarak dağıtılır.
  NC parçalar (iç kulak, böbrek) ticari olmayan kullanımla sınırlıdır.

## Kaynak kod

MIT OR Apache-2.0 önerilir (Rust ekosisteminin alışılmış ikilisi). Veri lisansı koddan bağımsızdır.

## Human Reference Atlas (kadın beden, 7 Ara 2026; önce v1.2 üreme organları, sonra güncel kadın seti)

> Human Reference Atlas (HuBMAP), 3D Reference Organs, female, CC BY 4.0. Modified.

- Güncel set: organ başına sürüm numaralı nesneler (v1.0-v1.5), `https://apps.humanatlas.io/api/v1/reference-organs`.
  Her nesnenin kendi alıntı metni olabilir; güncel set için tam alıntı metni **doğrulanmadı** (yayından önce
  kontrol edilecek).

- Lisans: https://creativecommons.org/licenses/by/4.0/
- Kaynak: https://hubmapconsortium.github.io/ccf/pages/ccf-3d-reference-library.html
- Kaynağın istediği alıntı (v1.2): Browne, K., Schlehlein, H., Herr II, B. W., Quardokus, E., Bueckle, A.,
  Börner, K. (2022). HuBMAP CCF 3D Reference Object Library.
- Değişiklik notu: konumlar birleştirildi (weld), sadeleştirildi, normaller ve ortam gölgelemesi hesaplandı,
  sistem başına glb dosyalarında toplandı.
- Uygulama kadın görünümündeyken atıf satırı panelde gösterilir.

## Visible Human Female alt ekstremite (Andreassen vd., eklendi 7 Ara 2026)

> Lower extremity geometry of the Visible Human Female, Center for Orthopaedic Biomechanics,
> University of Denver (Andreassen et al. 2022), CC BY 4.0. Modified.

- Lisans: CC BY 4.0 (zip içindeki README.txt, 7 Ara 2026'da okundu).
- Kaynak: https://digitalcommons.du.edu/visiblehuman/1 ("Final 3D STL Models"); Visible Human Female kaydının DOI'si
  https://doi.org/10.56902/COB.vh.2022.1 (`.0` erkek + kadın koleksiyon sayfası, `.2` erkek kaydı; 12 Ara 2026'da
  sayfalardan doğrulandı)
- README'nin istediği alıntılar:
  - Andreassen, T. E., Hume, D. R., Hamilton, L. D., Walker, K. E., Higinbotham, S. E., & Shelburne, K. B.
    "Three-dimensional lower extremity musculoskeletal geometry of the Visible Human Female and Male."
    Scientific Data 10, 34 (2023). https://doi.org/10.1038/s41597-022-01905-2
  - Andreassen, T. E., Hume, D. R., Hamilton, L. D., Higinbotham, S. E. & Shelburne, K. B.
    "An Automated Process for 2D and 3D Finite Element Overclosure and Gap Adjustment using Radial Basis
    Function Networks." arXiv, 2022. https://doi.org/10.48550/arXiv.2209.06948
- Değişiklik notu: eksenleri ve birimi çevrildi, HRA pelvisine hizalandı (ICP), birleştirildi, sadeleştirildi.

## BoneHub Visible Human tam iskelet (eklendi 7 Ara 2026)

> Visible-Human-3d-Models, Seyed Hamidreza Alavi and Malte Asseln (University of Twente), 2026,
> doi:10.57967/hf/10464, CC BY 4.0. Modified.

- Lisans: CC BY 4.0 (veri kartı ve API etiketi `license:cc-by-4.0`, 7 Ara 2026'da okundu).
- Kaynak: https://huggingface.co/datasets/BoneHub/visible-human-3d-models (yalnız `CT/Mesh/02_Female` STL'leri).
- Veri kartının istediği alıntılar: bu veri seti (yukarıdaki) **ve** Andreassen vd. 2023 (Sci Data 10, 34;
  https://doi.org/10.1038/s41597-022-01905-2), çünkü onların hizalanmış BT'sinden türetilmiş.
- Değişiklik notu: eksenleri ve birimi çevrildi, kadın bedenine hizalandı, birleştirildi, sadeleştirildi.

## Visible Human Project (NLM): kadın bedeninin ortak kaynağı (eklendi 12 Ara 2026)

> Courtesy of the U.S. National Library of Medicine.

- Neden: kadın bedenindeki HRA (`VH_F`), Andreassen vd. ve BoneHub verilerinin hepsi Visible Human Project
  kadın verisinden (BT, kriyosekşın) türetilmiştir. NLM bu ibarenin açık ve görünür biçimde yazılmasını ister.
- Şartlar: https://www.nlm.nih.gov/databases/download/terms_and_conditions.html (son gözden geçirme 21 Mayıs 2019,
  12 Ara 2026'da birebir okundu). Özet: kaynak NLM olarak belirtilir; NLM'nin ürünü onayladığı ima edilmez;
  yeniden dağıtan, verinin en güncel sürümünü tutar ya da ürünün NLM'nin en güncel verisini yansıtmadığını
  açıkça belirtir.
- Bu yüzden "Hakkında" ekranına ve dağıtılan paketlere ek not: "Bu uygulamadaki kadın modelleri Visible Human
  Project verisinden türetilmiş üçüncü taraf veri setlerinden üretilmiştir ve NLM'nin en güncel verisini
  yansıtmayabilir. NLM bu uygulamayı onaylamamıştır."
- Telif durumu: NLM politikası ABD devlet eserlerinin telife tabi olmadığını söyler
  (https://www.nlm.nih.gov/web_policies.html); VHP görüntülerinin devlet eseri sayılıp sayılmadığı
  doğrulanmadı. Bkz. `docs/veri-kaynaklari.md` 3.6.
- Uygulamada kadın görünümünde panelde gösterilir (28 Ara 2026: HRA, BodyParts3D, BoneHub, Andreassen vd. ve NLM notu).
- **NLM renkli kesitlerinden türetilen kaslar** (`NLM:<FMA>`, 13 Ara 2026): kaynak doğrudan NLM verisi (üçüncü taraf
  veri seti değil). Aynı ibare gerekir ("Courtesy of the U.S. National Library of Medicine.") ve yukarıdaki notun
  bu kaslar için hâli: "Bu kaslar Visible Human Project renkli kesitlerinden bu projede segmente edilmiştir ve
  NLM'nin en güncel verisini yansıtmayabilir. NLM bu uygulamayı onaylamamıştır." Kesitler kadının BT'sine
  (BoneHub, Andreassen vd. hizalı BT'si) hizalanıp BoneHub kemik dönüşümleriyle yerleştirildiği için BoneHub ve
  Andreassen vd. atıfları da geçerli. Değişiklik notu: kas dokusu renkten ayrıldı, kaslara bölündü, yüzeye çevrildi,
  BT'ye hizalandı, sadeleştirildi. Paneldeki NLM notu bu kasları da kapsar.

## Utah omuz ve humerus modelleri (eklendi 12 Ara 2026; kadın dirsek ucu için)

> 3D models of the human scapula and humerus with defined anatomic landmarks (v1.11), Henninger Lab,
> University of Utah, 2026, doi:10.5281/zenodo.19077748, CC BY 4.0. Modified.

- Lisans: CC BY 4.0 (Zenodo kayıt metaverisi `cc-by-4.0`, 12 Ara 2026'da okundu; README lisans yazmıyor).
- Kaynak: https://zenodo.org/records/19077748 (Henninger, Heath B.; veri toplayanlar: Chalmers, Jacxsens, Kawakami,
  Kolz, Sulkar, Suter, Zitnay).
- Kullanılan: yalnız seçilen kadın tam humerus(lar)ının distal ucu (seçim `docs/veri-kaynaklari.md` 3.7).
- Değişiklik notu: kadın iskeletine ölçeklenip hizalandı (ICP), distal uç kesilip birleştirildi, sadeleştirildi.
- Panelde "yaklaşık (başka bir kadından uyarlandı)" diye işaretlenecek.

## BodyParts3D Japonca adları (eklendi 12 Ara 2026)

- BodyParts3D ile aynı lisans ve atıf (yukarıda). Dosyalar: `isa_parts_list.txt`, `partof_parts_list.txt`
  (kanji, kana). Yalnız gerçek Japonca içeren satırlar kullanılır.

## BoneHub: kadının tam BT'si

- BoneHub atfı (yukarıda) kapsar; ayrıca `CT/Image/02_Female.nii.gz` kullanılır (hyoid, kostal kıkırdak ve
  karın duvarı segmentasyonu için kaynak). Bu dosyadan türetilen her mesh için hem BoneHub hem Andreassen vd. hem
  NLM atfı gerekir.
- Üretilenler (13 Ara 2026): hyoid, kostal kıkırdaklar 1-10 (`CT:<FMA>` anahtarlı).
- 8-10. kostal kıkırdakların FMA kimlikleri FMA 5.1.0'dan (EBI OLS üzerinden okundu); yalnız kimlik kullanılır,
  ontoloji içeriği kopyalanmaz. FMA lisansı ayrıca okunmadı (doğrulanmadı).

## Noto Sans JP (Japonca arayüz fontu, eklendi 13 Ara 2026)

> Noto Sans JP. Copyright 2014-2021 Adobe (http://www.adobe.com/). Noto is a trademark of Google Inc.
> SIL Open Font License 1.1. Modified (character subset).

- Kaynak: `notofonts/noto-cjk`, `Sans2.004` etiketi (commit `523d033d`), `Sans/SubsetOTF/JP/NotoSansJP-Regular.otf`;
  SHA-256 `scripts/fetch-data.sh`'te. Lisans metni depodaki `LICENSE`'tan birebir okundu (13 Ara 2026).
- Ad tablosunda ayrılmış font adı (Reserved Font Name) yok: alt kümenin adı değiştirilmedi.
- OFL şartı 2: her kopyada telif notu ve lisans olmalı. `anatomy-prep` fontun yanına `assets/fonts/OFL.txt`
  yazar (telif satırı + lisansın tamamı); dağıtılan her pakete bu dosya girer. Font tek başına satılamaz (şart 1).
- Değişiklik: yalnız kullanılan karakterler (Japonca terimler, kana, CJK noktalama, tam genişlikli biçimler) `skera`
  ile ayıklandı (`anatomy-prep/src/font.rs`).

## MuscleMap tüm vücut kas segmentasyon modeli (eklendi 20 Ara 2026)

> MuscleMap Toolbox, Contrast-Agnostic Wholebody Muscle Segmentation Model Weights v1.4, doi:10.5281/zenodo.21929873, MIT License,
> Copyright (c) 2023 MuscleMap.

- Lisans: MIT (Zenodo kayıt metaverisi `mit-license` ve kayıttaki `LICENSE` dosyası, 20 Ara 2026'da birebir okundu). Kod deposu
  (github.com/MuscleMap/MuscleMap) da MIT.
- Kullanım: ağırlıklar kadının kendi BT'sinden (BoneHub, Andreassen, NLM) kas segmentasyonu üretmek için Rust'ta çalıştırılacak; ağırlıklar
  depoya ve uygulamaya girmez. MIT şartı: ağırlıklar dağıtılırsa telif notu ve lisans metni birlikte verilir.
- Önerilen alıntı (araç): Wesselink EO vd., MuscleMap: An Open-Source, Community-Supported Consortium for Whole-Body Quantitative MRI of
  Muscle. J Imaging 2024;10(11):262. doi:10.3390/jimaging10110262.
