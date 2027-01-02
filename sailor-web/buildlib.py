"""Build a self-contained playable HTML page from a spec: shell + chassis + kit game + vendored three.js."""
import os, json
ROOT = os.path.dirname(os.path.abspath(__file__))
THREE = os.environ.get("SAILOR_THREE", os.path.join(ROOT, "..", "engine", "library", "vendor", "three.iife.js"))
def build(spec, path):
    kit = os.path.join(ROOT, "kits", spec["kit"]); ch = os.path.join(ROOT, "chassis")
    sh = open(os.path.join(kit, "shell.html")).read(); three = open(THREE).read()
    game = "\n".join(open(p).read() for p in (os.path.join(ch, "postfx.js"), os.path.join(ch, "models.js"), os.path.join(kit, "game.js")))
    html = sh.replace("/*SPEC*/", json.dumps(spec, ensure_ascii=False)).replace("/*THREE*/", three.replace("</script", "<\\/script")).replace("/*GAME*/", game.replace("</script", "<\\/script"))
    open(path, "w").write(html); return len(html.encode())
if __name__ == "__main__":
    import sys; print(build(json.load(open(sys.argv[1])), sys.argv[2]))
