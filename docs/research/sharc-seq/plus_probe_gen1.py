"""SHARC+ probe set plus_probe_gen1.py of the ADSP-21571 census follow-up (docs/research/sharc-plus-census.md).

usage: python plus_probe_gen1.py WORKDIR   then  python sim_batch.py cens21.dxe WORKDIR/cases.txt --output WORKDIR/sim.txt --target 21571
and the model with `sharc_census_run census21_fixture.txt WORKDIR/cases.txt`; compare with plus_probe_cmp.py.
"""
import sys,os,random,json
HERE=os.path.dirname(os.path.abspath(__file__))
OUT=sys.argv[1]   # work directory; writes OUT/cases.txt and OUT/meta.json
sys.path.insert(0,HERE)
import census_diff as cd
names=cd.layout(); ix={n:i for i,n in enumerate(names)}
SCR=0x90552
rnd=random.Random(21571)
scr=[rnd.getrandbits(32) for _ in range(512)]
cases=[]  # (group,label,parcel,state)
def add(g,label,parcel,mode,ov=None,hist=None):
    st=cd.make_state(rnd,SCR,mode)
    for k,v in (ov or {}).items(): st[ix[k]]=v
    cases.append((g,label,parcel,st))
S=[0x7FFFFFFF,0xFFFFFFFF,0x7FC00000,0xFFC00000,0x7F800001,0xFF800001,0xFFFF0000,0x7F800000,0xFF800000,0,0x80000000,0x3F800000,0xBF800000]
# G2 NaN multiply f14=f2*f4 ; also f1=f11*f0 shape with other operand regs
for mode in (0x010000,0x210000):
    for a in S:
        for b in S:
            add('nan','a=%08X b=%08X mode=%X'%(a,b,mode),'01930E24',mode,{'r2':a,'r4':b,'s2':b,'s4':a})
# G2b NaN multiply with MR-less different regs (x=f5,y=f10 same dest) f10=f5*f10
for a,b in [(0x7FFFFFFF,0xFFFF0000),(0xFFFF0000,0x7FFFFFFF),(0x7FC00000,0xFFFFFFFF),(0xFFFFFFFF,0x7FC00000),(0x3F800000,0xFFFF0000),(0xFFFF0000,0x3F800000)]:
    add('nan','f10=f5*f10 a=%08X b=%08X'%(a,b),'01930A5A',0x010000,{'r5':a,'r10':b})
# G3 modify
def t19(g,src,dst,imm): return '%012X'%(0x160000000000|(g<<38)|((dst^src)<<35)|(src<<32)|(imm&0xFFFFFFFF))
for g,src in [(0,7),(1,7),(0,3),(0,6),(1,3)]:
    reg=src+8*g
    for imm in (4,-4,1,-1,0,0x20,-0x20):
        for cfg,(L,Boff) in enumerate([(0,0),(0,-16),(16,-4),(16,0)]):
            for mode in (0x010000,0x210000):
                I=SCR+0x100+rnd.randrange(32)
                B = 0 if cfg==0 else I+Boff
                add('mod','I%d imm=%d L=%d B=I%+d mode=%X'%(reg,imm,L,Boff if cfg else 0,mode),t19(g,src,src,imm),mode,{'i%d'%reg:I,'l%d'%reg:L,'b%d'%reg:B})
# register form modify I7=modify(I7,M3) etc: parcels from firmware
for p,lab in [('043FD83F','i7=modify(i7,m3)'),('043FE83F','i7=modify(i7,m5)'),('043FA13F','i7=modify(i6,m4)')]:
    for m,mv in [('m3',4),('m3',0xFFFFFFFC),('m4',2),('m4',0xFFFFFFFE),('m5',1),('m5',0xFFFFFFFF)]:
        I=SCR+0x100
        add('mod','%s %s=%X'%(lab,m,mv),p,0x010000,{'i7':I,'l7':0,'b7':0,m:mv})
# memory access through I7/I15 with CBUFEN (mode1 bit 24 = 0x1000000)
for ii in (7,15,3):
    for mv in (1,0xFFFFFFFF):
        for L in (0,16):
            parc='%04X0000%04X'%(0x507E|(ii&7)<<9|(ii>>3), 0)  # r0 = dm(Ii,M1) / pm
            I=SCR+0x100
            add('modmem','r0=dm(i%d,m1) m1=%X L=%d cbufen'%(ii,mv,L),parc,0x1010000,{'i%d'%ii:I,'m%d'%(1 if ii<8 else 9):mv,'l%d'%ii:L,'b%d'%ii:I-4 if L else 0})
# G6 shifts
def shw(cond,op,data,n=0,x=12):
    return '%012X'%((0x02<<40)|(cond<<33)|(((data>>8)&0xF)<<27)|(op<<16)|((data&0xFF)<<8)|(n<<4)|x)
DATA=[0x001,0x01F,0x020,0x03F,0x040,0x07F,0x0FF,0x100,0x101,0x120,0x1C0,0x1FF,0x200,0x240,0x7FF,0x800,0x801,0xF00,0xFE0,0xFFF]
for cond,cn in ((0,'eq'),(31,'true')):
    for op,on in [(0,'lshift'),(1,'ashift'),(2,'rot'),(8,'or lshift'),(16,'fext'),(17,'fdep'),(18,'fext se'),(19,'fdep se'),(25,'or fdep')]:
        for d in DATA:
            for k,mode in enumerate((0x010000,0x000000,0x210000)):
                ov={'astat':(0x1<<0)|(rnd.getrandbits(32)&~0x4)} if cond==0 else {}
                add('shift','if %s %s data=%03X'%(cn,on,d),shw(cond,op,d),mode,ov)
add('shift','orig eq lshift 0x100','02000F80000C',0x010000,{'astat':0x761C8CE1,'r12':0x0000FFFF})
add('shift','orig eq fext','02000ED0000C',0x010000,{'astat':0x761C8CE1,'r12':0x0982C001})
# G7 LW to system registers
names7={0x76:'astatx',0x77:'astaty',0x78:'stkyx',0x79:'stkyy'}
for u in (0x76,0x77,0x78,0x79):
    for lw in (1,0):
        for off in (0x40,0x41,0x62,0x63):
            for mode in (0x010000,0x210000):
                a=SCR+off
                parc='%04X%08X'%(0x1000|(lw<<7)|u, a)
                parc='10%02X%08X'%((lw<<7)|u,a)
                add('lw','%s=dm(%x)%s mode=%X'%(names7[u],a,' (LW)' if lw else '',mode),parc,mode)
# G4 twin MR: prefix MRF=0 then mr0f read in SIMD
for k in range(4):
    add('mrtwin','prefix MRF=0 SIMD','2C4092114000',0x210000,{'i6':SCR+0x100,'i10':SCR+0x140,'m1':1,'m10':1})
    add('mrtwin','r0=mr0f SIMD after prefix','01C00000',0x210000)
    add('mrtwin','r0=mr0f SIMD alone','01C00000',0x210000)
# G5 address
for k in range(4):
    add('addr','r6=dm(0x183,i7) in range','AE0600000183',0x010000,{'i7':SCR+0x40-0x183+rnd.randrange(8)+0x183-0x183+0x183 if False else SCR+0x40+rnd.randrange(8)-0x183+0x183-0x183})
for k in range(4):
    add('addr','r6=dm(0x183,i7) default I7 (out of table)','AE0600000183',0x010000)
with open(os.path.join(OUT,'cases.txt'),'w') as f:
    f.write('plus\n')
    f.write('scr '+' '.join('%08X'%w for w in scr)+'\n')
    for g,l,p,st in cases: f.write(p+' '+' '.join('%08X'%w for w in st)+'\n')
json.dump([(g,l,p) for g,l,p,st in cases],open(os.path.join(OUT,'meta.json'),'w'))
print(len(cases),'cases')
