#!/usr/bin/env python3
"""Hair pictures come with light painted into them, different on each half of the head, which shows as a seam down the back. `even(col, mask)` takes the broad light and dark
out and keeps the strands. Run on .actor files to fix them in place: even_hair.py ava.actor ... (bake_actor.py calls `even` itself)."""
import json, struct, sys
import cv2, numpy as np

def even(col, mask, strength=0.9, width=0.045):
    """col: HxWx3 uint8, mask: HxW 0..255 where hair is. Same average colour, no broad shading."""
    m = (mask > 60).astype(np.float32); y = col.astype(np.float32).mean(2) + 1; s = col.shape[0] * width
    low = cv2.GaussianBlur(y * m, (0, 0), s) / np.maximum(cv2.GaussianBlur(m, (0, 0), s), 1e-3); mean = (y * m).sum() / max(m.sum(), 1)
    return np.clip(col * (np.clip(mean / np.maximum(low, 1), 0.4, 2.5) ** strength)[:, :, None], 0, 255).astype(np.uint8)

def main():
    for f in sys.argv[1:]:
        b = open(f, 'rb').read(); n = struct.unpack('<I', b[8:12])[0]; h = json.loads(b[12:12 + n]); o = len(b) - sum(i['bytes'] for i in h['images']); body = b[12 + n:o]; im = {}
        if h.get('even_hair'): print(f, 'already done'); continue
        for i in h['images']: im[i['name']] = b[o:o + i['bytes']]; o += i['bytes']
        a = cv2.imdecode(np.frombuffer(im['atlas'], np.uint8), 1); al = cv2.imdecode(np.frombuffer(im['atlas_alpha'], np.uint8), 0); k = a.shape[0] // 2
        a[:k, :k] = even(a[:k, :k], cv2.resize(al, a.shape[1::-1])[:k, :k]); im['atlas'] = cv2.imencode('.jpg', a, [cv2.IMWRITE_JPEG_QUALITY, 93])[1].tobytes()
        for i in h['images']: i['bytes'] = len(im[i['name']])
        h['even_hair'] = True; j = json.dumps(h).encode(); open(f, 'wb').write(b[:8] + struct.pack('<I', len(j)) + j + body + b''.join(im[i['name']] for i in h['images'])); print(f, 'evened')
if __name__ == '__main__': main()
