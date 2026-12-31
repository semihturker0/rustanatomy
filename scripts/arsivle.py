"""Büyük ara dosyaları kayıpsız arşivler (xz). Kaynağı SİLMEZ.
  python arsivle.py arsivle <liste.txt> <arşiv klasörü>   liste: satır başına mutlak yol
  python arsivle.py geri <arşiv klasörü> <yol parçası> [hedef klasör]   eşleşenleri eski yerine (ya da hedefe) açar, özeti denetler
Arşiv: <md5>.xz + dizin.tsv (md5, boyut, değişme zamanı, eski yol). Aynı içerik bir kez saklanır. Yazılan her dosya geri açılıp md5'i karşılaştırılır.
"""
import hashlib, os, subprocess, sys, time  # noqa: E401
from concurrent.futures import ThreadPoolExecutor


def ozet(akis):
    h = hashlib.md5()
    while b := akis.read(1 << 22):
        h.update(b)
    return h.hexdigest()


def arsivle(liste, ars):
    os.makedirs(ars, exist_ok=True)
    yol = [y for y in open(liste).read().split("\n") if y]
    with ThreadPoolExecutor(4) as ex:
        md = list(ex.map(lambda y: ozet(open(y, "rb")), yol))
    ilk = {}
    for m, y in zip(md, yol):
        ilk.setdefault(m, y)
    print(f"{len(yol)} dosya, {len(ilk)} farklı içerik", flush=True)

    def bir(k):
        m, y = k
        h = os.path.join(ars, m + ".xz")
        if not os.path.exists(h):
            with open(h + ".t", "wb") as f:
                subprocess.run(["xz", "-1", "-T2", "-c", y], stdout=f, check=True)
            os.replace(h + ".t", h)
        p = subprocess.Popen(["xz", "-dc", h], stdout=subprocess.PIPE)
        ok = ozet(p.stdout) == m and p.wait() == 0
        print(f"{'TAMAM' if ok else 'BOZUK'} {os.path.getsize(y) / 2**20:7.0f} -> {os.path.getsize(h) / 2**20:6.1f} MB {y}", flush=True)
        return m, ok

    with ThreadPoolExecutor(4) as ex:
        iyi = dict(ex.map(bir, ilk.items()))
    with open(os.path.join(ars, "dizin.tsv"), "a") as f:
        for m, y in zip(md, yol):
            if iyi[m]:
                s = os.stat(y)
                f.write(f"{m}\t{s.st_size}\t{time.strftime('%Y-%m-%d %H:%M', time.localtime(s.st_mtime))}\t{y}\n")
    print("BİTTİ, bozuk:", sum(not v for v in iyi.values()), flush=True)


def geri(ars, parca, hedef=None):
    for r in open(os.path.join(ars, "dizin.tsv")):
        m, _, _, y = r.rstrip("\n").split("\t")
        if parca in y:
            h = os.path.join(hedef, os.path.basename(y)) if hedef else y
            if os.path.exists(h):
                print("var, atlandı:", h)
                continue
            os.makedirs(os.path.dirname(h), exist_ok=True)
            with open(h, "wb") as f:
                subprocess.run(["xz", "-dc", os.path.join(ars, m + ".xz")], stdout=f, check=True)
            print("tamam" if ozet(open(h, "rb")) == m else "BOZUK", h)


if __name__ == "__main__":
    dict(arsivle=arsivle, geri=geri)[sys.argv[1]](*sys.argv[2:])
