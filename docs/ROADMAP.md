# What is left to do

Tramo opens, edits and saves whole OMSI 2 maps. This is what keeps 0.4 from being finished.

* **Android**: the app is built and its touch controls were tried with scripted fingers on a
  computer, but nobody has run it on a phone yet. A bus stop's name or a password typed with an
  on-screen keyboard is the first thing to look at. The system's own file picker is not used:
  files come from `openOMSI/Tramo/in` and go to `openOMSI/Tramo/out`.
* **Group editing**: the timetable, the traffic and the descriptions belong to the host. Sending
  the mods a guest lacks is not planned here: a map's host cannot decide that for the authors.
* **Easy mode**: a line with its trips and times still needs the Advanced mode.
* **Memory**: textures are compressed on the graphics card; models still take what they did in openMapper.
* **Packages**: signed and notarised macOS and Windows builds.
* **Languages**: the texts read through by a native speaker of each.
