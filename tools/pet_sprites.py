"""Original pixel-art pets for the ND104 Pet page: 5 species, any colour.

Every frame is drawn on a 20x20 grid and scaled 4x to 80x80. The body is drawn in two marker
colours (BODY_M / SHADE_M) that are swapped for the chosen colour at upload time, so one set of
pictures serves every colour. Background = the page's tile colour (#282828).
Frames per stage: 0 idle, 1 idle (bounce + blink), 2 happy, 3 happy (bounce), 4 eat, 5 sleep,
6 sad, 7 sick, 8 naughty. Items (32x32): mess, foods, toys, pill, heart, anger.
"""
from PIL import Image, ImageDraw

TILE = (40, 40, 40)
G = 20
INK = (18, 22, 20)
BODY_M, SHADE_M = (1, 254, 1), (1, 180, 1)            # replaced by the chosen colour
LEAF, LEAF_D = (64, 168, 80), (44, 128, 60)
CHEEK = (255, 150, 160)
SEED, SEED_D = (240, 226, 190), (205, 186, 140)
PETAL, PETAL_C = (255, 140, 190), (255, 214, 90)
WHITE, TEAR = (250, 250, 250), (110, 180, 255)
FOOD = (255, 120, 90)
MESS, MESS_D = (140, 96, 60), (100, 66, 40)
BEAK, FLAME, FLAME_C = (255, 170, 60), (255, 120, 60), (255, 220, 120)
SICK = (150, 200, 120)

SPECIES = ["sprout", "puff", "pip", "blub", "ember"]
COLORS = {  # name: (body, shade)
    "mint": ((124, 220, 150), (88, 176, 112)), "pink": ((255, 168, 196), (214, 120, 152)),
    "sky": ((124, 190, 255), (84, 144, 214)), "sun": ((255, 210, 96), (214, 166, 60)),
    "lilac": ((190, 162, 255), (146, 118, 214)), "peach": ((255, 176, 128), (214, 132, 92)),
    "snow": ((236, 236, 242), (186, 186, 198)), "charcoal": ((118, 118, 130), (84, 84, 96)),
}
DEFAULT_COLOR = {"sprout": "mint", "puff": "pink", "pip": "sun", "blub": "sky", "ember": "peach"}


def canvas(w=G, h=G):
    im = Image.new("RGB", (w, h), TILE)
    return im, ImageDraw.Draw(im)


def px(d, x, y, c):
    d.point((x, y), fill=c)


def size(stage):
    return {"sprout": (5, 4), "sapling": (6, 5), "bloom": (7, 6)}[stage]


def body(d, species, stage, dy):
    """Body silhouette per species. Returns (cx, top, bottom, half width)."""
    w, h = size(stage)
    cx, cy = 10, 13 + dy - (0 if stage == "sprout" else 1)
    if species == "blub":                                       # water drop: pointed top
        d.polygon([(cx - 1, cy - h - 3), (cx - w, cy), (cx + w - 1, cy)], fill=INK)
        d.ellipse((cx - w, cy - h, cx + w - 1, cy + h), fill=INK)
        d.polygon([(cx - 1, cy - h - 1), (cx - w + 2, cy - 1), (cx + w - 3, cy - 1)], fill=BODY_M)
        d.ellipse((cx - w + 1, cy - h + 1, cx + w - 2, cy + h - 1), fill=BODY_M)
    elif species == "puff":                                     # fluffy: scalloped edge
        d.ellipse((cx - w - 1, cy - h, cx + w, cy + h), fill=INK)
        d.ellipse((cx - w, cy - h + 1, cx + w - 1, cy + h - 1), fill=BODY_M)
        for x in range(cx - w + 1, cx + w - 1, 2):
            px(d, x, cy + h, INK)
    else:
        d.ellipse((cx - w, cy - h, cx + w - 1, cy + h), fill=INK)
        d.ellipse((cx - w + 1, cy - h + 1, cx + w - 2, cy + h - 1), fill=BODY_M)
    d.line((cx - w + 2, cy + h - 1, cx + w - 3, cy + h - 1), fill=SHADE_M)
    if stage != "sprout" and species not in ("blub", "ember"):  # little feet
        for fx in (cx - 3, cx + 2):
            d.rectangle((fx, cy + h, fx + 1, cy + h + 1), fill=INK)
    return cx, cy - h, cy + h, w


def topper(d, species, stage, cx, top, w):
    """What grows on top: leaves, ears, crest, bubble, flames."""
    big = stage in ("sapling", "bloom")
    if species == "sprout":
        px(d, cx - 1, top - 1, LEAF_D); px(d, cx - 1, top - 2, LEAF_D)
        d.polygon([(cx - 1, top - 2), (cx - 4, top - 4), (cx - 5, top - 3), (cx - 2, top - 1)], fill=LEAF)
        if big:
            d.polygon([(cx - 1, top - 2), (cx + 2, top - 4), (cx + 3, top - 3), (cx, top - 1)], fill=LEAF)
        if stage == "bloom":
            fx, fy = cx - 1, top - 5
            for ox, oy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                px(d, fx + ox, fy + oy, PETAL)
            px(d, fx, fy, PETAL_C)
    elif species == "puff":                                     # round ears
        for ex in (cx - w + 1, cx + w - 3):
            d.ellipse((ex - 1, top - 2, ex + 2, top + 1), fill=INK)
            d.ellipse((ex, top - 1, ex + 1, top), fill=SHADE_M)
        if stage == "bloom":
            for x in (cx - 2, cx, cx + 1):
                px(d, x, top - 1, BODY_M)                      # fluffy crown
    elif species == "pip":                                      # crest feathers + beak + wing
        n = 1 if stage == "sprout" else 2 if stage == "sapling" else 3
        for i in range(n):
            d.line((cx - 1 + i, top, cx - 2 + 2 * i, top - 3), fill=SHADE_M)
    elif species == "blub":
        if big:
            d.ellipse((cx + w - 2, top - 3, cx + w, top - 1), outline=WHITE)   # bubble
        if stage == "bloom":
            for fx in (cx - w - 1, cx + w):
                d.polygon([(fx, top + 6), (fx + (2 if fx > cx else -2), top + 4), (fx + (2 if fx > cx else -2), top + 8)], fill=SHADE_M)
    elif species == "ember":                                    # flame tips
        n = 2 if stage == "sprout" else 3
        for i in range(n):
            x = cx - w + 2 + i * (2 * w - 3) // max(1, n - 1)
            d.polygon([(x - 1, top + 1), (x, top - 3 - (i % 2)), (x + 1, top + 1)], fill=FLAME)
            px(d, x, top - 1, FLAME_C)


def face(d, cx, top, mood, blink=False, species="sprout"):
    ey = top + 4
    lx, rx = cx - 3, cx + 2
    if mood in ("sleep",) or blink:
        d.line((lx - 1, ey, lx, ey), fill=INK); d.line((rx, ey, rx + 1, ey), fill=INK)
    elif mood == "happy":
        for x in (lx, rx):
            px(d, x - 1, ey, INK); px(d, x, ey - 1, INK); px(d, x + 1, ey, INK)
    elif mood == "sick":
        for x in (lx, rx):                                      # swirly eyes
            px(d, x - 1, ey - 1, INK); px(d, x, ey, INK); px(d, x - 1, ey + 1, INK)
    elif mood == "naughty":
        for x, s in ((lx, 1), (rx, -1)):                        # cheeky brows + eyes
            d.rectangle((x - 1, ey, x, ey), fill=INK)
            px(d, x - 1 + (s < 0), ey - 2, INK); px(d, x - (s < 0), ey - 2 + s * 0, INK)
    else:
        for x in (lx, rx):
            d.rectangle((x - 1, ey - 1, x, ey), fill=INK); px(d, x - 1, ey - 1, WHITE)
    if mood != "sick":
        px(d, lx - 2, ey + 2, CHEEK); px(d, rx + 2, ey + 2, CHEEK)
    my = ey + 2
    if species == "pip":                                        # beak instead of a mouth
        d.polygon([(cx - 2, my), (cx + 1, my), (cx - 1, my + 2)], fill=BEAK)
        if mood == "eat":
            px(d, cx - 1, my + 1, INK)
        return
    if mood == "happy":
        d.rectangle((cx - 1, my, cx, my + 1), fill=INK)
    elif mood == "eat":
        d.ellipse((cx - 2, my, cx + 1, my + 2), fill=INK)
    elif mood == "sad":
        px(d, cx - 1, my + 1, INK); px(d, cx, my + 1, INK); px(d, cx - 2, my + 2, INK); px(d, cx + 1, my + 2, INK)
        px(d, rx + 1, ey + 1, TEAR); px(d, rx + 1, ey + 2, TEAR)
    elif mood == "sick":
        d.line((cx - 2, my + 1, cx + 1, my + 1), fill=INK)
    elif mood == "naughty":
        d.line((cx - 1, my + 1, cx + 1, my), fill=INK)          # smirk
        px(d, cx + 1, my + 1, (220, 80, 90))                    # tongue
    elif mood != "sleep":
        d.line((cx - 1, my + 1, cx, my + 1), fill=INK)


def creature(species, stage, mood="idle", dy=0, blink=False):
    im, d = canvas()
    cx, top, bottom, w = body(d, species, stage, dy)
    topper(d, species, stage, cx, top, w)
    face(d, cx, top, mood, blink, species)
    if species == "pip":                                        # wing
        d.ellipse((cx - w - 1, top + 5, cx - w + 2, top + 8), fill=SHADE_M)
    if mood == "eat":
        d.ellipse((cx + w - 1, bottom - 4, cx + w + 2, bottom - 1), fill=FOOD)
    if mood == "sleep":
        zx, zy = min(cx + w, 15), max(top - 2, 1)
        for x, y in ((0, 0), (1, 0), (2, 0), (3, 0), (2, 1), (1, 2), (0, 3), (1, 3), (2, 3), (3, 3)):
            px(d, zx + x, zy + y, WHITE)
    if mood == "happy":
        px(d, cx - w - 2, top, PETAL_C); px(d, cx + w + 1, top + 1, PETAL_C)
    if mood == "sick":                                          # thermometer
        d.line((cx + w - 1, top + 6, cx + w + 2, top + 3), fill=WHITE)
        px(d, cx + w - 1, top + 6, (230, 60, 60))
    if mood == "naughty":
        px(d, cx + w + 1, top - 1, (230, 60, 60)); px(d, cx + w + 2, top, (230, 60, 60))
    return im


def egg(species, tilt=0, crack=False):
    im, d = canvas()
    cx, cy = 10 + tilt, 12
    shell = {"sprout": SEED, "puff": (250, 220, 235), "pip": (245, 240, 210), "blub": (210, 235, 250), "ember": (255, 225, 190)}[species]
    spot = {"sprout": (120, 186, 110), "puff": (240, 150, 190), "pip": (230, 170, 80), "blub": (110, 170, 240), "ember": (240, 120, 70)}[species]
    d.ellipse((cx - 5, cy - 7, cx + 4, cy + 6), fill=INK)
    d.ellipse((cx - 4, cy - 6, cx + 3, cy + 5), fill=shell)
    d.line((cx - 3, cy + 4, cx + 2, cy + 4), fill=SEED_D)
    for sx, sy in ((-2, -3), (1, -1), (-1, 2), (2, 2)):
        px(d, cx + sx, cy + sy, spot)
    if crack:
        d.line((cx - 3, cy - 1, cx - 1, cy - 2, cx + 1, cy, cx + 3, cy - 1), fill=INK)
    d.line((cx - 3, cy + 7, cx + 2, cy + 7), fill=(30, 30, 30))
    return im


def frames(stage: str = "sprout", species: str = "sprout", color: str | None = None, recolor: bool = True) -> list:
    """9 frames (80x80): 0 idle, 1 idle bounce+blink, 2 happy, 3 happy bounce, 4 eat, 5 sleep, 6 sad, 7 sick, 8 naughty;
    then the mess icon (32x32) last, so index 7 stays the mess for older callers when recolor=True."""
    if stage == "seed":
        f = [egg(species, 0), egg(species, -1), egg(species, 1), egg(species, -1, True), egg(species, 0, True),
             egg(species, 0), egg(species, 0), egg(species, 0), egg(species, 0)]
    else:
        f = [creature(species, stage, "idle"), creature(species, stage, "idle", -1, True),
             creature(species, stage, "happy"), creature(species, stage, "happy", -1),
             creature(species, stage, "eat"), creature(species, stage, "sleep"), creature(species, stage, "sad"),
             creature(species, stage, "sick"), creature(species, stage, "naughty")]
    f = [im.resize((G * 4, G * 4), Image.NEAREST) for im in f]
    if recolor:
        f = [paint(im, color or DEFAULT_COLOR[species]) for im in f]
    # legacy layout for the Python engine: slots 0-6, then the mess as slot 7
    return f[:7] + [item("mess")] if recolor else f


def paint(im, color):
    body_c, shade_c = COLORS[color]
    px_ = im.load()
    for y in range(im.height):
        for x in range(im.width):
            if px_[x, y] == BODY_M:
                px_[x, y] = body_c
            elif px_[x, y] == SHADE_M:
                px_[x, y] = shade_c
    return im


def item(name: str) -> Image.Image:
    """32x32 icons shown beside the pet (slot 7): mess, foods, toys, medicine, praise, scold."""
    im, d = canvas(8, 8)
    if name == "mess":
        d.rectangle((0, 6, 7, 7), fill=MESS_D); d.rectangle((1, 4, 6, 6), fill=MESS)
        d.rectangle((2, 2, 5, 4), fill=MESS); d.rectangle((3, 1, 4, 2), fill=MESS); px(d, 4, 0, MESS)
        d.line((1, 6, 6, 6), fill=MESS_D); d.line((2, 4, 5, 4), fill=MESS_D)
        for x, y in ((0, 1), (7, 2), (6, 0)):
            px(d, x, y, (150, 150, 150))
    elif name == "riceball":
        d.polygon([(4, 0), (0, 6), (7, 6)], fill=WHITE); d.rectangle((2, 5, 5, 7), fill=(30, 60, 40))
    elif name == "salad":
        d.ellipse((0, 3, 7, 7), fill=(230, 230, 230)); d.ellipse((1, 1, 6, 5), fill=(90, 190, 80)); px(d, 3, 2, (230, 70, 60))
    elif name == "fish":
        d.ellipse((0, 2, 5, 5), fill=(120, 170, 230)); d.polygon([(5, 3), (7, 1), (7, 6)], fill=(90, 140, 210)); px(d, 1, 3, INK)
    elif name == "cake":
        d.rectangle((1, 3, 6, 7), fill=(250, 220, 170)); d.rectangle((1, 3, 6, 4), fill=(255, 150, 190)); px(d, 3, 1, (230, 60, 60)); px(d, 3, 2, WHITE)
    elif name == "candy":
        d.ellipse((2, 2, 5, 5), fill=(255, 110, 170)); d.polygon([(2, 3), (0, 1), (0, 6)], fill=(255, 200, 220)); d.polygon([(5, 3), (7, 1), (7, 6)], fill=(255, 200, 220))
    elif name == "berry":
        d.ellipse((1, 2, 6, 7), fill=FOOD); d.line((3, 0, 4, 2), fill=LEAF)
    elif name == "ball":
        d.ellipse((0, 0, 7, 7), fill=(240, 80, 80)); d.line((0, 3, 7, 4), fill=WHITE)
    elif name == "yarn":
        d.ellipse((0, 1, 7, 7), fill=(180, 140, 240)); d.line((1, 2, 6, 6), fill=(140, 100, 210)); d.line((6, 2, 1, 6), fill=(140, 100, 210))
    elif name == "blocks":
        d.rectangle((0, 3, 3, 7), fill=(90, 160, 240)); d.rectangle((4, 3, 7, 7), fill=(240, 190, 60)); d.rectangle((2, 0, 5, 3), fill=(110, 200, 110))
    elif name == "plush":
        d.ellipse((1, 2, 6, 7), fill=(200, 150, 110)); d.ellipse((0, 1, 2, 3), fill=(200, 150, 110)); d.ellipse((5, 1, 7, 3), fill=(200, 150, 110)); px(d, 3, 4, INK)
    elif name == "pill":
        d.rounded_rectangle((0, 2, 7, 5), radius=1, fill=WHITE); d.rectangle((4, 2, 7, 5), fill=(230, 80, 90))
    elif name == "heart":
        d.polygon([(0, 2), (2, 0), (4, 2), (6, 0), (8, 2), (4, 7)], fill=(240, 90, 120))
    elif name == "anger":
        for x, y in ((1, 1), (2, 2), (5, 1), (4, 2), (1, 6), (2, 5), (5, 6), (4, 5)):
            px(d, x, y, (230, 60, 60))
    elif name == "pizza":
        d.polygon([(0, 1), (7, 1), (4, 7)], fill=(240, 190, 90)); d.line((0, 1, 7, 1), fill=(200, 130, 60))
        for x, y in ((2, 2), (4, 3), (3, 5)): px(d, x, y, (220, 60, 50))
    elif name == "sushi":
        d.rounded_rectangle((0, 3, 7, 7), radius=1, fill=WHITE); d.rectangle((0, 2, 7, 4), fill=(250, 120, 90)); d.line((0, 5, 7, 5), fill=(30, 60, 40))
    elif name == "icecream":
        d.polygon([(2, 4), (5, 4), (3, 7)], fill=(220, 170, 100)); d.ellipse((1, 0, 6, 5), fill=(255, 180, 210)); px(d, 3, 0, (230, 60, 60))
    elif name == "cookie":
        d.ellipse((0, 0, 7, 7), fill=(205, 150, 90))
        for x, y in ((2, 2), (5, 3), (3, 5)): px(d, x, y, (90, 55, 30))
    elif name == "apple":
        d.ellipse((0, 2, 7, 7), fill=(230, 60, 60)); d.line((4, 0, 4, 2), fill=(110, 70, 40)); px(d, 5, 1, LEAF)
    elif name == "smoothie":
        d.polygon([(1, 2), (6, 2), (5, 7), (2, 7)], fill=(250, 150, 200)); d.line((4, 0, 5, 2), fill=WHITE); d.line((1, 2, 6, 2), fill=WHITE)
    elif name == "kite":
        d.polygon([(4, 0), (7, 3), (4, 6), (1, 3)], fill=(90, 190, 240)); d.line((4, 0, 4, 6), fill=(255, 220, 90)); d.line((4, 6, 2, 7), fill=WHITE)
    elif name == "drum":
        d.rectangle((1, 3, 6, 7), fill=(220, 70, 70)); d.ellipse((1, 1, 6, 4), fill=(240, 240, 240)); d.line((0, 0, 3, 2), fill=(200, 160, 110))
    elif name == "bubbles":
        for x, y, r in ((2, 4, 2), (5, 2, 1), (5, 5, 1)): d.ellipse((x - r, y - r, x + r, y + r), outline=(150, 210, 255))
    elif name == "robot":
        d.rectangle((1, 2, 6, 7), fill=(170, 175, 190)); px(d, 2, 4, (60, 220, 255)); px(d, 5, 4, (60, 220, 255)); d.line((3, 0, 3, 2), fill=(170, 175, 190)); px(d, 3, 0, (230, 60, 60))
    elif name == "book":
        d.rectangle((0, 1, 7, 6), fill=(90, 120, 220)); d.line((4, 1, 4, 6), fill=(240, 240, 240)); d.line((1, 7, 7, 7), fill=(230, 230, 230))
    elif name == "goldapple":
        d.ellipse((0, 2, 7, 7), fill=(250, 200, 60)); d.line((4, 0, 4, 2), fill=(110, 70, 40)); px(d, 5, 1, LEAF); px(d, 2, 3, (255, 245, 180))
    elif name == "starcandy":
        d.polygon([(4, 0), (5, 3), (7, 3), (5, 5), (6, 7), (4, 6), (2, 7), (3, 5), (1, 3), (3, 3)], fill=(255, 230, 90)); px(d, 4, 3, (255, 140, 200))
    elif name == "potion":
        d.rectangle((3, 0, 4, 2), fill=(200, 170, 120)); d.ellipse((1, 2, 6, 7), fill=(160, 90, 240)); px(d, 2, 4, (230, 200, 255))
    elif name == "rainbowkite":
        cols = [(240, 70, 70), (250, 170, 60), (250, 230, 80), (90, 200, 110), (90, 150, 240), (170, 110, 230)]
        for y in range(7):                                   # striped diamond
            half = 3 - abs(3 - y)
            d.line((4 - half, y, 3 + half if half else 4, y), fill=cols[y % 6])
        d.line((4, 6, 2, 7), fill=WHITE)
    elif name == "robopal":
        d.rectangle((1, 2, 6, 7), fill=(250, 200, 70)); px(d, 2, 4, (255, 80, 120)); px(d, 5, 4, (255, 80, 120)); d.line((3, 0, 3, 2), fill=(250, 200, 70)); px(d, 3, 0, (90, 220, 255))
    return im.resize((32, 32), Image.NEAREST)


ITEMS = ["mess", "riceball", "salad", "fish", "cake", "candy", "berry", "ball", "yarn", "blocks", "plush", "pill", "heart", "anger",
         "pizza", "sushi", "icecream", "cookie", "apple", "smoothie", "kite", "drum", "bubbles", "robot", "book",
         "goldapple", "starcandy", "potion", "rainbowkite", "robopal"]


if __name__ == "__main__":
    import sys
    rows = [(sp, st) for sp in SPECIES for st in ("seed", "sprout", "sapling", "bloom")]
    sheet = Image.new("RGB", (9 * 84, len(rows) * 84 + 40), (18, 18, 18))
    for r, (sp, st) in enumerate(rows):
        for c, im in enumerate(frames(st, sp, recolor=False)):
            sheet.paste(paint(im, DEFAULT_COLOR[sp]), (2 + c * 84, 2 + r * 84))
    for i, n in enumerate(ITEMS):
        sheet.paste(item(n), (2 + i * 36, len(rows) * 84 + 4))
    sheet.save(sys.argv[1] if len(sys.argv) > 1 else "pet_sheet.png")
