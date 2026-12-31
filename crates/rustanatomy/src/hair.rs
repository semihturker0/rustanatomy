//! Kıllar: deri sisteminin parçasıdır ama ayrı açılıp kapanır. Saç ve kaş açık gelir; genital kıl altındaki
//! yapıları örttüğü için kapalı. Hangi parçanın kıl olduğu adından anlaşılır (parts.json `name`): bir bedene
//! sonradan eklenen saç için kod değişmez.

use anatomy_core::System;
use bevy::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hair {
    /// Saç, kaş (ve varsa kirpik).
    Head,
    Pubic,
}

impl Hair {
    pub const ALL: [Hair; 2] = [Hair::Head, Hair::Pubic];

    /// `name`: İngilizce ad.
    pub fn of(system: &str, name: &str) -> Option<Hair> {
        if System::from_stem(system) != Some(System::Integumentary) {
            return None;
        }
        let name = name.to_lowercase();
        let has = |words: &[&str]| {
            name.split(|c: char| !c.is_alphanumeric())
                .any(|w| words.contains(&w))
        };
        if !has(&[
            "hair",
            "hairs",
            "eyebrow",
            "eyebrows",
            "eyelash",
            "eyelashes",
        ]) {
            None
        } else if has(&["pubic", "pubis"]) {
            Some(Hair::Pubic)
        } else {
            Some(Hair::Head)
        }
    }
}

/// Hangi kıllar gösteriliyor. Kapalı kıl çizilmez ve tıklanamaz.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct HairView {
    head: bool,
    pubic: bool,
}

impl Default for HairView {
    fn default() -> Self {
        HairView {
            head: true,
            pubic: false,
        }
    }
}

impl HairView {
    pub fn is_on(&self, h: Hair) -> bool {
        match h {
            Hair::Head => self.head,
            Hair::Pubic => self.pubic,
        }
    }

    pub fn set(&mut self, h: Hair, on: bool) {
        match h {
            Hair::Head => self.head = on,
            Hair::Pubic => self.pubic = on,
        }
    }

    /// Kıl olmayan parçada (`None`) hep `false`.
    pub fn hides(&self, h: Option<Hair>) -> bool {
        h.is_some_and(|h| !self.is_on(h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_is_recognized_by_name() {
        let of = |name| Hair::of("integumentary", name);
        assert_eq!(of("hair of head"), Some(Hair::Head));
        assert_eq!(of("eyebrow"), Some(Hair::Head));
        assert_eq!(of("Pubic hair"), Some(Hair::Pubic));
        for other in ["skin", "external ear", "lip", "chair"] {
            assert_eq!(of(other), None, "{other}");
        }
        assert_eq!(Hair::of("sensory", "hair cell"), None);
    }

    #[test]
    fn pubic_hair_starts_hidden() {
        let mut view = HairView::default();
        assert!(!view.hides(Some(Hair::Head)) && view.hides(Some(Hair::Pubic)));
        assert!(!view.hides(None));
        view.set(Hair::Pubic, true);
        view.set(Hair::Head, false);
        assert!(view.hides(Some(Hair::Head)) && !view.hides(Some(Hair::Pubic)));
    }
}
