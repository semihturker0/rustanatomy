# Çalışma kuralları

Durum: taslak, 27 Aralık 2026. *Öneri* yazan sayılar henüz kararlaştırılmadı.

Bu kurallar projeye giren her veri, denenen her yöntem ve yayınlanan her model için geçerlidir.

## 1. Kaynağın güven derecesi yazılır

| Derece | Kaynak | Örnek |
|---|---|---|
| A | Gerçek bedenden ölçüm ya da görüntü | BT, renkli kesit, kadavra ölçümü |
| B | Ders kitabı, atlas, bilimsel derleme, ontoloji | Gray 1918, FMA |
| C | Başka modelden türetme ya da yapay zekâ çıktısı | Erkekten uyarlanan kas, otomatik segmentasyon |

- Aynı kökten gelen iki kaynak tek kaynak sayılır. Örnek: BodyParts3D ve ondan türeyen bir atlas.
- Kaynaklar çelişirse derecesi yüksek olan seçilir. Dereceler eşitse kayıt "çelişkili" kalır; seçim ve nedeni yazılır.
- C dereceli yapı uygulamada "yaklaşık" diye gösterilir.
- Lisansı kaynağın kendi sayfasında okunmamış veri modele girmez.

## 2. Her bilginin izi tutulur

Her kayıtta şunlar bulunur: yapının FMA kimliği, değer, kaynak, sayfa ya da dosya adı, sürüm, lisans, derece, ekleme tarihi.

Örnek:

| Yapı | Bilgi | Kaynak | Derece | İkinci kaynak |
|---|---|---|---|---|
| Latissimus dorsi | Kaynaktaki tarife göre humerusta sonlanır | Gray 1918, s. 432 | B | aranıyor |

Bulunamayan bilgi boş bırakılmaz, "bulunamadı" yazılır ve nerelere bakıldığı eklenir.

## 3. Başarı şartı denemeden önce yazılır

Her deneme şu altı satırla başlar: amaç, yöntem, girdi, başarı şartı, bırakma şartı, tarih. Sonuç görüldükten sonra şart değiştirilmez; değişmesi gerekiyorsa yeni deneme açılır.

Bir model ancak bütün şartları birlikte sağlarsa geçer:

| Şart | Sınır |
|---|---|
| İstenmeyen çakışma | Noktaların en çok on binde 1'i |
| Çakışma sayılacak derinlik | 0,5 mm'den fazlası (*öneri*) |
| Hacim değişimi, yapı başına | En çok %5 (*öneri*) |
| Yapışma | Her kas, haritadaki başlangıç ve bitiş yerine bağlı; en çok 1 mm boşluk (*öneri*) |
| Şekil | Ezilme, kırışma, yırtılma yok; önce ve sonra aynı açıdan resimle bakılır |
| Oranlar | Bedenin ölçüleri gerçek insan ölçümlerinin aralığında |

- "Doğal" sayılıp çakışma dışında tutulan her çift adıyla ve kaynağıyla listelenir. Toptan istisna yapılmaz.
- Altın oran, yalnız gerçek ölçümlerle doğrulandığı yerde kullanılır.

## 4. Önce cevabı bilinen örnekte denenir

1. **Ölçüm aracı sınanır.** İçeride ve dışarıda olduğu bilinen noktalar verilir; doğru ayıramayan araçla ölçüm yapılmaz.
2. **Yöntem sınanır.** Düzgün bir yapı bilerek bozulur, yöntemden eski hâline getirmesi istenir.
3. **Küçük bölgede denenir.** Geçerse tüm bedene uygulanır.
4. **Sonucu başka bir araç ölçer.** Yöntemin kendi sayacı tek başına kanıt sayılmaz.

## 5. Her deneme kayda geçer

Başarısız olanlar da silinmez. Kayıtta yöntem, ölçülen sonuç, sorun, karar ve sonraki adım yer alır. Yayınlanan her modelin hangi veri ve hangi denemeyle üretildiği bu kayıttan bulunabilir.
