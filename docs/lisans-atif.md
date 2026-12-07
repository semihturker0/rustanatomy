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
