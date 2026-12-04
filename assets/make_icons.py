# Regenerates assets/icon.png from the source artwork (a JPEG with a baked-in checkerboard, as
# image generators give it). Copied from wat:
#   uv run --with pillow --with numpy --with scipy python assets/make_icons.py <source.jpg> <outdir>
#   npx tauri icon assets/icon.png -o crates/yap/icons   # then the app icon set; keep only the
#   files tauri.conf.json lists, plus icon.png

import sys, numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage as nd
from scipy.spatial import ConvexHull
src, out = sys.argv[1], sys.argv[2]
im = Image.open(src).convert('RGB')
im = im.filter(ImageFilter.MedianFilter(3))  # knock down JPEG noise before resampling
a = np.asarray(im).astype(int)
mx, mn = a.max(2), a.min(2)

# app icon: shape = everything that isn't the baked-in checkerboard
# Only checkerboard joined to the image's edge is background: white neon lines or highlights inside
# the icon look like checkerboard too, but they're enclosed (unlike wat's script, which kept the
# largest shape and so lost the background behind a neon outline).
checker = (mn > 185) & (mx - mn < 22)
checker = nd.binary_closing(checker, iterations=3)
lab, _ = nd.label(checker)
# A band, not the outermost pixels: some generators leave a thin dark line along the edge.
band = 16
edge = np.unique(np.concatenate([lab[:band].ravel(), lab[-band:].ravel(), lab[:, :band].ravel(), lab[:, -band:].ravel()]))
inside = ~np.isin(lab, edge[edge > 0])
inside = nd.binary_opening(inside, iterations=3)
# The icon is a rounded square, which is convex: fill the hull of every sizeable piece, so a neon
# line that reaches the edge and cuts the icon in two doesn't lose half of it.
lab, n = nd.label(inside)
sizes = np.bincount(lab.ravel())
keep = np.isin(lab, [i for i in range(1, n + 1) if sizes[i] > inside.size // 100])
ys, xs = np.nonzero(keep)
hull = ConvexHull(np.column_stack([xs, ys]))
mask = Image.new('L', (inside.shape[1], inside.shape[0]))
ImageDraw.Draw(mask).polygon([(int(xs[v]), int(ys[v])) for v in hull.vertices], fill=1)
inside = np.asarray(mask).astype(bool)
inside = nd.binary_erosion(inside, iterations=4)  # drop the light fringe at the edge
alpha = np.asarray(Image.fromarray((inside*255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(3)))
alpha = np.clip((alpha.astype(float) - 128) * 4 + 128, 0, 255).astype(np.uint8)
ys, xs = np.where(inside); y0, y1, x0, x1 = ys.min(), ys.max()+1, xs.min(), xs.max()+1
rgba = np.dstack([a, alpha]).astype(np.uint8)[y0:y1, x0:x1]
h, w = rgba.shape[:2]
side = round(max(h, w) * 1024 / 896)  # same 64px margin as the old icon.svg
canvas = Image.new('RGBA', (side, side))
canvas.paste(Image.fromarray(rgba), ((side-w)//2, (side-h)//2))
canvas.resize((1024, 1024), Image.LANCZOS).save(f'{out}/icon.png')
