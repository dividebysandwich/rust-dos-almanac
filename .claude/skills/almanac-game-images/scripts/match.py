#!/usr/bin/env python3
"""Candidates in LaunchBox's Metadata.zip for the games of scan.py.
Usage: match.py MISSING.json Metadata.zip   (prints them, for picks.json)"""
import difflib, json, re, sys, unicodedata, zipfile
import xml.etree.ElementTree as ET
from collections import Counter

PLATFORMS = {"dos": "MS-DOS", "win16": "Windows 3.X", "win32": "Windows"}


def norm(s):
    s = re.sub(r"\((19|20)\d\d\)", " ", s)  # "Delta Force (1998)"
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode().lower().replace("&", " and ")
    s = re.sub(r"[^a-z0-9]+", " ", re.sub(r"['’]", "", s))
    s = re.sub(r"\b(the|a|an|and|microsoft)\b", " ", s)
    for roman, n in (("ii", "2"), ("iii", "3"), ("iv", "4")):
        s = re.sub(rf"\b{roman}\b", n, s)
    return "".join(s.split())


missing = json.load(open(sys.argv[1]))
games, images, index = {}, {}, {}
for _, e in ET.iterparse(zipfile.ZipFile(sys.argv[2]).open("Metadata.xml")):
    if e.tag == "Game" and e.findtext("Platform") in PLATFORMS.values():
        games[e.findtext("DatabaseID")] = {c.tag: c.text for c in e if c.tag != "Overview"}
        index.setdefault(norm(e.findtext("Name") or ""), set()).add(e.findtext("DatabaseID"))
    elif e.tag == "GameAlternateName":
        index.setdefault(norm(e.findtext("AlternateName") or ""), set()).add(e.findtext("DatabaseID"))
    elif e.tag == "GameImage":
        images.setdefault(e.findtext("DatabaseID"), Counter())[e.findtext("Type")] += 1
    if e.tag in ("Game", "GameAlternateName", "GameImage"):
        e.clear()

for g in missing:
    found, fuzzy = set(), ""
    keys = {norm(n) for n in [g["name"], *g["aliases"]]} - {""}
    for k in keys:
        found |= index.get(k, set()) & games.keys()
    if not found:
        fuzzy = "  FUZZY: check these"
        for k in keys:
            near = [m for m in index if min(len(k), len(m)) >= 6 and (m.startswith(k) or k.startswith(m))]
            for m in near + difflib.get_close_matches(k, index, 5, 0.86):
                found |= index[m] & games.keys()
    print(f"\n## {g['slug']} | {g['name']} | {g['year']} {g['publisher']} {g['platforms']}{fuzzy}")
    for i in list(found)[:10]:
        r, n = games[i], images.get(i, Counter())
        year = (r.get("ReleaseDate") or r.get("ReleaseYear") or "?")[:4]
        box = sum(v for t, v in n.items() if t and t.startswith("Box - Front"))
        shots = {t[13:]: v for t, v in n.items() if t and t.startswith("Screenshot")}
        print(f"  {i}: {r['Name']} | {r['Platform']} {year} {r.get('Publisher')} | box {box} shots {shots}")
