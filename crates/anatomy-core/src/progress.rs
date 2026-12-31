//! Öğrencinin ilerlemesi: hangi yapıyı kaç kez doğru ya da yanlış bildiği. Saklama biçiminden ve Bevy'den
//! bağımsız (uygulamada `store.rs` dosyaya yazar).

use std::collections::BTreeMap;

/// Üst üste bu kadar doğru: yapı biliniyor sayılır (tek doğru şans olabilir).
const KNOWN_STREAK: u32 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Record {
    pub right: u32,
    pub wrong: u32,
    /// Son yanlıştan beri üst üste doğru.
    pub streak: u32,
}

impl Record {
    pub fn known(&self) -> bool {
        self.streak >= KNOWN_STREAK
    }

    /// Yanlış bilinmiş ve henüz toparlanmamış.
    pub fn struggling(&self) -> bool {
        self.wrong > 0 && !self.known()
    }
}

/// Yapı kimliği -> kayıt. Kimlikler bedene özgüdür; iki bedenin ilerlemesi karışmaz.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress(pub BTreeMap<String, Record>);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// En az bir kez cevaplanan yapı.
    pub asked: usize,
    pub known: usize,
    pub struggling: usize,
}

impl Progress {
    /// Bir sorunun ilk cevabı. Tur içindeki tekrar yazılmaz: cevap az önce görüldü, bilgiyi ölçmez.
    pub fn answered(&mut self, id: &str, correct: bool) {
        let r = self.0.entry(id.to_owned()).or_default();
        if correct {
            r.right = r.right.saturating_add(1);
            r.streak = r.streak.saturating_add(1);
        } else {
            r.wrong = r.wrong.saturating_add(1);
            r.streak = 0;
        }
    }

    pub fn counts(&self) -> Counts {
        let count = |f: fn(&Record) -> bool| self.0.values().filter(|r| f(r)).count();
        Counts {
            asked: self.0.len(),
            known: count(Record::known),
            struggling: count(Record::struggling),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_is_known_after_two_right_answers_in_a_row() {
        let mut p = Progress::default();
        let state = |p: &Progress| (p.0["a"].known(), p.0["a"].struggling());
        p.answered("a", true);
        assert_eq!(state(&p), (false, false)); // bir doğru: henüz ne biliniyor ne zorlanılıyor
        p.answered("a", true);
        assert_eq!(state(&p), (true, false));
        p.answered("a", false);
        assert_eq!(state(&p), (false, true));
        p.answered("a", true);
        assert_eq!(state(&p), (false, true)); // tek doğru toparlamaya yetmez
        p.answered("a", true);
        assert_eq!(state(&p), (true, false));
        p.answered("b", false);
        assert_eq!(
            p.counts(),
            Counts {
                asked: 2,
                known: 1,
                struggling: 1
            }
        );
        assert_eq!((p.0["a"].right, p.0["a"].wrong), (4, 1));
    }
}
