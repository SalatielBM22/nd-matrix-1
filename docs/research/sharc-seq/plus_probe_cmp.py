"""Compares sim.txt and model.txt of a plus_probe_gen run per group: python plus_probe_cmp.py WORKDIR [GROUP ...]"""
import sys,os,json,collections
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import census_diff as cd
names=cd.layout()
d=sys.argv[1] if len(sys.argv)>1 else 'p1'
meta=json.load(open(os.path.join(d,'meta.json')))
cs=open(os.path.join(d,'cases.txt')).read().split('\n')
cs=[l for l in cs if l and not l.startswith(('plus','scr'))]
s=open(os.path.join(d,'sim.txt')).read().split('\n'); m=open(os.path.join(d,'model.txt')).read().split('\n')
tot=collections.Counter(); bad=collections.Counter()
rows=collections.defaultdict(list)
for i,(g,l,p) in enumerate(meta):
    tot[g]+=1
    if s[i]!=m[i]:
        bad[g]+=1
        x,y=s[i].split(),m[i].split()
        dd=[(names[j] if j<cd.gen.N_STATE else 'scr%d'%(j-cd.gen.N_STATE),x[j],y[j]) for j in range(min(len(x),len(y))) if x[j]!=y[j]]
        rows[g].append((i,l,dd))
for g in tot: print(g,'cases',tot[g],'differ',bad[g])
if len(sys.argv)>2:
    for g in sys.argv[2:]:
        for i,l,dd in rows[g][:int(os.environ.get('N','40'))]: print(i,l,dd[:6])
