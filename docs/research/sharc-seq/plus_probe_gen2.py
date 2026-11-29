"""SHARC+ probe set plus_probe_gen2.py of the ADSP-21571 census follow-up (docs/research/sharc-plus-census.md).

usage: python plus_probe_gen2.py WORKDIR   then  python sim_batch.py cens21.dxe WORKDIR/cases.txt --output WORKDIR/sim.txt --target 21571
and the model with `sharc_census_run census21_fixture.txt WORKDIR/cases.txt`; compare with plus_probe_cmp.py.
"""
import sys,os,random,json
HERE=os.path.dirname(os.path.abspath(__file__))
OUT=sys.argv[1]   # work directory; writes OUT/cases.txt and OUT/meta.json
sys.path.insert(0,HERE)
import census_diff as cd
names=cd.layout(); ix={n:i for i,n in enumerate(names)}
SCR=0x90552
rnd=random.Random(215712)
scr=[rnd.getrandbits(32) for _ in range(512)]
cases=[]
def add(g,label,parcel,mode,ov=None):
    st=cd.make_state(rnd,SCR,mode)
    for k,v in (ov or {}).items(): st[ix[k]]=v
    cases.append((g,label,parcel,st))
def shw(cond,op,data,n=0,x=12,extra=0):
    return '%012X'%((0x02<<40)|(cond<<33)|(((data>>8)&0xF)<<27)|(op<<16)|((data&0xFF)<<8)|(n<<4)|x|(extra<<22))
R12=[0x13579BDF,0x80000001,0xF0F0F0F0]
# A: shift count sweep
for op,on in ((0,'lshift'),(1,'ashift')):
    for hi in range(16):
        for lo in (0x00,0x01,0x02,0x1F,0x20,0x7F,0x80,0x81,0xE0,0xFE,0xFF):
            d=(hi<<8)|lo
            for r in R12[:2]:
                add('shiftA','%s data=%03X'%(on,d),shw(31,op,d),0x010000,{'r12':r,'r0':0x5A5A5A5A})
# B: unknown bits 26..22 on lshift and fext
for extra in range(32):
    for op,on,d in ((0,'lshift',0x100),(0,'lshift',0x0FF),(16,'fext',0x100),(16,'fext',0x004),(16,'fext',0x0C4)):
        for r in R12[:2]:
            add('shiftB','%s data=%03X extra=%02X'%(on,d,extra),shw(31,op,d,extra=extra),0x010000,{'r12':r,'r0':0x5A5A5A5A})
# C: fext/fdep len/pos sweep
for op,on in ((16,'fext'),(17,'fdep'),(18,'fext se'),(19,'fdep se'),(25,'or fdep')):
    for ln in (0,1,4,31,32,33,63):
        for pos in (0,4,31,32,60,63):
            d=ln|pos<<6
            for r in R12[:2]:
                add('shiftC','%s len=%d pos=%d'%(on,ln,pos),shw(31,op,d),0x010000,{'r12':r,'r0':0x5A5A5A5A})
with open(os.path.join(OUT,'cases.txt'),'w') as f:
    f.write('plus\n')
    f.write('scr '+' '.join('%08X'%w for w in scr)+'\n')
    for g,l,p,st in cases: f.write(p+' '+' '.join('%08X'%w for w in st)+'\n')
json.dump([(g,l,p) for g,l,p,st in cases],open(os.path.join(OUT,'meta.json'),'w'))
print(len(cases))
