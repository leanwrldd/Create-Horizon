"""Checks every entry of the tags in content/ against the game's jar (the launcher's copy) and the port's own blocks and items.

Horizon refuses the whole package for one tag entry it can't resolve, which otherwise shows only when the game starts.
Also checks Minecraft's own tags and items named by the recipes and loot tables: a renamed one makes a recipe that never
works, silently.
"""
import zipfile,json,os,re,glob,sys
j=sorted(glob.glob(os.environ['APPDATA']+r'\horizon-launcher\minecraft\versions\26.3*\*.jar'))[-1]
z=zipfile.ZipFile(j); names=z.namelist()
blocks={n[29:-5] for n in names if n.startswith('assets/minecraft/blockstates/')}
items={n[23:-5] for n in names if n.startswith('assets/minecraft/items/')}|blocks
tags={}
for n in names:
    m=re.match(r'data/([a-z_]+)/tags/([a-z_]+)/(.*)\.json$',n)
    if m: tags.setdefault(m[2],set()).add(f'{m[1]}:{m[3]}')
have={'block':{f[:-5] for f in os.listdir('content/data/create/horizon/block')}}
have['item']={f[:-5] for f in os.listdir('content/data/create/horizon/item')}|have['block']
ours=[]
for p in glob.glob('content/data/*/tags/**/*.json',recursive=True):
    m=re.match(r'content/data/([a-z_]+)/tags/([a-z_]+)/(.*)\.json$',p.replace('\\','/'))
    if m: tags.setdefault(m[2],set()).add(f'{m[1]}:{m[3]}'); ours.append((p,m[2]))
bad=0
for p,kind in ours:
    for v in json.load(open(p,encoding='utf-8'))['values']:
        if isinstance(v,dict):
            if not v.get('required',True): continue
            v=v['id']
        if v[0]=='#': ok=v[1:] in tags.get(kind,())
        elif v.startswith('minecraft:') and kind in('block','item'): ok=v[10:] in (blocks if kind=='block' else items)
        elif v.startswith('create:') and kind in have: ok=v[7:] in have[kind]
        else: ok=True
        if not ok: bad+=1; print(p.replace('\\','/')[13:],v)
named=set()
for p in glob.glob('content/data/**/recipe/**/*.json',recursive=True):
    text=open(p,encoding='utf-8').read()
    for v in set(re.findall(r'"tag":\s*"(minecraft:[a-z0-9_/.]+)"',text))|set(re.findall(r'"#(minecraft:[a-z0-9_/.]+)"',text)):
        named.add(v)
        if not any(v in tags.get(kind,()) for kind in('item','block','fluid')): bad+=1; print(p.replace('\\','/')[13:],v)
for p in glob.glob('content/data/**/*.json',recursive=True):
    if not re.search(r'[\\/](recipe|loot_table)[\\/]',p): continue
    def walk(v,key=None):
        if isinstance(v,dict): return [x for k,w in v.items() if k not in('conditions','functions','components') for x in walk(w,k)]
        if isinstance(v,list): return [x for w in v for x in walk(w,key)]
        return [v] if isinstance(v,str) and v.startswith('minecraft:') and key in('item','id','name','ingredient','ingredients','key','result') else []
    for v in walk(json.load(open(p,encoding='utf-8'))):
        if v[10:] not in items|{'water','lava','empty'}: bad+=1; print(p.replace('\\','/')[13:],v)
print(f"{len(named)} of Minecraft's tags named by recipes")
print(f'{len(ours)} tags against {os.path.basename(j)}: {bad} bad')
sys.exit(bool(bad))
