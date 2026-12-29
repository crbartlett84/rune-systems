#!/usr/bin/env python3
"""Draws the Rune family icon: python3 tools/make-icon.py fehu|raidho|algiz|perthro|mannaz|berkano|tiwaz apps/runeflow/res/runeflow [sheet.png]"""
import io, math, sys
import cairocffi as c
from PIL import Image, ImageFilter
WHITE, EMBER, VOLT = (.95, .96, .98), (1, .478, .102), (.122, .616, 1)
def surface(n, paint):
    s = c.ImageSurface(c.FORMAT_ARGB32, n, n); paint(c.Context(s)); b = io.BytesIO(); s.write_to_png(b); return Image.open(b).convert("RGBA")
def draw(n):
    k = n / 256; big = n >= 48; w = 20 if big else 32
    def tile(x, line=True):
        r, m = 58 * k, 8 * k; h = n - 2 * m
        for i, (a, b) in enumerate([(m + h - r, m + r), (m + h - r, m + h - r), (m + r, m + h - r), (m + r, m + r)]): x.arc(a, b, r, (i - 1) * math.pi / 2, i * math.pi / 2)
        x.close_path()
    def back(x):
        tile(x); g = c.LinearGradient(n, 0, 0, n)
        for t, col in ((0, (.05, .17, .30)), (.5, (.035, .04, .07)), (1, (.24, .11, .04))): g.add_color_stop_rgb(t, *col)
        x.set_source(g); x.fill_preserve(); x.set_source_rgba(1, 1, 1, .24); x.set_line_width(max(1, 2.5 * k)); x.stroke()
    def cut(x, col, *pts):
        x.set_source_rgb(*col); x.set_line_width(max(w * k, 1.6)); x.move_to(pts[0][0] * k, pts[0][1] * k)
        for p in pts[1:]: x.line_to(p[0] * k, p[1] * k)
        x.stroke()
    stave = {"fehu": 96, "raidho": 88, "algiz": 128, "perthro": 80, "mannaz": 72, "berkano": 92, "tiwaz": 128}[rune]
    def twigs(x):
        if rune == "berkano": cut(x, EMBER, (92, 52), (172, 90), (92, 128)); cut(x, VOLT, (92, 128), (172, 166), (92, 204))
        elif rune == "tiwaz": cut(x, EMBER, (124, 52), (62, 118)); cut(x, VOLT, (132, 52), (194, 118))
        elif rune == "mannaz": cut(x, EMBER, (72, 60), (184, 142)); cut(x, VOLT, (184, 60), (72, 142))
        elif rune == "fehu": cut(x, EMBER, (100, 78), (184, 120)); cut(x, VOLT, (100, 136), (184, 178))
        elif rune == "perthro": cut(x, EMBER, (82, 58), (128, 106), (184, 56)); cut(x, VOLT, (82, 198), (128, 150), (184, 200))
        elif rune == "algiz": cut(x, EMBER, (124, 142), (60, 64)); cut(x, VOLT, (132, 142), (196, 64))
        else: cut(x, VOLT, (100, 134), (178, 208)); cut(x, EMBER, (90, 54), (168, 94), (90, 134))
    img = surface(n, back)
    if big:
        for r, a in ((16, .9), (7, .55)):
            g = surface(n, twigs).filter(ImageFilter.GaussianBlur(r * k)); g.putalpha(g.getchannel("A").point(lambda v: int(v * a))); img.alpha_composite(g)
    img.alpha_composite(surface(n, twigs)); img.alpha_composite(surface(n, lambda x: cut(x, WHITE, (stave, 44), (stave, 212))))
    if rune == "mannaz": img.alpha_composite(surface(n, lambda x: cut(x, WHITE, (184, 44), (184, 212))))
    return img
rune, out = sys.argv[1:3]; im = {n: draw(n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)}
im[256].save(out + ".ico", sizes=[(n, n) for n in im], append_images=[im[n] for n in im if n != 256]); im[256].save(out + ".png")
if len(sys.argv) > 3:
    sh = Image.new("RGB", (460, 270), (40, 44, 54)); X = 6
    for n in (256, 64, 48, 32, 16): sh.paste(im[n], (X, 7), im[n]); X += n + 8
    sh.save(sys.argv[3])
