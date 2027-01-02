#!/usr/bin/env python3
"""Writes games/hollowmere.json: a village by a lake at dusk, a stolen chest, a raider camp in the hills."""
import json, os
OUT = os.path.join(os.path.dirname(__file__), '../../engine-core/games/hollowmere.json')
S = lambda p, **k: dict(prop=p, physics='static', **k); T = {}; O = []
def P(t, x, z, y=0.0, turn=0, **k): O.append(dict(template=t, at=[round(x, 2), y, round(z, 2)], **({'turn': turn} if turn else {}), **k))
OAK = [.20, .125, .08]
def house(at, plan, cov, col, **k): return dict(at=[at[0], 0.12, at[1]], cell=1.25, height=k.pop('height', 2.9), plan=plan, wall='plaster', color=[.84, .78, .66], outside='plaster', outside_color=col, floor='planks', floor_color=[.62, .5, .38], trim=OAK, timber=True, beams=True, covering=cov, **k)
H = [house((0, -15.5), ['###W###W###W###', '#.............#', 'W.............W', '#.............#', '#.............#', '###W###D###W###'], 'shingle', [.90, .82, .66], height=3.4),
     house((-16.5, -2), ['###W###', '#.....#', 'W.....#', '#.....D', 'W.....#', '#.....#', '###W###'], 'thatch', [.93, .87, .75]),
     house((16, -3), ['##W###', '#....#', '#....W', 'D....#', '#....W', '##W###'], 'thatch', [.86, .72, .55]),
     house((-15.5, 13), ['##W####', '#.....#', 'W.....D', '#.....#', '##W####'], 'thatch', [.88, .84, .78]),
     house((14.5, 12.5), ['###W##', '#....#', 'W....#', 'D....W', '#....#', '##W###'], 'shingle', [.84, .74, .58])]
T.update(fire=S('fire_pit', burns=1.5), bigfire=S('fire_pit', burns=2.8, scale=1.3), torch=dict(shape='box', size=[.045, .75, .045], surface='wood', color=[.35, .24, .16, 1], physics='static', burns=0.35), lantern=S('lantern', lamp=0.35, scale=1.1), barrels=S('wood_barrels'), slats=S('crate_slats'), bucket=S('bucket'), stump=S('stump'), log=S('fallen_trunk'), table=S('wood_table'), chair=S('wood_chair'), bench=S('dining_table'), seat=S('dining_chair'), shelf=S('bookshelf'), candles=S('candles', lamp=0.28), chandelier=S('chandelier', lamp=0.6), bed=S('gothic_bed'), cabinet=S('gothic_cabinet'), stove=S('stove', lamp=0.3), rocker=S('rocking_chair'), statue=S('horse_statue'), pier=S('pier'), tower=S('fort_tower', scale=0.8), rocks=S('mossy_rocks'), boulder=S('boulder'), crate=dict(prop='crate', physics='dynamic', body=dict(mass=16, breaks=dict(pieces=12, at_speed=6))), barrel=dict(prop='wood_barrels', physics='static'),
         banner=dict(shape='box', size=[.05, .05, .05], cloth=dict(kind='curtain', size=[.9, 1.7], color=[.45, .06, .05], weight=1)), pennant=dict(shape='box', size=[.05, .05, .05], cloth=dict(kind='flag', size=[1.5, .9], color=[.12, .12, .14], stripe=[.5, .08, .06], weight=1)), pole=dict(shape='box', size=[.05, 2.6, .05], surface='wood', color=[.4, .3, .2, 1], physics='static'),
         chest=dict(prop='treasure_chest', tags=['chest'], reach=1.3, lamp=0.25))
still = lambda who, tag, x, z, **k: dict(shape='box', size=[.35, .9, .35], character=who, tags=[tag], behavior=dict(kind='patrol', speed=0.0001, points=[[x, .9, z], [x, .9, z + .1]]), **k)
T.update(monk=still('monk', 'monk', 1.9, 1.2), freya=still('freya', 'freya', 2.2, -9.6), walker=dict(shape='box', size=[.35, .9, .35], character='sten', tags=['villager'], behavior=dict(kind='patrol', speed=1.1, points=[[-8, .9, 4], [8, .9, 6], [9, .9, -6], [-8, .9, -6]])))
foe = lambda who, w, hp, dmg, sk, sh=False: dict(shape='box', size=[.35, .9, .35], character=who, health=hp, tags=['raider'], fight=dict(weapon=w, damage=dmg, skill=sk, shield=sh), behavior=dict(kind='chase', speed=2.9, sight=17))
T.update(axeman=foe('ulf', 'axe', 65, 9, .5), maceman=foe('sten', 'mace', 72, 9, .6, True), chief=foe('hakon', 'war_hammer', 150, 13, .85))
# the village
P('fire', 0, 0); [P('stump', x, z) for x, z in ((-2.3, .9), (-1.6, -2.2), (1.2, -2.5))]; P('log', -3.9, 2.9, turn=90); P('monk', 1.9, 1.2, .97); P('freya', 2.2, -9.6, .97, turn=180); P('walker', -8, 4, .97)
[P('torch', x, z, .75) for x, z in ((-2.3, -10.8), (2.9, -10.8), (-5.5, 19), (5.5, 19), (-9.5, -9.5))]; P('barrels', -10.6, 2.2, turn=90); P('barrels', 11.6, -7.8); P('slats', 11.2, 1.8); P('crate', 10.4, 2.9, .1, count=2, spacing=1.1); P('bucket', -10.9, 5.6); P('lantern', -11.2, .6); P('lantern', 10.9, 9.4); P('table', -5.2, -7.5, turn=90); P('chair', -6.3, -7.3, turn=90); P('bucket', 4.4, 3.8); P('barrels', 5.9, -11.2)
[P('banner', x, -11.55, 3.0) for x in (-4.6, 4.6)]
# inside the hall
P('bench', -3.5, -15.6, .17, 90); P('bench', 3.5, -15.6, .17, 90); [P('seat', x + d, z, .17, 90 if d < 0 else 270) for x in (-3.5, 3.5) for d in (-.85, .85) for z in (-16.4, -14.9)]; P('candles', -3.5, -15.6, .95); P('candles', 3.5, -15.6, .95); P('shelf', -7.6, -18, .17); P('cabinet', 7.2, -18, .17); P('stove', 0, -18, .17)
# homes
P('bed', -17.6, -4.3, .17, 90); P('table', -18.2, .6, .17); P('candles', -18.2, .6, .92); P('bed', 17.2, -4.9, .17, 270); P('rocker', 16.6, -.9, .17, 180); P('lantern', 17.4, -1.0, .17); P('table', -17, 12.2, .17); P('candles', -17, 12.2, .92); P('shelf', 15.9, 10, .17); P('lantern', 13.5, 14.2, .17)
# the lake
P('pier', 20.5, 4.5, .2, 90); P('lantern', 18.6, 3.4)
# the road and the camp
CAMP = (-34, -80); [P('torch', x, z, .75) for x, z in ((-10.6, -25), (-15.2, -36), (-24.4, -49), (-27, -62))]
cx, cz = CAMP; P('bigfire', cx, cz); P('tower', cx - 8, cz - 11, -.3); P('chest', cx - 1.4, cz - 6.2, .02); [P('stump', cx + a, cz + b) for a, b in ((-2.6, 1), (2.5, .6), (1, -2.7))]; P('log', cx + 4.6, cz - 3.2, turn=90); P('slats', cx + 6.3, cz + 1.5); P('crate', cx + 5.2, cz + 3.4, .1, count=3, spacing=1.05); P('barrels', cx - 6, cz + 3.5); P('boulder', cx + 9, cz - 7); P('rocks', cx - 9.5, cz + 4)
[P('pole', cx + a, cz + b, 2.6) for a, b in ((-4.5, 6.5), (4.5, 6.5))]; [P('pennant', cx + a, cz + b, 5.1) for a, b in ((-4.5, 6.5), (4.5, 6.5))]; [P('torch', cx + a, cz + b, .75) for a, b in ((-3, 9.5), (3, 9.5), (-3.2, -6.6))]
P('axeman', cx - 1.8, cz + 3.2, .97); P('maceman', cx + 2.6, cz + 2, .97); P('axeman', cx + 3.2, cz - 3.2, .97); P('chief', cx - 1.2, cz - 4.2, .97)
SCRIPT = '''// Hollowmere: the village chest is gone, and winter is coming.
fn start() { this.step = 0; tag(nearest("monk", player()), "goal"); message("HOLLOWMERE", 3); }
fn tick(dt) {
  let me = player(); let m = nearest("monk", me); let f = nearest("freya", me);
  if this.step == 0 && dist(me, pos(m)) < 2.7 {
    this.step = 1; set("asked", 1); untag(m, "goal"); tag(nearest("chest", me), "goal"); mood(m, -0.5, 0.6); say(m, "Bjorn. They came last night and took the winter chest. Follow the torches north, to the old tower. Bring it home.");
  }
  if this.step == 1 && dist(me, vec(-34, 0, -80)) < 24 { this.step = 2; message("F STRIKES, C GUARDS, G ROLLS", 5); sound("alert"); }
  if this.step == 3 && dist(me, pos(m)) < 2.9 {
    this.step = 4; mood(m, 1.0, 0.2); mood(f, 1.0, 0.2); say(m, "The chest! We will live to see the spring. Sit down by the fire, friend."); set("home", 1); win("HOLLOWMERE WILL SEE THE SPRING");
  }
  let goal = if this.step == 0 { pos(m) } else if this.step == 3 { pos(m) } else { vec(-34, 0, -80) }; set("metres", dist(me, goal));
}
fn on_death(tag, pos) { if tag == "raider" { set("fallen", get("fallen") + 1); heal(30); if get("fallen") >= 4 { message("TAKE THE CHEST", 3); } } }
fn on_touch(tag, thing) {
  if tag == "chest" && this.step < 3 && get("fallen") >= 4 { remove(thing); this.step = 3; tag(nearest("monk", player()), "goal"); set("chest", 1); sound("coin"); message("BRING IT HOME", 3); }
}'''.split('\n')
G = dict(sailor=1, name='Hollowmere', description='A village by a lake at dusk. Raiders took the winter chest: follow the torches, fight them at the old tower, and bring it home.', seed=12,
         world=dict(half=[240, 240], open=True, walls=False, houses=H, flat=[[cx, cz, 13]], paths=[dict(width=3.4, points=[[0, 62], [2, 40], [0, 22], [0, 6]]), dict(width=3.0, points=[[-2, -3], [-8.6, -8], [-10.2, -24], [-16, -38], [-26, -52], [-29, -66], [-34, -74]]), dict(width=1.9, points=[[3, 1], [10, 3.6], [19, 4.4]]), dict(width=1.6, points=[[0, -3], [0, -11.5]]), dict(width=1.5, points=[[-3, 1], [-11.8, -1.0]]), dict(width=1.5, points=[[-3, 4], [-10.5, 12.8]])]),
         environment=dict(biome='grove', mood='dusk', plants=True, air=1.5), sound=dict(music='adventure', ambience=1),
         player=dict(start=[1.2, 0, 24], speed=4.4, health=100, character='bjorn', camera=dict(distance=4.6, pitch=12), fight=dict(weapon='estoc', shield=True, damage=24)), vars=dict(asked=0, fallen=0, chest=0, home=0, metres=0), templates=T, objects=O, script=SCRIPT, win_when=dict(test='var', name='home', op='>=', value=1),
         objective=[dict(text='SPEAK WITH THE MONK AT THE FIRE', **{'if': dict(test='var', name='asked', op='==', value=0)}), dict(text='FOLLOW THE TORCHES TO THE OLD TOWER', **{'if': dict(test='var', name='fallen', op='<', value=4)}), dict(text='TAKE THE CHEST', **{'if': dict(test='var', name='chest', op='==', value=0)}), dict(text='BRING IT BACK TO THE MONK')],
         hud=[dict(text='{metres} m'), dict(text='RAIDERS {fallen}/4')], bot=dict(seek=['goal'], fight=['raider'], give_up=300), ui=dict(look='fantasy'))
json.dump(G, open(OUT, 'w'), indent=1); print(len(O), 'things,', len(T), 'templates')
