#!/usr/bin/env bash
# For every outfit in request.json: engine exports the sewing scene -> libuipc sews/drapes on a Modal GPU -> engine renders + checks.
# Then catalog_gate.py admits only garments that pass. No fallback to any other solver.
set -uo pipefail
REQ=sailor-engine/tools/cloth/request.json
export SAILOR_ALLOW_UNCATALOGUED=1  # candidates are being tested for admission
ENG=sailor-engine/engine-core/target/release/engine-core
BODY=/tmp/anny/src/anny/data/mpfb2
mkdir -p out
for O in $(python3 -c "import json;print(' '.join(json.load(open('$REQ'))['outfits']))"); do
  SPECS=$(python3 -c "import json;print(' '.join('sailor-engine/tools/garments/specs/'+g for g in json.load(open('$REQ'))['outfits']['$O']['garments']))")
  FAB=$(python3 -c "import json;print(json.load(open('$REQ'))['outfits']['$O'].get('fabrics','1'))")
  D=out/$O; mkdir -p $D
  echo "=== outfit $O: $SPECS"
  SAILOR_EXPORT_SIM=$D/scene $ENG --drape $BODY $SPECS 2>&1 | tee $D/export.log
  timeout 30m modal run sailor-engine/tools/cloth/modal_cloth.py --scene $D/scene --out $D/draped 2>&1 | grep -vE "skipping (advance|retrieve)" | tee $D/modal.log
  N=$(ls $D/scene/garment_*_rest.obj | wc -l); M=$(ls $D/draped/garment_*.obj 2>/dev/null | wc -l)
  if [ "$N" != "$M" ]; then echo "::error::outfit $O: libuipc produced $M of $N garments"; continue; fi
  SAILOR_DRAPE_CACHE=$D/draped $ENG --drape $BODY $SPECS --fabrics $FAB --out $D/render --samples 32 2>&1 | tee $D/render.log
done
python3 sailor-engine/tools/cloth/catalog_gate.py out
