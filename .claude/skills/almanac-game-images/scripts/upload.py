#!/usr/bin/env python3
"""Upload box shots and screenshots to the almanac as staff.

Usage: upload.py [--site URL] [--dir DIR] [--dry-run] [--only SLUG ...]

DIR holds <slug>/box.* and <slug>/shot-N.*, as fetch.py leaves them. Asks for
the staff user and password; neither is stored. A game that has a box shot
keeps it, and one with screenshots from elsewhere gets no more, so it can be
run again: DIR/uploaded.json remembers what this script sent."""
import argparse, getpass, json, pathlib, sys, time
import urllib.error, urllib.parse, urllib.request

EXTENSIONS = {".png", ".jpg", ".jpeg", ".webp", ".gif"}


class ApiError(Exception):
    def __init__(self, status, text):
        super().__init__(f"HTTP {status}: {text}")
        self.status = status


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """A redirect could carry the password or token to somewhere else."""
    def redirect_request(self, *args):
        return None


class Api:
    def __init__(self, site):
        self.base, self.token = site.rstrip("/") + "/api/v1", None
        self.opener = urllib.request.build_opener(NoRedirect)

    def call(self, method, path, body=None, mime="application/json"):
        if body is not None and mime == "application/json":
            body = json.dumps(body).encode()
        headers = {"User-Agent": "almanac-image-upload/1.0"}
        if body is not None:
            headers["Content-Type"] = mime
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        for _ in range(5):
            req = urllib.request.Request(self.base + path, data=body, headers=headers, method=method)
            try:
                with self.opener.open(req, timeout=120) as r:
                    return json.load(r)
            except urllib.error.HTTPError as e:
                if e.code != 429:
                    raise ApiError(e.code, e.read().decode(errors="replace")[:300]) from None
                time.sleep(min(int(e.headers.get("Retry-After") or 5), 60) + 1)
        raise ApiError(429, "still rate limited")


def pictures(folder, prefix):
    return sorted(p for p in folder.glob(prefix) if p.suffix.lower() in EXTENSIONS)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--site", default="https://almanac.rust-dos.com")
    ap.add_argument("--dir", type=pathlib.Path, default=pathlib.Path("game-images"))
    ap.add_argument("--dry-run", action="store_true", help="say what would be sent; needs no login")
    ap.add_argument("--only", nargs="+", metavar="SLUG")
    a = ap.parse_args()

    url = urllib.parse.urlsplit(a.site)
    if url.scheme != "https" and url.hostname not in ("localhost", "127.0.0.1", "::1"):
        sys.exit("refusing to send a password without https")
    folders = sorted(p for p in a.dir.iterdir() if p.is_dir()) if a.dir.is_dir() else []
    if a.only:
        folders = [f for f in folders if f.name in a.only]
    if not folders:
        sys.exit(f"no games' pictures in {a.dir}")

    api = Api(a.site)
    if not a.dry_run:
        user = input(f"Staff user for {a.site}: ").strip()
        try:
            api.token = api.call("POST", "/auth/login", {"username": user, "password": getpass.getpass("Password: ")})["token"]
            # Without staff rights the pictures would only wait for approval.
            if not api.call("GET", "/auth/me"):
                sys.exit("the site did not accept the login")
        except (ApiError, urllib.error.URLError) as e:
            sys.exit(f"login failed: {e}")

    log_file = a.dir / "uploaded.json"
    log = json.loads(log_file.read_text()) if log_file.exists() else {}
    sent = log.setdefault(a.site.rstrip("/"), {})
    count = failed = 0
    try:
        for folder in folders:
            slug = folder.name
            try:
                game = api.call("GET", "/games/" + urllib.parse.quote(slug))
            except (ApiError, OSError) as e:
                print(f"{slug}: {e}")
                failed += 1
                continue
            todo = []
            if not game["box_shot"]:
                todo += [("box", p) for p in pictures(folder, "box.*")[:1]]
            ours = {i for f, i in sent.items() if f.startswith(slug + "/")}
            if all(s["id"] in ours for s in game["screenshots"]):
                todo += [("screenshot", p) for p in pictures(folder, "shot-*")]
            todo = [(k, p) for k, p in todo if f"{slug}/{p.name}" not in sent]
            if not todo:
                print(f"{slug}: nothing to do")
            for kind, path in todo:
                if a.dry_run:
                    print(f"{slug}: would send {path.name} as {kind}")
                    count += 1
                    continue
                try:
                    info = api.call("POST", f"/games/{urllib.parse.quote(slug)}/images?kind={kind}",
                                    path.read_bytes(), "application/octet-stream")
                except (ApiError, OSError) as e:
                    print(f"{slug}: {path.name}: {e}")
                    failed += 1
                    if isinstance(e, ApiError) and e.status in (401, 403):
                        sys.exit("not allowed; stopping")
                    continue
                sent[f"{slug}/{path.name}"] = info["id"]
                log_file.write_text(json.dumps(log, indent=1))
                count += 1
                print(f"{slug}: {path.name} -> {info['url']}" + ("" if info["approved"] else " (waits for approval)"))
    finally:
        if api.token:
            try:
                api.call("POST", "/auth/logout")
            except (ApiError, OSError):
                pass
    print(f"{count} pictures {'to send' if a.dry_run else 'sent'}, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
