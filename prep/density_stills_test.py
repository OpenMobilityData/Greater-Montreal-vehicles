"""A stills test of a second view of the grid of modelled counts: the modelled density of registered vehicles
(vehicles per km2) drawn as stacked contour terraces seen at an angle. A test only: no part of the application.

What it reads (public files of this repository only; every path is an argument):
    --grid      static/data/grid.bin.gz        (through gridlib.py, which sits beside this program)
    --outlines  static/data/outlines.json      (the 82 municipalities, the territory, the outside, the water)
    --highways  static/data/highways.json      (the autoroutes, each piece with the year from which it is drawn)
    --values    static/data/values.json        (only to check three totals)
    --camera    src/map/camera.rs              (read only: the constants MAP_TURN_DEG, ORIGIN_X, ORIGIN_Y)
    --out       a folder for the stills, the contact sheets, the tables and the log

Definitions (fixed by the test's brief):
    count at a year end   the living lives of the grid at that year end, by 50 m cell;
    density grid          the counts summed into 250 m cells (5 x 5 of the 50 m cells, aligned on multiples of 250 m),
                          divided by 0.0625 km2;
    smoothing             a Gaussian on that grid, sigma 250 m or 500 m, separable, truncated at 3 sigma;
    steps                 "equal": a base level at 250, then 1,000, 2,000, 3,000 ... vehicles per km2, heights to scale;
                          "doubling": 250, 500, 1,000, 2,000 ..., one equal rise a level (heights NOT to scale);
    terraces              for each level, the region where the smoothed surface is at or above the level, on the land
                          of the 82, drawn as a flat slab raised to its height, with side walls;
    view                  the map turned as in the application (MAP_TURN_DEG, clockwise), seen from the bottom of the
                          turned map at VIEW_ELEVATION_DEG above the horizon, in an oblique parallel projection: the
                          ground's y is scaled by the sine of the angle and a height is added straight up.

The surface is sampled bilinearly from the 250 m grid at each pixel (what a graphics card does with a texture), and
the slabs are painted from the ground up, one pixel of height at a time (the wall tone), then the top: in a parallel
view from above, the higher point always hides the lower one, so painting in the order of height is exact.

Run:  python -B prep/density_stills_test.py --grid ... --outlines ... --highways ... --values ... --camera ... --out DIR
"""
import argparse
import csv
import json
import math
import os
import re
import sys
import time
from multiprocessing import Pool

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from shapely import make_valid
from shapely.geometry import Point, Polygon, box
from shapely.ops import unary_union

import gridlib

# ------------------------------------------------------------------------------------------------ fixed choices
YEARS = (1958, 1990, 2025)                 # the year ends of the stills
PEAK_YEARS = (2010, 2015, 2020, 2025)      # the year ends of the peaks table
CELL_M = 250                               # the density grid's cell
CELL_KM2 = (CELL_M / 1000.0) ** 2          # 0.0625 km2
SIGMAS_M = (250, 500)
STEP_KINDS = ("equal", "doubling")
BASE_LEVEL = 250
EQUAL_STEP = 1000
VIEW_ELEVATION_DEG = 50.0
W, H = 1920, 1080                          # the stills
SS = 2                                     # each still is painted at twice its size, then reduced
PEAK_RISE_SHARE = 1.0 / 3.0                # the tallest terrace of 2025, sigma 250 m, in the whole-region view
PEAK_MIN_DISTANCE_M = 1000.0
N_PEAKS = 10

# colours (this test's own)
C_PAGE = (255, 255, 255)                   # beyond the frame of the outline file: nothing is known there
C_WATER = (255, 255, 255)
C_LAND = (232, 232, 229)                   # a light neutral grey
C_OUTSIDE = (243, 238, 226)                # land outside the 82: a pale tint
C_ROAD = (70, 70, 70)
C_TOP_LOW = (208, 222, 241)                # the lowest level's top
C_TOP_HIGH = (0x1b, 0x3a, 0x6b)            # the application's navy, the highest level's top
WALL_FACTOR = 0.78                         # a wall is its top's colour, darker
EDGE_WHITE = 0.62                          # the thin edge of a top: its colour mixed with this share of white
C_TEXT = (40, 44, 52)
C_TEXT_SOFT = (95, 100, 110)
C_MARK = (196, 30, 58)                     # the numbers of the peaks

LINE_1 = "vehicles by the address of registration: not traffic, not parked cars"
LINE_2 = "a model below the municipality; before 2011 the placement is modelled from building age"
NOTE = {"equal": "equal steps of 1,000 per km\u00b2 above a base level of 250; heights to scale",
        "doubling": "each step doubles the density; heights are not to scale"}
PANEL = {"equal": "equal steps of 1,000 per km\u00b2", "doubling": "doublings"}
FRAMINGS = ("region", "island")


# ------------------------------------------------------------------------------------------------ small helpers
def log(*a):
    print(*a, flush=True)


def font(size, bold=False):
    import matplotlib
    name = "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"
    return ImageFont.truetype(os.path.join(matplotlib.get_data_path(), "fonts", "ttf", name), size)


def read_camera(path):
    """The turn of the map and the origin of the world coordinates, from the application's camera (read only)."""
    txt = open(path, encoding="utf-8").read()

    def const(name):
        m = re.search(r"pub const %s:\s*f64\s*=\s*([0-9_.]+)\s*;" % name, txt)
        assert m, "constant %s not found in the camera file" % name
        return float(m.group(1).replace("_", ""))
    return const("MAP_TURN_DEG"), const("ORIGIN_X"), const("ORIGIN_Y")


def ring(flat):
    """A delta-encoded ring or line of the outline and highway files, as an array of points (n, 2)."""
    return np.asarray(flat, dtype=np.int64).reshape(-1, 2).cumsum(axis=0)


def polygons(list_of_polygons):
    out = []
    for rings in list_of_polygons:
        p = Polygon(ring(rings[0]), [ring(r) for r in rings[1:]])
        out.append(p if p.is_valid else make_valid(p))
    return out


def parts_of(geom):
    """The polygons of a geometry, the largest first (so that an island in a lake is painted after the lake)."""
    if geom.is_empty:
        return []
    gs = [geom] if geom.geom_type == "Polygon" else [g for g in geom.geoms if g.geom_type == "Polygon"]
    return sorted(gs, key=lambda p: -p.area)


class Turn:
    """Map coordinates (EPSG:32188) to the application's world coordinates and back: the map turned clockwise by
    `deg` about the origin, exactly as `to_world` and `from_world` of the camera."""

    def __init__(self, deg, ox, oy):
        a = math.radians(deg)
        self.s, self.c, self.ox, self.oy = math.sin(a), math.cos(a), ox, oy

    def to_world(self, x, y):
        dx, dy = x - self.ox, y - self.oy
        return dx * self.c + dy * self.s, -dx * self.s + dy * self.c


class View:
    """A framing: world metres to pixels of the still. `scale` = metres a pixel of the still along x; the ground's y
    is scaled by sin(elevation); (cx, cy) = the world point shown at (W / 2, y_centre)."""

    def __init__(self, turn, cx, cy, scale, y_centre):
        self.turn, self.cx, self.cy, self.scale, self.y_centre = turn, cx, cy, scale, y_centre
        self.sin_e = math.sin(math.radians(VIEW_ELEVATION_DEG))

    def ground_px(self, x, y):
        """Map coordinates to pixels of the still, on the ground (floats)."""
        wx, wy = self.turn.to_world(np.asarray(x, dtype=np.float64), np.asarray(y, dtype=np.float64))
        return W / 2 + (wx - self.cx) / self.scale, self.y_centre - (wy - self.cy) * self.sin_e / self.scale

    def map_of_canvas(self, ncols, nrows):
        """Map coordinates, relative to the turn's origin, of the centres of the pixels of a canvas painted at SS
        times the still's size (float32 arrays (nrows, ncols))."""
        px = (np.arange(ncols, dtype=np.float32) + 0.5) / SS
        py = (np.arange(nrows, dtype=np.float32) + 0.5) / SS
        wx = (self.cx + (px - W / 2) * self.scale).astype(np.float32)[None, :]
        wy = (self.cy - (py - self.y_centre) * self.scale / self.sin_e).astype(np.float32)[:, None]
        t = self.turn
        return wx * np.float32(t.c) - wy * np.float32(t.s), wx * np.float32(t.s) + wy * np.float32(t.c)


# ------------------------------------------------------------------------------------------------ the density grid
class Density:
    """The 250 m grid over the frame of the 82 (the territory's bounds, outward to multiples of 250 m), with a border
    of `pad` empty cells so that the truncated Gaussian loses nothing at the edges."""

    def __init__(self, g, territory_bounds, pad):
        x0, y0, x1, y1 = territory_bounds
        self.jx0, self.jy0 = int(math.floor(x0 / CELL_M)), int(math.floor(y0 / CELL_M))
        self.ncols = int(math.ceil(x1 / CELL_M)) - self.jx0
        self.nrows = int(math.ceil(y1 / CELL_M)) - self.jy0
        self.pad = pad
        k = CELL_M // g.cell_m
        assert g.cell_m * k == CELL_M
        jx, jy = g.cell_ix // k - self.jx0, g.cell_iy // k - self.jy0      # floor(ix * 50 / 250): aligned on 250 m
        assert jx.min() >= 0 and jy.min() >= 0 and jx.max() < self.ncols and jy.max() < self.nrows, "a cell outside the frame"
        self.cell_jx, self.cell_jy = jx, jy
        self.pcols, self.prows = self.ncols + 2 * pad, self.nrows + 2 * pad
        self.lin = (jy + pad) * self.pcols + (jx + pad)                    # each 50 m cell's place in the padded grid

    def counts(self, cell_counts):
        """Vehicles by 250 m cell (padded grid, float64) from the counts by 50 m cell."""
        return np.bincount(self.lin, weights=cell_counts, minlength=self.pcols * self.prows).reshape(self.prows, self.pcols)

    def x_origin(self):
        return (self.jx0 - self.pad) * CELL_M                              # the west edge of the padded grid

    def y_origin(self):
        return (self.jy0 - self.pad) * CELL_M


def kernel(sigma_m):
    """The Gaussian's weights on the 250 m grid, truncated at 3 sigma, adding to 1."""
    sc = sigma_m / CELL_M
    r = int(math.ceil(3 * sc))
    d = np.arange(-r, r + 1, dtype=np.float64)
    k = np.exp(-0.5 * (d / sc) ** 2)
    return k / k.sum()


def smooth(a, k):
    """A separable convolution with zeros beyond the array's edges (numpy only)."""
    r = len(k) // 2
    n0, n1 = a.shape
    p = np.zeros((n0, n1 + 2 * r))
    p[:, r:r + n1] = a
    t = np.zeros_like(a)
    for j, w in enumerate(k):
        t += w * p[:, j:j + n1]
    p = np.zeros((n0 + 2 * r, n1))
    p[r:r + n0] = t
    out = np.zeros_like(a)
    for j, w in enumerate(k):
        out += w * p[j:j + n0]
    return out


def sample(surface, fx, fy):
    """The surface (padded grid, rows from the south) read bilinearly at fractional cell coordinates (fx, fy), where a
    cell's centre is at whole number + 0.5. Outside the grid: the nearest edge cell (zeros, in the border)."""
    fx = fx - 0.5
    fy = fy - 0.5
    i0 = np.floor(fx)
    j0 = np.floor(fy)
    tx = (fx - i0).astype(np.float32)
    ty = (fy - j0).astype(np.float32)
    i0 = np.clip(i0.astype(np.int32), 0, surface.shape[1] - 2)
    j0 = np.clip(j0.astype(np.int32), 0, surface.shape[0] - 2)
    s = surface.astype(np.float32)
    a = s[j0, i0] * (1 - tx) + s[j0, i0 + 1] * tx
    b = s[j0 + 1, i0] * (1 - tx) + s[j0 + 1, i0 + 1] * tx
    return a * (1 - ty) + b * ty


def levels_of(kind, top):
    """The levels of a kind of steps up to `top` vehicles per km2."""
    if kind == "equal":
        return [BASE_LEVEL] + list(range(EQUAL_STEP, int(top) + 1, EQUAL_STEP))
    out, v = [], BASE_LEVEL
    while v <= top:
        out.append(v)
        v *= 2
    return out


# ------------------------------------------------------------------------------------------------ painting
def raster(geom, to_px, ncols, nrows):
    """A geometry as a mask (bool (nrows, ncols)): `to_px` gives a ring's points in pixels of the canvas."""
    im = Image.new("L", (ncols, nrows), 0)
    d = ImageDraw.Draw(im)
    for p in parts_of(geom):
        d.polygon(to_px(np.asarray(p.exterior.coords)), fill=1)
        for hole in p.interiors:
            d.polygon(to_px(np.asarray(hole.coords)), fill=0)
    return np.asarray(im, dtype=bool)


def mix(c0, c1, t):
    return tuple(int(round(a + (b - a) * t)) for a, b in zip(c0, c1))


def colours(n_all):
    """Top, wall and edge colours of the n_all levels of a kind of steps: one hue, light to navy."""
    tops = [mix(C_TOP_LOW, C_TOP_HIGH, 0.0 if n_all == 1 else k / (n_all - 1)) for k in range(n_all)]
    walls = [tuple(int(round(v * WALL_FACTOR)) for v in c) for c in tops]
    edges = [mix(c, (255, 255, 255), EDGE_WHITE) for c in tops]
    return tops, walls, edges


def bbox(mask):
    rows = np.flatnonzero(mask.any(axis=1))
    if len(rows) == 0:
        return None
    cols = np.flatnonzero(mask.any(axis=0))
    return rows[0], rows[-1] + 1, cols[0], cols[-1] + 1


def rim(mask, width):
    """The pixels of a mask within `width` pixels of its edge (4 directions)."""
    inner = mask.copy()
    for s in range(1, width + 1):
        inner[s:] &= mask[:-s]
        inner[:-s] &= mask[s:]
        inner[:, s:] &= mask[:, :-s]
        inner[:, :-s] &= mask[:, s:]
        inner[:s] = False
        inner[-s:] = False
        inner[:, :s] = False
        inner[:, -s:] = False
    return mask & ~inner


def paint_terraces(canvas, regions, heights, tops, walls, edges, edge_px=SS):
    """Paint slabs on a canvas (uint8 (rows, cols, 3), ground already painted). regions[k]: bool mask of level k on the
    ground (each inside the one before); heights[k]: its top's height in pixels of the canvas (increasing). Painted
    from the ground up: at each pixel of height the region moved up by that much, in the wall's tone; then the top."""
    z0 = 0
    for k, reg in enumerate(regions):
        bb = bbox(reg)
        if bb is None:
            break
        r0, r1, c0, c1 = bb
        sub = reg[r0:r1, c0:c1]
        edge = rim(sub, edge_px)
        for z in range(z0 + 1, heights[k] + 1):
            a0, a1 = r0 - z, r1 - z                                        # the rows of the canvas painted at height z
            if a1 <= 0:
                continue
            cut = max(0, -a0)
            m = sub[cut:]
            view = canvas[a0 + cut:a1, c0:c1]
            view[m] = walls[k] if z < heights[k] else tops[k]
            if z == heights[k]:
                view[edge[cut:]] = edges[k]
        z0 = heights[k]


def reduce_image(canvas):
    im = Image.fromarray(canvas)
    return im.resize((im.width // SS, im.height // SS), Image.LANCZOS)


def legend_image(levels, heights_px, tops, walls, edges):
    """A small staircase painted by the same routine as the map, so that it shows the look and the true rises of the
    still: one step a level, the lowest in front. Returns the image (RGBA), for each level the y of the front edge of
    its top, and the x of the steps' right end (pixels of the image)."""
    n = len(levels)
    tread, depth0, width0, dx = 7, 26, 74, 0                               # pixels of the still
    total = heights_px[-1]
    wimg = width0 + 8
    himg = int(math.ceil(total + depth0 + (n - 1) * tread + 8))
    cv = np.zeros((himg * SS, wimg * SS, 4), dtype=np.uint8)
    regions, ys = [], []
    base = himg - 4                                                        # the ground line of the front step
    for k in range(n):
        y1 = base - k * tread                                              # the front edge of step k on the ground
        y0 = base - (n - 1) * tread - depth0                               # every step ends at the same back line
        m = np.zeros(cv.shape[:2], dtype=bool)
        m[int(y0 * SS):int(y1 * SS), 4 * SS:int((4 + width0 - k * dx) * SS)] = True
        regions.append(m)
        ys.append(y1 - heights_px[k])                                      # the front edge of the step's top
    rgb = cv[:, :, :3]
    before = rgb.copy()
    rgb[:] = 1                                                             # a marker colour: what stays 1 is empty
    paint_terraces(rgb, regions, [int(round(h * SS)) for h in heights_px], tops, walls, edges)
    painted = (rgb != 1).any(axis=2)
    rgb[~painted] = before[~painted]
    cv[:, :, 3] = np.where(painted, 255, 0)
    im = Image.fromarray(cv, "RGBA").resize((wimg, himg), Image.LANCZOS)
    return im, ys, 4 + width0


def fmt(v):
    return "{:,}".format(int(v))


def text_block(d, xy, lines, fnt, fill, spacing=4, anchor="l"):
    x, y = xy
    for ln in lines:
        d.text((x, y), ln, font=fnt, fill=fill, anchor=anchor + "a")
        y += fnt.size + spacing
    return y


# ------------------------------------------------------------------------------------------------ one still
G = {}                                                                     # what a worker holds (set by init)


def init(args_dict):
    """Load everything a still needs (once in each worker)."""
    a = args_dict
    deg, ox, oy = read_camera(a["camera"])
    turn = Turn(deg, ox, oy)
    o = json.load(open(a["outlines"], encoding="utf-8"))
    hw = json.load(open(a["highways"], encoding="utf-8"))
    territory = unary_union(polygons(o["territory"]))
    water = unary_union(polygons(o["water"]))
    frame = box(*o["frame"])
    munis = [(m["code"], m["name"], m["part"], unary_union(polygons(m["polygons"]))) for m in o["municipalities"]]
    G.update(turn=turn, frame=frame, territory=territory, water=water, land=territory.difference(water),
             outside_land=frame.difference(territory).difference(water), munis=munis,
             roads=[(p["year"], [ring(l) for l in p["lines"]]) for p in hw["pieces"]], out=a["out"])
    G["territory_bounds"] = territory.bounds


def make_views(px, py, ph):
    """The two framings. The whole-region view holds the whole of the 82 AND the terraces that stand on it: (px, py)
    are map points on the land where the reference surface (end of 2025, sigma 250 m) reaches the base level, and ph
    the height in pixels of the taller of the two kinds of steps there. The island view is centred on the island of
    Montréal and reaches 3 km beyond its two ends."""
    turn, territory = G["turn"], G["territory"]
    sin_e = math.sin(math.radians(VIEW_ELEVATION_DEG))
    tb = np.vstack([np.asarray(p.exterior.coords) for p in parts_of(territory)])
    wx, wy = turn.to_world(tb[:, 0], tb[:, 1])
    qx, qy = turn.to_world(px, py)
    top_m, bottom_m, right_m, left_m = 14, 14, 16, 330                     # pixels; the left margin holds the legend
    bottom = -wy.min() * sin_e                                             # metres down the screen from the world's y = 0
    lo, hi = (wx.max() - wx.min()) / (W - left_m - right_m), 4 * (wx.max() - wx.min()) / (W - left_m - right_m)

    def top_px(scale):                                                     # the highest painted pixel, from y = 0
        return min(float((-qy * sin_e / scale - ph).min()), float(-wy.max() * sin_e / scale))
    for _ in range(60):                                                    # the smallest scale that holds everything
        mid = (lo + hi) / 2
        if bottom / mid - top_px(mid) <= H - top_m - bottom_m:
            hi = mid
        else:
            lo = mid
    scale = hi
    cx = wx.max() - (W - right_m - W / 2) * scale                          # the territory's east end at the right margin
    views = {"region": View(turn, cx, 0.0, scale, top_m - top_px(scale))}
    isl = unary_union([g for _, _, part, g in G["munis"] if part == "island"])
    ib = np.vstack([np.asarray(p.exterior.coords) for p in parts_of(isl)])
    wx, wy = turn.to_world(ib[:, 0], ib[:, 1])
    shore_m = 3000.0
    views["island"] = View(turn, (wx.max() + wx.min()) / 2, (wy.max() + wy.min()) / 2,
                           (wx.max() - wx.min() + 2 * shore_m) / W, H * 0.56)
    return views


def canvas_of(view, year, pad_rows):
    """The ground of a still at SS times its size, with `pad_rows` more rows below the frame (terraces that stand
    south of the frame rise into it), and the mask of the land of the 82."""
    ncols, nrows = W * SS, H * SS + pad_rows

    def to_px(pts):
        x, y = view.ground_px(pts[:, 0], pts[:, 1])
        return [(float(u) * SS, float(v) * SS) for u, v in zip(x, y)]
    land = raster(G["land"], to_px, ncols, nrows)
    outside = raster(G["outside_land"], to_px, ncols, nrows)
    cv = np.empty((nrows, ncols, 3), dtype=np.uint8)
    cv[:] = C_PAGE
    cv[outside] = C_OUTSIDE
    cv[land] = C_LAND
    im = Image.fromarray(cv)
    d = ImageDraw.Draw(im)
    for yr, lines in G["roads"]:
        if yr <= year:
            for ln in lines:
                d.line(to_px(ln), fill=C_ROAD, width=SS + 1, joint="curve")
    return np.array(im), land


def surface_on_canvas(view, dens, surface, ncols, nrows):
    mx, my = view.map_of_canvas(ncols, nrows)
    t = G["turn"]
    fx = (mx + np.float32(t.ox - dens.x_origin())) / np.float32(CELL_M)
    fy = (my + np.float32(t.oy - dens.y_origin())) / np.float32(CELL_M)
    return sample(surface, fx, fy)


def draw_texts(im, year, kind, levels_shown, heights_px, tops, walls, edges, framing):
    d = ImageDraw.Draw(im, "RGBA")
    f_year, f_leg, f_title, f_small = font(40, True), font(15), font(16, True), font(14)
    pad = 18
    # the year and the legend, top left, on a light plate
    leg, ys, xr = legend_image(levels_shown, heights_px, tops, walls, edges)
    lab_w = max(d.textlength(fmt(v), font=f_leg) for v in levels_shown)
    note = NOTE[kind]
    words, lines, cur = note.split(" "), [], ""
    wrap_w = max(250, leg.width + 16 + lab_w)
    for w_ in words:
        if d.textlength((cur + " " + w_).strip(), font=f_small) > wrap_w and cur:
            lines.append(cur)
            cur = w_
        else:
            cur = (cur + " " + w_).strip()
    lines.append(cur)
    plate_w = int(max(wrap_w, d.textlength("end of %d" % year, font=f_year), d.textlength("vehicles per km\u00b2", font=f_title)) + 2 * pad)
    plate_h = pad + 48 + 14 + 22 + 8 + leg.height + 10 + len(lines) * 18 + pad
    x0, y0 = 14, 14
    d.rounded_rectangle((x0, y0, x0 + plate_w, y0 + plate_h), radius=6, fill=(255, 255, 255, 228), outline=(200, 203, 208, 255))
    d.text((x0 + pad, y0 + pad - 4), "end of %d" % year, font=f_year, fill=C_TEXT)
    y = y0 + pad + 48 + 14
    d.text((x0 + pad, y), "vehicles per km\u00b2", font=f_title, fill=C_TEXT)
    y += 22 + 8
    im.paste(leg, (x0 + pad, y), leg)
    for v, ty in zip(levels_shown, ys):
        d.line((x0 + pad + xr + 2, y + ty, x0 + pad + xr + 9, y + ty), fill=C_TEXT_SOFT + (255,), width=1)
        d.text((x0 + pad + xr + 13, y + ty), fmt(v), font=f_leg, fill=C_TEXT, anchor="lm")
    y += leg.height + 10
    text_block(d, (x0 + pad, y), lines, f_small, C_TEXT_SOFT)
    # the two fixed lines, bottom right, on a light plate
    wl = max(d.textlength(LINE_1, font=f_small), d.textlength(LINE_2, font=f_small))
    bx1, by1 = W - 14, H - 14
    bx0, by0 = bx1 - wl - 2 * 12, by1 - 2 * 18 - 2 * 9
    d.rounded_rectangle((bx0, by0, bx1, by1), radius=6, fill=(255, 255, 255, 228), outline=(200, 203, 208, 255))
    text_block(d, (bx0 + 12, by0 + 9), [LINE_1, LINE_2], f_small, C_TEXT)


def still_name(year, framing, sigma, kind):
    return "density_%d_%s_s%d_%s.png" % (year, framing, sigma, kind)


def render_task(task):
    """The two stills (equal steps, doublings) of one year, framing and smoothing."""
    year, framing, sigma, view, dens, surface, scales, all_levels, marks = task
    max_rise = max(scales["equal_px_per_unit"] * all_levels["equal"][-1], scales["doubling_px_per_level"] * len(all_levels["doubling"]))
    pad_rows = int(math.ceil(max_rise)) * SS + 4 * SS
    t0 = time.time()
    ground, land = canvas_of(view, year, pad_rows)
    s = surface_on_canvas(view, dens, surface, ground.shape[1], ground.shape[0])
    out = []
    for kind in STEP_KINDS:
        lv_all = all_levels[kind]
        tops, walls, edges = colours(len(lv_all))
        if kind == "equal":
            h_all = [scales["equal_px_per_unit"] * v for v in lv_all]
        else:
            h_all = [scales["doubling_px_per_level"] * (k + 1) for k in range(len(lv_all))]
        regions = []
        for v in lv_all:
            reg = (s >= v) & land
            if not reg.any():
                break
            regions.append(reg)
        n = len(regions)
        cv = ground.copy()
        if n:
            paint_terraces(cv, regions, [int(round(h * SS)) for h in h_all[:n]], tops[:n], walls[:n], edges[:n])
        im = reduce_image(cv[:H * SS])
        if n:
            draw_texts(im, year, kind, lv_all[:n], h_all[:n], tops[:n], walls[:n], edges[:n], framing)
        name = still_name(year, framing, sigma, kind)
        im.save(os.path.join(G["out"], name), optimize=True)
        shown_in_frame = int(sum(1 for r in regions if r[:H * SS].any()))
        # what the walls take: in the frame, the pixels painted as tops (with their edges) and as walls, against the
        # terraces' footprint on the ground (a rough measure: a top can leave the frame, or enter it from below)
        code = lambda c: (int(c[0]) << 16) | (int(c[1]) << 8) | int(c[2])
        top_codes = {code(c) for c in tops[:n] + edges[:n]}
        wall_codes = {code(c) for c in walls[:n]}
        ground_codes = {code(c) for c in (C_PAGE, C_WATER, C_LAND, C_OUTSIDE, C_ROAD)}
        seen = None
        if n and not (top_codes & wall_codes) and not ((top_codes | wall_codes) & ground_codes):
            fr = cv[:H * SS].astype(np.uint32)
            packed = (fr[:, :, 0] << 16) | (fr[:, :, 1] << 8) | fr[:, :, 2]
            foot = int(regions[0][:H * SS].sum())
            seen = (int(np.isin(packed, list(top_codes)).sum()) / foot, int(np.isin(packed, list(wall_codes)).sum()) / foot) if foot else None
        out.append((name, year, framing, sigma, kind, n, shown_in_frame, seen))
        if marks is not None and kind == "equal":
            # the extra still: the peaks numbered, each at the top of the terrace it stands on
            d = ImageDraw.Draw(im)
            fnt = font(15, True)
            placed = []
            for rank, x, y, value in marks:
                px, py = view.ground_px(x, y)
                k = sum(1 for v in lv_all[:n] if value >= v)
                top_y = float(py) - (h_all[k - 1] if k else 0.0)
                lx, ly = float(px), top_y - 26
                for qx, qy in placed:                                       # keep two numbers apart
                    if abs(lx - qx) < 24 and abs(ly - qy) < 22:
                        ly = qy - 22
                placed.append((lx, ly))
                inside = 0 <= px < W and 0 <= top_y < H
                out.append(("peak_mark", rank, round(float(px), 1), round(top_y, 1), inside))
                if not inside:
                    continue
                d.line((px, top_y, lx, ly + 10), fill=C_MARK, width=2)
                d.ellipse((px - 3, top_y - 3, px + 3, top_y + 3), fill=C_MARK)
                d.ellipse((lx - 11, ly - 11, lx + 11, ly + 11), fill=(255, 255, 255), outline=C_MARK, width=2)
                d.text((lx, ly), str(rank), font=fnt, fill=C_MARK, anchor="mm")
            im.save(os.path.join(G["out"], "peaks_2025_island.png"), optimize=True)
    return out, time.time() - t0


# ------------------------------------------------------------------------------------------------ contact sheets
def contact_sheet(out_dir, year, framing, limit_bytes=4_000_000):
    label_h, gap, margin = 44, 16, 20
    panels = [(kind, sigma) for kind in STEP_KINDS for sigma in SIGMAS_M]   # rows: the kind of steps; columns: sigma
    sheet = Image.new("RGB", (2 * W + gap + 2 * margin, 2 * (H + label_h) + gap + 2 * margin), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    fnt = font(30, True)
    for i, (kind, sigma) in enumerate(panels):
        x = margin + (i % 2) * (W + gap)
        y = margin + (i // 2) * (H + label_h + gap)
        d.text((x + 2, y + label_h / 2), "%s, sigma %d m" % (PANEL[kind], sigma), font=fnt, fill=C_TEXT, anchor="lm")
        sheet.paste(Image.open(os.path.join(out_dir, still_name(year, framing, sigma, kind))), (x, y + label_h))
        d.rectangle((x - 1, y + label_h - 1, x + W, y + label_h + H), outline=(170, 173, 178))
    path = os.path.join(out_dir, "sheet_%d_%s.png" % (year, framing))
    width = sheet.width
    while True:
        im = sheet if width == sheet.width else sheet.resize((width, round(sheet.height * width / sheet.width)), Image.LANCZOS)
        im.save(path, optimize=True)
        if os.path.getsize(path) < limit_bytes:
            return path, width, os.path.getsize(path)
        width = int(width * 0.9)


# ------------------------------------------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    for name in ("grid", "outlines", "highways", "values", "camera", "out"):
        ap.add_argument("--" + name, required=True)
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--only", default="", help="a test: render only the stills whose name contains this text; no sheets")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    args_dict = {k: getattr(a, k) for k in ("outlines", "highways", "camera", "out")}
    init(args_dict)
    turn = G["turn"]
    log("== the turn")
    log("MAP_TURN_DEG = %g (read in the camera file); origin %.0f, %.0f" % (math.degrees(math.asin(turn.s)), turn.ox, turn.oy))
    log("applied as the camera's to_world: world = (dx cos + dy sin, -dx sin + dy cos): the map is turned CLOCKWISE,")
    log("north points up and to the right; the still is seen from the bottom of the turned map (the south-south-east),")
    log("at %g degrees above the horizon: ground y x %.4f, heights straight up." % (VIEW_ELEVATION_DEG, math.sin(math.radians(VIEW_ELEVATION_DEG))))

    # ---- the counts and the check of the totals
    t0 = time.perf_counter()
    g = gridlib.decode_grid(open(a.grid, "rb").read())
    t_decode = (time.perf_counter() - t0) * 1000
    vals = json.load(open(a.values, encoding="utf-8"))["by_year"]
    log("\n== check: living dots of the grid at a year end = values.json, the 82 together")
    cell_counts = {}
    for y in sorted(set(YEARS) | set(PEAK_YEARS)):
        cell_counts[y] = gridlib.living_by_cell(g, y)
    for y in YEARS:
        want = vals["all82"]["values"][vals["years"].index(y)]
        got = int(cell_counts[y].sum())
        log("end of %d: grid %s, values.json %s: %s" % (y, fmt(got), fmt(want), "equal" if got == want else "DIFFERENT"))
        assert got == want

    # ---- the density grid and the smoothing
    kernels = {s: kernel(s) for s in SIGMAS_M}
    pad = max(len(k) // 2 for k in kernels.values())
    dens = Density(g, G["territory_bounds"], pad)
    log("\n== the density grid")
    log("frame of the 82 (the territory's bounds, outward to multiples of %d m): x %d to %d, y %d to %d"
        % (CELL_M, dens.jx0 * CELL_M, (dens.jx0 + dens.ncols) * CELL_M, dens.jy0 * CELL_M, (dens.jy0 + dens.nrows) * CELL_M))
    log("size: %d columns x %d rows = %s cells of %d m; with a border of %d cells for the smoothing: %d x %d"
        % (dens.ncols, dens.nrows, fmt(dens.ncols * dens.nrows), CELL_M, pad, dens.pcols, dens.prows))
    for s in SIGMAS_M:
        log("kernel sigma %d m: %d weights (truncated at 3 sigma = %d cells a side): %s"
            % (s, len(kernels[s]), len(kernels[s]) // 2, " ".join("%.5f" % w for w in kernels[s])))
    counts250 = {y: dens.counts(cell_counts[y]) for y in cell_counts}
    surfaces = {}
    log("\n== check: the smoothing keeps the sum (vehicles; before any clipping to the land)")
    for y in YEARS:
        raw = counts250[y] / CELL_KM2
        for s in SIGMAS_M:
            sm = smooth(raw, kernels[s])
            surfaces[(y, s)] = sm
            log("end of %d, sigma %d m: grid %.3f, smoothed %.3f, difference %.6f"
                % (y, s, raw.sum() * CELL_KM2, sm.sum() * CELL_KM2, (sm.sum() - raw.sum()) * CELL_KM2))
            assert abs(sm.sum() - raw.sum()) * CELL_KM2 < 1e-3

    # ---- the surface on the land, at 50 m, in map coordinates (independent of any view): maxima, levels, shares
    x0, y0, x1, y1 = dens.jx0 * CELL_M, dens.jy0 * CELL_M, (dens.jx0 + dens.ncols) * CELL_M, (dens.jy0 + dens.nrows) * CELL_M
    step = 50
    nc, nr = (x1 - x0) // step, (y1 - y0) // step
    land50 = raster(G["land"], lambda p: [((u - x0) / step, (y1 - v) / step) for u, v in p], nc, nr)
    fx = ((np.arange(nc, dtype=np.float32) + 0.5) * step + (x0 - dens.x_origin())) / CELL_M
    fy = ((y1 - (np.arange(nr, dtype=np.float32) + 0.5) * step) - dens.y_origin()) / CELL_M
    fx, fy = np.meshgrid(fx, fy)
    px_km2 = (step / 1000.0) ** 2
    log("\n== the largest density, by year and smoothing (vehicles per km2)")
    log("land of the 82 at 50 m: %s km2" % fmt(land50.sum() * px_km2))
    log("%-6s %-10s %12s %12s %12s %10s" % ("year", "smoothing", "250 m cell", "on the land", "shown share", "land km2>=250"))
    on_land, measures = {}, []
    for y in YEARS:
        raw = counts250[y] / CELL_KM2
        log("%-6d %-10s %12s" % (y, "none", fmt(raw.max())))
        for s in SIGMAS_M:
            sl = sample(surfaces[(y, s)], fx, fy)
            sl[~land50] = 0
            on_land[(y, s)] = sl
            share = float(sl.sum() * px_km2 / (raw.sum() * CELL_KM2))
            log("%-6d %-10s %12s %12s %11.1f%% %10s" % (y, "%d m" % s, fmt(surfaces[(y, s)].max()), fmt(sl.max()), 100 * share,
                                                         fmt((sl >= BASE_LEVEL).sum() * px_km2)))
            measures.append(dict(year=y, sigma_m=s, max_250m_cell_unsmoothed=round(float(raw.max()), 1),
                                 max_smoothed_grid=round(float(surfaces[(y, s)].max()), 1), max_on_land=round(float(sl.max()), 1),
                                 share_of_volume_on_land=round(share, 4)))
    top_all = max(float(v.max()) for v in on_land.values())
    all_levels = {k: levels_of(k, top_all) for k in STEP_KINDS}
    ref = float(on_land[(2025, 250)].max())
    ref_levels = {k: levels_of(k, ref) for k in STEP_KINDS}
    rise = PEAK_RISE_SHARE * H
    scales = {"equal_px_per_unit": rise / ref_levels["equal"][-1], "doubling_px_per_level": rise / len(ref_levels["doubling"])}
    log("\n== the vertical scales (pixels of a 1920 x 1080 still; the same in both framings and all three years)")
    log("reference: end of 2025, sigma 250 m, largest density on the land %s per km2" % fmt(ref))
    log("equal steps: the tallest terrace of the reference is the level %s; %.4f px for 1,000 per km2 (%.2f px for the base level 250); tallest %.1f px"
        % (fmt(ref_levels["equal"][-1]), scales["equal_px_per_unit"] * 1000, scales["equal_px_per_unit"] * 250, rise))
    log("doublings: %d levels in the reference (250 to %s); %.2f px a level; tallest %.1f px"
        % (len(ref_levels["doubling"]), fmt(ref_levels["doubling"][-1]), scales["doubling_px_per_level"], rise))
    # the two framings (the whole-region view leaves room for the terraces of the reference surface)
    ref_s = on_land[(2025, 250)]
    sel = ref_s >= BASE_LEVEL
    sel[1::2] = False
    sel[:, 1::2] = False                                                   # every second sample each way is enough
    rv = ref_s[sel]
    h_eq = np.where(rv >= EQUAL_STEP, np.floor(rv / EQUAL_STEP) * EQUAL_STEP, BASE_LEVEL) * scales["equal_px_per_unit"]
    h_db = (np.floor(np.log2(rv / BASE_LEVEL)) + 1) * scales["doubling_px_per_level"]
    mx = (np.arange(nc) + 0.5) * step + x0
    my = y1 - (np.arange(nr) + 0.5) * step
    mx, my = np.meshgrid(mx, my)
    views = make_views(mx[sel], my[sel], np.maximum(h_eq, h_db))
    for name in FRAMINGS:
        v = views[name]
        log("view %-6s: %.2f m a pixel across, %.2f m a pixel up the ground; %.1f km x %.1f km of ground in the frame"
            % (name, v.scale, v.scale / v.sin_e, W * v.scale / 1000, H * v.scale / v.sin_e / 1000))
    for name in FRAMINGS:
        v = views[name]
        log("  in the %s view, at its scale across: 1,000 per km2 of equal steps = %.0f m of ground; one doubling = %.0f m of ground"
            % (name, scales["equal_px_per_unit"] * 1000 * v.scale, scales["doubling_px_per_level"] * v.scale))
    log("\n== how many levels each variant shows (regions on the land of the 82, at 50 m), and each level's area in km2")
    level_rows = []
    for y in YEARS:
        for s in SIGMAS_M:
            for k in STEP_KINDS:
                areas = [(v, float((on_land[(y, s)] >= v).sum() * px_km2)) for v in all_levels[k]]
                areas = [(v, ar) for v, ar in areas if ar > 0]
                log("end of %d, sigma %d m, %-8s: %2d levels (top %s): %s"
                    % (y, s, k, len(areas), fmt(areas[-1][0]), "  ".join("%s: %.1f" % (fmt(v), ar) for v, ar in areas)))
                level_rows.append(dict(year=y, sigma_m=s, steps=k, levels=len(areas), top_level=areas[-1][0],
                                       area_km2={str(v): round(ar, 2) for v, ar in areas}))

    # ---- the peaks of the end of 2025, sigma 250 m
    sm = surfaces[(2025, 250)]
    is_max = np.ones(sm.shape, dtype=bool)
    is_max[[0, -1]] = False
    is_max[:, [0, -1]] = False
    core = sm[1:-1, 1:-1]
    for dj in (-1, 0, 1):
        for di in (-1, 0, 1):
            if dj or di:
                is_max[1:-1, 1:-1] &= core >= sm[1 + dj:sm.shape[0] - 1 + dj, 1 + di:sm.shape[1] - 1 + di]
    is_max &= sm > 0
    jj, ii = np.nonzero(is_max)
    order = np.argsort(-sm[jj, ii], kind="stable")
    chosen = []
    for q in order:
        j, i = int(jj[q]), int(ii[q])
        if all(math.hypot(j - cj, i - ci) * CELL_M >= PEAK_MIN_DISTANCE_M for cj, ci in chosen):
            chosen.append((j, i))
            if len(chosen) == N_PEAKS:
                break
    peak_rows, marks = [], []
    for rank, (j, i) in enumerate(chosen, start=1):
        jx, jy = i - pad, j - pad                                          # the cell in the frame of the 82
        x, y = (dens.jx0 + jx) * CELL_M + CELL_M // 2, (dens.jy0 + jy) * CELL_M + CELL_M // 2
        pt = Point(x, y)
        muni = next((name for _, name, _, geom in G["munis"] if geom.covers(pt)), "")
        inside = (dens.cell_jx == jx) & (dens.cell_jy == jy)
        c = np.sort(cell_counts[2025][inside])[::-1]
        n = int(c.sum())
        row = dict(rank=rank, x=x, y=y, municipality=muni, on_land=bool(G["land"].covers(pt)),
                   smoothed_per_km2=round(float(sm[j, i]), 1), unsmoothed_per_km2=round(float(counts250[2025][j, i] / CELL_KM2), 1),
                   vehicles_250m_cell_2025=n, occupied_50m_cells=int((c > 0).sum()),
                   share_largest_50m_cell=round(float(c[0] / n), 4) if n else "",
                   share_two_largest_50m_cells=round(float(c[:2].sum() / n), 4) if n else "")
        around = int(counts250[2025][j - 1:j + 2, i - 1:i + 2].sum())      # the 3 x 3 cells of 250 m (750 m a side)
        row["vehicles_3x3_cells_2025"] = around
        row["share_centre_cell_of_3x3"] = round(n / around, 4) if around else ""
        for yy in PEAK_YEARS:
            row["vehicles_250m_cell_%d" % yy] = int(counts250[yy][j, i])
        if n:
            big = np.flatnonzero(inside)[np.argmax(cell_counts[2025][inside])]
            for yy in PEAK_YEARS:
                row["largest_50m_cell_%d" % yy] = int(cell_counts[yy][big])
        else:
            for yy in PEAK_YEARS:
                row["largest_50m_cell_%d" % yy] = ""
        peak_rows.append(row)
        marks.append((rank, x, y, float(sm[j, i])))
    with open(os.path.join(a.out, "peaks_2025.csv"), "w", newline="", encoding="utf-8") as f:
        wr = csv.DictWriter(f, fieldnames=list(peak_rows[0].keys()))
        wr.writeheader()
        wr.writerows(peak_rows)
    log("\n== the ten highest local maxima of the smoothed surface, end of 2025, sigma 250 m, at least 1 km apart")
    log("(x, y: the centre of the 250 m cell, EPSG:32188; n: vehicles in the 250 m cell; top1, top2: the share of n in its")
    log(" largest and two largest 50 m cells; then n at the ends of %s; then the largest 50 m cell at the same year ends)" % ", ".join(map(str, PEAK_YEARS)))
    log(" last: the vehicles of the 3 x 3 cells of 250 m around it, and the centre cell's share of them)")
    for r in peak_rows:
        log("%2d  %6d %7d  %-28s smoothed %7s  unsmoothed %7s  n %5d  top1 %5s  top2 %5s  | %s | %s | %5d %4s"
            % (r["rank"], r["x"], r["y"], r["municipality"], fmt(r["smoothed_per_km2"]), fmt(r["unsmoothed_per_km2"]), r["vehicles_250m_cell_2025"],
               ("%.0f%%" % (100 * r["share_largest_50m_cell"])) if r["share_largest_50m_cell"] != "" else "-",
               ("%.0f%%" % (100 * r["share_two_largest_50m_cells"])) if r["share_two_largest_50m_cells"] != "" else "-",
               " ".join("%5d" % r["vehicles_250m_cell_%d" % yy] for yy in PEAK_YEARS),
               " ".join("%5s" % r["largest_50m_cell_%d" % yy] for yy in PEAK_YEARS),
               r["vehicles_3x3_cells_2025"], ("%.0f%%" % (100 * r["share_centre_cell_of_3x3"])) if r["share_centre_cell_of_3x3"] != "" else "-"))
    log("\n== for comparison: the ten 250 m cells with the most vehicles at the end of 2025, unsmoothed")
    log("(x, y of the centre; vehicles per km2; vehicles at the ends of %s; the smoothed value there, sigma 250 m and 500 m)" % ", ".join(map(str, PEAK_YEARS)))
    c25g = counts250[2025]
    for q in np.argsort(-c25g, axis=None, kind="stable")[:10]:
        j, i = divmod(int(q), c25g.shape[1])
        log("%6d %7d  %7s per km2 | %s | smoothed %7s %7s"
            % ((dens.jx0 + i - pad) * CELL_M + CELL_M // 2, (dens.jy0 + j - pad) * CELL_M + CELL_M // 2, fmt(c25g[j, i] / CELL_KM2),
               " ".join("%5d" % counts250[yy][j, i] for yy in PEAK_YEARS), fmt(surfaces[(2025, 250)][j, i]), fmt(surfaces[(2025, 500)][j, i])))

    # ---- the times
    log("\n== times (numpy, one core of this machine; the median of 25 runs, milliseconds)")
    def med(fn, n=25):
        ts = []
        for _ in range(n):
            t = time.perf_counter()
            fn()
            ts.append((time.perf_counter() - t) * 1000)
        return float(np.median(ts))
    c25 = cell_counts[2025]
    raw25 = counts250[2025] / CELL_KM2
    times = {"decode_grid_file_ms_once": round(t_decode, 1),
             "living_by_cell_one_year_ms": round(med(lambda: gridlib.living_by_cell(g, 2025)), 2),
             "sum_50m_counts_into_250m_grid_ms": round(med(lambda: dens.counts(c25)), 3),
             "smooth_sigma_250_ms": round(med(lambda: smooth(raw25, kernels[250])), 3),
             "smooth_sigma_500_ms": round(med(lambda: smooth(raw25, kernels[500])), 3)}
    log("decoding the grid file (once): %.1f" % times["decode_grid_file_ms_once"])
    log("the counts by 50 m cell of one year end from the decoded runs (gridlib.living_by_cell; %s runs): %.2f" % (fmt(g.n_runs), times["living_by_cell_one_year_ms"]))
    log("(i) summing a year's counts by 50 m cell (%s cells) into the 250 m grid (%d x %d): %.3f" % (fmt(g.n_cells), dens.pcols, dens.prows, times["sum_50m_counts_into_250m_grid_ms"]))
    log("(ii) the smoothing of the %d x %d grid: sigma 250 m (7 + 7 weights) %.3f; sigma 500 m (13 + 13 weights) %.3f"
        % (dens.pcols, dens.prows, times["smooth_sigma_250_ms"], times["smooth_sigma_500_ms"]))

    # ---- the stills
    tasks = []
    for y in YEARS:
        for fr in FRAMINGS:
            for s in SIGMAS_M:
                names = [still_name(y, fr, s, k) for k in STEP_KINDS]
                if a.only and not any(a.only in n for n in names):
                    continue
                tasks.append((y, fr, s, views[fr], dens, surfaces[(y, s)], scales, all_levels, marks if (y, fr, s) == (2025, "island", 250) else None))
    log("\n== the stills (%d tasks of two stills, %d at a time)" % (len(tasks), a.jobs))
    log("(tops seen, walls: the pixels of the frame painted as tops and as walls, as shares of the terraces' footprint on")
    log(" the ground in the frame; tops seen under 100%: tops hidden behind walls, or risen out of the frame)")
    stills, peak_marks = [], []
    with Pool(a.jobs, initializer=init, initargs=(args_dict,)) as pool:
        for res, secs in pool.imap_unordered(render_task, tasks):
            for r in res:
                if r[0] == "peak_mark":
                    peak_marks.append(r)
                else:
                    stills.append(r)
                    log("%-40s levels on the land of this view: %2d; in the frame: %2d; tops seen %s of the footprint, walls %s   (%.0f s the pair)"
                        % (r[0], r[5], r[6], "%3.0f%%" % (100 * r[7][0]) if r[7] else "  - ", "%3.0f%%" % (100 * r[7][1]) if r[7] else "  - ", secs))
    for r in sorted(peak_marks, key=lambda r: r[1]):
        log("peak %2d on the extra still at (%.0f, %.0f): %s" % (r[1], r[2], r[3], "marked" if r[4] else "OUTSIDE the island framing: not marked"))
    sheets = []
    if not a.only:
        log("\n== the contact sheets")
        for y in YEARS:
            for fr in FRAMINGS:
                path, width, size = contact_sheet(a.out, y, fr)
                sheets.append(dict(file=os.path.basename(path), width_px=width, bytes=size))
                log("%s: %d px wide, %s bytes" % (os.path.basename(path), width, fmt(size)))
    with open(os.path.join(a.out, "measures.json"), "w", encoding="utf-8") as f:
        json.dump(dict(density_grid=dict(cell_m=CELL_M, columns=dens.ncols, rows=dens.nrows, border_cells=pad,
                                         x_min=dens.jx0 * CELL_M, y_min=dens.jy0 * CELL_M),
                       vertical_scales_px=scales, levels_all=all_levels, largest_density=measures, levels=level_rows,
                       times_ms=times, stills=[dict(file=r[0], levels=r[5], levels_in_frame=r[6],
                                    tops_seen_share_of_footprint=round(r[7][0], 3) if r[7] else None,
                                    walls_share_of_footprint=round(r[7][1], 3) if r[7] else None) for r in sorted(stills, key=lambda r: r[0])],
                       sheets=sheets), f, indent=1)
        f.write("\n")
    log("\ndone")


if __name__ == "__main__":
    main()
