---
name: almanac-game-images
description: Find box art and screenshots for games on the live almanac (almanac.rust-dos.com) that have none, and upload them as staff. Use when asked to add, find or fill in missing game pictures, box shots or screenshots.
---

# Pictures for games that have none

Work in the repository root. Pictures go to `game-images/` (ignored by git: they are
other people's copyright). `S=.claude/skills/almanac-game-images/scripts`, and `T` is
a temporary folder. Needs python3 with `requests` and `Pillow`; upload.py needs neither.

1. **List the games**: `python3 $S/scan.py $T/missing.json`. Only games with neither
   a box shot nor screenshots; it names those that lack just the box.
2. **Get LaunchBox's dump** (about 115 MB, no key):
   `curl -L -o $T/Metadata.zip https://gamesdb.launchbox-app.com/Metadata.zip`
3. **Match**: `python3 $S/match.py $T/missing.json $T/Metadata.zip` prints candidates
   with their database ids. It takes about a minute.
4. **Pick by hand** into `game-images/picks.json`; replace the last batch's picks:
   `{"slug": {"box": [id or URL, ...], "shots": [id or URL, ...]}}`.
   For `box` the first that works is taken, for `shots` up to 4 from all.
   - Compare year, publisher and platform, never the name alone.
   - Platform: `win16` is "Windows 3.X", `win32` "Windows", `dos` "MS-DOS". The Windows
     3.X entry often has the screenshots when the Windows one has only the box.
   - Leave out a picture of another game or platform. None is better than a wrong one.
5. **Fill gaps** with URLs, below.
6. **Fetch**: `python3 -I $S/fetch.py game-images/picks.json $T/Metadata.zip game-images`.
   Files already there stay, so delete a game's files to fetch them again.
   `sources.json` records where each came from.
7. **Look at every picture** in contact sheets (ImageMagick):
   `montage -label '%d %t' game-images/*/*.* -thumbnail 150x130 -geometry +3+3 -tile 12x $T/sheet.jpg`,
   in parts of about 100. Remove wrong ones from both the folder and picks.json.
8. **Upload**: `python3 $S/upload.py --dry-run`, then the user runs
   `python3 $S/upload.py` in their own terminal: it asks for the staff user and
   password. Never ask for the password in the chat. It skips what the site has
   already and can be run again; `--only SLUG` does single games, `--site` another server.
   Before a new batch, empty `game-images/` except `uploaded.json` (ask first).

## Sources for gaps

- **MyAbandonware**: robots.txt forbids `/search` but allows game pages. Find the page in
  `https://www.myabandonware.com/games.xml.gz`, take `/media/screenshots/...` from it
  (not `thumbs/` or `webp/`). Mostly screenshots. Check the year in its meta description.
- **archive.org**: `advancedsearch.php?q=title:(...)&output=json`, then `/metadata/<id>`
  for scans of the box. Often only the disc: that is no box art.
- **Gamepressure** (`cdn.gracza.pl/galeria/gry13/`): small covers. The page also shows
  other games' covers, so look at each.
- Wikipedia's page image, Home of the Underdogs, RAWG, GameWatcher, fan wikis.
- **Not MobyGames**: its robots.txt forbids it and it blocks scripts.

## Traps met so far

- Same name, other game: Infestation (1990 Psygnosis / 2000 Frontier), Delta Force
  (1998 / 2024), Space Empires II (LaunchBox has the board game's box).
- LaunchBox puts a year in some names, "Delta Force (1998)"; match.py knows that.
- Titles differ: EcoQuest 2 is "Lost Secret of the Rainforest", Rockman KSC is the
  Korean Mega Man Legends for PC, Risk (win16) is "The Computer Edition of Risk", APBA
  Baseball is "APBA presents: Baseball for Windows". match.py misses these: search the
  dump for a part of the name.
- LaunchBox's "Box - Front" can be a title screen (Comet Busters!) or a budget
  re-release (Theme Park World): look, and pick another cover by URL.
- Shareware often had no box. Screenshots alone are fine.
- Nothing usable found in December 2026 for: nfl-football (Konami, win16), air-command
  (1996), taran-im-abenteuerland (win16), bugfixed.
