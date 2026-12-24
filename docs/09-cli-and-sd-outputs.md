# CLI contract and SD-card output

The CLI is a headless scripting/diagnostic interface to the same core the GUI
uses. There is no implicit GUI startup. `--json` emits versioned event/result
lines on stdout with errors on stderr. The product contract is
`docs/20-appliance-ui.md`.

## Commands

```sh
# read-only: identify a verified ROM and its metadata
johjoh inspect heartgold.nds

# read-only: show the complete install plan (never a partial one)
johjoh plan heartgold.nds --out ./sd

# the one normal operation: one to three ROMs, complete SD tree, fresh runtime
johjoh build heartgold.nds --out ./sd
johjoh build heartgold.nds soulsilver.nds platinum.nds --out ./sd
johjoh build platinum.nds --sd-root E:\\    # mounted SD card root
johjoh build platinum.nds --out ./sd --cheats   # add the cheat scripts and menu
johjoh build platinum.nds --out ./sd --cheat fast_text=on --cheat exp_rate.percent=300

# read-only re-check and diagnostics
johjoh verify ./sd
johjoh bundle
johjoh render-title heartgold.nds --out ./private-debug/  # private ROM art!
johjoh render-banner platinum.nds --out ./private-debug/
johjoh release latest
johjoh release fetch --game platinum        # diagnostic/cache only
```

`build` accepts `--out DIR` or `--sd-root DIR`, plus `--overwrite-generated`,
`--dry-run`, `--cheats`, `--cheat NAME[.SETTING]=VALUE` and the developer-only
`--title-image PNG`. `plan` takes `--cheats` and `--cheat` too. `build` has **no** mode
flags: no `--art`, `--kind`, `--port-release`, `--offline`,
`--refresh-releases` or `--app-3dsx`, and no ROM-free `forwarder` command.
`--json` gives machine-readable output; `--quiet` prints only warnings and
final paths. Release failures exit with code 12.

## Output policy

- Human log: game identity, ROM hash prefix, source size, plain stage text,
  release tag, output paths. Never print internal tool flags or hashes as the
  primary message.
- `--quiet` prints warnings and final paths only. `--json` prints versioned
  event lines to stdout and structured errors to stderr.
- Exit 0 on success; stable typed codes for invalid arguments (2), unsupported
  ROM (3), malformed ROM (4), missing bundle (5), art (6), external tool (7),
  destination conflict (8), verification (9), cancelled (10), I/O (11) and
  release (12).
- Never claim success before read-back verification and commit.
- `--dry-run` verifies and plans but writes nothing and runs no tools.
- `--overwrite-generated` replaces only differing Johjoh-owned files after
  ownership validation; it never deletes saves or unrelated files. The GUI
  asks for this consent in a sheet instead of showing a persistent checkbox.

## SD-card target layout

```text
sd-root/
  3ds/
    kohjoh-gold.3dsx          (downloaded fresh)
    kohjoh-silver.3dsx        (downloaded fresh)
    sinjoh-platinum.3dsx      (downloaded fresh)
    kohjoh/data/
      heartgold.pak  heartgold.manifest.json
      soulsilver.pak soulsilver.manifest.json
    kohjoh/config.txt         (merged: only field_scale is Johjoh's)
    sinjoh/data/
      platinum.pak   platinum.manifest.json
    sinjoh/config.txt         (merged, like Kohjoh's)
    kohjoh/cheats/  sinjoh/cheats/   (only with --cheats)
      cheats.txt              (merged: menu, and what you chose)
      *.lua                   (the bundled scripts)
  cias/
    kohjoh-gold.cia  kohjoh-silver.cia  sinjoh-platinum.cia
  johjoh-build.json
```

Every build produces all five output kinds for each selected game (`.pak`,
manifest, `.3dsx`, CIA and one shared build record). There are no data-only or
CIA-only builds. Each port being installed also gets its display scale set in
`config.txt`. That file is the user's: every other line is kept, a file over
the game's 4096-byte limit is refused, and an edit made during the install
stops it. The CLI always writes the default, 1.25×. The build record merges
with earlier Johjoh records so other games already on the card survive.

## Cheats

`--cheats`, or **Cheats** in the GUI, adds pndse's cheat scripts to each
port being installed. It is off by default, and then Johjoh writes, changes and
deletes nothing in any cheats folder.

A new `cheats.txt` has `menu = on` and everything else off, so the player turns
cheats on in the game. They can also be set up before installing:

- **Choose…** in the GUI opens a window with every cheat, by group. It starts
  from the destination's `cheats.txt`, or the bundled one. With both ports
  loaded, each has its own cheats. Nothing is written until Install.
- `--cheat NAME=on` and `--cheat NAME.SETTING=VALUE` set one value and imply
  `--cheats`. The option can be repeated, and applies to every port being
  installed. An unknown name or a value out of range is refused.

Names, descriptions and allowed values come from the bundled scripts' own
comments and the bundled `cheats.txt`; Johjoh has no list of its own.

An existing `cheats.txt` is the user's: only `menu` and the values the user
changed are written, in place. Everything else stays, comments included, and a
file over the game's 8192-byte limit is refused.

The scripts are ordinary Johjoh files. An identical one is left alone. One that
differs, because the user edited it or an older Johjoh wrote it, needs the
usual consent. If the user edited it, the question says that their changes will
be lost and names it, and so does the result. The hashes in an earlier build
record tell an edited script from an older one; without a record, a script that
differs counts as edited.
Scripts Johjoh doesn't ship, and the `.dat` files cheats save, are never
touched. The build record lists cheat files under `ports`; `verify` compares the
scripts by hash but only checks that `cheats.txt` is there.

## Mounted SD workflow

1. Present the chosen root and planned complete output tree.
2. Refuse files, symlinks/junctions, system roots and source-ROM aliases.
3. Detect existing Johjoh-owned outputs; a differing file requires explicit
   overwrite consent. Never delete `.sav` files or anything in a save folder.
4. Write to a private staging directory on the same filesystem, verify by
   read-back, then commit under a journal with rollback on failure. Files with
   identical bytes are left exactly as they were.
5. Explain on completion that the CIA is a forwarder installed with FBI on a
   Luma3DS console, not a self-contained game.

## Name/path handling

Use edition profiles for stable ASCII output basenames; never derive output
paths from ROM filenames. Avoid case-insensitive collisions on FAT32/exFAT.
Bounded native tools run with argument vectors (never a shell) from a short
ASCII working directory when a path would otherwise be problematic.

## Console runtime note

`hb:ldr` forwarding depends on Luma internals. The installed CIA cannot make a
stock 3DS homebrew-capable, and Johjoh never downloads or flashes console
firmware.
