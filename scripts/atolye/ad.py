"""Kas adı ya da FMA -> üst gövde kası FMA'ları (satır başına bir). ad.py <parts.json> <FMA... | ad parçası...>"""
import json,re,sys
P=[p for p in json.load(open(sys.argv[1])) if p['fma'].startswith(('NLM:FMA','MALE:FMA')) and p['system']=='muscular']; gor=[]
for a in sys.argv[2:]:
    if a=='hepsi': print(a); sys.exit()
    if re.fullmatch(r'(FMA)?\d+',a): b=[('FMA'+a.removeprefix('FMA'),'')]
    else: b=[(p['fma'].split(':')[1],p['name']) for p in P if all(re.search(r'\b'+re.escape(k),(p['name'] or '').lower()) for k in a.lower().split())]
    if not b: print('eşleşme yok:',a,file=sys.stderr)
    for f,n in b:
        if f not in gor: gor.append(f); print(f); print(f'  {f} {n}',file=sys.stderr)
