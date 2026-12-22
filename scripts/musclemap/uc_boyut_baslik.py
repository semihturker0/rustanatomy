#!/usr/bin/env python3
"""uc_boyut_ciz.py resimlerine üst başlık şeridi ekler (yerinde).
Kullanım: python uc_boyut_baslik.py <resim klasörü> [ikinci kaynağın adı, varsayılan NLM→BT]"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

BASLIK = {
    '01': 'Ortak kaslar, ARKADAN',
    '02': 'Ortak kaslar, ÖNDEN',
    '03': 'Boyun-omuz, ARKADAN',
    '04': 'Boyun-omuz, ÖNDEN',
    '05': 'Sırt (erector spinae + multifidus), ARKADAN',
    '06': 'Ortak kaslar, SOLDAN — yalnız MuscleMap',
    '07': 'Ortak kaslar, SOLDAN — yalnız {ikinci}',
    '08': 'MuscleMap tamamı (kemikler dahil), ÖNDEN',
    '09': 'MuscleMap tamamı (kemikler dahil), ARKADAN',
}
YAN_YANA = {'01', '02', '03', '04', '05'}

try:
    yazi = ImageFont.truetype('DejaVuSans.ttf', 26)
except OSError:
    yazi = ImageFont.load_default()
IKINCI = sys.argv[2] if len(sys.argv) > 2 else 'NLM→BT'
for p in sorted(Path(sys.argv[1]).glob('[0-9][0-9]_*.png')):
    k = p.name[:2]
    im = Image.open(p).convert('RGB')
    t = Image.new('RGB', (im.width, im.height + 50), (20, 21, 24))
    t.paste(im, (0, 50))
    c = ImageDraw.Draw(t)
    c.text((14, 10), BASLIK.get(k, p.stem).format(ikinci=IKINCI), fill='white', font=yazi)
    if k in YAN_YANA:
        c.text((im.width // 4, 10), '', font=yazi)
        c.text((im.width - 14, 10), 'sol yarı: MuscleMap   |   sağ yarı: ' + IKINCI, fill=(200, 200, 200), font=yazi, anchor='ra')
    t.save(p, optimize=True)
    print('başlık:', p.name)
