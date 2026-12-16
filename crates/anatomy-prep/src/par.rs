//! Sırayı koruyan paralel eşleme (15 Ara 2026): hattın ağır döngüleri için, ek bağımlılık olmadan.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

thread_local! {
    /// Bu iş parçacığı bir `map` işçisi mi: içteki `map` yeni iş parçacığı açmaz (çekirdek sayısı katlanmasın).
    static WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Her öğeye `f`'yi ayrı iş parçacıklarında uygular; sonuçlar öğelerin sırasındadır, yani iş parçacığı sayısı ve
/// zamanlama sonucu değiştirmez. `weight`: yaklaşık iş yükü; ağır işler önce başlar ki sonda tek uzun iş kalmasın.
pub fn map<T: Sync, R: Send>(
    items: &[T],
    weight: impl Fn(&T) -> usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    // `available_parallelism` cgroup işlemci kotasını da sayar.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len());
    if threads < 2 || WORKER.get() {
        return items.iter().map(f).collect();
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(weight(&items[*i])));
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                WORKER.set(true);
                while let Some(&i) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let r = f(&items[i]);
                    out.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|r| r.expect("her iş bir sonuç yazar")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn map_keeps_order() {
        let v: Vec<usize> = (0..200).collect();
        let r = super::map(&v, |x| x % 7, |x| x * x);
        assert_eq!(r, v.iter().map(|x| x * x).collect::<Vec<_>>());
        assert!(super::map(&[] as &[usize], |_| 0, |x| *x).is_empty());
        // İç içe çağrı da sırayı korur.
        let n = super::map(&v, |_| 1, |x| super::map(&v, |_| 1, |y| x * y));
        assert_eq!(n[7][9], 63);
    }
}
