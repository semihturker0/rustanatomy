//! Arayüz metinleri, tek yerde. İki dilde yazılır; Japonca arayüzde İngilizcesi görünür (yapı adları
//! `terms.json`dan gelir, burada değildir).

use crate::hair::Hair;
use crate::panel::Tab;
use anatomy_core::region::Region;
use anatomy_core::{Body, Lang, System};

pub struct Text {
    en: &'static str,
    tr: &'static str,
}

impl Text {
    pub fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Tr => self.tr,
            Lang::En | Lang::Ja => self.en,
        }
    }
}

macro_rules! texts {
    ($($name:ident: $en:literal, $tr:literal;)*) => {
        $(pub const $name: Text = Text { en: $en, tr: $tr };)*
        #[cfg(test)]
        const ALL: &[(&str, Text)] = &[$((stringify!($name), $name)),*];
    };
}

texts! {
    TAB_EXPLORE: "Explore", "Keşfet";
    TAB_STUDY: "Study", "Çalış";
    TAB_QUIZ: "Quiz", "Quiz";
    HELP: "How to move", "Nasıl gezilir";
    SOURCES: "Sources (CC BY 4.0)", "Kaynaklar (CC BY 4.0)";
    STATUS: "Project status", "Proje durumu";
    STATUS_INTRO: "This is an alpha: it is meant for trying out and must not be used for medical decisions.",
        "Bu bir alfa sürümüdür: denemek içindir, tıbbi karar için kullanılmaz.";
    STATUS_DONE: "Done", "Biten";
    STATUS_PARTIAL: "Works, with known flaws", "Çalışıyor, bilinen kusuru var";
    STATUS_TODO: "To do", "Kalan";
    DONE_BODIES: "Two bodies: {male} structures in the male, {female} in the female",
        "İki beden: erkekte {male}, kadında {female} yapı";
    DONE_EXPLORE: "Exploring: search, systems, body regions, hiding, X-ray, free movement",
        "Keşif: arama, sistemler, vücut bölgeleri, gizleme, X-ray, serbest dolaşma";
    DONE_QUIZ: "Two kinds of quiz; missed structures are asked again and can be practised separately",
        "İki tür quiz; yanlış bilinen yeniden sorulur ve ayrıca çalışılır";
    DONE_PROGRESS: "Progress is kept on the device; no account", "İlerleme cihazda saklanır; hesap gerekmez";
    DONE_SKIN: "Skin: no muscle, vessel or bone sticks out in our measurements",
        "Deri: ölçümümüzde deriden taşan kas, damar ya da kemik yok";
    PARTIAL_BONE: "Muscles enter the bone in places: about 7% of muscle points in the male and 9% in the female are more than 2 mm inside (measured in December 2026)",
        "Kaslar yer yer kemiğe giriyor: kas noktalarının erkekte yaklaşık %7'si, kadında %9'u 2 mm'den derinde (Aralık 2026 ölçümü)";
    PARTIAL_ADAPTED: "Female: {adapted} of {muscles} muscles are adapted from the male; the panel marks them as approximate",
        "Kadın: {muscles} kasın {adapted} tanesi erkekten uyarlama; panelde \"yaklaşık\" yazar";
    PARTIAL_MOUTH: "Female: gums and palate were rebuilt to fit the jaw, their thickness is representative; small gaps remain",
        "Kadın: diş eti ve damak çeneye göre yeniden kuruldu, kalınlıkları temsili; küçük boşluklar kaldı";
    PARTIAL_MISSING: "Missing muscles: chewing and facial muscles in both bodies",
        "Eksik kaslar: iki bedende çiğneme ve yüz kasları";
    PARTIAL_ORGANS: "Abdominal organs were shifted and slightly squeezed to make room for the added trunk muscles, more so in the female",
        "Eklenen gövde kaslarına yer açmak için karın organları kaydırıldı ve biraz sıkıştı; kadında daha çok";
    PARTIAL_REGION: "Body regions are assigned by the nearest bone, not by an anatomist",
        "Vücut bölgeleri en yakın kemiğe göre belirlendi, uzman ayırmadı";
    PARTIAL_NAMES: "Structure names are in English, partly in Japanese", "Yapı adları İngilizce, bir kısmı Japonca";
    PARTIAL_DEVICES: "Not yet tried on real phones and tablets", "Gerçek telefon ve tablette henüz denenmedi";
    TODO_EXPERT: "Review by an anatomist, and Turkish structure names", "Anatomi uzmanının denetimi ve Türkçe yapı adları";
    TODO_FEMALE: "Female: hair, external genitals, areola colour", "Kadın: saç, dış genital bölge, areola rengi";
    TODO_PLATFORMS: "Installable app: Windows first, then Android, Linux and macOS",
        "Kurulan uygulama: önce Windows, sonra Android, Linux ve macOS";
    BODY: "Body:", "Beden:";
    MALE: "Male", "Erkek";
    FEMALE: "Female", "Kadın";
    TRANSPARENT_SKIN: "Transparent skin", "Deri saydam";
    HAIR: "Hair", "Kıllar";
    PUBIC_HAIR: "Pubic hair", "Genital kıl";
    SEARCH_HINT: "Search: femur, heart…", "Ara: femur, kalça, heart…";
    NO_RESULTS: "No results.", "Sonuç yok.";
    SYSTEMS: "Systems", "Sistemler";
    LOADING: "loading…", "yükleniyor…";
    LOAD_FAILED: "could not be loaded", "yüklenemedi";
    PARTS_FAILED: "The structure list could not be loaded; search and quiz will not work.",
        "Yapı listesi yüklenemedi; arama ve quiz çalışmaz.";
    TERMS_FAILED: "The names could not be loaded; structures are shown by their codes.",
        "Yapı adları yüklenemedi; yapılar koduyla görünür.";
    PICK_SOMETHING: "Click a structure or search.", "Bir yapıya tıkla ya da ara.";
    NO_TRANSLATION: "(no translation in this language, shown in English)",
        "(bu dilde çeviri yok, İngilizce gösteriliyor)";
    FROM_MALE: "approximate: adapted from the male model", "yaklaşık: erkek modelden uyarlandı";
    FROM_DONOR: "approximate: adapted from another woman's scan",
        "yaklaşık: başka bir kadının taramasından uyarlandı";
    FROM_CT: "source: segmented from this woman's CT", "kaynak: bu kadının BT'sinden çıkarıldı";
    FROM_CRYO: "source: this woman's color cryosections", "kaynak: bu kadının renkli kesitlerinden";
    SYSTEM: "system:", "sistem:";
    PARENT: "part of:", "üst yapı:";
    FOCUS: "Focus", "Odakla";
    HIDE: "Hide", "Gizle";
    DESELECT: "Deselect (Esc)", "Seçimi kaldır (Esc)";
    SHOW_HIDDEN: "Show hidden", "Gizlenenleri göster";
    OTHERS: "Others:", "Diğerleri:";
    OTHERS_NORMAL: "Normal", "Normal";
    OTHERS_HIDDEN: "Hidden", "Gizli";
    OTHERS_XRAY: "X-ray", "X-ray";
    VIEW: "View:", "Bakış:";
    VIEW_FRONT: "Front", "Ön";
    VIEW_BACK: "Back", "Arka";
    VIEW_RIGHT: "Right", "Sağ";
    VIEW_LEFT: "Left", "Sol";
    VIEW_RESET: "Reset", "Başa dön";
    REGION: "Region:", "Bölge:";
    REGION_ALL: "Whole body", "Tüm beden";
    REGION_HEAD: "Head & neck", "Baş ve boyun";
    REGION_CHEST: "Chest & back", "Göğüs ve sırt";
    REGION_ABDOMEN: "Abdomen & pelvis", "Karın ve leğen";
    REGION_ARM: "Arm", "Kol";
    REGION_LEG: "Leg", "Bacak";
    CAMERA_HELP: "Left drag: rotate · Right drag: pan · Wheel / two fingers: zoom",
        "Sol sürükle: döndür · Sağ sürükle: kaydır · Tekerlek / iki parmak: yakınlaştır";
    DATA_MALE: "BodyParts3D © DBCLS, CC BY 4.0 (modified)", "BodyParts3D © DBCLS, CC BY 4.0 (değiştirildi)";
    DATA_FEMALE: "Data (CC BY 4.0, all modified):", "Veriler (CC BY 4.0, hepsi değiştirildi):";
    DATA_BP3D: "• BodyParts3D, © The Database Center for Life Science (parts adapted from the male)",
        "• BodyParts3D, © The Database Center for Life Science (erkekten uyarlanan parçalar)";
    DATA_NLM: "NLM has not endorsed this application; the models may not reflect the most current data available from NLM.",
        "NLM bu uygulamayı onaylamamıştır; modeller NLM'nin en güncel verisini yansıtmayabilir.";

    QUIZ_TOO_FEW: "Not enough structures in the open systems and this region. Turn on a system or choose a larger region.",
        "Açık sistemlerde ve bu bölgede yeterli yapı yok. Bir sistem aç ya da bölgeyi genişlet.";
    QUIZ_DONE: "Quiz finished", "Quiz bitti";
    QUIZ_NONE_ANSWERED: "No questions answered.", "Cevaplanan soru yok.";
    QUIZ_MISSED: "Missed (click to view):", "Yanlış bilinenler (görmek için tıkla):";
    QUIZ_LEARNED: "Green: you got it right the second time.", "Yeşil: tekrarında doğru bildin.";
    REPEAT: "Once more: you missed this one", "Bir kez daha: bunu kaçırmıştın";
    STUDY_EMPTY: "Nothing practised yet. Start a round in the Quiz tab; what you miss is collected here.",
        "Henüz çalışılan yapı yok. Quiz sekmesinden bir tur başlat; yanlış bildiklerin burada toplanır.";
    STUDY_ELSEWHERE: "What you struggle with is in another body or region.", "Zorlandıkların başka bedende ya da bölgede.";
    STUDY_ASKED: "Structures practised", "Çalışılan yapı";
    STUDY_KNOWN: "Known", "Bilinen";
    STUDY_KNOWN_HELP: "Answered correctly at least twice in a row.", "En az iki kez üst üste doğru bilinen.";
    STUDY_STRUGGLING: "Struggling", "Zorlanılan";
    PRACTICE: "Practise my mistakes", "Yanlışlarımı çalış";
    PRACTICE_HELP: "Asks only what you struggle with; two right answers in a row remove a structure from the list.",
        "Yalnız zorlandıklarını sorar; üst üste iki doğru yapıyı listeden çıkarır.";
    FREE_MOVE: "Free movement", "Serbest dolaşma";
    FREE_HELP: "Left drag: turn around the point you hold · Right drag: pan · Wheel: move towards the cursor, also into the body · W A S D, Q E: fly (Shift: faster) · \"Reset\": back",
        "Sol sürükle: tuttuğun noktanın çevresinde dön · Sağ sürükle: kaydır · Tekerlek: imlece doğru ilerle, bedenin içine de girer · W A S D, Q E: uç (Shift: hızlı) · kaybolursan: \"Başa dön\"";
    RESET: "Delete progress", "İlerlemeyi sil";
    RESET_SURE: "Delete all quiz progress? This cannot be undone.", "Bütün quiz ilerlemesi silinsin mi? Geri alınamaz.";
    RESET_YES: "Delete", "Sil";
    RESET_NO: "Cancel", "Vazgeç";
    SAVE_BROKEN: "The saved progress could not be read; starting fresh. The old file was kept.",
        "Kayıtlı ilerleme okunamadı, baştan başlandı. Eski dosya saklandı.";
    SAVE_NEWER: "The saved progress belongs to a newer version; nothing will be saved now.",
        "Kayıtlı ilerleme daha yeni bir sürüme ait; bu oturumda kayıt yapılmaz.";
    SAVE_FAILED: "Progress cannot be saved on this device.", "İlerleme bu cihaza kaydedilemiyor.";
    QUIZ_CLOSE: "Close summary", "Özeti kapat";
    QUIZ_SOURCE: "Questions come from the open systems and the chosen region.", "Sorular açık sistemlerden ve seçili bölgeden gelir.";
    QUIZ_FIND: "Find the named structure", "Adı verilen yapıyı bul";
    QUIZ_NAME: "Name the marked structure", "İşaretli yapının adını seç";
    CORRECT: "Correct", "Doğru";
    WRONG: "Wrong", "Yanlış";
    SKIPPED: "Skipped", "Geçilen";
    QUESTION: "Question", "Soru";
    PREPARING: "Preparing…", "Soru hazırlanıyor…";
    FIND_PROMPT: "Find and click:", "Modelde bul ve tıkla:";
    NAME_PROMPT: "What is the marked structure?", "İşaretli yapının adı ne?";
    IS_CORRECT: "Correct!", "Doğru!";
    IS_WRONG: "Wrong.", "Yanlış.";
    YOU_CLICKED: "You clicked:", "Tıkladığın:";
    NOW_MARKED: "The right structure is now marked.", "Doğru yapı modelde işaretlendi.";
    SEE_RESULT: "See result", "Sonucu gör";
    NEXT: "Next", "Sonraki";
    SKIP: "Skip", "Geç";
    FINISH: "Finish", "Bitir";

    SKELETAL: "Skeletal", "İskelet";
    MUSCULAR: "Muscular", "Kas";
    NERVOUS: "Nervous", "Sinir";
    CARDIOVASCULAR: "Cardiovascular", "Dolaşım";
    RESPIRATORY: "Respiratory", "Solunum";
    DIGESTIVE: "Digestive", "Sindirim";
    URINARY: "Urinary", "Üriner";
    REPRODUCTIVE: "Reproductive", "Üreme";
    SENSORY: "Sensory (eye)", "Duyu (göz)";
    ENDOCRINE: "Endocrine", "Endokrin";
    INTEGUMENTARY: "Integumentary", "Deri";
    OTHER: "Other", "Diğer";
}

pub fn system(s: System, lang: Lang) -> &'static str {
    match s {
        System::Skeletal => SKELETAL,
        System::Muscular => MUSCULAR,
        System::Nervous => NERVOUS,
        System::Cardiovascular => CARDIOVASCULAR,
        System::Respiratory => RESPIRATORY,
        System::Digestive => DIGESTIVE,
        System::Urinary => URINARY,
        System::Reproductive => REPRODUCTIVE,
        System::Sensory => SENSORY,
        System::Endocrine => ENDOCRINE,
        System::Integumentary => INTEGUMENTARY,
        System::Other => OTHER,
    }
    .get(lang)
}

pub fn tab(t: Tab, lang: Lang) -> &'static str {
    match t {
        Tab::Explore => TAB_EXPLORE,
        Tab::Study => TAB_STUDY,
        Tab::Quiz => TAB_QUIZ,
    }
    .get(lang)
}

/// `None`: bütün beden.
pub fn region(r: Option<Region>, lang: Lang) -> &'static str {
    match r {
        None => REGION_ALL,
        Some(Region::HeadNeck) => REGION_HEAD,
        Some(Region::Chest) => REGION_CHEST,
        Some(Region::Abdomen) => REGION_ABDOMEN,
        Some(Region::Arm) => REGION_ARM,
        Some(Region::Leg) => REGION_LEG,
    }
    .get(lang)
}

pub fn hair(h: Hair, lang: Lang) -> &'static str {
    match h {
        Hair::Head => HAIR,
        Hair::Pubic => PUBIC_HAIR,
    }
    .get(lang)
}

pub fn body(b: Body, lang: Lang) -> &'static str {
    match b {
        Body::Male => MALE,
        Body::Female => FEMALE,
    }
    .get(lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// İngilizce arayüzde Türkçe yazı kalmıştı: Türkçeye özgü harf İngilizce metinde geçemez.
    #[test]
    fn english_texts_are_english() {
        for (name, t) in ALL {
            assert!(!t.en.is_empty() && !t.tr.is_empty(), "{name} boş");
            assert!(
                !t.en.contains(|c| "çğıöşüÇĞİÖŞÜ".contains(c)),
                "{name}: {}",
                t.en
            );
        }
    }
}
