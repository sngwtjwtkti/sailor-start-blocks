sh=open('/home/claude/mrr/shell.html').read()
three=open('/home/claude/sailor-start-blocks/engine/library/vendor/three.iife.js').read()
game=open('/home/claude/mrr/postfx.js').read()+'\n'+open('/home/claude/mrr/game.js').read()
open('/home/claude/mrr/index.html','w').write(sh.replace('/*THREE*/',three.replace('</script','<\\/script')).replace('/*GAME*/',game.replace('</script','<\\/script')))
