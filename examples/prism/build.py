"""Rebuild Station.forge and the two original PNGs with Python 3 and Pycairo.

Run this script in an empty output folder. JoltCAD only needs the finished files.
"""
import math
from pathlib import Path
import random

import cairo


def rgba(hex_color, alpha=1):
    return *(v / 255 for v in bytes.fromhex(hex_color)), alpha


def shape(points, color, alpha=1):
    c.move_to(*points[0])
    for point in points[1:]:
        c.line_to(*point)
    c.close_path()
    c.set_source_rgba(*rgba(color, alpha))
    c.fill()


def box(x, y, w, h, color, alpha=1):
    c.rectangle(x, y, w, h)
    c.set_source_rgba(*rgba(color, alpha))
    c.fill()


def line(points, width, color, alpha=1):
    c.move_to(*points[0])
    for point in points[1:]:
        c.line_to(*point)
    c.set_line_width(width)
    c.set_source_rgba(*rgba(color, alpha))
    c.stroke()


def circle(x, y, r, color, alpha=1):
    c.arc(x, y, r, 0, 2 * math.pi)
    c.set_source_rgba(*rgba(color, alpha))
    c.fill()


def peaks(x, y, w, h, lit, shade, snow):
    # Distinct shadow and snow cuts keep the silhouette clear from a distance.
    def layer(poly, color):
        shape([(x + a*w, y + b*h) for a, b in poly], color)
    layer([(-1, 1), (-.46, .52), (-.4, .54), (0, 0), (.18, .2), (.23, .21),
           (.33, .4), (.44, .39), (1, 1)], lit)
    layer([(0, 0), (.18, .2), (.23, .21), (.33, .4), (.44, .39), (1, 1),
           (.12, 1), (-.24, .88), (.05, .48), (-.12, .46)], shade)
    layer([(-.4, .54), (0, 0), (-.12, .46), (-.23, .64), (-.15, .41),
           (-.27, .48), (-.21, .34)], snow)
    layer([(0, 0), (.18, .2), (.23, .21), (.32, .38), (.1, .24),
           (.17, .4), (.03, .2)], lit)
    layer([(.16, .63), (.28, .56), (.52, .91), (.23, .69), (.1, .8)], lit)


def poster(t):
    rng = random.Random(14)
    g = cairo.LinearGradient(0, 0, 0, 216)
    for off, color in [(0, "88487D"), (.43, "FC7773"), (1, "FFD683")]:
        g.add_color_stop_rgba(off, *rgba(color))
    c.set_source(g)
    c.paint()
    for radius in range(102, 66, -8):
        circle(499, 127, radius, "FFCB77", .13)
    circle(499, 127, 66, "FFF5BC")
    for x, y, w in [(345, 83, 144), (589, 105, 172), (316, 59, 57),
                    (428, 73, 76), (500, 33, 204), (65, 139, 178)]:
        x += 7*math.sin(t*math.tau + y)
        shape([(x, y), (x+w*.42, y-5), (x+w*.57, y-4), (x+w*.69, y-9),
               (x+w, y), (x+.57*w, y+2)], "FFE5AD", .85)
    for x, y in [(349, 163), (427, 138), (539, 164), (724, 120)]:
        peaks(x, y, 135, 165, "FDA085", "C35B82", "FFF0BD")
    peaks(616, 71, 216, 249, "FF9987", "914981", "FFFFCA")
    peaks(330, 92, 196, 228, "FA827B", "724780", "FFEABF")
    peaks(262, 76, 213, 244, "EC6478", "493D76", "FFF7D7")
    peaks(73, 157, 189, 163, "CE5571", "473673", "FFC5AD")
    peaks(737, 138, 225, 182, "C05B7F", "553576", "FFDDAC")
    for i, col in enumerate(["444179", "28355B", "182643"]):
        def ridge(x):
            return 258 + 35*i - .26*abs(x - 433) + 7*math.sin(x*.034 + 2*i)
        shape([(x, ridge(x)) for x in range(-10, 790, 6)] +
              [(790, 325), (-10, 325)], col)
        for x in range(0, 780, 7):
            x += rng.uniform(-2, 2)
            y = ridge(x) + 3
            h = rng.uniform(10, 25) * (1+.38*i)
            for step in [0, .27, .52]:
                shape([(x, y - h + step*h), (x + .18*h, y - .45*h + step*h),
                       (x - .18*h, y - .45*h + step*h)], col)
    # Hand-lettered route wordmark.
    ink = "FFF4D0"
    c.save()
    c.translate(29, 32)
    c.transform(cairo.Matrix(1, 0, -.14, 1, 0, 0))
    for x in (0, 39):
        line([(x, 48), (x, 4), (x+20, 4), (x+27, 10), (x+27, 19),
              (x+20, 25), (x, 25)], 9, ink)
    line([(52, 25), (68, 47)], 9, ink)
    box(78, 0, 9, 48, ink)
    line([(124, 5), (104, 5), (99, 10), (99, 18), (105, 24), (119, 24),
          (124, 29), (124, 38), (118, 43), (95, 43)], 9, ink)
    line([(141, 48), (141, 4), (145, 4), (157, 28), (169, 4), (173, 4), (173, 48)], 9, ink)
    c.restore()
    for i in range(3):
        box(22+19*i, 92, 14, 4, ink)
    box(80, 92, 114, 4, ink, .65)
    # Continuous cable, with a car entering as the previous car exits.
    ink = "161E38"
    line([(-2, 285), (770, 42)], 4, ink)
    for j in range(-1, 3):
        x = 164 + 422*(j+t)
        y = 285 - (x+2)*243/772
        line([(x-10, y+3), (x+10, y-3)], 8, ink)
        line([(x, y), (x-7, y+12), (x, y+27)], 4, ink)
        c.save()
        c.translate(x, y+27)
        c.rotate(.05*math.sin(2*math.tau*t))
        shape([(-24, 0), (24, 0), (31, 8), (31, 42), (23, 50),
               (-23, 50), (-31, 42), (-31, 8)], ink)
        box(-27, 9, 54, 30, "FF4B36")
        for k in (-24, -8, 8):
            box(k, 10, 14, 16, ink)
            box(k+1, 11, 11, 9, "FFBE87")
        box(-25, 39, 50, 5, "FFB952")
        box(-6, 31, 12, 4, "FFEBA8")
        c.restore()
    for _ in range(92):
        x = (rng.random()*768 - 15*math.sin(t*math.tau)) % 768
        y = (rng.random()*320 + 320*t) % 320
        circle(x, y, rng.uniform(.5, 1.8), "FFF8CF", .7)


def prism():
    # Two-tone ice crystal with an inset dark cut and a white peak.
    c.translate(256, 256)
    g = cairo.RadialGradient(0, 0, 12, 0, 0, 249)
    g.add_color_stop_rgba(0, *rgba("00FFE0", .7))
    g.add_color_stop_rgba(1, *rgba("14EDF8", 0))
    c.set_source(g)
    c.paint()
    corners = [(0, -220), (167, -4), (0, 203), (-167, -4)]
    inset = [(0, -130), (105, -4), (0, 119), (-105, -4)]
    shape(corners, "142852")
    for i, color in enumerate(["EFFFE5", "41FEEF", "1D97F5", "79FFF9"]):
        shape([corners[i-1], corners[i], inset[i], inset[i-1]], color)
        line([corners[i], inset[i]], 4, "C8FFFF")
    line(corners+[corners[0]], 7, "D3FFF7")
    shape([(-74, 23), (-18, -59), (12, -8), (33, -34), (73, 23)], "F0FFFF")
    shape([(-30, 23), (-4, -14), (19, 23)], "14B4AF")
    for dx in [-1, 1]:
        line([(dx*147, -93), (dx*204, -4), (dx*148, 65)], 7, "9CFFF5")
        for i in [0, 1, 2]:
            circle(dx*(216+14*i), -4, 4, "C7FFFF")
    c.save()
    c.translate(0, 199)
    c.scale(1, .17)
    c.arc(0, 0, 140, 0, math.tau)
    c.set_source_rgba(*rgba("E6FFFF"))
    c.set_line_width(10)
    c.stroke()
    c.restore()


sheet = cairo.ImageSurface(cairo.FORMAT_RGB24, 3072, 1280)
c = cairo.Context(sheet)
for n in range(16):
    c.save()
    c.translate(n % 4 * 768, n // 4 * 320)
    c.rectangle(0, 0, 768, 320)
    c.clip()
    poster(n / 16)
    c.restore()
sheet.write_to_png("Alpenglow.png")
icon = cairo.ImageSurface(cairo.FORMAT_ARGB32, 512, 512)
c = cairo.Context(icon)
prism()
icon.write_to_png("Crystal.png")


# Geometry is Z-up in metres. Names are part of the editable example.
scene = ["// PRISM . upper station . alpine cableway"]
add = scene.append
for name, rgb, metal, rough in [
    ("enamel", "213750", .23, .38), ("ink", "10192D", .22, .48),
    ("jacket", "DF3C2E", .04, .34), ("orange", "FF651F", .03, .45),
    ("walnut", "843D29", 0, .6), ("cedar", "B66539", 0, .58),
    ("ash", "F4CFA1", 0, .46), ("plaster", "FFEFD7", 0, .55),
    ("trim", "EFB163", .38, .3), ("plum", "81334A", 0, .8),
    ("pine", "1B615E", .05, .47), ("spruce", "12404C", 0, .6),
    ("tile", "3F5566", .01, .6), ("slate", "495F71", .01, .59),
    ("ice", "50FFF4", .05, .26), ("ceramic", "A4EFEA", 0, .33),
    ("wick", "FFDF7A", .07, .27), ("coal", "381D27", .05, .76),
]:
    add(f"mat {name} {rgb} {metal} {rough}")


def v(values, join=" "):
    return join.join(f"{x:.4f}".rstrip("0").rstrip(".") for x in values)


def mesh(name, shape, pos, material, rot=()):
    rotation = " ^" + v(rot, ",") if rot else ""
    add(f"{shape.replace('ID', name)} @{v(pos, ',')}{rotation} :{material}")


def block(name, pos, size, material, r=0, rot=()):
    bevel = f" {r} 3" if r else ""
    mesh(name, f"box ID {v(size)}{bevel}", pos, material, rot)


def disc(name, pos, radius, depth, material, rot=(), sides=48):
    mesh(name, f"cylinder ID {radius} {depth} {sides}", pos, material, rot)


def ring(name, pos, radius, tube, material, rot=()):
    mesh(name, f"torus ID {radius} {tube} 56 10", pos, material, rot)


def taper(name, pos, rb, rt, depth, material, sides=36):
    mesh(name, f"cone ID {rb} {rt} {depth} {sides}", pos, material)


add("// Floating platform and tiled concourse")
block("keel", (0, 0, -.51), (10.99, 6.99, .35), "ink", .16)
block("edge", (0, 0, -.32), (11.19, 7.19, .095), "trim", .04)
block("deck", (0, 0, -.17), (11.3, 7.3, .25), "enamel", .1)
for n in range(7):
    for j in range(4):
        block(f"floor{n}_{j}", (-4.77+1.59*n, -2.67+1.78*j, -.031),
              (1.578, 1.768, .062), ["tile", "slate"][(n+j)%2], .012)
for x in [-4.9, 4.9]:
    block("strake" + str(x), (x, -3.635, -.175), (.64, .038, .082), "orange", .014)
block("safety", (0, -3.25, .009), (10.74, .092, .018), "wick")
for n in range(4):
    block(f"mark{n}", (4.11+.29*n, -3.01, .009), (.14, .32, .018), "wick", 0, (0, 0, -25))

add("// Panoramic departure screen and cedar surrounds")
block("rear", (0, 3.33, 2.525), (11.12, .42, 5.05), "spruce", .075)
block("rail.low", (-1.65, 3.04, .67), (7.47, .21, 1.34), "walnut", .04)
for i in range(16):
    block(f"slat{i}", (-5.05+i*.439, 2.94, .74), (.36, .14, 1.31), "cedar", .024)
block("ledge", (-1.66, 2.88, 1.38), (7.54, .62, .16), "ash", .048)
block("cornice", (-1.66, 3.04, 4.911), (7.64, .94, .32), "cedar", .08)
block("corniceLine", (-1.66, 2.57, 4.865), (7.3, .058, .07), "wick", .019)
block("displayTrim", (-1.63, 2.965, 3.1), (7.48, .26, 3.28), "trim", .11)
block("frame", (-1.63, 2.833, 3.1), (7.39, .172, 3.19), "ink", .071)
block("display", (-1.63, 2.731, 3.1), (7.2, .07, 3), "enamel")
add("panel departures display front Alpenglow.png 1 4 4 6")
block("pier", (2.165, 2.91, 2.53), (.29, 1.07, 5.06), "plaster", .056)

add("// Firebox with mantle clock")
block("flue", (3.916, 3.04, 3.55), (3.22, .8, 3.29), "jacket", .087)
block("hood", (3.91, 2.82, 2.14), (3.34, 1.18, .52), "orange", .078)
block("mantle", (3.91, 2.48, 2.46), (3.49, 1.09, .21), "ash", .065)
block("roof", (3.91, 2.99, 5.17), (3.39, 1.13, .28), "enamel", .11)
block("hearth", (3.9, 2.13, .214), (3.3, 2.04, .428), "enamel", .105)
block("brick", (3.9, 2.95, 1.17), (3.21, .43, 1.54), "coal", .09)
for k, x in enumerate((2.61, 5.2)):
    block(f"jamb{k}", (x, 2.41, 1.13), (.55, 1.17, 1.58), "plaster", .07)
    block(f"brass{k}", (x, 1.84, 1.18), (.09, .06, 1.227), "trim", .023)
block("embers", (3.91, 2.08, .447), (2.04, .94, .075), "orange", .026)
for i in range(3):
    disc(f"log{i}", (3.91, 1.735+i*.29, .55), .126, 1.72, "walnut", (0, 90, 0), 12)
for i in range(7):
    block(f"grate{i}", (3.1+i*.27, 1.456, .58), (.058, .09, .38), "ink", .022)
block("bar", (3.91, 1.457, .695), (1.94, .08, .079), "trim", .03)
for i in range(3):
    add(f"particles flame{i} fire {3.38+i*.51} 1.89 .62 {32+i} 1.02 {1.14 if i==1 else .87} .58 FF620C")
add("particles sparks sparks 3.87 1.84 .66 21 .72 1.96 .047 FFE068")
add("particles smoke smoke 3.96 2.12 1.11 5 .7 .78 .41 594758")
add("light firelight 3.91 1.63 .97 FF6520 3.65 5")
disc("clock", (3.87, 2.59, 3.79), .87, .2, "ink", (90, 0, 0))
disc("face", (3.87, 2.47, 3.79), .746, .058, "plaster", (90, 0, 0))
ring("rim", (3.87, 2.47, 3.79), .78, .044, "trim", (90, 0, 0))
for i in range(12):
    a = i*math.pi/6
    block(f"hour{i}", (3.87+.63*math.sin(a), 2.429, 3.79+.63*math.cos(a)),
          (.056, .027, .156 if i%3==0 else .086), "ink", 0, (0, 30*i, 0))
block("minute", (4.071, 2.4, 3.958), (.045, .05, .56), "ink", .02, (0, 50, 0))
block("hour", (3.714, 2.38, 3.88), (.086, .064, .392), "ink", .03, (0, -60, 0))
disc("pin", (3.87, 2.325, 3.79), .073, .052, "jacket", (90, 0, 0))
for i in range(3):
    block(f"ribs{i}", (5.535, 2.86+i*.197, 3.812), (.062, .1, 2.11), "orange", .024)

add("// Upholstered waiting area and cafe table")
block("rug", (-2.59, -.695, .045), (4.97, 4.34, .085), "plum", .04)
block("rugInset", (-2.59, -.695, .094), (4.74, 4.1, .03), "jacket", .014)
for i in range(3):
    block(f"rugStripe{i}", (-2.59, -2.56+.176*i, .116),
          (4.69, .072, .014), "ash" if i!=1 else "orange")
block("banquette", (-3.08, 1.43, .405), (4.19, 1.39, .647), "walnut", .11)
block("back", (-3.08, 1.955, 1.025), (4.34, .519, 1.26), "pine", .203, (-7, 0, 0))
for j in range(3):
    block(f"pad{j}", (-4.465+1.392*j, 1.163, .794), (1.36, 1.265, .363),
          "pine", .144)
for j, x in enumerate([-4.68, -1.5]):
    block(f"pillow{j}", (x, 1.366, 1.216), (.67, .323, .666),
          "orange" if j else "plaster", .149, (-14, 12-22*j, 5))
block("corner", (-4.58, -.47, .363), (1.335, 2.39, .55), "walnut", .107)
block("backLeft", (-5.078, -.47, .94), (.501, 2.46, 1.26), "pine", .179, (0, -6, 0))
for j in range(2):
    block(f"padL{j}", (-4.41, -1.061+1.189*j, .702), (1.224, 1.16, .36), "pine", .143)
disc("tableLeg", (-2.42, -.903, .384), .211, .536, "ink")
disc("tableFoot", (-2.42, -.903, .152), .531, .082, "trim")
disc("table", (-2.42, -.903, .732), .917, .16, "ash")
ring("tableRim", (-2.42, -.903, .732), .91, .033, "cedar")
for j,(x,y) in enumerate([(-2.81, -.84), (-2.152, -.734)]):
    disc(f"tea{j}", (x, y, .933), .134, .239, "plaster")
    disc(f"cocoa{j}", (x, y, 1.055), .105, .01, "coal")
    ring(f"handle{j}", (x+.129, y, .94), .072, .024, "plaster", (90, 0, 0))
block("book", (-2.2, -1.327, .834), (.572, .37, .04), "spruce", .017, (0, 0, -12))

add("// Holographic information stand")
x, y = 1.271, -1.037
disc("socket", (x,y,.117), 1.28, .235, "ink")
disc("band", (x,y,.273), 1.213, .119, "ice")
taper("dais", (x,y,.58), 1.194, .925, .512, "plaster")
disc("emitter", (x,y,.831), 1.015, .14, "enamel")
disc("lens", (x,y,.918), .65, .038, "ice")
for n, r in enumerate([.41, .756, .93]):
    ring(f"halo{n}", (x,y,.952), r, .028, "ceramic" if n<2 else "ice")
for n in range(8):
    a = n*math.pi/4
    block(f"lock{n}", (x+1.066*math.sin(a), y+1.066*math.cos(a), .58),
          (.156, .061, .372), "spruce", .023, (-27, 0, -45*n))
add("hologram wayfinder Crystal.png 1.271 -1.037 2.346 2.52 2.52 FFFFFF")
add("light projection 1.271 -1.037 1.7 34EFFE 3.25 2.2")
add("light floorGlow 1.271 -1.48 .453 21DBFF 2.15 1.72")
add("light monitor -1.87 1.746 2.936 FFADD3 5.26 1.2")

add("// Brushed brass floor lamp")
disc("foot", (-5.15, -2.33, .109), .414, .201, "ink")
disc("stem", (-5.15, -2.33, 1.63), .057, 3.04, "trim")
disc("bulb", (-5.15, -2.33, 2.974), .319, .465, "wick")
taper("shade", (-5.15, -2.33, 3.23), .644, .414, .686, "orange")
disc("cap", (-5.15, -2.33, 3.609), .104, .088, "trim")
add("light lamp -5.15 -2.33 2.694 FFB258 5 2")

add("// Hard shell travel case")
block("case", (4.12, -1.348, .742), (1.5, .604, 1.216), "orange", .137)
block("caseTrim", (4.12, -1.348, .742), (1.53, .091, 1.238), "ink", .038)
for j in range(2):
    x=3.68+.88*j
    disc(f"wheel{j}", (x, -1.348, .127), .127, .152, "ink", (0, 90, 0))
    block(f"strap{j}", (x, -1.348, .742), (.14, .646, 1.251), "walnut", .06)
    block(f"buckle{j}", (x, -1.676, .936), (.183, .045, .319), "trim", .019)
    block(f"slider{j}", (3.831+.578*j, -1.223, 1.619), (.065, .074, .558), "trim", .028)
block("grip", (4.12, -1.223, 1.902), (.692, .138, .136), "ink", .062)
block("pass", (4.067, -1.669, .801), (.4, .039, .249), "ceramic", .014, (0, 12, 0))
add("// Louvered windbreak and mantel ornaments")
for i in range(9):
    block(f"fin{i}", (-5.458, -.438+.371*i, 1.891+i*.083),
          (.184, .187, 3.782+i*.166), "cedar" if i%2==0 else "walnut", .042)
block("glazing", (-5.516, 1.022, 1.839), (.074, 3.194, 3.678), "enamel", .021)
for i in range(2):
    x = 2.71+.36*i
    size = 1.07-i*.34
    disc(f"plant{i}", (x, 2.151, 2.669), .145, .205, "trim", (), 12)
    for j in range(3):
        taper(f"branch{i}_{j}", (x, 2.151, 2.734+size*(.157+j*.203)),
              (.246-.035*j)*size, .001, .351*size,
              ["spruce", "pine", "ceramic"][j], 10)
for i in range(3):
    block(f"guide{i}", (4.921+.166*i, 2.246, 2.851+.052*(i%2)),
          (.144, .419, .561+.104*(i%2)), ["spruce", "plaster", "pine"][i], .029)
    block(f"guideTrim{i}", (4.921+.166*i, 2.032, 2.732),
          (.106, .016, .047), "trim")
block("caseTag", (4.077, -1.692, .761), (.31, .015, .052), "pine", 0, (0, 12, 0))
block("title", (-2.17, -1.385, .859), (.368, .051, .014), "ash", 0, (0, 0, -12))
block("bagTag", (3.85, -1.26, 1.601), (.165, .095, .362), "jacket", .029, (-3, 11, 0))
add("lighting studio 14.6 3 828399")
Path("Station.forge").write_text("\n".join(scene)+"\n")
