# Vendored GarmentCode
Source: https://github.com/maria-korosteleva/GarmentCode  commit d449629979028123a5c4dc9e732a2ec19b7fce31  (MIT, see LICENSE)
Kept: pygarment, assets/garment_programs, assets/design_params, assets/bodies (body parameter files and the average-body OBJ), assets/Sim_props.
Dropped: Windows cairo DLLs, Maya tools, GUI, docs, images, extra body meshes, simulation runners.
Used by tools/garments/design_outfit.py and gen_patterns.py to write sewing-pattern specs (no cloth simulation from this code; libuipc does the draping).
