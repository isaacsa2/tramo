<p align="center"><img alt="Tramo" src="assets/icons/app/tramo-256.png" width="128"></p>
<h1 align="center">Tramo</h1>
<p align="center">A map editor for <a href="https://github.com/openOMSI-org/openOMSI">openOMSI</a> and OMSI 2, on a computer or a phone, alone or with others.</p>

![Easy mode](docs/images/easy.jpg)

Build a map as in a city builder: pick a road, click where it starts and where it ends, and the
junctions build themselves. Or switch to the Advanced mode and work with every panel, on the keys
you know from OMSI's editor or from Blender. It is the same map in both.

> [!IMPORTANT]
> Tramo needs a copy of OMSI 2: maps are built from its content. Its folder is never written to.
> Maps go into openOMSI's content folder, which the game reads first.

> [!WARNING]
> This is an early version. The Android app has not been tried on a real phone yet. Saving keeps
> the last ten versions of a map; keep a copy of one you care about all the same.

## Get it

Packages are on the [Releases](https://github.com/isaacsa2/tramo/releases) page. Betas, for testing, are marked *Pre-release*:

| System | |
| --- | --- |
| Windows 10 / 11 | `-setup.exe`, or the `.zip` to run without installing (x64, ARM64) |
| macOS 11 or later | `.dmg` (Apple silicon, Intel), not with every release. Not notarised: the first time macOS refuses it; allow it in System Settings > Privacy & Security > Open Anyway (macOS 14 and older: right-click it and choose Open) |
| Linux | `.tar.gz` (x64, ARM64), for Ubuntu 22.04, Debian 12 or newer. Needs GTK 3 for the file dialogs |
| Android 8 or later | `.apk` (arm64). Copy your `OMSI 2` folder into `openOMSI` on the phone, where the game looks for it too |

[Your first map](docs/TUTORIAL.md) starts from an empty window and ends with a map to drive.

## What it does

* **Roads**: junctions, traffic lights, crossings, roundabouts, grids of streets, bus bays, rails, bridges and tunnels.
* **Ground**: shaping, slopes, lakes and rivers, painted textures, height maps, LiDAR.
* **Real places**: satellite pictures, terrain heights and OpenStreetMap.
* **Lines**: stops, timetable, tours, depot files, AI traffic, trolleybus wire.
* **Your own things**: models (glTF, FBX, OBJ), materials, road types, map scripts in Lua.
* **Together**: one hosts, the others join, and the host decides who edits. See [docs/COLLABORATION.md](docs/COLLABORATION.md).
* **Checks**: what would go wrong in the game is listed before you drive, and `F5` starts it.

Everything is in [docs/FEATURES.md](docs/FEATURES.md); the changes are in the [changelog](CHANGELOG.md).

![Advanced mode](docs/images/advanced.jpg)

## Build it

```bash
cargo run --release
```

Linux needs `libgtk-3-dev`, `libxkbcommon-dev` and `libwayland-dev`. The `tools/package-*` scripts
make the packages; `tools/package-android.sh` needs the Android SDK, its NDK and a JDK. Releases
are made as [docs/VERSIONING.md](docs/VERSIONING.md) says: a beta first, then the stable one.

Tramo is written in Rust with wgpu and egui, and reads and builds content with openOMSI's own
crates, so what you see is what the game makes of the same files. `tramo path/to/global.cfg` opens
a map straight away.

## Where it comes from

Tramo is made from [openMapper](https://github.com/turbo-devv/openMapper) by turbo-devv and its
contributors, who wrote most of it. Maps made with it open as they are: its
objects and roads stay in their folders, and what is kept beside a map goes on under `Tramo`.

The speed humps and speed limits the map generator takes from OpenStreetMap, and generating a map
again without losing what was done by hand, follow ideas of
[Feditor](https://github.com/FelixAyram/Feditor-OMSI-2) by FelixAyram.

[GNU AGPL v3 only](LICENSE), as openMapper and openOMSI. Copyright (c) 2026 openOMSI contributors
and the authors of openMapper and Tramo. The interface is set in [Inter](https://rsms.me/inter/)
(SIL Open Font License); the icons are Google's [Material Symbols](https://fonts.google.com/icons)
(Apache 2.0).
