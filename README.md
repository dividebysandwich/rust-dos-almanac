# Rust-DOS Almanac

Game compatibility reports and recommended settings for the
[Rust-DOS](https://rust-dos.com/) emulator: a web UI styled like
rust-dos.com's Turbo Vision desktop, and a JSON API Rust-DOS can query.

- Anyone can add games, versions (identified by file names + CRC32/MD5/SHA-1,
  or Rust-DOS's RetroAchievements archive MD5) and reports: a stoplight rating
  (green, yellow or red) plus the Rust-DOS settings they used.
- Each setting is recommended by **mode**, not average. Green reports count 1,
  yellow 0.5 and red 0. Ties go to the newest green report, then to the value
  nearest the median.
- A report can hold the player's gamepad mapping for the game. A game has one
  recommended mapping, taken whole from one report.
- A report can hold the two speeds the player tried the game at. A game's
  speed range is the medians of the green reports', or of the yellow ones'
  where no green one has a range.
- A report can say how the player plays the game with a finger on a
  touchscreen. A game has what most green reports say, or most yellow ones
  where no green one says anything.
- Games have a box shot and screenshots. Anyone can upload them; one from
  somebody who isn't staff shows once a moderator has approved it.
- A statistics page (`/stats`) shows how many games run well, by platform
  and era, and which settings they need. It is counted from the public reports
  and kept in memory until a game, version, report or blessing changes, for
  10 minutes at most.
- Moderators and admins can edit or hide anything, write experience
  descriptions, and **bless** one report per game + version, which then
  overrides the consensus.
- Anonymous writes are rate limited per client address.
- DOS programs and Windows 3.1/95/98 programs alike: Rust-DOS runs Windows
  programs on its built-in Windows. Each version has a platform (`dos`,
  `win16`, `win32`, or none if unknown), and a Windows version is
  recommended `builtin_windows=true` unless reports or a blessing set
  `builtin_windows` themselves.

Stack: Leptos 0.8 (SSR + hydration), Axum 0.8, SeaORM 2 on SQLite (MariaDB
works via `DATABASE_URL=mysql://…`).

## Running

```sh
cargo install cargo-leptos
rustup target add wasm32-unknown-unknown

# Create the first admin (the password is prompted for, or read from stdin).
cargo run --features ssr -- create-user admin --role admin

cargo leptos watch        # development, http://127.0.0.1:3000
cargo leptos build --release
```

The release build is `target/release/rust-dos-almanac` and the static site is
`target/site`. In production, set:

| Variable | Meaning |
|---|---|
| `DATABASE_URL` | Default `sqlite://almanac.db?mode=rwc` |
| `ALMANAC_IMAGE_DIR` | Folder for uploaded pictures, default `images` in the working directory. Made if missing; the server must be able to write to it. |
| `LEPTOS_SITE_ADDR` | Address to listen on, e.g. `127.0.0.1:3000` |
| `LEPTOS_SITE_ROOT` | Path to the `site` directory |
| `LEPTOS_OUTPUT_NAME` | `rust-dos-almanac` |
| `ALMANAC_SECRET` | Key for hashing client addresses. If unset, one is generated and stored in the DB. |
| `ALMANAC_TRUSTED_PROXIES` | CIDRs allowed to set `CF-Connecting-IP`. Default: Cloudflare's ranges. Add `127.0.0.1/32` when `cloudflared` runs on the same host. |
| `ALMANAC_SECURE_COOKIES` | `true` (default); `false` only for plain-HTTP development |
| `ALMANAC_WRITE_BURST`, `ALMANAC_WRITE_REFILL_SECS`, `ALMANAC_WRITES_PER_DAY`, `ALMANAC_READS_PER_MINUTE`, `ALMANAC_LOGIN_BURST` | Rate limits (5, 360 s, 40, 120, 5) |

`CF-Connecting-IP` is only believed when the TCP peer is a trusted proxy.
Otherwise, anyone reaching the server directly could fake an address and dodge
the limits. Client addresses are never stored, only an HMAC pseudonym, which
lets moderators hide everything from one source.

Other commands: `migrate`, `set-password <user>`. `migrate --dry-run` lists
what the migration to chosen settings would change in the stored reports,
with what each keeps and what is taken out. It opens the database for
reading only, so it can run beside the server that is to be updated. It
stops with an error if the database lacks an earlier migration.

## API (`/api/v1`)

| Method & path | Who | |
|---|---|---|
| `GET /schema` | all | Known settings, allowed values and form groups; `version` bumps when they change (2 added `win32_depth`, 3 `fps_cap`, 4 `win32_desktop`, `win32_locale`, `adlibgold`, `svga_toadforce` and `fps_cap=auto`, 5 `opl=auto`, `opl=dualopl2`, `sbtype=sbpro1` and `sbtype=gb`, 6 `renderer`, 7 `cd_pregap`, 8 `win32_locale` `ja-JP`, `zh-CN`, `ko-KR` and `zh-TW`, 9 `win32_depth` `24` and `32`, 10 `cd_speed`, 11 `win32=auto`, 12 the Windows settings' new names and `windows_shims`, 13 `window_timers`, 14 `reelmagic`, 15 `extra_vesa_modes` and `vesa_memory`) |
| `GET /games?q=&platform=all\|dos\|windows&page=` | all | Search name, aliases and slug; `platform` keeps games with a version of that platform |
| `POST /games/lookup` | all | `{"ra_md5": "…", "files": [{"name", "size", "crc32", "md5", "sha1"}]}` → matching versions with their `platform`, best first |
| `GET /games/{slug}` | all | Game, versions, files, rating counts |
| `GET /games/{slug}/config?version=&format=json\|ini` | all | Recommended settings; `ini` is a fragment for `rust-dos.conf`. A setting with `"implied": true` comes from the platform, not reports. JSON also has `notes`: the blessed report's notes, or those of the reports the consensus came from (red ones too), newest first, at most 10; `launch`, how Rust-DOS starts the game (below); `gamepad`, the lines of its gamepad mapping, or `null`; `speed_range`, or `null`; and `touch`, or `null` |
| `GET /games/{slug}/reports` | all | |
| `POST /games`, `POST /games/{slug}/versions`, `POST /reports` | all, rate limited | |
| `POST /games/{slug}/images?kind=box\|screenshot` | all, rate limited | The body is the picture's file (below) |
| `PATCH /images/{id}`, `DELETE /images/{id}`, `GET /moderation/images` | staff | `{"approved": true}` shows a picture, `false` hides it; deleting is for good; the pictures waiting for approval |
| `PATCH /games/{slug}`, `PATCH /versions/{id}` | staff, or the adder's `key` | Edit; staff may also `{"hidden": true}` |
| `PATCH /reports/{id}` | staff | Edit, or `{"hidden": true}` |
| `POST /reports/{id}/bless`, `DELETE /games/{slug}/blessing?version=` | staff | |
| `GET /moderation/reports`, `POST /moderation/hide-source`, `GET /moderation/log` | staff | |
| `POST /auth/login` → `{"token"}`, then `Authorization: Bearer <token>` | | |
| `GET/POST /users`, `PATCH /users/{id}` | admin | |

`POST /reports` takes `game`, `version_id`, `rating`, `settings`,
`rust_dos_version`, and optionally:

- `notes`: the player's own words, shown with the report (2000 characters).
- `key`: a secret of the sender's, 16 to 64 letters, digits and dashes, such
  as the UUID of the Rust-DOS game profile it comes from. A report with a key
  replaces the one sent with the same key on the same game before, and the
  answer says `"replaced": true`. A key keeps a report on each game, as one
  profile (a Windows 98 image, say) can run several. A report staff blessed is left as it
  is, and the key moves to a new report; a hidden one stays hidden. Only the
  key's SHA-256 is stored, and it is never shown.
- `year`, `publisher`: fill in what the game lacks. A game added with
  `POST /games` and a `key` takes its adder's corrections from reports with
  the same key, until staff edit it.
- `chosen_only`: `true` says that `settings` are those somebody chose, and
  that every other setting was at Rust-DOS's default. Such a report votes
  for leaving out what it leaves out (below).
- `game_fixes`: the names of the Rust-DOS game fixes that applied in the
  run (`["nfl-football-win31-ticks"]`), at most 32, each lower-case
  letters, digits and dashes. Reports return them sorted, and the game's
  page shows them with the report. They are information: a
  recommendation never sets them. Staff replace the list with
  `PATCH /reports/{id}` and `game_fixes` (`[]` clears it).
- `gamepad`: the lines of the profile's `[gamepad]` section, such as
  `["x=space Jump", "start=esc Menu", "l=wheel", "wheel_1=1 Fists"]`, for a
  mapping that the player made for the game. Each input is named once: the
  gamepad's 24 inputs, `wheel_1` to `wheel_16`, `mousewheelup`,
  `mousewheeldown`, and the speeds `padmousespeed`, `mousespeed` and
  `mousexfactor` (10 to 1000 percent). A line has up to four of Rust-DOS's
  names for the PC's keys and the mouse's and joystick's actions
  (`src/gamepad.rs`), then up to 40 letters, digits and other characters of
  a PC's keyboard that say what they do. A mapping has at most 48 lines of
  160 characters and 4096 characters in all. One wrong line refuses the
  report (422). Reports return the lines in one order, with one name for
  each key and action, and a report that a key replaces takes the new
  mapping or none. Staff replace it with `PATCH /reports/{id}` and
  `gamepad` (`[]` clears it).
- `speed_range`: `{"minimum": 10000, "ideal": 60000}`, the lowest speed at
  which the game was worth playing and the one at which it ran as it should,
  for a player who played it at both. Both are whole numbers from 100 to
  2000000, and the minimum is no more than the ideal. `settings` has
  `cycles=auto` beside it, or no `cycles`. Anything else is refused (422).
  Staff replace it with `PATCH /reports/{id}` and `speed_range` (`null`
  clears it).
- `touch`: `{"direct_touch": "on", "touch_hold": "right"}`, how the player
  plays the game with a finger on a touchscreen. `direct_touch` is `off` (a
  finger moves the pointer, as on a trackpad), `on` (the pointer goes where
  they tap) or `hidden` (as `on`, without Rust-DOS's own pointer).
  `touch_hold` is what a long press does, `left` or `right`, and counts only
  beside `on` or `hidden`. A key or a value that the almanac doesn't know is
  left out and the rest is kept, so that a newer Rust-DOS can send more.
  Staff replace the whole of it with `PATCH /reports/{id}` and `touch`
  (`null` clears it). There it needs a `direct_touch` that the almanac knows,
  else it is refused (422).

`GET /games/{slug}/config` answers with one mapping as `gamepad`, the same
kind of list, from the reports for all versions of the game: a blessed
report's, else the one of the green reports that presses the same in most of
them, with the words of the newest. Of several blessed ones, the one for the
version asked about goes first, then the one for the whole game, then the
newest blessing's. Of green ones that tie, the newest wins. Lines of two
reports are never mixed. Without a mapping it is `null`. It isn't in the
`ini`, which is for `rust-dos.conf`: a mapping goes in a game's profile.
Rust-DOS checks it again, asks the player, and never puts it over a
`[gamepad]` section of the player's own.

Its `speed_range` is the blessed report's, else the median minimum and the
median ideal of the green reports' ranges: of the version's, if it has three
or more, else of all. Where no green report of the game has a range, the
yellow ones' count in the same way. Where the count is even, the lower of
the middle two counts, so each is a speed that somebody played at. It is
`null` without any, and where the settings recommend another speed than
`cycles=auto`. It is a field of its own and not in the `ini`, since a
Rust-DOS before speed ranges can't read `cycles=auto 10000-60000`.

Its `touch` is a blessed report's, chosen among several as the mapping's is.
Else the green reports for all versions count: whether most of them tap, then
which pointer and which long press most of those that tap have, where a
report without a long press counts for leaving it out. Where no green report
has touch settings, the yellow ones count in the same way. Of two that tie,
the newest counts. It isn't in the `ini`: it goes in a game's profile,
and counts only on a device with a touchscreen.

`POST /games` and `POST /games/{slug}/versions` take a `key` too (a
`version` in `POST /games` takes the game's unless it has its own). With
it, the adder corrects what they added, in the API or on the game's page:
`PATCH /games/{slug}` with `key` and `name`, `year`, `publisher` or
`aliases`, and `PATCH /versions/{id}` with `key` and `label`, `platform`,
`files` (each with a hash), `ra_md5` or `launch`. Such an edit spends from
the write budget and shows in the moderation log as `owner-edit`. Once
staff edit the game or version, the key no longer does; a wrong key gets
403.

`POST /games` for a name that is taken answers 409 with the existing
game's slug as `game`, to report on it or add a version to it instead.

The report and new game forms take a game profile, chosen as a file or
pasted, and fill themselves in from it, in the browser
(`model::parse_config`). A line with `default` fills in nothing, and nor
do the gamepad mapping and the touch settings of a profile that came with a
game or in a package (`source` or `checked` in `[game]`): they may not be the
player's. The file
itself is never sent.

Report settings are `{"emulator": {"cpu": "486", "memsize": "16"}, "sound": {"sbtype": "sb16"}}`.
They are validated against the values Rust-DOS accepts (`src/settings_schema.rs`)
and normalised (`586` → `pentium`, `0x220` → `220`, `on` → `true`).
`[drives]`, `[autoexec]` and file paths are deliberately not accepted. A
value that is empty or `default` is left out.

A recommendation names the settings that a game needs. For one it leaves
out, Rust-DOS uses the player's own configuration, or its default. For each
setting, a report with `chosen_only` that doesn't name it votes for nothing,
and where nothing wins, or ties without a newer green report for a value,
the setting is left out. A report without `chosen_only`, such as one from
the website, has no vote on what it leaves out.

Rust-DOS up to 1.11.0 sends every setting it knows, chosen or not. When a
report names all those its version knows, the values that are that version's
defaults are taken out, and it gets `chosen_only` (`migration/src/unchosen.rs`
has the defaults of each version). A build made after a release still says
that release's version: of the settings that came later, it loses those at
their default too. The values taken out stay in the table
`report_defaults`, also when staff edit the report, but for the settings
that the edit names. A migration did the same for the reports stored
before, and undoing it (`migrate --undo`) puts them
back. That takes back the migrations after it too, so the reports lose their
gamepad mappings, speed ranges and touch settings, and the games their
pictures (the files stay in the folder).

Pictures are PNG, JPEG, WebP or GIF files of at most 8 MB and 6000 pixels a
side. The server decodes each and writes it anew, at most 1600 pixels a side
and without its metadata, with a thumbnail of at most 320, and keeps both
as files in `ALMANAC_IMAGE_DIR`: `<id / 1000>/<id>.png` or `.jpg`, and
`<id>-thumb` beside it. A file that doesn't decode as a picture is refused
(422) and never stored. The database has only what they are, so back up the
folder with it. `GET /games` answers with `box_shot`, and `GET /games/{slug}` with `box_shot` and
`screenshots`: `url` and `thumb_url` (`/images/{id}`, `/images/{id}/thumb`),
`width` and `height`. A game shows one box shot and up to 24 screenshots.
Approving another box shot puts the one before back among those that wait. At
most 12 pictures of a game wait for approval, and 300 in all; more get 409.

Versions keep how Rust-DOS starts them, for its `[launch]` section: the
DOS paths of the game's program and of its installer, a kind, and notes.
`VersionInfo` (in `GET /games/{slug}`, and the answer of
`POST /games/{slug}/versions` and `PATCH /versions/{id}`) carries it as
`launch`, `null` when no field is set:

```json
"launch": {
  "game": "C:\\PROGRA~1\\MICROS~1\\MONSTE~1\\MONSTER.EXE",
  "installer": "D:\\SETUP.EXE",
  "kind": "structured",
  "notes": null
}
```

- `kind` is `structured` when `[launch]` with the two paths starts the
  game (`game` is then required), `custom` when the game needs more, such
  as its CD's menu program or a `SET` (`notes` then says what, for a
  person to write the `[autoexec]` from), or `null` when nobody said.
- A path is read as Rust-DOS reads it: a drive letter, `:\`, then the
  path; `/` read as `\`; stored in upper case. Whitespace, a `\` at the
  end and the characters `*?"<>|,;=+[]:` after the drive are refused, as
  Rust-DOS refuses them, and so are paths longer than 260 characters or
  with characters outside printable ASCII. Long names are written as
  their 8.3 short names (`PROGRA~1`). With an installer, `game` needs its
  extension, which Rust-DOS's install test needs. Notes are at most 2000
  characters. A value that fails is refused with the reason (422).
- `POST /games` (`version`), `POST /games/{slug}/versions` and
  `PATCH /versions/{id}` take `launch`, under the rules for the version's
  other fields. In a patch, it replaces the whole launch, and `null`
  clears it.
- `POST /reports` takes `launch` too: the `[launch]` of the profile the
  report comes from, so `kind` is `structured` (missing reads as
  `structured`), `game` is required, and `custom` or notes are refused.
  It fills in the launch of the report's version when that has none;
  once the version has one, only staff and its adder change it. The
  report keeps its own copy, which only staff see, and the moderation
  queue shows it beside the version's when the two differ.
- `GET /games/{slug}/config` answers with `launch` and
  `launch_version_id`: with `?version=`, that version's launch and its
  id; without, the launch every visible version that has one agrees on,
  with `null` as the id, or `null` for both when the versions differ.
  `format=ini`, and the JSON's `ini`, end with a `[launch]` section with
  `game=` and `installer=` for a structured launch, or with the notes as
  `#` lines for a custom one.

The almanac keeps no commands, only these paths and notes: Rust-DOS
writes the commands itself, so an entry can't run anything but the
game's own installer and program.

Versions take `"platform": "dos" | "win16" | "win32"` in `POST /games`
(`version`), `POST /games/{slug}/versions` and `PATCH /versions/{id}`
(`null` clears it). Windows settings are `emulator.builtin_windows`
(`auto`, Rust-DOS's default, starts the built-in Windows when DOS loads a
Windows program; `true` always; `false` never; `on`, `yes` and `1` are
taken as `true`, and `off`, `no` and `0` as `false`), `windows_version`
(`95`, `98`, `98se`), `windows_color_depth` (`auto`, `8`, `16`, `24`,
`32`), `windows_resolution` (`640x480`, `800x600`, `1024x768`),
`windows_locale` (the built-in Windows' system locales, such as `en-US` or
`ru-RU`), `windows_shims` (`none`, `win31`, `win32s`) and `window_timers`
(`win98`, where a window timer comes every 55 ms at most, as on Windows
98; `fast`, up to 100 times a second, as in Rust-DOS 1.11 and before and
by default in 1.11.1). Rust-DOS's `windows_dll_folder`, `windows_replaced_dlls`
and `windows_call_log`, and a profile's `[game] windows=` and `[install]`,
are host or launch matters and are not accepted.

Rust-DOS 1.11.0 renamed these settings: before, they were `win32`,
`win32_version`, `win32_depth`, `win32_desktop`, `win32_locale` and
`win32_shims`. Reports and pasted profiles may carry the old names, which
are stored as the new ones; given under both, the new name wins. A client
whose `User-Agent` is `rust-dos/x.y.z` with a version before 1.11.0 reads
only the old names, so the answers of `GET /games/{slug}/config` (JSON and
`ini`) and the reports the API gives back carry the old names for it, and
the new ones for every other client. A migration renamed the settings of
the reports stored before.

A Rust-DOS up to 1.11.0 takes a `machine`, `cpu` or `memsize` that a
recommendation doesn't name from the player's own configuration; later ones
take the default. So `GET /games/{slug}/config` names these three at their
default for a client whose version is 1.11.0 or lower, where a report that
counts for the recommendation had them at the default. `cpu` and `memsize`
follow a recommended ToadForce, processor or `builtin_windows=true`, with
Rust-DOS 1.11.1's defaults. A build made after 1.11.0 that still says
1.11.0 gets them too. The website and all other clients get only what was
chosen. The answer depends on the `User-Agent`, so it has
`Cache-Control: no-store` and `Vary: User-Agent`. If 1.11.1 doesn't take
the default by itself, `LAST_WITHOUT_HARDWARE_DEFAULTS` has to be raised.

`emulator.fps_cap` is Rust-DOS's frame rate cap for whichever card shows the
picture: `auto` (Rust-DOS's default: 60 for a program that doesn't wait for
the display's retrace, none for one that does), `off` (`0` is taken as
`off`) or 10 to 240, as Rust-DOS's parser accepts it. Benchmarks and
timedemos report at most the cap, so `off` is a recommendation of its own. The old
name `voodoo_fps_cap` is accepted in reports and pasted profiles and stored
as `fps_cap`; given under both names, `fps_cap` wins. Recommendations only
ever carry `fps_cap`.

`emulator.renderer` is what draws the 3dfx cards and the ToadForce on the
host: `auto`, `opengl` or `software` (rust-dos#2081). It replaced two
settings, `voodoo_renderer` (`software`, `opengl`) and `toadforce_renderer`
(`auto`, `opengl`, `software`), which reports and pasted profiles may still
carry and which are stored as `renderer`, read as Rust-DOS reads them: one
alone gives its value; both give `software` when both say `software`,
`opengl` when `voodoo_renderer` is `opengl`, and `auto` otherwise;
`voodoo_renderer=opengl` with `toadforce_renderer=software` asks for two
renderers and is rejected, as Rust-DOS rejects it. In a report `renderer`
wins over the old names. In a pasted profile, line order counts, as it does
in Rust-DOS: a `renderer` line overrides the old lines before it, and an old
line after it overrides it for its own card. Recommendations only ever carry
`renderer`. Rust-DOS releases without it in `KEYS` neither send it nor
apply it.

`emulator.cd_pregap` says how CD drives read the first pregap, the two
seconds before sector 0, where the disc image doesn't keep it: `zeros`, as
on a pressed disc and Rust-DOS's default, or `unreadable`, for a disc
whose pregap a drive can't read. Rust-DOS has it as `cd_pregap` in
`[emulator]` and in `KEYS`. A drive's own `-pregap zeros` or `-pregap
unreadable`, on a `[drives]` line or `MOUNT`, wins over the key for that
drive, and a report sends `unreadable` when any drive has `-pregap
unreadable`. A pasted profile gives `cd_pregap` the same way: from each
drive's last line, as in Rust-DOS, `unreadable` if any drive has it, over
an `[emulator]` line too, and otherwise the `[emulator]` line. The almanac
takes only the option, never the drive line. The `ini` download gives it
as a `cd_pregap` line in `[emulator]`.

`emulator.cd_speed` is how fast CD-ROM drives read (rust-dos#3725): `max`,
Rust-DOS's default, where a read takes no time, or the speed of a real
drive from `1x` to `72x`. Rust-DOS takes `maximum` for `max`, and a speed
without its `x` (`2`); the almanac stores `max` or `2x`. It is for a game
that paces itself by its reads, such as a Windows 3.1 title whose opening
shows each picture while it reads the next from the disc, and flashes past
at `max`. The form offers `max` and every speed, and when reports tie, the
speed nearest the median wins, as for other numbers.

`emulator.reelmagic` puts Sigma Designs' ReelMagic in the machine
(rust-dos#5670), the MPEG-1 card for DOS games that came in a version for
it, such as Return to Zork and The Horde: `true`, or `false`, Rust-DOS's
default. The usual versions of these games don't use the card.

`emulator.extra_vesa_modes` is which VESA modes larger than 1024x768 DOS
programs find: `auto`, Rust-DOS's default (1280x1024 and 1600x1200 on the
Super VGA), `none`, for a game that stumbles over a longer list of modes,
or up to 16 sizes from 320x200 to 4096x4096 with commas between them, such
as `1920x1080`, or `1280x720x16` with one of the depths 8, 15, 16 and 32
(24 is stored as 32). Sizes come beside those of `auto`, or alone with
`none` before them. The almanac stores the value as Rust-DOS writes it, and
the form takes any size and suggests the ones in Rust-DOS's menus.
`emulator.vesa_memory` is the megabytes of video memory of the VESA modes:
`auto`, 4, 8, 16, 32 or 64. A number is what every mode has and what a game
is told. With `auto`, Rust-DOS's default, a game is told 4, or more where an
added size needs it, and a mode over 1024x768 on `machine=svga` has room for
three pictures while it is set (64 MB at most), though the game is told less.

Rust-DOS sends those of its almanac keys (`KEYS` in
`rust-dos/src/almanac.rs`) that were chosen with each report, and the
almanac rejects a report with a key or value it doesn't know. A key or value Rust-DOS adds
must be added to `src/settings_schema.rs` before a release that sends it;
`a_current_rust_dos_report_is_accepted` there holds a report as it sends it.
`RUST_DOS_TAKES` in its tests lists, for each key, the values Rust-DOS's
configuration parser takes (aliases too); the tests check that the almanac
takes every one of them and offers none Rust-DOS doesn't. Update it together
with the schema whenever Rust-DOS's parser or `KEYS` change.

## Tests

```sh
cargo test --features ssr
```

## Credits

IBM VGA 8x16 font by VileR, [int10h.org](https://int10h.org/oldschool-pc-fonts/),
CC BY-SA 4.0 (`public/fonts/LICENSE-font.txt`). Look and feel after rust-dos.com.
