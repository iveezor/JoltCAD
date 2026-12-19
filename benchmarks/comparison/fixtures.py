"""A common design sheet, two native builders. No engine output feeds the other builder."""
import math

# sRGB, metalness, roughness. All slots used in a given brief have distinct factors.
SWATCHES = {
    "ink": ("283440", .35, .36), "rubber": ("191E22", .01, .76),
    "brass": ("E9A447", .82, .24), "steel": ("B5C5CA", .74, .23),
    "ivory": ("F1E2C4", .04, .41), "signal": ("E4522A", .11, .33),
    "teal": ("19746D", .22, .28), "pane": ("274D68", .45, .17),
    "clay": ("B8533E", .03, .51), "leaf": ("6F9845", .02, .55),
    "bud": ("FFD061", .02, .46), "iris": ("55609D", .11, .42),
}
UNIT = (1, 1, 1)
ZERO = (0, 0, 0)
BEAT = (0, 33, 0, -25, 0)  # angle in degrees about world Y, at quarter-second intervals


class Design:
    def __init__(self, name, category, reference, change, focus, span):
        self.sheet = dict(id=name, category=category, reference=reference, change=change,
                          split="development" if name in ("sword", "car", "dragon") else "heldout",
                          parts={}, edit={}, focus=focus, detail_span=span, rig=None)

    def add(self, name, shape, args, slot, at, rotation=ZERO, scale=UNIT, bone="body"):
        parts = self.sheet["parts"]
        if name in parts:
            raise ValueError(f"duplicate fixture part {name}")
        parts[name] = dict(shape=shape, args=args, slot=slot, at=at, rotation=rotation,
                           scale=scale, bone=bone)

    def box(self, name, size, at, slot="ink", radius=0, rotation=ZERO):
        self.add(name, "box", (*size, radius, 3), slot, at, rotation)

    def wheel(self, name, radius, depth, at, slot="ink", rotation=ZERO):
        self.add(name, "cylinder", (radius, depth, 40), slot, at, rotation)

    def oval(self, name, radii, at, slot, rotation=ZERO, bone="body"):
        self.add(name, "sphere", (1, 32, 16), slot, at, rotation, radii, bone)

    def resize(self, name, factor):
        original = self.sheet["parts"][name]["scale"]
        self.sheet["edit"][name] = dict(scale=[x*y for x, y in zip(original, factor)])

    def move(self, name, at):
        self.sheet["edit"][name] = dict(at=at)


def edged(sword):
    d = Design("sword" if sword else "adze", "hand_tools",
               "Upright silver blade, flared brass guard and ribbed dark grip." if sword else
               "Field adze with a curved teal socket, silver cutting edge and ribbed ash grip.",
               "Widen only the guard from 0.32 m to 0.40 m." if sword else
               "Increase the cutting head width by 15%, keeping the grip and socket fixed.",
               (0, 0, .32 if sword else .69), .45)
    d.wheel("handle", .029, .27 if sword else .62, (0, 0, .16 if sword else .325),
            "ink" if sword else "ivory")
    d.oval("pommel", (.046, .046, .04), (0, 0, .04), "brass")
    for i in range(8):
        d.wheel(f"grip{i}", .032, .011, (0, 0, .08 + .025*i), "rubber")
    if sword:
        d.box("guard", (.32, .06, .048), (0, 0, .32), "brass", .013)
        d.add("blade", "taper", ((.335, .081, .023), (.46, .073, .02),
                                 (1.18, .055, .014), (1.30, .002, .002)), "steel", ZERO)
        d.box("fuller", (.011, .004, .76), (0, -.009, .79), "ink", .001)
        d.oval("setting", (.052, .021, .055), (0, -.023, .325), "teal")
        d.oval("stone", (.027, .017, .032), (0, -.036, .325), "signal")
        d.resize("guard", (1.25, 1, 1))
    else:
        d.add("socket", "lathe", (40, (.035, .55), (.044, .602), (.042, .68),
                                   (.032, .728)), "teal", ZERO)
        d.add("head", "taper", ((.59, .131, .006, .123, 0), (.658, .21, .047, .09, 0),
                                (.716, .208, .052, .073, 0)), "steel", ZERO)
        d.wheel("rivet", .014, .1, (0, 0, .66), "signal", (90, 0, 0))
        d.resize("head", (1.15, 1, 1))
    return d


def transport(car):
    d = Design("car" if car else "tram", "vehicles",
               "Short ochre utility vehicle with dark glass, pale roof and four inset wheel hubs."
               if car else "Compact city tram, five bays, low roof collector and paired headlights.",
               "Double the height of the two beltline strips. Keep glazing and wheel positions.",
               (.766, -.45, 1.06), 1.23)
    length, high = (3.75, 1.64) if car else (5.1, 2.27)
    d.box("chassis", (1.55, length, .59), (0, 0, .675), "brass" if car else "teal", .11)
    cabin = 2.35 if car else length - .15
    y = .26 if car else 0
    d.box("cabin", (1.42, cabin, high-1), (0, y, high/2+.45), "pane", .12)
    d.box("roof", (1.52, cabin+.04, .125), (0, y, high-.071), "ivory", .05)
    d.box("bumper", (1.56, .12, .16), (0, -length/2, .46), "ink", .04)
    d.box("grille", (.78, .04, .223), (0, -.5*length, .738), "ink", .017)
    for i in range(6):
        d.box(f"bar{i}", (.051, .04, .165), (i*.12-.3, -.5*length-.024, .74),
              "steel", .01)
    for side in (-1, 1):
        s = "L" if side < 0 else "R"
        d.box("trim"+s, (.046, cabin, .042), (side*.714, y, 1.016), "signal", .009)
        d.resize("trim"+s, (1, 1, 2))
        d.wheel("lamp"+s, .116, .08, (side*.556, -.5*length, .74), "ivory", (90, 0, 0))
        for i in range(2 if car else 4):
            d.box(f"post{s}{i}", (.073, .083, high-1.07),
                  (side*.702, y+(i-(.5 if car else 1.5))*.91, high/2+.46), "ink", .02)
        for i in range(2):
            station = (2*i-1)*length*.31
            d.wheel(f"wheel{s}{i}", .367, .22, (.743*side, station, .367), "rubber", (0, 90, 0))
            d.wheel(f"hub{s}{i}", .211, .03, (.855*side, station, .367), "steel", (0, 90, 0))
    if not car:
        for i, angle in enumerate((29, -29)):
            d.box(f"pickup{i}", (.06, .9, .04), (0, .5, 2.48), "ink", .01, (angle, 0, 0))
        d.box("contact", (.9, .89, .042), (0, .5, 2.7), "steel", .01)
    return d


def flying(dragon):
    d = Design("dragon" if dragon else "moth", "rigged_characters",
               "Teal hatchling in flight with scalloped wings, crest and two swept horns."
               if dragon else "Luna moth with apricot eyespots, tapered hindwings and a striped abdomen.",
               "Extend both wing panels by 20% about their roots. Keep their markings attached, "
               "leave the body fixed and preserve the 1 s wingbeat.", (.39, -.14, .18), .87)
    d.sheet["rig"] = {"joints": {"root": ZERO, "body": (0, 0, .12),
                                 "port": (-.095, 0, .175), "starboard": (.095, 0, .175)},
                      "angles": BEAT, "fps": 24}
    d.oval("thorax", (.155, .413, .185) if dragon else (.12, .267, .126),
           (0, 0, .143), "teal" if dragon else "ink")
    d.oval("head", (.191, .19, .163) if dragon else (.12, .102, .111),
           (0, -.396 if dragon else -.222, .224), "teal" if dragon else "iris")
    for i in range(6):
        r = .125 - i*.015
        d.oval(f"tail{i}", (r, .164, r), (0, (.346 if dragon else .195)+i*.092, .128-i*.011),
               ("brass" if dragon else "bud") if i % 2 else "ink")
    for side, bone in ((-1, "port"), (1, "starboard")):
        sx = .095 * side
        d.oval(bone+"Eye", (.044, .038, .044), (side*(.104 if dragon else .07),
               -.54 if dragon else -.295, .268), "signal")
        if dragon:
            d.add(bone+"Horn", "taper", ((0, .066, .068), (.202, .006, .007)),
                  "ivory", (side*.1, -.36, .31), (-28, side*17, 0))
        else:
            d.wheel(bone+"Antenna", .008, .32, (side*.123, -.39, .323),
                    "brass", (58, side*27, 0))
        shape = ([(0, -.107), (.376, -.38), (.93, -.22), (1.17, .245),
                  (.855, .078), (.773, .327), (.525, .152), (.367, .387), (0, .118)]
                 if dragon else [(0, -.095), (.35, -.41), (.74, -.49), (.942, -.397),
                                (.885, -.08), (.69, .142), (.82, .466), (.62, .741),
                                (.433, .379), (.16, .237), (0, .089)])
        wing = bone+"Wing"
        d.add(wing, "extrude", (.043, *((side*x, y) for x, y in shape)),
              "iris" if dragon else "leaf", (sx, 0, .175), bone=bone)
        d.resize(wing, (1.2, 1, 1))
        for i, (x, y, r) in enumerate(((.312, -.066, .048), (.609, -.133, .079))):
            mark = bone+f"Spot{i}"
            d.oval(mark, (r, r*.97, .02), (sx+side*x, y, .203), "bud", bone=bone)
            d.resize(mark, (1.2, 1, 1))
            d.sheet["edit"][mark]["at"] = (sx+side*x*1.2, y, .203)
    return d


def radio():
    d = Design("radio", "commercial_props", "Portable tabletop radio in warm ivory, a woven-style "
               "speaker grille, orange tuning pointer, dual dials and brass handle.",
               "Move only the tuning pointer 65 mm right.", (.18, -.154, .359), .36)
    d.box("case", (.91, .30, .55), (0, 0, .305), "ivory", .065)
    d.box("panel", (.44, .025, .38), (-.168, -.147, .297), "ink", .012)
    for i in range(13):
        d.box(f"slat{i}", (.014, .021, .344), (-.36+i*.032, -.166, .299), "brass", .005)
    for i in range(7):
        d.box(f"weft{i}", (.398, .005, .007), (-.168, -.177, .151+i*.049), "steel", .001)
    d.box("scale", (.287, .02, .139), (.214, -.146, .397), "pane", .008)
    for i in range(11):
        d.box(f"tick{i}", (.003, .005, .031 if i%5 else .047),
              (.093+i*.024, -.158, .432), "ivory")
    d.box("needle", (.008, .012, .11), (.122, -.164, .399), "signal", .002)
    d.move("needle", (.187, -.164, .399))
    for i in range(2):
        d.wheel(f"dial{i}", .066, .069, (.136+i*.16, -.158, .203), "teal", (90, 0, 0))
        d.box(f"support{i}", (.034, .09, .11), (-.237+i*.474, 0, .627), "brass", .01)
    d.box("handle", (.506, .089, .047), (0, 0, .69), "ink", .017)
    return d


def bottle():
    d = Design("flask", "product_surfaces", "Satin enamel vacuum flask with rounded shoulder, "
               "turned brass neck, ribbed stopper and a thin vermilion seal.",
               "Increase the stopper height by 25% with the seal fixed.", (0, -.087, .498), .31)
    d.add("body", "lathe", (64, (.138, 0), (.15, .012), (.156, .033), (.156, .358),
                           (.154, .391), (.149, .418), (.136, .439), (.116, .455),
                           (.09, .462), (.086, .474)), "teal", ZERO)
    d.wheel("neck", .09, .061, (0, 0, .482), "brass")
    d.wheel("seal", .101, .018, (0, 0, .506), "signal")
    d.add("stopper", "lathe", (48, (.088, 0), (.097, .011), (.097, .081), (.083, .093)),
          "ink", (0, 0, .515))
    d.resize("stopper", (1, 1, 1.25))
    for i in range(5):
        d.add(f"knurl{i}", "torus", (.097, .003, 48, 8), "steel", (0, 0, .535+i*.012))
    return d


def botanical():
    d = Design("rosette", "organics", "Low ceramic planter with two tiers of fleshy leaves "
               "and a pale flower gathered round a yellow center.",
               "Enlarge the central pollen dome by 30% in X and Y.", (0, 0, .455), .34)
    d.add("bowl", "lathe", (48, (.126, 0), (.15, .028), (.216, .153), (.213, .187)),
          "clay", ZERO)
    d.wheel("soil", .196, .02, (0, 0, .193), "ink")
    for n, length, z, slot in ((11, .18, .251, "leaf"), (7, .132, .326, "teal"),
                               (6, .076, .413, "ivory")):
        for i in range(n):
            a = 360*i/n + n*3
            rad = math.radians(a)
            d.oval(f"layer{n}_{i}", (.05 if n > 6 else .026, length, .031),
                   (-math.sin(rad)*length*.88, math.cos(rad)*length*.88, z),
                   slot, (14 if n == 11 else 32, 0, a))
    d.add("rim", "torus", (.209, .009, 48, 8), "signal", (0, 0, .181))
    d.oval("pollen", (.048, .048, .051), (0, 0, .444), "bud")
    d.resize("pollen", (1.3, 1.3, 1))
    return d


def vise():
    d = Design("vise", "assemblies", "Bench vise with dovetail carriage, steel pads, horizontal "
               "lead screw, sliding crossbar and two contrasting jaw inserts.",
               "Move the sliding jaw and its insert 60 mm right. Keep the fixed jaw and guide.",
               (.035, -.14, .325), .501)
    d.box("foot", (.788, .44, .082), (0, 0, .041), "ink", .024)
    d.box("way", (.868, .216, .12), (0, 0, .137), "steel", .017)
    d.wheel("screw", .048, .65, (.284, 0, .258), "brass", (0, 90, 0))
    d.wheel("hub", .073, .096, (.621, 0, .258), "ink", (0, 90, 0))
    d.wheel("crossbar", .018, .429, (.618, 0, .261), "steel")
    for i, x in enumerate((-.24, .123)):
        d.box(f"jaw{i}", (.134, .322, .224), (x, 0, .299), "teal", .016)
        at = x + (.074 if not i else -.074)
        d.box(f"insert{i}", (.024, .336, .098), (at, 0, .374), "signal", .005)
        d.oval(f"stop{i}", (.032, .032, .032), (.618, 0, .043+i*.432), "brass")
        if i:
            d.move("jaw1", (x+.06, 0, .299))
            d.move("insert1", (at+.06, 0, .374))
    return d


def stop():
    d = Design("shelter", "scenes", "Tram shelter with striped canopy, lit timetable, slatted "
               "seat and a freestanding station marker on a raised platform.",
               "Raise the freestanding station marker by 0.24 m.", (1.87, -.33, 1.95), 1.4)
    d.box("apron", (4.88, 2.33, .16), (0, 0, .08), "steel", .053)
    d.box("fascia", (3.46, 1.64, .191), (-.36, .212, 2.442), "teal", .039)
    d.box("rail", (3.06, .112, 1.53), (-.36, .766, 1.415), "pane", .041)
    for i in range(3):
        d.box(f"upright{i}", (.123, .143, 2.21), (-1.911+i*1.55, .718, 1.254), "ivory", .026)
        d.box(f"seat{i}", (1.655, .13, .07), (-.896, .019+i*.154, .59), "brass", .017)
    for i in range(2):
        d.box(f"leg{i}", (.108, .418, .395), (-1.51+i*1.21, .172, .357), "ink", .017)
    for i in range(9):
        d.box(f"stripe{i}", (.179, 1.625, .032), (-1.91+i*.388, .215, 2.544), "ivory")
    d.box("timetable", (.74, .094, 1.11), (.578, .622, 1.361), "bud", .045)
    for i in range(8):
        d.box(f"line{i}", (.48, .02, .018), (.55, .571, 1.704-i*.105), "ink")
    d.wheel("post", .047, 2.37, (1.87, -.33, 1.274), "ink")
    d.wheel("marker", .345, .092, (1.87, -.373, 2.071), "signal", (90, 0, 0))
    d.move("marker", (1.87, -.373, 2.311))
    return d


def switch():
    d = Design("switch", "small_edits", "Compact two-position panel switch with a red slider, "
               "inset path and four recessed steel fasteners.",
               "Slide the red control 48 mm right.", (0, -.026, .073), .192)
    d.box("plate", (.28, .154, .032), (0, 0, .016), "ivory", .011)
    d.box("track", (.15, .061, .008), (0, 0, .035), "ink", .003)
    for i in range(4):
        d.wheel(f"cap{i}", .009, .004, ((i%2-.5)*.218, (i//2-.5)*.104, .033), "steel")
    d.box("slider", (.076, .054, .048), (-.024, 0, .057), "signal", .009)
    d.move("slider", (.024, 0, .057))
    return d


BUILDERS = {"sword": lambda: edged(True), "car": lambda: transport(True),
            "dragon": lambda: flying(True), "adze": lambda: edged(False),
            "tram": lambda: transport(False), "moth": lambda: flying(False),
            "radio": radio, "flask": bottle, "rosette": botanical, "vise": vise,
            "shelter": stop, "switch": switch}


def envelope(part):
    """Reference bounds from the design sheet. Loose on objects rotated off principal axes."""
    shape, args = part["shape"], part["args"]
    if shape == "box":
        half = [x/2 for x in args[:3]]
    elif shape == "cylinder":
        half = [args[0], args[0], args[1]/2]
    elif shape == "torus":
        half = [args[0]+args[1], args[0]+args[1], args[1]]
    elif shape == "sphere":
        half = [args[0]]*3
    elif shape == "extrude":
        return [[part["at"][i]+part["scale"][i]*f(p[i] for p in args[1:]) for i in range(2)]
                + [part["at"][2]+sign*args[0]/2] for f, sign in [(min, -1), (max, 1)]]
    elif shape == "lathe":
        radius = max(r for r, _ in args[1:])
        return [[part["at"][0]+sign*radius, part["at"][1]+sign*radius,
                 part["at"][2]+part["scale"][2]*z] for sign, z in [(-1, args[1][1]), (1, args[-1][1])]]
    elif shape == "taper":
        return [[part["at"][i]+part["scale"][i]*f((row[i+3] if len(row)>3 else 0)
                 + sign*row[i+1]/2 for row in args) for i in range(2)]+[part["at"][2]+z]
                for f, sign, z in [(min, -1, args[0][0]), (max, 1, args[-1][0])]]
    else:
        raise ValueError(shape)
    half = [s*x for s, x in zip(part["scale"], half)]
    for (j, k), degrees in zip(((1, 2), (2, 0), (0, 1)), part["rotation"]):
        c, s = abs(math.cos(math.radians(degrees))), abs(math.sin(math.radians(degrees)))
        half[j], half[k] = c*half[j]+s*half[k], s*half[j]+c*half[k]
    return [[x+sign*h for x, h in zip(part["at"], half)] for sign in (-1, 1)]


def fixture(name, width=320):
    sheet = BUILDERS[name]().sheet
    slots = {p["slot"] for p in sheet["parts"].values()}
    sheet["swatches"] = {slot: SWATCHES[slot] for slot in sorted(slots)}
    bounds = [envelope(p) for p in sheet["parts"].values()]
    low, high = [[f(b[k][i] for b in bounds) for i in range(3)] for k, f in enumerate((min, max))]
    center = [(x+y)/2 for x, y in zip(low, high)]
    scale = max(high[0]-low[0], high[1]-low[1], (high[2]-low[2])*1.26)
    sheet.update(size=[width, width*4//5], center=center, span=scale)
    def camera(target, distance, az, el):
        a, e = map(math.radians, (az, el))
        axis = (math.sin(a)*math.cos(e), -math.cos(a)*math.cos(e), math.sin(e))
        return dict(eye=[t+u*distance for t, u in zip(target, axis)], target=target, lens=54, sensor=36)
    sheet["cameras"] = {"hero": camera(center, scale*2.14, 32, 36 if sheet["rig"] else 21),
                        "profile": camera(center, scale*2.14, 90, 9),
                        "detail": camera(sheet["focus"], sheet["detail_span"]*1.87, 53, 23)}
    return sheet


def numbers(items, sep=" "):
    return sep.join(numbers(x, ",") if isinstance(x, (tuple, list)) else f"{x:.9g}" for x in items)


def jolt(sheet):
    lines = [f"mat {slot} {rgb} {metal} {rough}" for slot, (rgb, metal, rough) in sheet["swatches"].items()]
    for key, p in sheet["parts"].items():
        lines.append(f"{p['shape']} {key} {numbers(p['args'])} @{numbers(p['at'], ',')} "
                     f"^{numbers(p['rotation'], ',')} :{p['slot']}")
        if tuple(p["scale"]) != UNIT:
            lines.append(f"scale {key} {numbers(p['scale'])}")
    if rig := sheet["rig"]:
        for joint, at in rig["joints"].items():
            parent = {"root": "-", "body": "root"}.get(joint, "body")
            lines.append(f"joint {joint} {parent} {numbers(at)}")
        for name, part in sheet["parts"].items():
            lines.append(f"bind {name} {part['bone']}")
        lines.append("clip beat 1 loop")
        for joint, sign in (("port", 1), ("starboard", -1)):
            keys = [(i/4, 0, sign*a, 0) for i, a in enumerate(rig["angles"])]
            lines.append(f"track beat {joint} {numbers(keys)}")
    for key, c in sheet["cameras"].items():
        lines.append(f"camera {key} {numbers([*c['eye'], *c['target'], c['lens'], c['sensor'], *sheet['size']])}")
    lines.extend(("lighting classic", "require 100000"))
    edits = [f"{op} {name} {numbers(args)}" for name, ops in sheet["edit"].items() for op, args in ops.items()]
    return "\n".join(lines)+"\n", "\n".join(edits+["require 100000"])+"\n"
