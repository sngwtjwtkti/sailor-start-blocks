import sys, os, yaml, copy
GC=os.path.join(os.path.dirname(os.path.abspath(__file__)),'vendor','GarmentCode'); OUTD=os.environ.get('GC_OUT','/tmp/gc/out'); sys.path.insert(0,GC); os.chdir(GC)
from assets.garment_programs.meta_garment import MetaGarment
from assets.bodies.body_params import BodyParameters
arm = float(sys.argv[1]) if len(sys.argv) > 1 else 45.483
body = BodyParameters('./assets/bodies/mean_all.yaml'); body.params['arm_pose_angle'] = arm
for k,v in {'waist':70.0,'hips':101.0,'bust':88.0,'underbust':76.0,'leg_circ':53.0,'neck_w':17.0}.items(): body.params[k]=v
body.eval_dependencies()
base = yaml.safe_load(open('./assets/design_params/default.yaml'))['design']
def make(name, f):
    d = copy.deepcopy(base); f(d); g = MetaGarment(name, body, d); p = g.assembly()
    print(name, p.serialize(OUTD, tag='', to_subfolder=True, with_3d=False, with_text=False, view_ids=False))
def shirt(d):
    d['meta']['upper']['v']='Shirt'; d['meta']['wb']['v']=None; d['meta']['bottom']['v']=None
    d['shirt']['length']['v']=1.3; d['shirt']['width']['v']=1.17
    d['sleeve']['sleeveless']['v']=False; d['sleeve']['length']['v']=1.0; d['sleeve']['end_width']['v']=0.75
    d['collar']['f_collar']['v']='CircleNeckHalf'; d['collar']['fc_depth']['v']=0.5
def trousers(d):
    d['meta']['upper']['v']=None; d['meta']['wb']['v']='StraightWB'; d['meta']['bottom']['v']='Pants'
    d['pants']['length']['v']=0.86; d['pants']['width']['v']=1.12; d['pants']['flare']['v']=0.9
make('shirt', shirt); make('trousers', trousers)

def jacket(d):
    d['meta']['upper']['v']='Shirt'; d['meta']['wb']['v']=None; d['meta']['bottom']['v']=None
    d['shirt']['length']['v']=1.5; d['shirt']['width']['v']=1.23
    d['sleeve']['sleeveless']['v']=False; d['sleeve']['length']['v']=1.0; d['sleeve']['end_width']['v']=0.97
    d['collar']['f_collar']['v']='CircleNeckHalf'; d['collar']['fc_depth']['v']=0.62
    d['collar']['b_collar']['v']='CircleNeckHalf'
make('jacket', jacket)

def open_front(path_in, path_out):
    """Remove the centre-front stitch so the jacket hangs open; keeps all other seams."""
    import json
    s=json.load(open(path_in)); p=s['pattern']
    keep=[]
    for st in p['stitches']:
        a,b=st
        names={a['panel'],b['panel']}
        if names=={'left_ftorso','right_ftorso'}: continue
        keep.append(st)
    removed=len(p['stitches'])-len(keep); p['stitches']=keep
    json.dump(s,open(path_out,'w')); print('open front: removed',removed,'stitch(es)')
if os.path.exists(OUTD+'/jacket/jacket_specification.json'):
    open_front(OUTD+'/jacket/jacket_specification.json',OUTD+'/jacket/jacket_open_specification.json')

# --- v2 designs: proper lengths and silhouettes (new files; the gated v1 specs stay untouched until v2 passes the gate)
def shirt_long(d):
    d['meta']['upper']['v']='Shirt'; d['meta']['wb']['v']=None; d['meta']['bottom']['v']=None
    d['shirt']['length']['v']=1.75; d['shirt']['width']['v']=1.17
    d['sleeve']['sleeveless']['v']=False; d['sleeve']['length']['v']=1.0; d['sleeve']['end_width']['v']=0.75
    d['collar']['f_collar']['v']='CircleNeckHalf'; d['collar']['fc_depth']['v']=0.5
def tee_fitted(d):
    d['meta']['upper']['v']='Shirt'; d['meta']['wb']['v']=None; d['meta']['bottom']['v']=None
    d['shirt']['length']['v']=1.45; d['shirt']['width']['v']=1.13
    d['sleeve']['sleeveless']['v']=False; d['sleeve']['length']['v']=0.35; d['sleeve']['end_width']['v']=1.0
    d['collar']['f_collar']['v']='CircleNeckHalf'; d['collar']['fc_depth']['v']=0.45
def skirt_flare(d):
    d['meta']['upper']['v']=None; d['meta']['wb']['v']='StraightWB'; d['meta']['bottom']['v']='Skirt2'
    d['skirt']['length']['v']=0.55; d['skirt']['ruffle']['v']=1.6; d['skirt']['flare']['v']=10
make('shirt_long', shirt_long); make('tee_fitted', tee_fitted); make('skirt_flare', skirt_flare)
