# A viewer of your own

A running GPU machine's daemon hands the guest's screen to a viewer over a unix socket, as a ring of buffers and a message for each finished frame. The machine's own screen is one such viewer. This page is for writing another: a program that shows the guest's screen itself, on a GPU of its choosing, while the machine's screen goes on as it was.

## Two sockets

Both are in the machine's run folder: `$XDG_RUNTIME_DIR/guesthouse/run` for the machine in slot 0, and `run-1` to `run-3` for slots 1 to 3.

- `frames.sock` is the viewer's. It has one viewer at a time, and a new one takes the place of the old: connect there and the machine's screen loses its picture.
- `mirror.sock` is a mirror's: a second viewer that gets the same frames as the first, or has them alone when no screen is open. It only watches. It sends the guest nothing, never changes what the guest draws, and nothing ever waits for it. It also has one client at a time, and a new mirror takes the place of the old one.

The daemon serves `mirror.sock` only for a machine that allows a mirror: turn on Allow a Mirror on the Viewer card of its Display tab, or `guesthouse-vm set MACHINE allow-mirror on`, and it counts from the next start. A Windows machine that runs a plugin you let watch the screen serves one too, for that plugin. The daemon is then started with `GUESTHOUSE_MIRROR=1` in its environment. The app also passes its own `GUESTHOUSE_` variables on to the daemons it starts, so starting the app with that set still turns it on for every machine. It's off unless asked for, as a mirror sees the guest's screen without the machine's screen knowing. Both sockets can be opened only by the user the machine runs as.

## Messages

Each message is one `SOCK_SEQPACKET` packet, so a read gets one whole message. All numbers are little-endian. Every packet starts with the same eight bytes:

| Bytes | What |
|---|---|
| 4 | `GHFR` |
| 2 | the protocol's version, 2 today |
| 2 | the kind of message |

The version goes up with any change to a message's bytes, and a packet of another version is refused: the daemon drops a peer whose hello isn't its version, and logs both numbers, and a viewer should do the same with the daemon's first packet. A message with a kind a viewer never asked for doesn't come, so new kinds come without a new version. `linux/frame-socket` and `shared/frames` are the Rust for all of it, and their tests hold the bytes.

What a mirror sends:

| Kind | Message | After the header |
|---|---|---|
| 1 | Hello, first and once | refresh in mHz, `u32` (0 if not known); peak nits, `u32` (0 if not known); a count, `u16`, at most 64; that many formats, each a DRM fourcc `u32` and modifier `u64`; wants memory, `u8`, 0 or 1 |
| 4 | Release | generation `u32`, slot `u32` |
| 6 | Cursor wanted | nothing |

What it gets:

| Kind | Message | After the header |
|---|---|---|
| 2 | Ring | generation `u32`; slots `u32`, 1 to 16; bytes in each slot `u64`. One file descriptor for each slot comes with it. |
| 3 | Frame | generation `u32`, slot `u32`, sequence `u64`, width `u32`, height `u32`, stride `u32`, offset `u64`, fourcc `u32`, modifier `u64`, then the colour as H.273 code points: primaries `u8`, transfer `u8`, matrix `u8`, full range `u8` |
| 5 | Light | only before an HDR frame: generation `u32`, slot `u32`, SDR white in nits `u32`, whether mastering follows `u8`, then eight chromaticities `u16`, max nits `u16`, min in 0.0001 nits `u16`, max content nits `u16`, max frame average nits `u16` |
| 7 | Cursor shape | shape, width, height, pitch, hot spot x, hot spot y and size, each `u32`. One file descriptor comes with it: a sealed file of BGRA pixels with straight alpha, `size` bytes long. |
| 8 | Cursor move | x `i32`, y `i32`, visible `u8`, cursor white in nits `u32` |

The viewer's socket has three more kinds, for explicit sync on the machine's own card (9 to 11). A mirror's frames are whole when they come, so it isn't offered them, and asking changes nothing.

## The rules

- The hello must offer `XR24` with the linear modifier, which is what an SDR Windows desktop is. A mirror that can show HDR adds `XB30`, and gets HDR frames only then.
- With wants memory set, the slots are sealed files in memory (memfds), which can't grow or shrink: map them, or read them at an offset. Ask for that when your screen is on another GPU than the machine's card. Without it, the slots may be dmabufs of the machine's card. When the guest's display driver draws the screen and the viewer wants memory, a mirror that doesn't gets the guest's own buffers on the card. Otherwise, when the two want different kinds, both get memory.
- A frame is in rows, with the linear modifier, unless the viewer takes it in the card's own tiles, as the machine's screen does on NVIDIA. A mirror shares those slots only if its hello offers `XR24` with the same modifier, and `XB30` with it too if it offers `XB30` at all. Otherwise it gets the guest's own buffers, in rows, while the viewer keeps its tiles. The Frame's modifier says which.
- A frame's numbers can come from the guest. Check that the picture lies inside its slot, as `Descriptor::fits` does, before touching the buffer.
- A frame's slot is yours from its Frame until your Release, and nothing writes it meanwhile. A mirror holds one slot at most: until it gives one back it gets no frame, and then it gets the newest frame there is, never one it has had. So copy the picture out and release at once, or hold it while it's on show and miss the frames in between.
- A new Ring has a new generation, and new descriptors for its slots. They can be the same memory as the old ring's, as the guest's display driver's slots are. So the frame in hand stays yours until you release it with its own generation, as you would without the new Ring: nothing writes its slot meanwhile, and a mirror gets no frame of the new ring until then. Close the old descriptors once nothing shows them.
- A mirror gets a new Ring when the viewer comes or goes, as each of them gets buffers of its own, and when the screen changes size or the guest's display driver starts over.
- A mirror's frames are the viewer's frames. When the viewer draws the cursor itself, as the machine's screen does, the guest leaves it out of the frames, and a mirror that sent Cursor wanted gets its shape and position, as the viewer does. When the cursor goes back into the frames, it's told the cursor isn't visible.
- A mirror's refresh and peak brightness reach the guest only while no viewer is open.
- Anything out of turn, such as a Release before the hello, drops the client and nothing else.

`cargo run -p guesthouse-daemon --example fake_frames -- FOLDER` serves both sockets in `FOLDER` with a pretend guest and no card, for trying a viewer. Its buffers are pretend dmabufs: plain memfds without seals.
