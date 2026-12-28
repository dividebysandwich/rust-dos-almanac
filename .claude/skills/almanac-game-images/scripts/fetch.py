#!/usr/bin/env python3
"""Download the pictures picked in PICKS.json. Usage: fetch.py PICKS.json Metadata.zip OUT_DIR

PICKS.json: {"slug": {"box": SOURCES, "shots": SOURCES}}. Each source is a
LaunchBox database id or a picture's URL. For "box" the first that works is
taken; for "shots" all together, up to MAX_SHOTS. Files already there stay.
OUT_DIR gets <slug>/box.*, <slug>/shot-N.* and sources.json."""
import hashlib, io, json, pathlib, sys, time, zipfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
import requests
from PIL import Image

MAX_SHOTS = 4
BOXES = ["Box - Front", "Box - Front - Reconstructed", "Fanart - Box - Front"]
SHOTS = ["Screenshot - Game Title", "Screenshot - Gameplay", "Screenshot - Game Select"]
REGIONS = ["North America", "United States", "World", None, "Europe", "United Kingdom"]
EXT = {"PNG": "png", "JPEG": "jpg", "GIF": "gif", "WEBP": "webp"}

picks, out = json.load(open(sys.argv[1])), pathlib.Path(sys.argv[3])
wanted = {str(s) for p in picks.values() for k in ("box", "shots") for s in p.get(k, [])}
images = {}
for _, e in ET.iterparse(zipfile.ZipFile(sys.argv[2]).open("Metadata.xml")):
    if e.tag == "GameImage" and e.findtext("DatabaseID") in wanted:
        images.setdefault(e.findtext("DatabaseID"), []).append(
            (e.findtext("Type"), e.findtext("Region"), "https://images.launchbox-app.com/" + e.findtext("FileName")))
    if e.tag in ("Game", "GameAlternateName", "GameImage"):
        e.clear()

s = requests.Session()
s.headers["User-Agent"] = "Mozilla/5.0 (compatible; image-fetch/1.0)"


def urls(source, kinds):
    if str(source).startswith("http"):
        return [source]
    rank = lambda i: (kinds.index(i[0]), REGIONS.index(i[1]) if i[1] in REGIONS else 99)
    return [i[2] for i in sorted((i for i in images.get(str(source), []) if i[0] in kinds), key=rank)]


def download(url):
    try:
        r = s.get(url, timeout=60)
        r.raise_for_status()
        img = Image.open(io.BytesIO(r.content))
        fmt = img.format
        img.load()
    except Exception as e:
        print(f"  failed: {url}: {e}")
        return None
    time.sleep(0.2)
    # What the server refuses: other formats, over 8 MB, over 6000 pixels.
    if fmt not in EXT or len(r.content) > 8 * 1024 * 1024 or max(img.size) > 6000:
        img = img.convert("RGB")
        img.thumbnail((1600, 1600))
        buf = io.BytesIO()
        img.save(buf, "PNG" if fmt == "BMP" else "JPEG", **({} if fmt == "BMP" else {"quality": 92}))
        return buf.getvalue(), "png" if fmt == "BMP" else "jpg"
    return r.content, EXT[fmt]


log_file = out / "sources.json"
log = json.loads(log_file.read_text()) if log_file.exists() else {}

def fetch(item):
    slug, p = item
    d = out / slug
    d.mkdir(parents=True, exist_ok=True)
    if not list(d.glob("box.*")):
        for url in [u for src in p.get("box", []) for u in urls(src, BOXES)]:
            if got := download(url):
                (d / f"box.{got[1]}").write_bytes(got[0])
                log[f"{slug}/box.{got[1]}"] = url
                break
    if not list(d.glob("shot-*")):
        seen, n = set(), 0
        for url in [u for src in p.get("shots", []) for u in urls(src, SHOTS)]:
            if n == MAX_SHOTS:
                break
            got = download(url)
            if not got or (h := hashlib.sha256(got[0]).digest()) in seen:
                continue
            seen.add(h)
            n += 1
            (d / f"shot-{n}.{got[1]}").write_bytes(got[0])
            log[f"{slug}/shot-{n}.{got[1]}"] = url
    print(f"{slug}: box {len(list(d.glob('box.*')))}, screenshots {len(list(d.glob('shot-*')))}", flush=True)


with ThreadPoolExecutor(4) as pool:
    list(pool.map(fetch, picks.items()))
log_file.write_text(json.dumps(log, indent=1, sort_keys=True))
