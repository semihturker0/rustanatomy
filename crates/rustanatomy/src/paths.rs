//! Varlık klasörünün yeri (masaüstü). Derleme makinesinin yolu programa gömülmez: klasör çalışma anında,
//! programın kendi yerinden aranır; böylece program nereye kopyalanırsa kopyalansın çalışır.

use std::path::{Path, PathBuf};

/// Klasörün gerçekten bizim varlıklarımız olduğunu gösteren dosya.
const MARKER: &str = "parts.json";

/// Sıra: `RUSTANATOMY_ASSETS`; programın yanındaki `assets/`; macOS paketinde `../Resources/assets`; üst klasörlerdeki
/// `assets/` (geliştirirken `target/<profil>/`ten workspace köküne çıkılır); çalışma klasöründeki `assets/`.
/// Hiçbiri yoksa programın yanı: panel "yapı listesi yüklenemedi" der.
pub fn asset_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RUSTANATOMY_ASSETS") {
        return dir.into();
    }
    // Program bir kısayoldan (sembolik bağ) açıldıysa asıl yerine bakılır.
    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_default();
    find(&exe, &cwd).unwrap_or_else(|| exe.with_file_name("assets"))
}

fn find(exe: &Path, cwd: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let mut candidates = vec![dir.join("assets"), dir.join("../Resources/assets")];
    candidates.extend(dir.ancestors().skip(1).map(|a| a.join("assets")));
    candidates.push(cwd.join("assets"));
    candidates.into_iter().find(|c| c.join(MARKER).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn assets_are_found_next_to_the_program_first() {
        let root = std::env::temp_dir().join(format!("rustanatomy-yol-{}", std::process::id()));
        let exe = root.join("kök/target/release/rustanatomy");
        let put = |d: &str| {
            fs::create_dir_all(root.join(d)).unwrap();
            fs::write(root.join(d).join(MARKER), "[]").unwrap();
        };
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let cwd = root.join("başka");
        assert_eq!(find(&exe, &cwd), None);
        put("başka/assets");
        assert_eq!(find(&exe, &cwd), Some(cwd.join("assets")));
        put("kök/assets");
        assert_eq!(find(&exe, &cwd), Some(root.join("kök/assets")));
        // Boş bir assets/ klasörü yanıltmaz.
        fs::create_dir_all(root.join("kök/target/release/assets")).unwrap();
        assert_eq!(find(&exe, &cwd), Some(root.join("kök/assets")));
        put("kök/target/release/assets");
        assert_eq!(
            find(&exe, &cwd),
            Some(root.join("kök/target/release/assets"))
        );
        fs::remove_dir_all(root).unwrap();
    }
}
