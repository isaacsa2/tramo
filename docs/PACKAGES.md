# Map packages

**File > Export map for sharing…** makes a zip laid out like OMSI 2. This page says what goes
into it, and how a server or a site can tell whether a map may be passed on.

## What goes in

- The map: the files of the tiles it has, its timetable, texts and pictures. Backups, saved
  games, tiles taken off the map and Tramo's own files stay behind.
- Of the content folder, the objects and roads the map names, and what those use: models,
  pictures (also for winter, night and PBR), sounds and scripts. Where a script may put a
  picture's name together, every picture near the object goes along.
- Vehicles and people as whole folders.
- The papers beside them (readme, licence, `openomsi-share.txt`).

## Whose word counts

Each mod folder (`Sceneryobjects\Name`, `Splines\Name`, …) is judged by the rule openOMSI has
for sharing mods between a server and its players. It goes along when its author allows it in
an `openomsi-share.txt`:

```
share  = yes
author = Name
link   = https://example.org
```

It never does when it holds a protected model, a file of a paid add-on or of OMSI 2, when it is
marked `noshare`, or when its publisher keeps it. What stays out is named in the readme, so that
players know what to install.

Ticking "I made this" in the export window writes that file into the folder. A file that is
there already is not changed: if it says no, it stays no.

## Checking a package

**File > Check a map package…**, or without a window:

```
tramo --check-package map.zip
```

It ends with 0 when the package may be passed on, 1 when not, 2 when it cannot be read. A
package passes when

- it holds exactly one map, and the map's author allows it;
- every folder in it may be shared;
- nothing was changed, added or removed since the export;
- it holds no program and nothing outside the places OMSI has.

Scripts are listed, for somebody to read them.

What the check cannot know: whether the person who wrote `share = yes` is the author. And it
only knows the paid add-ons installed on the computer it runs on.

The list in the package is not signed: somebody who changes the package can write a new list
too. Whoever approves a map keeps the SHA-256 of the zip (the window and the command show it) and
compares it with that of the file being shared.

## tramo-package.json

At the top of the zip:

| Field | |
|---|---|
| `format` | 1 |
| `name`, `map`, `made_with` | the map's name and folder, the version of Tramo |
| `folders` | the folders in the package, with author and link |
| `left_out` | the mods the map uses that stayed out |
| `needs`, `paid_addons`, `missing` | what players need besides; files that were not found |
| `files` | path (lower case, `/`), size and SHA-256 of each file |
