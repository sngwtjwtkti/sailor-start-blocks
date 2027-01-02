import json
C=1.25
X=lambda c:(c-8)*C
Z=lambda r:(r-5.5)*C
plan=["#####W#####W#####",
      "#.....#...#.....#",
      "W.....D...D.....W",
      "#.....#...#.....#",
      "#.....#...#.....#",
      "###D###...###D###",
      "#.....#...#.....#",
      "W.....#...#.....W",
      "#.....D...D.....#",
      "W.....#...#.....W",
      "#.....#...#.....#",
      "###W####D####W###"]
F=0.05+0.03
P=lambda t,x,z,y=0,turn=0,**k:dict(template=t,at=[round(x,2),round(F+y,2),round(z,2)],**({'turn':turn} if turn else {}),**k)
S=lambda p,**k:dict(prop=p,physics="static",**k)
T=dict(shelf=S('bookshelf'),armchair=S('armchair'),low_table=S('gothic_table'),bed=S('gothic_bed'),commode=S('gothic_commode'),cabinet=S('gothic_cabinet'),clock=S('grandfather_clock'),
 dining=S('dining_table'),chair=dict(prop='dining_chair',physics='dynamic',body=dict(mass=7)),sofa=S('sofa'),stove=S('stove'),console=S('console_table'),rocker=dict(prop='rocking_chair',physics='dynamic',body=dict(mass=9)),
 portrait=dict(prop='portrait',scale=1.5,tags=["art"]),picture=dict(prop='picture',scale=1.3,tags=["art"]),mirror=dict(prop='mirror',scale=1.4,tags=["art"]),lion=dict(prop='lion_head',tags=["art"]),
 bust=S('marble_bust'),vase=dict(prop='vase',physics='dynamic',body=dict(mass=2),health=5),chess=S('chess_set'),plant=S('house_plant'),books=S('books'),
 candles=S('candles',lamp=0.42,tags=["flame"],scale=0.55),oil=S('oil_lamp',lamp=0.38,tags=["flame"],scale=0.7),sconce=dict(prop='wall_sconce',lamp=0.30,tags=["flame"]),hearth=dict(shape="box",size=[.02,.02,.02],lamp=0.5,tags=["flame"],color=[1.0,0.42,0.12,1]),
 chandelier=dict(prop='chandelier',lamp=0.55,tags=["flame","chandelier"],scale=1.25),
 wreck=dict(prop='chandelier',physics='dynamic',scale=1.25,body=dict(mass=45),tags=["wreck"]),
 page=dict(prop='books',scale=0.55,spin=1.2,bob=0.04,glow=0,lamp=0.16,color=[0.75,0.9,1.0,1],tags=["page"],reach=1.0),
 figure=dict(shape="box",size=[.35,.9,.35],character="monk",tags=["figure"],behavior=dict(kind="patrol",speed=0.0001,points=[[0,1,-5.6],[0,1,-5.5]])),
 tree=S('oak',scale=2.2),lantern_post=S('street_lamp',lamp=0.45),gate=S('iron_gate'),path=dict(shape="box",size=[1.1,.03,6],surface="gravel",color=[.6,.58,.55,1],physics="static"),bush=S('bush',scale=1.0))
O=[P('path',0,13.1,-.05),P('lantern_post',-2.6,9.2,-.06),
 # library
 P('shelf',-9.2,-6.42),P('shelf',-7.78,-6.42),P('shelf',-6.36,-6.42),P('low_table',-6.2,-3.9),P('oil',-6.2,-3.9,.56),P('armchair',-4.4,-4.9,0,300),P('rocker',-8.0,-2.6,0,140),P('portrait',-9.84,-2.4,1.55,90),P('plant',-3.6,-1.5),
 # bedroom
 P('bed',6.2,-5.68),P('commode',9.55,-3.2,0,270),P('mirror',9.84,-3.2,1.45,270),P('candles',4.5,-6.45,0),P('armchair',4.3,-1.7,0,160),P('picture',8.5,-.76,1.55,180),
 # dining
 P('dining',-6.3,3.3),P('candles',-6.3,3.3,.88),P('chair',-7.2,2.35),P('chair',-5.4,2.35),P('chair',-7.2,4.3,0,180),P('chair',-5.4,4.3,0,180),P('chair',-4.6,3.3,0,270),P('cabinet',-9.25,1.1,0,90),P('vase',-5.5,3.5,.88),P('portrait',-4.3,-.5,1.6,0),P('plant',-9.4,6.1),
 # parlour
 P('stove',9.1,1.1,0,270),P('hearth',8.3,1.1,.55),P('sofa',5.9,1.0),P('armchair',4.3,5.2,0,120),P('low_table',6.5,3.3),P('chess',6.5,3.3,.56),P('bust',9.5,4.6,0),P('picture',3.9,-.5,1.65,0),P('shelf',7.4,6.42,0,180),
 # hall
 P('console',-1.38,-3.0,0,90),P('bust',-1.38,-3.2,.95,90),P('clock',1.5,-2.6,0,270),P('portrait',1.74,.2,1.6,270),P('portrait',-1.74,1.0,1.6,90),P('mirror',-1.74,-3.0,1.75,90),P('sconce',-1.72,-1.0,1.85,90),P('sconce',1.72,3.0,1.85,270),P('lion',0,6.74,2.5,180),P('chandelier',0,2.2,1.95),
 P('page',-6.2,-3.2,.75),P('page',6.2,-4.2,.95),P('page',-5.0,5.6,.9),P('page',7.9,4.6,.9)]
import math
for k in range(14): a=k*2*math.pi/14+.2; O.append(dict(template='tree',at=[round(17.5*math.cos(a),1),0,round(17.5*math.sin(a),1)]))
O=[o for o in O if not(o['template']=='tree' and o['at'][2]>11 and abs(o['at'][0])<6)]
for x,z in((-5,7.9),(-3,8.0),(3,8.0),(5.2,7.9),(8,8.0),(-8,8)): O.append(dict(template='bush',at=[x,0,z]))
script='''// Blackwood Manor. Four torn pages, one house, and somebody who does not want them read.
fn start() { this.step = 0; this.seen = false; this.lines = [
  "The first night, I only heard the clock.",
  "The second night, he was standing in the hall.",
  "Never look at him twice. Never let the lights go out.",
  "If you are reading this, he already knows your name."]; message("A STORM. AN OPEN DOOR.", 3.5); }
fn tick(dt) {
  let me = player();
  // The figure at the end of the hall: gone the moment you come close.
  let f = nearest("figure", me);
  if f != 0 && dist(me, pos(f)) < 4.2 { thunder(1.3); remove(f); sound("whoosh"); }
  if this.step == 2 && !this.seen && me.x > -1.9 && me.x < 1.9 && me.z > -1.5 && me.z < 1.4 { this.seen = true; this.fall = time() + 0.35; thunder(1.2); }
  if this.step >= 2 && this.fall != () && time() > this.fall { this.fall = ();
    let c = nearest("chandelier", me); if c != 0 { let p = pos(c); remove(c); make("wreck", vec(p.x, 2.0, p.z)); sound("whoosh"); shake(0.7); } }
}
fn on_touch(tag, thing) {
  if tag == "page" {
    remove(thing); this.step += 1; set("pages", this.step); sound("chime"); say(0, this.lines[this.step - 1], 5);
    if this.step == 1 { make("figure", vec(0, 1, -5.6)); thunder(0.9); }
    if this.step == 3 { for l in things("flame") { light(l, 0.0); } thunder(1.5); message("THE LIGHTS GO OUT", 3); make("figure", vec(0, 1, 5.2)); }
    if this.step == 4 { message("RUN. THE FRONT DOOR.", 4); set("run", 1); thunder(1.5); }
  }
}'''
# leave the house after the 4th page
script=script.replace("  // The figure","  if this.step == 4 && me.z > 8.2 { win(\"YOU GOT OUT. HE IS STILL IN THE WINDOW.\"); }\n  // The figure")
d=dict(sailor=1,name="Blackwood Manor",description="A stormy night, an empty manor and four torn pages. Find them by lantern light and get out.",seed=31,
 world=dict(half=[24,24],walls=False,houses=[dict(at=[0,0.05,0],cell=C,height=3.2,plan=plan,wall="plaster",color=[.30,.40,.36],outside="brick",outside_color=[.44,.47,.52],floor="planks",floor_color=[.62,.50,.40],trim=[.26,.15,.09],panels=True,beams=True)]),
 environment=dict(biome="forest",mood="night",plants=False,rain=0.9,air=1.5),sound=dict(music="none"),
 player=dict(start=[0,0,17.5],speed=3.0,jump=5,character="mei",show_vitals=False,holds="lantern",camera=dict(distance=3.3,pitch=12)),
 vars=dict(pages=0,run=0),templates=T,objects=O,script=script.split('\n'),
 win_when={"test":"var","name":"run","op":">","value":9},hud=[{"text":"PAGES {pages}/4"}],objective=[{"text":"FIND THE FOUR PAGES","if":{"test":"var","name":"run","op":"==","value":0}},{"text":"GET OUT OF THE HOUSE"}],
 bot=dict(seek=["page"],goal=[0,1,10],give_up=200),ui=dict(look="horror"))
json.dump(d,open('/home/claude/sailor-start-blocks/sailor-engine/engine-core/games/blackwood_manor.json','w'),indent=1)
