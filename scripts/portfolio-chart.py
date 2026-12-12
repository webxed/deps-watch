#!/usr/bin/env python3
"""Renders the portfolio charts used at the top of the README.

Reads portfolio/summaries.json (written by scripts/portfolio-scan.mjs) and writes
assets/portfolio-top-projects.png and assets/portfolio-ecosystems.png.

    python3 scripts/portfolio-chart.py
"""
import json
import os
import sys

from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SUMMARIES = os.path.join(ROOT, "portfolio", "summaries.json")
ASSETS = os.path.join(ROOT, "assets")

BG = (13, 17, 23)
FG = (230, 237, 243)
DIM = (139, 148, 158)
BAR = (255, 138, 76)
BAR2 = (88, 166, 255)

FONT_CANDIDATES = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "C:/Windows/Fonts/CascadiaMono.ttf",
    "C:/Windows/Fonts/consola.ttf",
]


def font(size):
    for path in FONT_CANDIDATES:
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def load():
    with open(SUMMARIES, encoding="utf-8") as fh:
        data = json.load(fh)
    rows = []
    for slug, s in data["summaries"].items():
        if s.get("scanError") or not s.get("deps"):
            continue
        rows.append(
            {
                "slug": slug,
                "eco": s.get("eco", "?"),
                "critical": s.get("critical", 0),
                "high": s.get("high", 0),
            }
        )
    return data, rows


def top_projects(rows, out):
    rows = sorted(rows, key=lambda r: r["critical"] * 3 + r["high"], reverse=True)[:15]
    W, H = 1200, 640
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)
    d.text((40, 26), "Top projects by advisories in dependencies", font=font(24), fill=FG)
    d.text((40, 60), "critical x 3 + high, deps-watch portfolio", font=font(14), fill=DIM)
    left, top, bottom = 380, 100, H - 40
    maxval = max(r["critical"] * 3 + r["high"] for r in rows) or 1
    bar_h = (bottom - top) / len(rows) - 8
    for i, r in enumerate(rows):
        y = top + i * (bar_h + 8)
        d.text((40, y + 2), r["slug"][:44], font=font(15), fill=FG)
        w = (W - left - 70) * (r["critical"] * 3 + r["high"]) / maxval
        d.rectangle([left, y, left + w, y + bar_h], fill=BAR)
        d.text((left + w + 8, y + 2), f"{r['critical']}c/{r['high']}h", font=font(13), fill=DIM)
    img.save(out)


def ecosystems(rows, out):
    by = {}
    for r in rows:
        acc = by.setdefault(r["eco"], [0, 0])
        acc[0] += r["critical"]
        acc[1] += r["high"]
    items = sorted(by.items(), key=lambda kv: kv[1][0] * 3 + kv[1][1], reverse=True)
    W, H = 1200, 420
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)
    d.text((40, 26), "Advisories by ecosystem", font=font(24), fill=FG)
    d.text((40, 60), "critical and high counts across the scanned portfolio", font=font(14), fill=DIM)
    left, top, bottom = 200, 100, H - 30
    maxval = max(c * 3 + h for _, (c, h) in items) or 1
    bar_h = (bottom - top) / len(items) - 6
    for i, (eco, (c, h)) in enumerate(items):
        y = top + i * (bar_h + 6)
        d.text((40, y + 1), eco, font=font(14), fill=FG)
        w = (W - left - 90) * (c * 3 + h) / maxval
        d.rectangle([left, y, left + w, y + bar_h], fill=BAR2)
        d.text((left + w + 8, y + 1), f"{c}c/{h}h", font=font(12), fill=DIM)
    img.save(out)


def overview(data, rows, out):
    totals = {"deps": 0, "outdated": 0, "vulnerable": 0, "critical": 0, "high": 0}
    for s in data["summaries"].values():
        if s.get("scanError"):
            continue
        for key in totals:
            totals[key] += s.get(key, 0) or 0
    W, H = 1200, 380
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)
    d.text((40, 26), "Portfolio at a glance", font=font(24), fill=FG)
    d.text((40, 60), f"{len(rows)} projects with dependencies, scanned by deps-watch {data.get('appVersion', '?')}", font=font(14), fill=DIM)

    # donut: safe vs vulnerable packages
    cx, cy, r = 200, 230, 95
    safe = max(totals["deps"] - totals["vulnerable"], 0)
    total = max(totals["deps"], 1)
    start = -90
    for value, colour in ((safe, (46, 160, 67)), (totals["vulnerable"], BAR)):
        end = start + 360 * value / total
        d.pieslice([cx - r, cy - r, cx + r, cy + r], start=start, end=end, fill=colour)
        start = end
    d.ellipse([cx - r * 0.55, cy - r * 0.55, cx + r * 0.55, cy + r * 0.55], fill=BG)
    d.text((cx - 42, cy - 14), f"{totals['deps']}", font=font(20), fill=FG)
    d.text((cx - 34, cy + 12), "packages", font=font(12), fill=DIM)
    d.text((cx - 120, cy + r + 14), f"vulnerable {totals['vulnerable']}", font=font(13), fill=BAR)
    d.text((cx - 120, cy + r + 34), f"outdated {totals['outdated']}", font=font(13), fill=DIM)

    # bars: advisories by severity
    items = [("critical", totals["critical"], BAR), ("high", totals["high"], (255, 138, 76))]
    left, top = 470, 130
    maxval = max(v for _, v, _ in items) or 1
    for i, (label, value, colour) in enumerate(items):
        y = top + i * 70
        d.text((left, y), label, font=font(15), fill=FG)
        w = (W - left - 200) * value / maxval
        d.rectangle([left, y + 24, left + w, y + 58], fill=colour)
        d.text((left + w + 10, y + 30), f"{value:,}".replace(",", " "), font=font(14), fill=DIM)
    d.text((left, top + 160), "advisory counts across all scanned projects", font=font(13), fill=DIM)
    img.save(out)


def main():
    if not os.path.exists(SUMMARIES):
        sys.exit("portfolio/summaries.json is missing; run scripts/portfolio-scan.mjs first")
    os.makedirs(ASSETS, exist_ok=True)
    data, rows = load()
    top_projects(rows, os.path.join(ASSETS, "portfolio-top-projects.png"))
    ecosystems(rows, os.path.join(ASSETS, "portfolio-ecosystems.png"))
    overview(data, rows, os.path.join(ASSETS, "portfolio-overview.png"))
    print(f"charts written for {len(rows)} projects (deps-watch {data.get('appVersion', '?')})")


if __name__ == "__main__":
    main()
