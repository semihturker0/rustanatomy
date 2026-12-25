"""Canlı izleme sayfası (yalnız 127.0.0.1). python3 canli.py <klasör> <iş kimliği dosyası> <port>
Colab işçisini 10 sn'de bir sorar; tur ilerlemesini ve resimleri gösterir. Hiçbir işi başlatmaz/durdurmaz."""
import functools, http.server, json, os, re, subprocess, sys, threading, time  # noqa: E401
K, IDF, PORT = os.path.abspath(sys.argv[1]), sys.argv[2], int(sys.argv[3])
KOK = os.path.abspath(os.path.join(os.path.dirname(__file__), "../.."))
tur = {}


def dongu():
    son = None
    while True:
        try:
            i = open(IDF).read().strip()
            if i != son:
                tur.clear()
                tur.update(erkek={}, kadin={})
                son = i
            q = subprocess.run([sys.executable, KOK + "/scripts/colab/isci_mcp.py", "is", i], capture_output=True, text=True, timeout=60)
            j = json.loads(q.stdout)
            b, asama = None, {}
            for l in j.get("gunluk_son", []):
                m = re.search(r"/(erkek|kadin)\.log", l)
                b = m.group(1) if m else b
                m = re.search(r"tur (\d+): (\d+) çift, (\d+) köşe, en derin ([\d.]+)", l)
                if m and b and "beyin" not in l:
                    tur[b][int(m.group(1))] = [int(m.group(2)), int(m.group(3)), float(m.group(4))]
                elif b and l.startswith("[") and "Warning" not in l:
                    asama[b] = l[:160]
            r = sorted((f for f in os.listdir(K + "/resim") if f.endswith(".png")), key=lambda f: -os.path.getmtime(f"{K}/resim/{f}"))
            d = dict(ad=j.get("ad"), durum=j.get("durum"), sure=j.get("sure_dk"), tur=tur, asama=asama, resim=[[f, int(os.path.getmtime(f"{K}/resim/{f}"))] for f in r], saat=time.strftime("%H:%M:%S"))
        except Exception as e:
            d = dict(durum="bağlantı yok", hata=type(e).__name__, tur=tur, asama={}, resim=[], saat=time.strftime("%H:%M:%S"))
        open(K + "/d.tmp", "w").write(json.dumps(d, ensure_ascii=False))
        os.replace(K + "/d.tmp", K + "/durum.json")
        time.sleep(10)


threading.Thread(target=dongu, daemon=True).start()


class H(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def log_message(self, *a):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), functools.partial(H, directory=K)).serve_forever()
