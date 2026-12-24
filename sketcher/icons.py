"""OpenLaser's own symbols for the sketcher, drawn once for both places.

The tool bar takes them as markup (`ui/src/sketch/cad-icons.ts`), the sketcher's
windows as one SVG file each. Everything is drawn on a grid of 32:

    g  what is there, in the text color      n  what the tool makes, blue
    f  its area, a soft blue                 e  an area of what was there, grey
    d  a guide, thin and dashed              r  what goes away, red
    p  a point to click, a ring
"""
import json
import math
import re
import sys
from pathlib import Path

ARITY = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "Q": 4, "A": 7, "Z": 0}


def num(v: float) -> str:
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def path(d: str, k: float = 1.0) -> str:
    """The path in absolute M L C Q A Z, `k` times as large."""
    out, x, y, sx, sy, i = [], 0.0, 0.0, 0.0, 0.0, 0
    parts = re.findall(r"[A-Za-z]|-?\d*\.?\d+", d)
    op = ""
    while i < len(parts):
        if parts[i].isalpha():
            op = parts[i]
            i += 1
        up, rel = op.upper(), op.islower()
        a = [float(v) for v in parts[i:i + ARITY[up]]]
        i += ARITY[up]
        if up == "Z":
            x, y = sx, sy
            out.append("Z")
            continue
        if up == "H":
            x = a[0] + (x if rel else 0)
            out.append(f"L{num(x * k)} {num(y * k)}")
        elif up == "V":
            y = a[0] + (y if rel else 0)
            out.append(f"L{num(x * k)} {num(y * k)}")
        elif up == "A":
            ex, ey = a[5] + (x if rel else 0), a[6] + (y if rel else 0)
            out.append(f"A{num(a[0] * k)} {num(a[1] * k)} {num(a[2])} {int(a[3])} {int(a[4])} {num(ex * k)} {num(ey * k)}")
            x, y = ex, ey
        else:
            pts = [(a[j] + (x if rel else 0), a[j + 1] + (y if rel else 0)) for j in range(0, len(a), 2)]
            out.append(up + " ".join(f"{num(px * k)} {num(py * k)}" for px, py in pts))
            x, y = pts[-1]
            if up == "M":
                sx, sy = x, y
                op = "l" if rel else "L"
    return "".join(out)


def ring(x: float, y: float, r: float) -> str:
    return f"M{x - r} {y}A{r} {r} 0 1 1 {x + r} {y}A{r} {r} 0 1 1 {x - r} {y}Z"


def box(x: float, y: float, w: float, h: float, r: float = 0) -> str:
    if not r:
        return f"M{x} {y}h{w}v{h}h{-w}z"
    return (f"M{x + r} {y}h{w - 2 * r}a{r} {r} 0 0 1 {r} {r}v{h - 2 * r}a{r} {r} 0 0 1 {-r} {r}"
            f"h{2 * r - w}a{r} {r} 0 0 1 {-r} {-r}v{2 * r - h}a{r} {r} 0 0 1 {r} {-r}z")


def gon(x: float, y: float, r: float, n: int = 6, turn: float = 0) -> str:
    at = [(x + r * math.cos(turn + 2 * math.pi * i / n), y + r * math.sin(turn + 2 * math.pi * i / n)) for i in range(n)]
    return "M" + "L".join(f"{num(a)} {num(b)}" for a, b in at) + "Z"


def slot(x1: float, x2: float, y: float, r: float) -> str:
    return f"M{x1} {y - r}H{x2}A{r} {r} 0 0 1 {x2} {y + r}H{x1}A{r} {r} 0 0 1 {x1} {y - r}Z"


g, n, f, e, d, r = (lambda k: lambda s: [(k, s)])("g"), (lambda k: lambda s: [(k, s)])("n"), (lambda k: lambda s: [(k, s)])("f"), (lambda k: lambda s: [(k, s)])("e"), (lambda k: lambda s: [(k, s)])("d"), (lambda k: lambda s: [(k, s)])("r")


def p(*at: float) -> list:
    return [("p", (at[i], at[i + 1])) for i in range(0, len(at), 2)]


def shape(s: str) -> list:
    """What the tool draws: its area and its outline."""
    return f(s) + n(s)


BENT = "M4.6 14.2A17 17 0 0 1 27.4 14.2A3.9 3.9 0 0 1 22.2 20.1A9.2 9.2 0 0 0 9.8 20.1A3.9 3.9 0 0 1 4.6 14.2Z"
WAVE = "M5 23C9 5 13 6 16 15.5S23 27 27 9"
WAVE = "M5 23C9 5 13 6 16 15.5C19 25 23 27 27 9"
HEAD = "l-3.6 -2.4v4.8z"
CORNER = "M6 27V6H27"
PAGE = "M8 4.5h11l5.5 5.5v17.5H8z"

ICONS: dict[str, list] = {
    # Draw
    "line": n("M7 25L25 7") + p(7, 25, 25, 7),
    "line_mid": n("M6 26L26 6") + p(16, 16, 26, 6),
    "rect": shape(box(5, 8, 22, 16, 1)) + p(5, 24, 27, 8),
    "rect_center": shape(box(5, 8, 22, 16, 1)) + d("M9 11L23 21M23 11L9 21") + p(16, 16, 27, 8),
    "rect_rounded": shape(box(5, 8, 22, 16, 5.5)) + p(21.5, 13.5),
    "rect3": shape("M4.5 17.5L16 5.5L27.5 14.5L16 26.5Z") + p(4.5, 17.5, 16, 5.5, 27.5, 14.5),
    "rect_edge_center": shape(box(5, 8, 22, 16, 1)) + p(5, 16, 27, 8),
    "circle": shape(ring(16, 16, 11)) + d("M16 16L23.8 8.2") + p(16, 16, 23.8, 8.2),
    "circle2": shape(ring(16, 16, 11)) + d("M7 16h18") + p(5, 16, 27, 16),
    "circle3": shape(ring(16, 16, 11)) + p(16, 5, 6.5, 21.5, 25.5, 21.5),
    "circle_tt": g("M5 27V5M5 27H27") + shape(ring(14.5, 17.5, 9.5)) + p(5, 17.5, 14.5, 27),
    "circle_ttt": g("M3.5 26.5H28.5L16 4.5Z") + shape(ring(16, 19.2, 7.2)) + p(16, 26.5),
    "arc3": n("M5.5 22A11 11 0 1 1 26.5 22") + p(5.5, 22, 16, 7.6, 26.5, 22),
    "arc_center": f("M7 25H26A19 19 0 0 0 7 6Z") + d("M7 25H26M7 25V6") + n("M26 25A19 19 0 0 0 7 6") + p(7, 25, 26, 25, 7, 6),
    "arc_tangent": g("M4 25.5H15") + n("M15 25.5A9.5 9.5 0 0 0 15 6.5") + p(15, 25.5, 15, 6.5),
    "slot": shape(slot(10.5, 21.5, 16, 6.5)) + d("M10.5 16H21.5") + p(10.5, 16, 21.5, 16),
    "slot_overall": shape(slot(10.5, 21.5, 16, 6.5)) + p(4, 16, 28, 16),
    "slot_center": shape(slot(10.5, 21.5, 16, 6.5)) + d("M16 16H21.5") + p(16, 16, 21.5, 16),
    "arc_slot": shape(BENT) + p(7.2, 17.1, 16, 13, 24.8, 17.1),
    "arc_slot_center": shape("M4.6 11.2A17 17 0 0 1 27.4 11.2A3.9 3.9 0 0 1 22.2 17.1A9.2 9.2 0 0 0 9.8 17.1A3.9 3.9 0 0 1 4.6 11.2Z") + d("M16 26L7.2 14.1M16 26L24.8 14.1") + p(16, 26, 7.2, 14.1, 24.8, 14.1),
    "polygon": d(ring(16, 16, 11.8)) + shape(gon(16, 16, 11.8)) + p(16, 16, 27.8, 16),
    "polygon_circumscribed": shape(gon(16, 16, 11.8)) + d(ring(16, 16, 9)) + p(16, 16, 16, 5.8),
    "polygon_edge": shape(gon(16, 15, 11.5)) + p(10.25, 25, 21.75, 25),
    "spline": n(WAVE) + p(5, 23, 16, 15.5, 27, 9),
    "spline_cv": d("M5 23L10 5L21 27L27 9") + n(WAVE) + p(10, 5, 21, 27),
    "ellipse": shape("M4.5 16A11.5 7.5 0 1 1 27.5 16A11.5 7.5 0 1 1 4.5 16Z") + p(16, 16, 27.5, 16),
    "conic": d("M5 26L16 3L27 26") + n("M5 26Q16 3 27 26") + p(5, 26, 27, 26, 16, 14.5),
    "equation_curve": g("M5 4V27H28") + n("M8 20C11 8 14.5 8 17 15.5C19.5 23 23 23 26.5 10"),
    "construction_line": [("c", "M6 26L26 6")] + p(6, 26, 26, 6),
    "normal": n("M6 26L26 6"),
    "infinite": [("c", "M3 29L29 3")] + n("M3 23.5V29H8.5M23.5 3H29V8.5"),
    "construction_line_horizontal": [("c", "M4 16H28")] + p(4, 16, 28, 16),
    "construction_line_vertical": [("c", "M16 4V28")] + p(16, 4, 16, 28),
    "construction_line_angle": g("M5 26H27") + [("c", "M5 26L24 7")] + n("M15 26A10 10 0 0 0 12.1 18.9") + p(5, 26),
    "construction_line_parallel": g("M4 22L18 6") + [("c", "M14 26L28 10")] + p(14, 26, 28, 10),
    "construction_line_perpendicular": g("M4 26H28") + d("M16 21H21V26") + [("c", "M16 26V5")] + p(16, 26, 16, 5),
    "construction_line_tangent_external": g(ring(12, 18, 8)) + [("c", "M4 7L28 14")] + p(14.2, 10.1),
    "construction_line_tangent_at": g(ring(16, 19, 8.5)) + [("c", "M4 10.5H28")] + p(16, 10.5),
    "construction_line_tangent_two": g(ring(9.5, 20, 5)) + g(ring(22.5, 20, 5)) + [("c", "M4 15H28")] + p(9.5, 15, 22.5, 15),
    "construction_line_bisector": g("M27 6L5 16L27 26") + [("c", "M5 16H28")] + p(5, 16),
    "centerline": [("x", "M16 3V29")] + g("M11 10H7V22H11M21 10H25V22H21"),
    "point": d("M16 4V28M4 16H28") + p(16, 16),
    "text": n("M6 26L14 6L22 26M9 19H19") + g("M27 5V27"),
    "dxf": e(PAGE) + g(PAGE) + n("M12 21L16 14L20 21Z"),
    "svg": e(PAGE) + g(PAGE) + n("M11.5 21C13 13 15.5 13 16.2 17C17 21 19 21 21 14"),
    # Change
    "trim": g("M12 4V28M4 16H12") + r("M16 16H28") + p(12, 16),
    "extend": g("M26 4V28M4 16H11") + n("M11 16H24M19.5 11.5L24 16L19.5 20.5"),
    "break": g("M4 16H12M20 16H28") + d("M16 5V27") + p(12, 16, 20, 16),
    "sketch_fillet": d("M7 18V7H18") + g("M7 27V18M18 7H27") + n("M7 18A11 11 0 0 1 18 7") + p(7, 18, 18, 7),
    "sketch_chamfer": d("M7 17V7H17") + g("M7 27V17M17 7H27") + n("M7 17L17 7") + p(7, 17, 17, 7),
    "sketch_chamfer_two_distances": d("M7 20V7H14") + g("M7 27V20M14 7H27") + n("M7 20L14 7") + p(7, 20, 14, 7),
    "sketch_chamfer_angle": d("M7 20V7H15") + g("M7 27V20M15 7H27") + n("M7 20L15 7M7 13.5A6.5 6.5 0 0 1 10.6 14.2") + p(7, 20),
    "offset": g("M12 27V17A5 5 0 0 1 17 12H27") + n("M5 27V16A11 11 0 0 1 16 5H27"),
    "offset_symmetric": g("M12 27V17A5 5 0 0 1 17 12H27") + n("M6 27V16A10 10 0 0 1 16 6H27M18 27V18H27"),
    "offset_two_sides": g("M11 27V17A6 6 0 0 1 17 11H27") + n("M6 27V16A10 10 0 0 1 16 6H27M20 27V20H27"),
    "move": f(ring(16, 16, 5)) + n("M16 4V28M4 16H28M12.5 7.5L16 4L19.5 7.5M12.5 24.5L16 28L19.5 24.5M7.5 12.5L4 16L7.5 19.5M24.5 12.5L28 16L24.5 19.5"),
    "scale": d(box(5, 5, 22, 22)) + e(box(5, 16, 11, 11)) + g(box(5, 16, 11, 11)) + n("M18 14L25 7M19.5 7H25V12.5"),
    "sketch_mirror": d("M16 3V29") + e("M12 8V24H4Z") + g("M12 8V24H4Z") + shape("M20 8V24H28Z"),
    "mirror": d("M16 3V29") + e(box(4, 9, 8, 14, 1)) + g(box(4, 9, 8, 14, 1)) + shape(box(20, 9, 8, 14, 1)),
    "pattern_rect": e(box(4.5, 18, 6.5, 6.5, 1)) + g(box(4.5, 18, 6.5, 6.5, 1)) + shape(box(12.8, 18, 6.5, 6.5, 1)) + shape(box(21, 18, 6.5, 6.5, 1)) + shape(box(4.5, 7.5, 6.5, 6.5, 1)) + shape(box(12.8, 7.5, 6.5, 6.5, 1)) + shape(box(21, 7.5, 6.5, 6.5, 1)),
    "pattern_circ": d(ring(16, 16, 10.5)) + e(ring(16, 5.8, 3.2)) + g(ring(16, 5.8, 3.2)) + [x for a in (30, 90, 150, 210) for x in shape(ring(round(16 + 10.5 * math.cos(math.radians(a - 60 + 30)), 2), round(16 + 10.5 * math.sin(math.radians(a - 60 + 30)), 2), 3.2))],
    "pattern_path": d("M4 24C10 6 20 28 28 9") + e(box(3, 20, 6, 6, 1)) + g(box(3, 20, 6, 6, 1)) + shape(box(12.5, 14, 6, 6, 1)) + shape(box(23, 6.5, 6, 6, 1)),
    "delete": g("M6 9H26M12.5 9V5.5H19.5V9") + e("M8.5 9L10 27H22L23.5 9Z") + g("M8.5 9L10 27H22L23.5 9M13.5 13.5L14 22.5M18.5 13.5L18 22.5"),
    "copy": e(box(5, 5, 15, 15, 2)) + g(box(5, 5, 15, 15, 2)) + shape(box(12, 12, 15, 15, 2)),
    "cut": g("M10 5L20 21M22 5L12 21") + n(ring(9.5, 24, 3.5) + ring(22.5, 24, 3.5)),
    "paste": e(box(6, 6, 20, 22, 2)) + g(box(6, 6, 20, 22, 2) + "M12 6V3.5H20V8H12Z") + n("M11 15H21M11 20.5H21"),
    # Relate
    "dimension": g("M5 6V26M27 6V26") + n("M5 16H27M9.5 12L5 16L9.5 20M22.5 12L27 16L22.5 20"),
    "c_hv": n("M5 26H19") + g("M26 5V19") + p(5, 26, 19, 26, 26, 5, 26, 19),
    "c_horizontal": n("M6 16H26") + p(6, 16, 26, 16),
    "c_vertical": n("M16 6V26") + p(16, 6, 16, 26),
    "c_coincident": g("M5 27L15 14L28 20") + p(15, 14),
    "c_parallel": g("M6 25L15 7") + n("M17 25L26 7"),
    "c_perpendicular": g("M4 27H28") + n("M16 5V27") + f("M16 19H24V27H16Z") + n("M16 19H24V27"),
    "c_tangent": e(ring(15, 19, 8.5)) + g(ring(15, 19, 8.5)) + n("M4 10.5H28") + p(15, 10.5),
    "c_equal": n("M6 12H26M6 20H26"),
    "c_midpoint": g("M4 23H28") + n("M16 23V6") + p(16, 23),
    "c_concentric": g(ring(16, 16, 11.5)) + shape(ring(16, 16, 6)) + p(16, 16),
    "c_collinear": g("M4 27L12 19") + d("M12 19L20 11") + n("M20 11L28 3") + p(12, 19, 20, 11),
    "c_symmetry": d("M16 3V29") + g("M11.5 9L5 23") + n("M20.5 9L27 23") + p(11.5, 9, 20.5, 9),
    "c_fix": e(box(7, 14, 18, 13, 2.5)) + g("M11 14V10A5 5 0 0 1 21 10V14") + n(box(7, 14, 18, 13, 2.5)) + p(16, 20.5),
    "c_smooth": g("M4 25C9 25 13 22 16 16") + n("M16 16C19 10 23 7 28 7") + p(16, 16),
    "c_polygon": shape(gon(16, 16, 11)) + d("M16 16L27 16M16 16L21.5 6.5") + p(16, 16),
    "c_pierce": e("M4 20L16 13L28 20L16 27Z") + g("M4 20L16 13L28 20L16 27Z") + n("M16 4V20") + p(16, 20),
    "c_group": d(box(4, 4, 24, 24, 3)) + g(box(8, 8, 8, 8, 1)) + n(ring(20, 20, 4.5)),
    "constrain": g("M6 25L15 7") + n("M17 25L26 7"),
    "auto_constrain": g("M4 26H16V14") + n("M23 4L24.8 9.2L30 11L24.8 12.8L23 18L21.2 12.8L16 11L21.2 9.2Z"),
    # Construct, project, look
    "sketch": e(box(4, 7, 24, 20, 2)) + g(box(4, 7, 24, 20, 2)) + n("M9 21L16 12L23 21Z"),
    "finish": shape(ring(16, 16, 12)) + n("M10 16.5L14.5 21L22.5 12"),
    "finish_edit": shape(ring(16, 16, 12)) + n("M10 16.5L14.5 21L22.5 12"),
    "project": e("M4 12L16 5L28 12L16 19Z") + g("M4 12L16 5L28 12L16 19Z") + d("M4 12V20M28 12V20M16 19V27") + n("M4 20L16 27L28 20"),
    "include": g("M4 12L16 5L28 12L16 19Z") + n("M16 12V27M11.5 22.5L16 27L20.5 22.5"),
    "intersect": g(ring(12, 16, 8)) + n(ring(20, 16, 8)) + f("M16 9A8 8 0 0 1 16 23A8 8 0 0 1 16 9Z"),
    "construction": [("c", "M6 26L26 6")] + p(6, 26, 26, 6),
    "origin": g("M16 28V5M16 5L12.5 9M16 5L19.5 9M4 16H27") + p(16, 16),
    "inspect": e(ring(14, 14, 9)) + g(ring(14, 14, 9) + "M20.5 20.5L27.5 27.5") + n("M10 14.5L13 17.5L18 11"),
    "measure": e(box(3.5, 11, 25, 10, 1.5)) + g(box(3.5, 11, 25, 10, 1.5)) + n("M8 11V16M12 11V14M16 11V16M20 11V14M24 11V16"),
    "curvature_comb": d("M5 20L3 11M10 15L6.5 7M16 13V4M22 15L25.5 7M27 20L29 11") + n("M5 20C10 11 22 11 27 20"),
    "params": n("M7 26C12 26 11 6 17 6C19.5 6 20 8 20 9.5M8 14.5H18") + g("M20 18L27.5 26M27.5 18L20 26"),
    "configuration_table": e(box(4, 6, 24, 20, 2)) + g(box(4, 6, 24, 20, 2) + "M4 12.5H28M12 6V26") + n("M16 17H24M16 21.5H24"),
    "list": n(ring(7, 8, 1.8) + ring(7, 16, 1.8) + ring(7, 24, 1.8)) + g("M13 8H27M13 16H27M13 24H27"),
    "edit": e("M6 26L8 19L21.5 5.5L26.5 10.5L13 24Z") + g("M6 26L8 19L21.5 5.5L26.5 10.5L13 24Z") + n("M18.5 8.5L23.5 13.5"),
    "rename": g("M5 22H15M20 5V27M17 5H23M17 27H23") + n("M5 16L10 9L15 16"),
    "select": e("M8 4.5L25 16.5L17.3 18L13.5 26.5Z") + g("M8 4.5L25 16.5L17.3 18L13.5 26.5Z"),
    "filter": e("M5 6H27L19 16V26L13 23V16Z") + g("M5 6H27L19 16V26L13 23V16Z"),
    "snap": g("M7 5V16A9 9 0 0 0 25 16V5H19V16A3 3 0 0 1 13 16V5Z") + n("M7 10H13M19 10H25"),
    "update": n("M26 16A10 10 0 1 1 22.5 8.4M23 3.5V9H17.5"),
    "chain": g("M13 19L19 13") + n("M15 10L19 6A5.5 5.5 0 0 1 26.5 13.5L22 18M17 22L13 26A5.5 5.5 0 0 1 5.5 18.5L10 14"),
    "pattern_flip": g("M5 11H25M20.5 6.5L25 11L20.5 15.5") + n("M27 21H7M11.5 16.5L7 21L11.5 25.5"),
    "pattern_center": g(box(4.5, 12.5, 7, 7, 1) + box(20.5, 12.5, 7, 7, 1)) + p(16, 16),
    "status_error": f(ring(16, 16, 12)) + n(ring(16, 16, 12) + "M11.5 11.5L20.5 20.5M20.5 11.5L11.5 20.5"),
    "status_warning": f("M16 4.5L29 27H3Z") + n("M16 4.5L29 27H3ZM16 12.5V19M16 23V23.2"),
    "status_recovery": f(ring(16, 16, 12)) + n(ring(16, 16, 12) + "M16 9V16L20.5 19"),
    "plane": shape("M5 21L12 8H27L20 21Z"),
    "axis": d("M6 26L26 6") + n("M9 23L23 9"),
    "body": e("M16 4L27 10V22L16 28L5 22V10Z") + g("M16 4L27 10V22L16 28L5 22V10ZM5 10L16 16L27 10M16 16V28"),
    "component": e("M16 4L27 10V22L16 28L5 22V10Z") + g("M16 4L27 10V22L16 28L5 22V10ZM5 10L16 16L27 10M16 16V28") + p(16, 16),
    "folder": e("M4 8H13L16 11H28V25H4Z") + g("M4 8H13L16 11H28V25H4Z"),
    "export": g("M6 18V27H26V18") + n("M16 21V5M10.5 10.5L16 5L21.5 10.5"),
    "import": g("M6 18V27H26V18") + n("M16 5V21M10.5 15.5L16 21L21.5 15.5"),
    # The bar's own
    "auto_dimension": g("M4 27H18M4 27V13") + n("M4 21.5H18M8 18L4 21.5L8 25M14 18L18 21.5L14 25") + n("M24 3L25.6 7.4L30 9L25.6 10.6L24 15L22.4 10.6L18 9L22.4 7.4Z"),
    "repair": r("M4 24L8 19L10.5 21.5L14 15L17 17.5L20 10.5L23 12.5L28 6") + n("M4 28C13 27 21 21 28 11"),
    "report": e(PAGE) + g(PAGE + "M12 12H18M12 16H20") + n("M12 22L15 25L21 19.5"),
    "shows": n("M4 9L6.5 11.5L10.5 6.5M4 17L6.5 19.5L10.5 14.5M4 25L6.5 27.5L10.5 22.5") + g("M15 9H28M15 17H28M15 25H28"),
    "insert": e("M5 17V27H27V17") + g("M5 17V27H27V17") + n("M16 4V20M10.5 14.5L16 20L21.5 14.5"),
}

# Plain symbols in one color, for the small buttons of the windows.
FLAT: dict[str, str] = {
    "chevron": "M8 12L16 20L24 12", "chevron_right": "M12 8L20 16L12 24",
    "disclosure_closed": "M12 8L20 16L12 24", "disclosure_open": "M8 12L16 20L24 12",
    "close": "M8 8L24 24M24 8L8 24", "plus": "M16 6V26M6 16H26",
    "eye": "M3 16C9 6 23 6 29 16C23 26 9 26 3 16Z" + ring(16, 16, 4),
    "undo": "M11 6L5 12L11 18M5 12H20A7 7 0 0 1 20 26H12", "redo": "M21 6L27 12L21 18M27 12H12A7 7 0 0 0 12 26H20",
    "help": ring(16, 16, 12) + "M12 12.5A4 4 0 1 1 17 16.3C16.2 16.7 16 17.2 16 18.5M16 22.8V23",
    "home": "M4 15L16 5L28 15M7.5 13V27H24.5V13", "folder": "", "save": "M6 5H22L27 10V27H6ZM11 5V12H20V5M10 27V18H23V27",
    "zoom": ring(14, 14, 9) + "M20.5 20.5L27.5 27.5M10 14H18M14 10V18", "fit": "M5 12V5H12M20 5H27V12M27 20V27H20M12 27H5V20",
    "pan": "M16 4V28M4 16H28M12.5 7.5L16 4L19.5 7.5M12.5 24.5L16 28L19.5 24.5M7.5 12.5L4 16L7.5 19.5M24.5 12.5L28 16L24.5 19.5",
    "orbit": "M4 16A12 5 0 1 1 28 16A12 5 0 1 1 4 16ZM16 4A5 12 0 1 1 16 28A5 12 0 1 1 16 4Z",
    "grid": "M5 5H27V27H5ZM5 12.3H27M5 19.6H27M12.3 5V27M19.6 5V27",
    "settings": ring(16, 16, 4.5) + "M16 4V8M16 24V28M4 16H8M24 16H28M7.5 7.5L10.4 10.4M21.6 21.6L24.5 24.5M24.5 7.5L21.6 10.4M10.4 21.6L7.5 24.5",
    "refresh": "M26 16A10 10 0 1 1 22.5 8.4M23 3.5V9H17.5", "reload": "M6 16A10 10 0 1 0 9.5 8.4M9 3.5V9H14.5",
    "reset": "M6 16A10 10 0 1 0 9.5 8.4M9 3.5V9H14.5M16 11V16.5L20 19", "swap": "M5 11H25M20.5 6.5L25 11M7 21H27M7 21L11.5 25.5",
    "stop": "M8 8H24V24H8Z", "status_pin": "M12 4H20L19 14L23 18H9L13 14ZM16 18V28",
    "link": "M13 19L19 13M15 10L19 6A5.5 5.5 0 0 1 26.5 13.5L22 18M17 22L13 26A5.5 5.5 0 0 1 5.5 18.5L10 14",
    "link_broken": "M15 10L19 6A5.5 5.5 0 0 1 26.5 13.5L22 18M17 22L13 26A5.5 5.5 0 0 1 5.5 18.5L10 14M9 7L11 9M21 25L23 27",
    "sort_by": "M6 8H26M6 16H20M6 24H14", "lookat": ring(16, 16, 11) + ring(16, 16, 3) + "M16 2V6M16 26V30M2 16H6M26 16H30",
    "display": "M4 6H28V22H4ZM11 27H21M16 22V27", "style": "M16 4L27 10V22L16 28L5 22V10ZM5 10L16 16L27 10M16 16V28",
    "panel_popout": "M14 7H5V27H25V18M18 5H27V14M27 5L15 17", "panel_float": "M4 6H28V26H4ZM4 12H28",
    "panel_dock_left": "M4 6H28V26H4ZM12 6V26", "panel_dock_right": "M4 6H28V26H4ZM20 6V26", "panel_dock_bottom": "M4 6H28V26H4ZM4 19H28",
    "panel_reset_height": "M6 5H26M6 27H26M16 10V22M12 13L16 9.5L20 13M12 19L16 22.5L20 19",
    "turn_around": "M8 27V13A8 8 0 0 1 24 13V27M19 22L24 27L29 22", "suppress": ring(16, 16, 11) + "M8.2 8.2L23.8 23.8",
    "send": "M4 16L28 5L19 28L15 18ZM15 18L28 5", "review_mark": "M6 17L13 24L27 8", "spin": "M26 16A10 10 0 1 1 16 6",
}
FLAT = {k: v for k, v in FLAT.items() if v}

CLASSES = "gnfedrcx"


def markup(name: str) -> str:
    """For the tool bar: its style sheet gives the colors."""
    out = []
    for kind, what in ICONS[name]:
        if kind == "p":
            out.append(f'<circle class="p" cx="{num(what[0])}" cy="{num(what[1])}" r="2.3"/>')
        else:
            out.append(f'<path class="{kind}" d="{path(what)}"/>')
    return "".join(out)


# The sketcher paints these identifiers in its palette's colors (palette.toml).
LINE, MADE, AREA, BODY, GUIDE, GONE, GAP = "currentColor", "#236ead", "#b9ddf8", "#e2e8ef", "#6f879c", "#c06f00", "#ffffff"


def svg(title: str, parts: list) -> str:
    def stroke(shape_: str, color: str, width: float, dash: str = "") -> str:
        dashed = f' stroke-dasharray="{dash}"' if dash else ""
        return f'  <path d="{path(shape_, 2)}" fill="none" stroke="{color}" stroke-width="{num(width)}" stroke-linejoin="round" stroke-linecap="round"{dashed}/>'
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', f"  <title>{title}</title>"]
    for kind, what in parts:
        if kind == "p":
            x, y = num(what[0] * 2), num(what[1] * 2)
            out += [f'  <circle cx="{x}" cy="{y}" r="6.4" fill="{GAP}"/>', f'  <circle cx="{x}" cy="{y}" r="4.8" fill="{MADE}"/>']
        elif kind == "f":
            out.append(f'  <path d="{path(what, 2)}" fill="{AREA}"/>')
        elif kind == "e":
            out.append(f'  <path d="{path(what, 2)}" fill="{BODY}"/>')
        else:
            out.append(stroke(what, *{"g": (LINE, 3.6), "n": (MADE, 4.4), "d": (GUIDE, 2.4, "5 5"), "r": (GONE, 4.4, "6 6"), "c": (MADE, 4.4, "9 7"), "x": (MADE, 4.4, "13 6 0.01 6")}[kind]))
    return "\n".join([*out, "</svg>", ""])


def write_bar(to: Path) -> None:
    body = "".join(f"  {name}: {json.dumps(markup(name))},\n" for name in ICONS)
    to.write_text("// Drawn by sketcher/icons.py; change them there.\n"
                  f"export const CAD_ICONS = {{\n{body}}} as const;\n", encoding="utf-8", newline="\n")


def write_set(folder: Path) -> tuple[int, int]:
    """Replaces every master in the sketcher's icon folder: ours where a
    symbol can be seen, a plain mark for the tools this program leaves out."""
    ours = blank = 0
    for file in sorted(folder.glob("*/*.svg")):
        family, name = file.parent.name, file.stem
        title = name.replace("_", " ").capitalize()
        if family == "small":
            file.unlink()
            continue
        if family == "flat" and name in FLAT:
            text = svg(title, [("g", FLAT[name])]).replace('stroke-width="3.6"', 'stroke-width="5"')
            ours += 1
        elif family == "model" and name in ICONS:
            text, ours = svg(title, ICONS[name]), ours + 1
        else:
            text, blank = svg(title, [("g", box(9, 9, 14, 14, 4))]), blank + 1
        file.write_text(text, encoding="utf-8", newline="\n")
    return ours, blank


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    write_bar(root / "ui/src/sketch/cad-icons.ts")
    if len(sys.argv) > 1:
        print("own %d, plain %d" % write_set(Path(sys.argv[1])))
