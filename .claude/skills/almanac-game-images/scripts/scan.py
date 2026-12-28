#!/usr/bin/env python3
"""List the almanac's games without pictures. Usage: scan.py OUT.json [SITE]"""
import json, sys, time
import requests

out, site = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "https://almanac.rust-dos.com").rstrip("/")
s = requests.Session()


def get(path, **params):
    while True:
        r = s.get(site + "/api/v1" + path, params=params, timeout=30)
        if r.status_code == 429:
            time.sleep(int(r.headers.get("retry-after", 5)) + 1)
            continue
        r.raise_for_status()
        return r.json()


games, page = {}, 0
while True:
    new = [g for g in get("/games", page=page) if g["slug"] not in games]
    if not new:
        break
    games.update((g["slug"], g) for g in new)
    page += 1

missing = []
for g in sorted(games.values(), key=lambda g: -g["updated_at"]):
    # The list has box shots only; screenshots need the game itself. A game
    # with a box shot counts as done.
    if g["box_shot"]:
        continue
    d = get("/games/" + g["slug"])
    if d["screenshots"]:
        print(f"has screenshots, no box: {g['slug']}")
        continue
    missing.append({k: d[k] for k in ("slug", "name", "aliases", "year", "publisher", "platforms", "updated_at")})
json.dump(missing, open(out, "w"), indent=1, ensure_ascii=False)
print(f"{len(games)} games, {len(missing)} with neither box shot nor screenshots -> {out}")
