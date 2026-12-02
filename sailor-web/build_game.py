sh=open('/home/claude/mrr/shell.html').read()
three=open('/home/claude/sailor-start-blocks/engine/library/vendor/three.iife.js').read()
import sys
name=sys.argv[1] if len(sys.argv)>1 else 'spec.json'; outp=sys.argv[2] if len(sys.argv)>2 else '/home/claude/mrr/index.html'
game=open('/home/claude/mrr/postfx.js').read()+'\n'+open('/home/claude/mrr/models.js').read()+'\n'+open('/home/claude/mrr/game.js').read()
spec=open('/home/claude/mrr/'+name).read()
open(outp,'w').write(sh.replace('/*SPEC*/',spec).replace('/*THREE*/',three.replace('</script','<\\/script')).replace('/*GAME*/',game.replace('</script','<\\/script')))
