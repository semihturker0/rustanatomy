# Boyun tohumları (elle, kesit okunarak). Koordinat tam kesit pikseli (0,33 mm; x kişinin soluna, y öne), n kesit no.
# T[n][KOD+yan] = [(x, y), ...]: anahtar kesitler; arası en yakın nokta eşlemesiyle ara değer (ustkol/ayir.py gibi).
# Bir kod T'de varsa o kasın atlas tohumları kullanılmaz (ATLASSIZ): yalnız elle tohum; ilk/son anahtar kesitten ±3 kesit ötesi yok.
# X = kas olmayan ya da kümeye girmeyen doku (tiroit, strap kasları, bez): boşaltım. İki yan ayrı okundu, aynalanmadı.
# Kas kimlikleri kesit okumasıyla verildi, DOĞRULANMADI (anatomist sorusu).
# SCM+LS paketi (boyun-2): elle tohumlu kasta atlas tohumu hiç kullanılmaz.
ATLAS_PAY=1000
T={
1162:dict(SCMR=[(885,515),(895,530)],SCML=[(1195,505),(1205,520)]),
1170:dict(SCMR=[(865,505),(875,530)],SCML=[(1185,510),(1200,535)]),
1185:dict(X=[(960,610),(1130,620)]),
1195:dict(SCMR=[(870,520),(880,540)],SCML=[(1220,500),(1215,525)]),
1200:dict(X=[(960,610),(1130,620)]),
1215:dict(X=[(960,610),(1130,620),(945,585)]),
1220:dict(SCMR=[(885,560),(900,585)],SCML=[(1190,550),(1200,580)]),
1225:dict(X=[(945,585),(935,560)]),
1240:dict(SCMR=[(875,530),(895,570),(915,600)],X=[(945,605)],SCML=[(1170,525),(1160,565),(1150,605)]),
1262:dict(SCMR=[(885,578),(915,598),(945,615)],SCML=[(1130,605),(1170,600),(1210,590)],X=[(985,595),(1085,600)]),
1285:dict(SCMR=[(965,620),(980,630),(920,610)],SCML=[(1115,625),(1130,615),(1175,605)],X=[(1050,630)]),
1300:dict(SCMR=[(985,620),(1010,625)],SCML=[(1085,630),(1105,625)]),
}
