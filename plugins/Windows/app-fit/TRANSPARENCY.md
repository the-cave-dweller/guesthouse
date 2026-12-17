# Compositing Windows app surfaces in Plasma

Design for this optional plugin. The current implementation handles rounded
edges only. Removing the plugin must restore the stock App Windows viewer.
Show Screen and fullscreen game or video processing stay independent.

## What the viewer receives today

The version 1 window message in `shared/window-cells/src/message.rs` identifies
a rectangle on the guest display and the corner radius in guest pixels. The
viewer crops that display. The shared-memory path in
`linux/screen/src/frames/surface_formats.rs` presents both AR24 and XR24 as
XRGB. The alpha byte has no defined coverage for a composited desktop. The
corner strips in `viewer.patch` can reconstruct geometric coverage because
the radius is known. The same reasoning cannot recover a translucent terminal
or a shadow from a picture that already contains the Windows background.

## Proposed implementation

1. Add a switch to the Plasma plugin with capability detection on both ends.
   Require a matching, optional guest helper for isolated window surfaces. Keep
   version 1 and the stock launcher usable. Until a supported helper can supply
   real coverage, keep the switch unavailable and explain why.
2. Test the guest source on a layered test window over two different Windows
   backgrounds. Require identical isolated premultiplied color and alpha in
   both samples. Reject desktop crops, capture-excluded windows, secure
   desktops and frames with unspecified alpha. Uniform opacity alone is useful
   only if the source colors have not already been blended. Treat backdrop
   blur and material effects as separate features.
3. Negotiate a bounded side channel per signed-in session. Pair each surface
   with its window generation, frame number, dimensions, stride, source
   scale and alpha representation. Reject partial, obsolete or mismatched
   frames, including reused handles and popups after a resize. Discard the
   channel on sign-out, revocation or helper loss.
4. Start in SDR with ARGB8888 shared memory on the plugin's Wayland surface.
   Use premultiplied colors exactly once and leave the opaque region empty
   for partial coverage. Keep the normal zero-copy path for opaque windows.
   Use source coverage instead of applying the corner mask twice. Preserve
   popup ordering, source coordinates and input regions. Only explicit
   click-through regions should pass input to the Linux desktop.
5. If the optional path stops, switch back to a complete ordinary frame in
   one commit. Never guess transparency from black pixels, a color key or
   the desktop background. Keep secure surfaces opaque throughout.

## Verification before enabling

Compare alpha 0, 0.5 and 1 over a moving Linux checkerboard. Include an opaque
black patch, small text, a rounded menu with a shadow, nested popups, mixed
DPI, fractional scaling, rapid resizing, maximize and restore. Verify that
only Linux shows through, that clicks land on the intended surface and that
a stale frame never exposes a previous window. Repeat with the helper
missing, incompatible, disconnected and revoked, with HDR and DMA-BUF, and
after removing the plugin. Measure frame time and transfer size before
enabling any full-window copy path by default.
