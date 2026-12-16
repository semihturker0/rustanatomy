//! Ara çıktı önbelleği (`assets/debug/`, git dışı): kadın bedeninin sadeleştirilmemiş parçaları + `frames.json`.
//! Hattın tamamını (~15 dk) çalıştırmadan kadın bedeni üzerinde çalışan işler için (ör. NLM kas segmentasyonu).
//!
//! `female-parts.bin` biçimi (küçük uçlu): "RAFP" + u32 sürüm (1) + u32 parça sayısı; parça başına
//! u32 uzunluk + UTF-8 anahtar, u32 uzunluk + sistem adı (`System::file_stem`), u32 köşe sayısı + f32 x 3 köşe
//! (yerleştirilmiş çerçeve, glTF metre), u32 indeks sayısı + u32 indeksler.

use anyhow::{ensure, Context, Result};
use std::io::{Read, Write};
use std::path::Path;

pub const DIR: &str = "debug";
pub const PARTS: &str = "female-parts.bin";
pub const FRAMES: &str = "frames.json";
/// Bitmiş kaslar (NLM uydurması ve deri içine çekmeden sonra, sadeleştirmeden önce). `dene.rs` komşu ve "önce" olarak okur.
pub const FINAL: &str = "female-kaslar-son.bin";

pub struct CachedPart {
    pub key: String,
    pub system: String,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

pub fn write_parts<'a>(
    path: &Path,
    parts: impl IntoIterator<Item = (&'a str, &'a str, &'a [[f32; 3]], &'a [u32])>,
) -> Result<usize> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut body = Vec::new();
    let mut n = 0u32;
    let put = |b: &mut Vec<u8>, v: u32| b.extend(v.to_le_bytes());
    for (key, system, pos, idx) in parts {
        for s in [key, system] {
            put(&mut body, s.len() as u32);
            body.extend(s.as_bytes());
        }
        put(&mut body, pos.len() as u32);
        for p in pos {
            for v in p {
                body.extend(v.to_le_bytes());
            }
        }
        put(&mut body, idx.len() as u32);
        for i in idx {
            body.extend(i.to_le_bytes());
        }
        n += 1;
    }
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(path).with_context(|| format!("yazılamadı: {}", path.display()))?,
    );
    f.write_all(b"RAFP")?;
    f.write_all(&1u32.to_le_bytes())?;
    f.write_all(&n.to_le_bytes())?;
    f.write_all(&body)?;
    Ok(n as usize)
}

pub fn read_parts(path: &Path) -> Result<Vec<CachedPart>> {
    let mut b = Vec::new();
    std::fs::File::open(path)
        .with_context(|| format!("okunamadı: {} (önce anatomy-prep çalıştır)", path.display()))?
        .read_to_end(&mut b)?;
    ensure!(b.len() >= 12 && &b[..4] == b"RAFP", "önbellek biçimi değil");
    let mut o = 4;
    let u = |o: &mut usize| -> Result<u32> {
        ensure!(*o + 4 <= b.len(), "önbellek kısa");
        let v = u32::from_le_bytes(b[*o..*o + 4].try_into()?);
        *o += 4;
        Ok(v)
    };
    ensure!(u(&mut o)? == 1, "önbellek sürümü");
    let n = u(&mut o)?;
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let mut s = || -> Result<String> {
            let l = u(&mut o)? as usize;
            ensure!(o + l <= b.len(), "önbellek kısa");
            let t = String::from_utf8(b[o..o + l].to_vec())?;
            o += l;
            Ok(t)
        };
        let key = s()?;
        let system = s()?;
        let nv = u(&mut o)? as usize;
        let mut positions = Vec::with_capacity(nv);
        for _ in 0..nv {
            let mut p = [0f32; 3];
            for v in &mut p {
                *v = f32::from_bits(u(&mut o)?);
            }
            positions.push(p);
        }
        let ni = u(&mut o)? as usize;
        let mut indices = Vec::with_capacity(ni);
        for _ in 0..ni {
            indices.push(u(&mut o)?);
        }
        out.push(CachedPart {
            key,
            system,
            positions,
            indices,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join(format!("rafp-{}", std::process::id()));
        let path = dir.join("p.bin");
        let pos = [[1.0f32, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.5]];
        let idx = [0u32, 1, 2];
        let n = write_parts(&path, [("MALE:FMA1", "muscular", &pos[..], &idx[..])]).unwrap();
        assert_eq!(n, 1);
        let r = read_parts(&path).unwrap();
        assert_eq!(
            (r[0].key.as_str(), r[0].system.as_str()),
            ("MALE:FMA1", "muscular")
        );
        assert_eq!(r[0].positions[2], [7.0, 8.0, 9.5]);
        assert_eq!(r[0].indices, idx);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
