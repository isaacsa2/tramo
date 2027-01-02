# Measuring how a map opens and runs

With `TRAMO_PROFILE=1` Tramo writes its times to `.openomsi/logs/tramo.log` in your home folder (the run
before is `tramo.previous.log`). Close Tramo first. In PowerShell, with your own two paths:

```powershell
$env:TRAMO_PROFILE="1"; & "C:\Tramo\tramo.exe" "C:\OMSI 2\maps\My map\global.cfg"
```

Leave the camera alone until the picture is complete, wait ten seconds more and close Tramo. Then:

```powershell
Select-String "profile:|frame took|not answered" "$HOME\.openomsi\logs\tramo.log"
```

| Line | What it says |
|---|---|
| `read N tiles: X ms` | reading the map's files |
| `map fully built X ms after opening` | from then until everything in view is there |
| `frame interval` | the time from one frame to the next: 1000 divided by its average is the frames a second, its `max` the longest the window stood still |
| `sync.tiles`, `sync.objects`, `sync.splines`, `sync.cut` | where a frame's time went |

Memory: the `Memory` column of Task Manager's Details page, once the map is complete.

To compare two versions, or two choices of how many tiles are loaded, change that one thing only: same map,
same place of the camera (Tramo opens a map where it was left), same window size, other programs closed.
Measure each twice and take the second run: the first one reads the files from the disk, the second
from the system's cache. `TRAMO_PROFILE=orbit` turns the camera round by itself, for a moving picture that is
the same each time. Frames are not held to the screen's refresh while measuring. In versions up to
0.1.0 `frame interval` stops at 100 ms: take `frame took` from those.
