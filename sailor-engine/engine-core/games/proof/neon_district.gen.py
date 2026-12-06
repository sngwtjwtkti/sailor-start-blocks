import json, random, math
exec(open('/tmp/proof/cyber.py').read().split("models={}")[0])   # helpers + tower()/lit()
random.seed(21)
M={}; T={}
def addm(n,hx,hz,h,shape,lights=None,col=None,glow=3.0,step=0.1,tris=12000):
    d={"half":[hx,hz],"height":h,"max_tris":tris,"step":step,"shape":shape}
    if lights is not None: d["lights"]={"shape":lights,"color":col,"glow":glow}
    M[n]=d
def tpl(n,m,col,surf="plain",solid=False):
    T[n]={"model":m,"color":col,"tags":[n],"surface":surf}
    if solid: T[n]["physics"]="static"
PAL={"mag":[1.0,0.12,0.6],"cyan":[0.1,0.85,1.0],"amb":[1.0,0.55,0.1],"red":[1.0,0.12,0.12],"yel":[1.0,0.9,0.1],"vio":[0.55,0.25,1.0],"grn":[0.2,1.0,0.5]}
def tw(name,hx,hz,h,stepped,col,glow=0.8):
    body=tower(hx,hz,h,stepped)
    M[name]={"half":[hx+0.5,hz+0.5],"height":h,"max_tris":60000,"step":0.2,"shape":body,
      "lights":{"shape":lit(hx,hz,h,col,1),"color":col,"glow":glow}}
    tpl(name,name,[0.13,0.14,0.2,1],"glossy",True)
for i,(hx,hz,h,st,c) in enumerate([(5,5,46,0,PAL["mag"]),(6,5,64,1,PAL["cyan"]),(4.5,4.5,34,0,PAL["amb"]),(5,6,52,1,PAL["vio"]),(4,5,40,0,PAL["cyan"]),(6,6,58,0,PAL["mag"])]):
    tw(f"tw{i}",hx,hz,h,bool(st),c)
# vertical glyph sign: panel + glow glyph bars (intersect with high-freq blotch = character-like strokes)
def vsign(name,w,h,col,seed):
    panel=box([w,h,0.1],0.04)
    glyph={"t":"intersect","of":[mv([0,0,0.06],box([w-0.12,h-0.12,0.08])),{"t":"blotch","freq":[3.2,2.2,1.0],"keep":0.5,"seed":seed}]}
    border=uni(mv([0,h-0.07,0.08],box([w,0.04,0.07])),mv([0,-h+0.07,0.08],box([w,0.04,0.07])),mv([w-0.07,0,0.08],box([0.04,h,0.07])),mv([-w+0.07,0,0.08],box([0.04,h,0.07])))
    addm(name,w+0.1,0.3,2*h,mv([0,h,0],panel),mv([0,h,0],uni(glyph,border)),col,glow=5.0,step=0.04,tris=9000)
    tpl(name,name,[0.05,0.05,0.07,1],"metal")
sid=0
for cname,c in PAL.items():
    for k,(w,h) in enumerate([(0.45,1.8),(0.7,2.6),(1.1,1.0),(0.5,3.4)]):
        sid+=1; vsign(f"sign_{cname}_{k}",w,h,c,sid)
# awning (slanted slab with lit underside strip), AC unit, balcony, pipe, lantern, wire, ground streak
aw=rot=None
addm("awning",1.8,1.2,1.0,{"t":"rotate","deg":[14,0,0],"of":mv([0,0.5,0],box([1.7,0.06,1.0],0.03))},mv([0,0.28,0.7],box([1.6,0.03,0.05])),[1.0,0.55,0.2],3.0,0.04,4000); tpl("awning","awning",[0.35,0.08,0.12,1],"plain")
addm("ac",0.7,0.5,0.9,uni(mv([0,0.4,0],box([0.6,0.4,0.4],0.05)),mv([0,0.42,0.4],{"t":"torus","big":0.22,"small":0.03})),None,step=0.04,tris=4000); tpl("ac","ac",[0.5,0.5,0.55,1],"metal")
addm("balcony",1.6,0.9,1.4,uni(mv([0,0.05,0.5],box([1.5,0.05,0.5])),mv([0,0.62,0.95],box([1.5,0.025,0.03])),{"t":"repeat","of":mv([0,0.35,0.95],box([0.02,0.3,0.02])),"step":[0.22,0,0],"count":[14,1,1]}),
     mv([0,0.2,0.5],box([1.3,0.025,0.4])),[1.0,0.7,0.35],2.0,0.04,tris=10000); tpl("balcony","balcony",[0.1,0.1,0.13,1],"metal")
addm("lantern",0.4,0.4,1.2,uni(mv([0,0.5,0],{"t":"ellipsoid","radii":[0.26,0.36,0.26]}),mv([0,0.92,0],box([0.08,0.12,0.08]))),mv([0,0.5,0],{"t":"ellipsoid","radii":[0.22,0.32,0.22]}),[1.0,0.4,0.1],4.0,0.04,tris=3000); tpl("lantern","lantern",[0.5,0.08,0.05,1],"plain")
def wire(name,span,sag):
    pts=[(-span+2*span*i/6, sag*(1-((i-3)/3)**2)) for i in range(7)]
    segs=[cap([pts[i][0],sag-pts[i][1],0],[pts[i+1][0],sag-pts[i+1][1],0],0.07) for i in range(6)]
    addm(name,span+0.2,0.2,sag+0.3,uni(*segs),None,step=0.05,tris=9000); tpl(name,name,[0.04,0.04,0.05,1],"plain")
wire("wire_a",12.5,1.1); wire("wire_b",12.5,0.6)
addm("streak",0.5,3.0,0.12,mv([0,0.05,0],box([0.35,0.03,2.8])),mv([0,0.05,0],box([0.3,0.03,2.6])),[1,1,1],1.0,0.04,tris=800)
for cname,c in PAL.items():
    M[f"streak_{cname}"]=json.loads(json.dumps(M["streak"])); M[f"streak_{cname}"]["lights"]["color"]=c; M[f"streak_{cname}"]["lights"]["glow"]=1.6
    tpl(f"streak_{cname}",f"streak_{cname}",[0.02,0.02,0.03,1],"glossy")
del M["streak"]
# robot, lamp, taxi, sign big from v1
src=open('/tmp/proof/cyber.py').read(); exec(src[src.index("# robot:"):src.index("T={}")].replace("models[","M[").replace("models=","M="))
tpl("robot","robot",[0.5,0.53,0.6,1],"metal",True); tpl("lamp","lamp",[0.2,0.2,0.24,1],"metal"); tpl("taxi","taxi",[0.9,0.65,0.08,1],"glossy",True)
T["chip"]={"shape":"sphere","size":[0.3,0.3,0.3],"color":[0.2,1.0,0.8,1],"glow":4,"tags":["chip"],"spin":3,"bob":0.1,"on_touch":[{"act":"add","var":"chips","value":1},{"act":"despawn","target":"self"}]}
O=[]
def put(t,x,y,z): O.append({"template":t,"at":[round(x,2),round(y,2),round(z,2)]})
names=[f"tw{i}" for i in range(6)]
signs=[n for n in T if n.startswith("sign_")]
for side in (-1,1):
    z=-95
    while z<30:
        n=random.choice(names); depth=6
        put(n,side*(11.5+random.uniform(0,1.2)),0,z)
        z+=random.uniform(9.5,12)
    # facade clutter on the street face (x = side*6.4 .. wall at ~ side*6.6)
    for z in [-90+random.uniform(0,1)*3+i*3.1 for i in range(36)]:
        wx=side*random.uniform(6.2,6.7)
        r=random.random(); y=random.uniform(2.5,14)
        if r<0.40:
            s=random.choice(signs); put(s,wx*0.9,y,z)
            c=s.split('_')[1]; put(f"streak_{c}",side*random.uniform(0,4.5),0.02,z+random.uniform(-1,3))
        elif r<0.55: put("awning",wx,random.uniform(3,4.2),z)
        elif r<0.70: put("ac",wx,random.uniform(3,12),z)
        elif r<0.82: put("balcony",wx,random.uniform(5,16),z)
        else: put("lantern",wx*0.8,random.uniform(3.2,4.4),z)
for z in range(-85,22,7):
    put("wire_a" if (z//7)%2 else "wire_b",0,random.uniform(7,13),z)
for z in range(-60,16,11): put("lamp",-6.4,0,z); put("lamp",6.4,0,z+5)
for (x,z) in [(-4.5,-8),(-3.2,-11),(4.6,-15),(3.4,-18),(-5.0,-27),(4.8,-31),(-2.5,-4),(2.2,-22)]: put("robot",x,0,z)
put("taxi",1.8,0,-20); put("taxi",-2.4,0,-42)
for k in range(8): O.append({"template":"chip","at":[0,1.0,-6-4*k]})
for x in (-9,0,9): put("tw1" if x==0 else "tw5",x,0,-110)
g={"sailor":1,"name":"Neon District","description":"Cyberpunk Tokyo, robots instead of people.","seed":3,
 "world":{"half":[60,60],"walls":False},"player":{"start":[0,0,12],"speed":6.0,"camera":{"mode":"follow"}},
 "vars":{"chips":0},"models":M,"templates":T,"objects":O,
 "win_when":{"test":"var","name":"chips","op":">=","value":8},"hud":[{"text":"Chips {chips}/8"}],"objective":[{"text":"Collect the data chips"}],
 "environment":{"biome":"meadow","hour":18.9,"air":2.6,"plants":False,"ground":{"color":[0.04,0.045,0.07],"patch":[0.10,0.08,0.14],"rough":0.07}}}
json.dump(g,open('/tmp/proof/cyber2.json','w')); print(len(M),len(O))
