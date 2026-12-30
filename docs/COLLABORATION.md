# Group editing

File > Multiplayer… lets several people edit one map at once: they build the same map
together, see who is working where, and each keeps their own undo. One of them hosts the map
open in their Tramo; the others join with an address.

## Hosting and joining

* **On the same network:** the host ticks "Others on this network can join" and gives out one
  of the addresses the window lists (`192.168.0.10:27560`; port 27560 unless changed). The
  host's firewall must let the port in.
* **From anywhere:** the host ticks "Others anywhere can join". Tramo starts a free
  Cloudflare quick tunnel (openOMSI's own: `cloudflared` is fetched the first time and checked
  against its published SHA-256) and shows an `https://….trycloudflare.com` address. Nothing
  to set up on the router. The address changes every time.
* **Joining:** type or paste the address and the password. The host's map is copied into
  `maps/<folder>_multiplayer` and opened; a map of the same name you have is left alone.

What the editor makes while you build comes along: junctions, road types, markings and buildings
drawn in Tramo (`Sceneryobjects\openMapper`, `Splines\openMapper`), with their textures. **Mods and
imported models are never sent**: they are somebody's work, so everybody installs their own. When a
map uses something you do not have, Tramo says how much, and the window lists the files.

A file that comes never takes the place of one you had: if you have another road type of the same
name, yours stays and you are told.

## Who may do what

Beside each name in the window is what that person may do: **host**, **edits** or **looks on**.
The host changes it at any time, for one person or, before hosting, for everybody who will
join ("Those who join only look on until I let them edit"). Somebody who looks on sees
everything and can use the chat; an edit of theirs is put back. It is the host's program that
decides, not the guest's.

The host can take somebody out (the cross beside the name). That name cannot join again in
this session; to keep the person from coming back under another one, type a new password there.

The magnifying glass beside a name moves the view to where that person is working. Selecting
something somebody else has selected says so.

## What is shared

As they are made: every tile (objects, roads and splines, ground, paint, water), the global
settings with the tile list, and the groups. Every editor hands out IDCodes from a block of
its own. The others' cursors, names, tools and selections are drawn in the view.

**Not shared yet:** the timetable, the traffic and AI and the descriptions. They stay the
host's: a guest's change of them is put back, with a message. **The host saves the map**; a
guest cannot save during the session, and can save their copy once they leave.

## Two people on one tile

Each edit goes to the host with the versions of the tiles it was made from. When somebody else
changed one of those tiles first, the two edits are joined, and nobody notices: roads, objects,
lamps along a road, the ground point by point and the paint point by point, new tiles, single
map settings and groups each on their own. A road can be carried on from both ends at once.

Only where both changed **the very same thing** does the first one count:

* the same object or road, or one of them deleted it: the second edit is put back as a whole
  and its author told;
* the same points of the ground or the paint: those points stay as the first left them, and
  the rest of the second edit is taken.

Either way a copy of the second edit is kept (see below).

**Undo** puts back one's own work only: the kept steps take the others' changes along. A step
on something that somebody else changed since is dropped from the list.

## Held edits, recovery and broken connections

* **An edit is sent once its gesture ends.** A drag, a brush stroke or a road being drawn is
  one history step, open until it ends; while it is open, what the others did is read and
  held, and put in once it ends (put in its middle it would end the step while the tool still
  holds its starting state). Cursors, the list of people and the chat come in at once. At most
  4096 messages or 512 MiB are held this way; beyond that the session ends with a message and
  the map stays open.
* **Conflicting local work is kept.** Before the host's state replaces local work it
  conflicts with, that work is written to a recovery file in the map's `openMapper/conflicts`
  folder (512 MiB at most). If it cannot be written, the session ends and the local work stays
  open. After leaving, File > Multiplayer > Recover a conflicting edit… puts a copy back into
  the open map as one undoable edit; it does not save the map nor send the edit to the session
  left. The folder is not emptied by itself.
* **Queues are bounded.** The editor sends one edit at a time; its cursor is not queued (only
  the latest goes). A send queue that still fills (a stalled connection) closes the connection
  rather than blocking the window or dropping an edit unseen.
* **A guest whose connection breaks gets back in by itself.** It tries for ten minutes; go on
  working meanwhile: what you did is sent once you are back, joined with what the others did,
  and only the tiles that changed are fetched. You come back as the same person, with the same
  colour and the same rights. If the host has ended the session, it says so and the map stays
  open, to be saved as a copy.

## Security: what to know before hosting

* **Whoever edits can change the whole map**, everything listed above, and whoever joins gets a
  copy of it, those who only look on too. Give the password only to people you would give the
  map. If you do not know them well, let them look on first.
* **A password is needed.** Hosting without one is a choice the window asks you to confirm,
  only possible on the local network, never through the tunnel. Over the internet the password
  must have at least 8 letters.
* **On the local network the connection is not encrypted.** Somebody who can listen in on it
  sees the map and its edits. The password itself is never sent: the host sends a fresh nonce
  with a salt and a work factor; the guest answers with an HMAC of the nonce under a key
  derived from the password with PBKDF2-HMAC-SHA256 (200,000 rounds). Somebody who catches a
  nonce and its answer can still try passwords on their own computer, though each try costs
  them the whole derivation: **a long password is what keeps it out of reach.** Use the tunnel
  when the network is not yours.
* **Through the tunnel** the connection is encrypted (HTTPS to Cloudflare, Cloudflare to the
  host's `cloudflared`). Cloudflare carries the traffic. The address is public: anybody who
  has it can try to join, so the password matters most here.

## Limits of a host

A host takes nothing unbounded from whoever reaches its port:

| What | Limit |
|---|---|
| People in a session | 16 (the host's own editor counted) |
| Connections still in their handshake | 8 at once; more are closed at once |
| A handshake | 10 seconds in all |
| Wrong passwords | checked one at a time; after each the next waits 250 ms, doubling up to 4 s (forgotten after a minute without one); a wrong one ends the connection |
| One message from a guest | 64 MiB (unpacked) |
| One edit | 4096 tiles and other parts |
| What the host holds | 512 MiB and 4096 parts more than the map it started with |
| Where new tiles may lie | within 32 tiles of the map's tiles at the start |
| A guest that stops reading | let go once 256 messages wait for it |
| Files made for the map | 24 MiB each, 256 MiB and 20,000 in all; plain names and picture, mesh and object files only, below the two `openMapper` folders |
| Replaced versions kept for joining edits | 64 MiB (an edit made from an older one is put back) |
| A guest not heard from | gone after 45 seconds |

An edit beyond these is turned down whole and its author told why. Each edit sends whole tiles:
painting on tiles with many layers through the tunnel can be slow.

## Not done yet

* The timetable, the traffic, the descriptions and chrono patches are not edited together yet.
* If the host's program closes, the session ends for everybody: nobody takes over.
* Projects that stay hosted while nobody's Tramo is open are not there.
* How it behaves on Windows and macOS, and through a real tunnel, still needs testing by hand.
