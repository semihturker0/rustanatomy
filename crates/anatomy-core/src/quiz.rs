//! Quiz mantığı: soru havuzu, çeldirici seçimi, skor. Arayüzden ve Bevy'den bağımsız.
//!
//! İki kip (docs/yol-haritasi.md, Faz 4): "adı ver, parçayı bul" ve "göster, adını bul".

use crate::{FmaId, Lang, System, TermTable};
use std::collections::{HashMap, HashSet, VecDeque};

/// Bir turdaki soru sayısı (havuz küçükse daha az).
pub const ROUND_LENGTH: usize = 10;
/// "Adını seç" kipinde seçenek sayısı.
pub const OPTIONS: usize = 4;
/// Çeldiriciler, hedefe en yakın bu kadar adayın içinden rastgele seçilir: hep aynı üçü gelmesin.
const NEAREST: usize = 8;
/// Yanlış bilinen yapı, araya bu kadar başka soru girince yeniden sorulur (tur sonunda beklenmez).
const REPEAT_AFTER: usize = 3;
/// Bir yapı turda en çok bu kadar kez yeniden sorulur: bilinmeyen yapı turu uzatıp durmasın.
const MAX_REPEATS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Adı verilen yapıyı modelde tıkla.
    Find,
    /// İşaretli yapının adını seç.
    Name,
}

/// Sorulabilecek bir yapı. `name` İngilizce addır: taraf ve tekillik ona göre belirlenir.
#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub system: System,
    pub parent: Option<String>,
    /// Sınır kutusunun merkezi (metre).
    pub center: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Addaki taraf ve tarafsız ad: "left femur" -> (Left, "femur"). İki taraf da geçiyorsa
/// ("right branch of left portal vein") taraf belirsizdir, ad olduğu gibi kalır.
pub fn split_side(name: &str) -> (Option<Side>, String) {
    let name = name.to_lowercase();
    let has = |w: &str| name.split_whitespace().any(|x| x == w);
    let side = match (has("left"), has("right")) {
        (true, false) => Side::Left,
        (false, true) => Side::Right,
        _ => return (None, name),
    };
    let base: Vec<&str> = name
        .split_whitespace()
        .filter(|w| !matches!(*w, "left" | "right"))
        .collect();
    (Some(side), base.join(" "))
}

/// Küçük, bağımlılıksız rastgele üreteç (SplitMix64); quiz için yeterli.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, (self.next() % (i as u64 + 1)) as usize);
        }
    }
}

/// Hangisinin sorulduğu belli olmayanları atar: adı birden çok yapıda geçenler (ör. kadın bedende üç ayrı
/// "sigmoid artery") ve daha belirli adlıları varken genel kalanlar ("intervertebral disk of ninth thoracic
/// vertebra" varken "intervertebral disk": ikisi de doğru cevap gibi görünür).
pub fn unambiguous(items: Vec<Item>) -> Vec<Item> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for i in &items {
        *count.entry(i.name.to_lowercase()).or_default() += 1;
    }
    let generic: HashSet<String> = count
        .keys()
        .flat_map(|n| n.match_indices(" of ").map(|(at, _)| n[..at].to_owned()))
        .collect();
    items
        .into_iter()
        .filter(|i| {
            let name = i.name.to_lowercase();
            count[&name] == 1 && !generic.contains(&name)
        })
        .collect()
}

/// Yapının türü: "of"tan önceki son kelime ("intervertebral disk of fifth lumbar vertebra" -> "disk").
fn head(base: &str) -> &str {
    let phrase = base.split(" of ").next().unwrap_or(base);
    phrase.split_whitespace().last().unwrap_or(phrase)
}

/// `target` için üç çeldirici: aynı sistemden, konumca en yakınlardan. Yeterli aday yoksa `None`.
///
/// Yalnız ada bakarak elenebilen seçenekler geri plana atılır: hedefle aynı tarafta olmayanlar ve
/// hedeften farklı bir türün tekrarları (omur sorulurken üç disk). Hedefin ayna eşi, üst ya da alt
/// yapısı çeldirici olmaz; seçeneklerin tarafsız adları birbirinden farklıdır.
pub fn distractors(items: &[Item], target: usize, rng: &mut Rng) -> Option<Vec<usize>> {
    let t = &items[target];
    let (side, base) = split_side(&t.name);
    let related = |i: &Item| {
        i.parent.as_deref() == Some(t.id.as_str()) || t.parent.as_deref() == Some(i.id.as_str())
    };
    struct Near {
        index: usize,
        other_side: bool,
        distance: f32,
        base: String,
    }
    let mut near: Vec<Near> = items
        .iter()
        .enumerate()
        .filter(|(k, i)| *k != target && i.system == t.system && !related(i))
        .map(|(index, i)| {
            let (s, base) = split_side(&i.name);
            Near {
                index,
                other_side: s != side,
                distance: (0..3).map(|a| (i.center[a] - t.center[a]).powi(2)).sum(),
                base,
            }
        })
        .collect();
    near.sort_by(|a, b| {
        a.other_side
            .cmp(&b.other_side)
            .then(a.distance.total_cmp(&b.distance))
    });

    let mut names = HashSet::from([base.clone()]);
    near.retain(|c| names.insert(c.base.clone()));
    let mut heads = HashSet::new();
    let (mut good, weak): (Vec<Near>, Vec<Near>) = near.into_iter().partition(|c| {
        let h = head(&c.base);
        !c.other_side && (h == head(&base) || heads.insert(h.to_owned()))
    });
    good.truncate(NEAREST);
    // Zayıf adaylar ancak iyiler yetmezse kullanılır.
    let short = (OPTIONS - 1).saturating_sub(good.len());
    good.extend(weak.into_iter().take(short));
    if good.len() < OPTIONS - 1 {
        return None;
    }
    rng.shuffle(&mut good);
    Some(good.iter().take(OPTIONS - 1).map(|c| c.index).collect())
}

/// Seçeneklerin yazılacağı dil. Biri bile çevrilmemişse ya da çeviriler aynıysa hepsi İngilizce:
/// yoksa farklı dildeki seçenek göze batar ve cevabı ele verir.
pub fn options_lang(terms: &TermTable, ids: &[String], lang: Lang) -> Lang {
    let mut seen = HashSet::new();
    let ok = ids.iter().all(
        |id| matches!(terms.name(&FmaId(id.clone()), lang), Some((n, false)) if seen.insert(n)),
    );
    if ok {
        lang
    } else {
        Lang::En
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Score {
    pub correct: usize,
    pub wrong: usize,
    pub skipped: usize,
}

impl Score {
    pub fn asked(&self) -> usize {
        self.correct + self.wrong + self.skipped
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    /// Doğru cevap.
    pub target: String,
    /// `Name` kipinde karışık sıralı dört seçenek; `Find` kipinde boş.
    pub options: Vec<String>,
    /// Verilen cevap; `None` = bekleniyor.
    pub given: Option<String>,
    /// Bu turda yanlış bilinmiş yapının tekrarı: skoru değiştirmez.
    pub repeat: bool,
}

/// Yeniden sorulmayı bekleyen yapı.
#[derive(Debug, Clone)]
struct Repeat {
    item: usize,
    /// Gösterilen soru sayısı buna ulaşınca sorulur.
    due: usize,
    /// Kaçıncı tekrar olacak (1'den).
    count: usize,
}

/// Bir quiz turu.
///
/// Akış: `candidate` sıradaki adayı gösterir; çağıran ya `ask` ile sorar ya `reject` ile atlar
/// (ör. modelde görünmüyorsa). Sonra `answer` + `advance` ya da `skip`.
/// Yanlış bilinen yapı birkaç soru sonra yeniden aday olur; skor yalnız ilk cevaba bakar.
#[derive(Debug, Clone)]
pub struct Round {
    kind: Kind,
    items: Vec<Item>,
    /// Sorulacak adaylar; sondan alınır.
    queue: Vec<usize>,
    rng: Rng,
    length: usize,
    question: Option<Question>,
    score: Score,
    /// Yanlış cevaplanan yapılar, sırayla.
    missed: Vec<String>,
    /// Yanlış bilinip tekrarında doğru bilinenler.
    learned: Vec<String>,
    repeats: VecDeque<Repeat>,
    /// Ekrandaki sorunun yapısı ve kaçıncı tekrarı olduğu (0: ilk soruluş).
    current: (usize, usize),
    /// Şimdiye kadar gösterilen soru, tekrarlar dahil.
    shown: usize,
}

impl Round {
    /// Havuz seçenek üretmeye yetmiyorsa `None`.
    pub fn new(kind: Kind, items: Vec<Item>, seed: u64) -> Option<Round> {
        Self::build(kind, items, None, seed)
    }

    /// Yalnız `targets`ın sorulduğu tur ("yanlışlarımı çalış"); çeldiriciler bütün `items`tan gelir.
    pub fn practice(
        kind: Kind,
        items: Vec<Item>,
        targets: &HashSet<String>,
        seed: u64,
    ) -> Option<Round> {
        Self::build(kind, items, Some(targets), seed)
    }

    fn build(
        kind: Kind,
        items: Vec<Item>,
        targets: Option<&HashSet<String>>,
        seed: u64,
    ) -> Option<Round> {
        let items = unambiguous(items);
        let mut rng = Rng::new(seed);
        let mut queue: Vec<usize> = (0..items.len()).collect();
        rng.shuffle(&mut queue);
        if let Some(t) = targets {
            queue.retain(|i| t.contains(&items[*i].id));
        }
        // Aynı yapının sağı ve solu aynı turda sorulmaz.
        let mut bases = HashSet::new();
        queue.retain(|i| bases.insert(split_side(&items[*i].name).1));
        // Çalışma turunda tek zorlanılan yapı da sorulur.
        let enough = if targets.is_some() { 1 } else { OPTIONS };
        if queue.len() < enough || items.len() < OPTIONS {
            return None;
        }
        Some(Round {
            kind,
            length: ROUND_LENGTH.min(queue.len()),
            items,
            queue,
            rng,
            question: None,
            score: Score::default(),
            missed: Vec::new(),
            learned: Vec::new(),
            repeats: VecDeque::new(),
            current: (0, 0),
            shown: 0,
        })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn length(&self) -> usize {
        self.length
    }

    pub fn score(&self) -> Score {
        self.score
    }

    pub fn missed(&self) -> &[String] {
        &self.missed
    }

    /// Yanlış bilinip aynı turda sonradan doğru bilinenler.
    pub fn learned(&self) -> &[String] {
        &self.learned
    }

    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    /// Yeni soru kalmadı: soru sayısı doldu ya da aday bitti.
    fn no_new(&self) -> bool {
        self.score.asked() >= self.length || self.queue.is_empty()
    }

    /// Tur bitti mi: ne yeni soru ne de bekleyen tekrar kaldı.
    pub fn finished(&self) -> bool {
        self.question.is_none() && self.no_new() && self.repeats.is_empty()
    }

    /// Ekrandaki cevaplanmış sorudan sonra tur bitiyor mu ("Sonraki" yerine "Sonucu gör")?
    pub fn is_last(&self) -> bool {
        self.no_new() && self.repeats.is_empty()
    }

    /// Sıradaki soru bir tekrar mı? Vakti gelen tekrar yeni sorudan önce gelir; yeni soru kalmadıysa beklenmez.
    fn repeat_is_next(&self) -> bool {
        self.repeats
            .front()
            .is_some_and(|r| self.no_new() || self.shown >= r.due)
    }

    /// Sorulmayı bekleyen aday; soru ekrandayken ya da tur bitince `None`.
    pub fn candidate(&self) -> Option<&Item> {
        if self.question.is_some() || self.finished() {
            return None;
        }
        let next = if self.repeat_is_next() {
            self.repeats.front().map(|r| r.item)
        } else {
            self.queue.last().copied()
        };
        next.map(|i| &self.items[i])
    }

    /// Sıradaki adayı kuyruktan al: yapı ve kaçıncı tekrarı olduğu.
    fn take_candidate(&mut self) -> Option<(usize, usize)> {
        self.candidate()?;
        if self.repeat_is_next() {
            self.repeats.pop_front().map(|r| (r.item, r.count))
        } else {
            self.queue.pop().map(|i| (i, 0))
        }
    }

    pub fn reject(&mut self) {
        self.take_candidate();
    }

    /// Sıradaki adayı sor. `Name` kipinde çeldirici bulunamazsa aday atlanır.
    pub fn ask(&mut self) {
        let Some((target, count)) = self.take_candidate() else {
            return;
        };
        let mut options = Vec::new();
        if self.kind == Kind::Name {
            let Some(mut picks) = distractors(&self.items, target, &mut self.rng) else {
                return;
            };
            picks.push(target);
            self.rng.shuffle(&mut picks);
            options = picks.iter().map(|i| self.items[*i].id.clone()).collect();
        }
        self.question = Some(Question {
            target: self.items[target].id.clone(),
            options,
            given: None,
            repeat: count > 0,
        });
        self.current = (target, count);
        self.shown += 1;
    }

    /// Cevap ver. Soru yoksa ya da zaten cevaplandıysa `None`, değilse doğru mu.
    pub fn answer(&mut self, id: &str) -> Option<bool> {
        let q = self.question.as_mut().filter(|q| q.given.is_none())?;
        q.given = Some(id.to_owned());
        let correct = q.target == id;
        match (q.repeat, correct) {
            (false, true) => self.score.correct += 1,
            (false, false) => {
                self.score.wrong += 1;
                self.missed.push(q.target.clone());
            }
            (true, true) => self.learned.push(q.target.clone()),
            (true, false) => {}
        }
        let (item, count) = self.current;
        if !correct && count < MAX_REPEATS {
            self.repeats.push_back(Repeat {
                item,
                due: self.shown + REPEAT_AFTER,
                count: count + 1,
            });
        }
        Some(correct)
    }

    /// Cevaplanmamış soruyu geç.
    pub fn skip(&mut self) {
        if let Some(q) = self.question.take_if(|q| q.given.is_none()) {
            // Geçilen tekrar yeniden sorulmaz, skora da yazılmaz.
            if !q.repeat {
                self.score.skipped += 1;
            }
        }
    }

    /// Cevaplanmış sorudan sonrakine geç.
    pub fn advance(&mut self) {
        if self.question.as_ref().is_some_and(|q| q.given.is_some()) {
            self.question = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Term;

    fn item(id: &str, name: &str, system: System, x: f32) -> Item {
        Item {
            id: id.into(),
            name: name.into(),
            system,
            parent: None,
            center: [x, 0.0, 0.0],
        }
    }

    /// 12 kemik, sağlı sollu, konumları sırayla uzaklaşır; araya kaslar da katılır.
    fn pool() -> Vec<Item> {
        let mut v = Vec::new();
        for k in 0..12 {
            let x = k as f32;
            v.push(item(
                &format!("L{k}"),
                &format!("left bone {k}"),
                System::Skeletal,
                x,
            ));
            v.push(item(
                &format!("R{k}"),
                &format!("right bone {k}"),
                System::Skeletal,
                -x,
            ));
            v.push(item(
                &format!("M{k}"),
                &format!("left muscle {k}"),
                System::Muscular,
                x,
            ));
        }
        v
    }

    fn index(items: &[Item], id: &str) -> usize {
        items.iter().position(|i| i.id == id).unwrap()
    }

    #[test]
    fn side_is_split_from_name() {
        assert_eq!(split_side("Left femur"), (Some(Side::Left), "femur".into()));
        assert_eq!(
            split_side("ulnar head of right pronator teres"),
            (Some(Side::Right), "ulnar head of pronator teres".into())
        );
        assert_eq!(split_side("atlas").0, None);
        assert_eq!(split_side("right branch of left portal vein").0, None);
    }

    #[test]
    fn shared_names_are_dropped() {
        let v = unambiguous(vec![
            item("a", "Sigmoid artery", System::Cardiovascular, 0.0),
            item("b", "sigmoid artery", System::Cardiovascular, 1.0),
            item("c", "aorta", System::Cardiovascular, 2.0),
        ]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, "c");
    }

    #[test]
    fn generic_name_is_dropped_when_specific_ones_exist() {
        let v = unambiguous(vec![
            item("g", "intervertebral disk", System::Skeletal, 0.0),
            item("a", "Intervertebral disk of axis", System::Skeletal, 1.0),
            item("b", "axis", System::Skeletal, 2.0),
            item("c", "aorta", System::Cardiovascular, 3.0),
            item("d", "arch of aorta", System::Cardiovascular, 4.0),
        ]);
        let ids: Vec<&str> = v.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"]);
    }

    #[test]
    fn practice_round_asks_only_the_targets() {
        let targets = HashSet::from(["L2".to_owned(), "R5".to_owned(), "yok".to_owned()]);
        let mut r = Round::practice(Kind::Name, pool(), &targets, 4).unwrap();
        assert_eq!(r.length(), 2);
        let mut asked = HashSet::new();
        while !r.finished() {
            r.ask();
            if let Some(q) = r.question().cloned() {
                assert_eq!(q.options.len(), OPTIONS);
                r.answer(&q.target);
                asked.insert(q.target);
                r.advance();
            }
        }
        assert_eq!(asked, HashSet::from(["L2".to_owned(), "R5".to_owned()]));
        assert!(Round::practice(Kind::Name, pool(), &HashSet::new(), 4).is_none());
    }

    #[test]
    fn distractors_are_near_same_system_and_same_side() {
        let items = pool();
        let t = index(&items, "L0");
        let mut seen = HashSet::new();
        for seed in 0..50 {
            let d = distractors(&items, t, &mut Rng::new(seed)).unwrap();
            assert_eq!(d.len(), 3);
            for i in d {
                assert_eq!(items[i].system, System::Skeletal);
                assert_eq!(split_side(&items[i].name).0, Some(Side::Left));
                assert!(items[i].center[0] <= NEAREST as f32);
                seen.insert(i);
            }
        }
        assert!(seen.len() > 3, "hep aynı çeldiriciler");
    }

    #[test]
    fn other_kinds_are_not_repeated() {
        let mut items = Vec::new();
        for k in 0..6 {
            let x = k as f32;
            let v = format!("thoracic vertebra {k}");
            // Tür son kelimedir; sayı başta olmalı.
            items.push(item(
                &format!("v{k}"),
                &format!("{k}th thoracic vertebra"),
                System::Skeletal,
                x,
            ));
            items.push(item(
                &format!("d{k}"),
                &format!("intervertebral disk of {v}"),
                System::Skeletal,
                x + 0.1,
            ));
        }
        let t = index(&items, "v2");
        for seed in 0..50 {
            let d = distractors(&items, t, &mut Rng::new(seed)).unwrap();
            let disks = d.iter().filter(|i| items[**i].id.starts_with('d')).count();
            assert!(disks <= 1, "{disks} disk");
        }
        // Başka tür yoksa tekrar eden tür yine kullanılır.
        items.retain(|i| i.id == "v2" || i.id.starts_with('d'));
        let t = index(&items, "v2");
        assert!(distractors(&items, t, &mut Rng::new(1)).is_some());
    }

    #[test]
    fn mirror_twin_parent_and_child_are_not_distractors() {
        let mut items = vec![
            item("t", "left femur", System::Skeletal, 0.0),
            item("twin", "right femur", System::Skeletal, 0.1),
            item("child", "left femoral head", System::Skeletal, 0.1),
            item("parent", "left thigh bone set", System::Skeletal, 0.1),
            item("a", "left tibia", System::Skeletal, 1.0),
            item("b", "left fibula", System::Skeletal, 2.0),
        ];
        items[2].parent = Some("t".into());
        items[0].parent = Some("parent".into());
        assert_eq!(distractors(&items, 0, &mut Rng::new(1)), None);
        // Aynı tarafta yeterli aday yoksa öteki taraf da kullanılır.
        items.push(item("c", "right patella", System::Skeletal, 3.0));
        let mut d = distractors(&items, 0, &mut Rng::new(1)).unwrap();
        d.sort();
        assert_eq!(d, [4, 5, 6]);
    }

    #[test]
    fn options_do_not_mix_languages() {
        let mut t = TermTable::default();
        let mut add = |id: &str, lang, name: &str| {
            t.insert(
                FmaId(id.into()),
                lang,
                Term {
                    name: name.into(),
                    ..Default::default()
                },
            )
        };
        for id in ["a", "b", "c"] {
            add(id, Lang::En, id);
        }
        add("a", Lang::Ja, "骨");
        add("b", Lang::Ja, "筋");
        add("c", Lang::Tr, "kemik");
        let ids = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(options_lang(&t, &ids(&["a", "b"]), Lang::Ja), Lang::Ja);
        assert_eq!(options_lang(&t, &ids(&["a", "b", "c"]), Lang::Ja), Lang::En);
        // İki yapının çevirisi aynıysa da İngilizce.
        t.insert(
            FmaId("c".into()),
            Lang::Ja,
            Term {
                name: "骨".into(),
                ..Default::default()
            },
        );
        assert_eq!(options_lang(&t, &ids(&["a", "b", "c"]), Lang::Ja), Lang::En);
    }

    #[test]
    fn name_round_scores_and_finishes() {
        let mut r = Round::new(Kind::Name, pool(), 7).unwrap();
        assert_eq!(r.length(), ROUND_LENGTH);
        let mut asked = HashSet::new();
        for k in 0..ROUND_LENGTH {
            assert!(!r.finished());
            r.ask();
            let mut q = r.question().unwrap().clone();
            if q.repeat {
                r.skip(); // tekrarlar ayrı sınanıyor
                r.ask();
                q = r.question().unwrap().clone();
            }
            assert_eq!(q.options.len(), OPTIONS);
            assert_eq!(q.options.iter().filter(|o| **o == q.target).count(), 1);
            assert_eq!(q.options.iter().collect::<HashSet<_>>().len(), OPTIONS);
            assert!(asked.insert(q.target.clone()), "soru tekrarlandı");
            match k {
                0 => r.skip(),
                1 => {
                    let wrong = q.options.iter().find(|o| **o != q.target).unwrap();
                    assert_eq!(r.answer(wrong), Some(false));
                    // İkinci cevap ve cevaptan sonra geçme skoru değiştirmez.
                    assert_eq!(r.answer(&q.target), None);
                    r.skip();
                    assert_eq!(r.missed(), [q.target]);
                    r.advance();
                }
                _ => {
                    assert_eq!(r.answer(&q.target), Some(true));
                    r.advance();
                }
            }
        }
        assert!(r.finished());
        assert!(r.candidate().is_none());
        assert_eq!(
            r.score(),
            Score {
                correct: ROUND_LENGTH - 2,
                wrong: 1,
                skipped: 1
            }
        );
    }

    #[test]
    fn last_question_stays_until_advanced() {
        let mut r = Round::new(Kind::Find, pool(), 3).unwrap();
        for _ in 0..ROUND_LENGTH - 1 {
            r.ask();
            r.skip();
        }
        r.ask();
        assert!(r.question().unwrap().options.is_empty());
        r.advance(); // cevapsızken ilerlemez
        assert!(r.question().is_some());
        r.answer("başka");
        assert!(!r.finished()); // doğru cevap hâlâ ekranda
        assert!(!r.is_last()); // yanlış bilinen yapı bir kez daha gelecek
        r.advance();
        assert!(!r.finished());
        r.ask();
        let q = r.question().unwrap().clone();
        assert!(q.repeat);
        assert_eq!(r.answer(&q.target), Some(true));
        assert!(r.is_last());
        r.advance();
        assert!(r.finished());
    }

    #[test]
    fn missed_structure_returns_after_a_few_questions_without_changing_the_score() {
        let mut r = Round::new(Kind::Name, pool(), 5).unwrap();
        let mut order = Vec::new();
        while !r.finished() {
            r.ask();
            let Some(q) = r.question().cloned() else {
                continue;
            };
            // Yalnız ilk soru, ilk soruluşunda yanlış.
            let wrong = q.options.iter().find(|o| **o != q.target).unwrap();
            let first = order.is_empty();
            r.answer(if first { wrong } else { &q.target });
            order.push((q.target, q.repeat));
            r.advance();
        }
        assert_eq!(order.len(), ROUND_LENGTH + 1);
        let again = order.iter().position(|(_, repeat)| *repeat).unwrap();
        assert_eq!(again, REPEAT_AFTER + 1); // araya üç başka soru girdi
        assert_eq!(order[again].0, order[0].0);
        assert_eq!((r.score().correct, r.score().wrong), (ROUND_LENGTH - 1, 1));
        assert_eq!(r.missed(), r.learned());
    }

    #[test]
    fn round_ends_even_if_everything_is_missed() {
        let mut r = Round::new(Kind::Name, pool(), 9).unwrap();
        let mut shown = 0;
        while !r.finished() {
            r.ask();
            let Some(q) = r.question().cloned() else {
                continue;
            };
            let wrong = q.options.iter().find(|o| **o != q.target).unwrap();
            r.answer(wrong);
            r.advance();
            shown += 1;
        }
        assert_eq!(shown, ROUND_LENGTH * (1 + MAX_REPEATS));
        assert_eq!(r.score().wrong, ROUND_LENGTH);
        assert_eq!(r.missed().len(), ROUND_LENGTH);
        assert!(r.learned().is_empty());
    }

    #[test]
    fn rejected_candidates_do_not_count() {
        let mut r = Round::new(Kind::Find, pool(), 3).unwrap();
        while r.candidate().is_some() {
            r.reject();
        }
        assert!(r.finished());
        assert_eq!(r.score().asked(), 0);
    }

    #[test]
    fn both_sides_are_not_asked_in_one_round() {
        let mut r = Round::new(Kind::Find, pool(), 11).unwrap();
        let mut bases = HashSet::new();
        while let Some(c) = r.candidate() {
            assert!(bases.insert(split_side(&c.name).1));
            r.reject();
        }
        assert_eq!(bases.len(), 24);
    }

    #[test]
    fn small_pool_is_refused() {
        let v = pool().into_iter().take(3).collect();
        assert!(Round::new(Kind::Find, v, 0).is_none());
    }

    #[test]
    fn same_seed_same_round() {
        let targets = |seed| {
            let mut r = Round::new(Kind::Name, pool(), seed).unwrap();
            let mut v = Vec::new();
            while r.candidate().is_some() {
                r.ask();
                v.push(r.question().unwrap().target.clone());
                r.skip();
            }
            v
        };
        assert_eq!(targets(5), targets(5));
        assert_ne!(targets(5), targets(6));
    }
}
