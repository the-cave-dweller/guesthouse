# Compositing Windows app windows in Plasma

**Window transparency** is off by default. Enable it in the
Plasma integration settings to let the Linux desktop or another window show
through supported Windows applications. The setting applies to the selected
machine. Turning it off restores the regular viewer path. Show Screen and
fullscreen games and videos use their existing paths.

Resizing works with both visual effects off. With **Window transparency**
on, turn off **Blur behind translucent title bars** to keep the Linux
background sharp. The blur preference is local to the selected machine.
The viewer measures the bottom of the Explorer tab strip in guest pixels.
It maps that boundary to the current surface for both tiling and live resizing,
including moves between monitors with different fractional scales.
Dragging a tab uses a matching image of its strip and document. The
measured gap after the last control can move the window directly in KWin.
A native button, an overlaid window or a resize edge takes precedence.

## How it works

The Windows helper already supplies the image and position of each window.
When the optional viewer requests coverage, the helper also reports constant
window opacity and explicit window regions. It reads these from Windows.
The plugin does not capture the Linux desktop or send it to Windows. A marker in private plugin state holds the local preference.

The existing version 1 `can` request gains an optional `coverage` field set
to 1. With coverage enabled, a layout cell may include an array containing
alpha followed by zero or more groups of x, y, width and height in guest
pixels relative to the visible frame. An older helper can ignore the request.
An older viewer sends the original request and receives the ordinary layout.
The Windows component is part of this fork and is built separately from the
plugin ZIP. Upgrading the ZIP alone cannot add metadata to an older helper.

For a supported linear SDR frame, the viewer removes the known solid overlay
contribution, keeps the color premultiplied, and clears pixels outside the
window region. KWin composites that Wayland buffer over the current desktop.
A black pixel alone never becomes a hole. An explicit shape takes precedence
over a guessed corner radius. Windows with uniform opacity and no explicit
region can still use the existing rounded corners.

The updated Windows helper keeps the original default radius when it requests
square capture surfaces. It measures the DPI with the caption metrics. The
viewer reads the top and bottom strips together on supported DMA-BUF frames,
sharing the top rows with tab detection and Explorer title composition.
Rounded edges retain the PQ signal and use the same color description as
the center of the window. Compositors advertising AR30 shared memory can
keep all ten bits of each color channel. The fallback uses eight bits.

## Native window stack

The viewer opts in with `planes: 1` on the existing version 1 capability
request. The helper adds Z order (smaller is higher), topmost state, direct
owner, placement underneath an on-site popup, disabled state and layered
click-through style. The order of cells in the atlas stays unchanged.
Native frame coordinates and owner chains separate menus and dialogs
from unrelated apps even when their packed pictures overlap.

While the pointer moves over an integrated top-level window, the viewer
can request up to 20 primary read-only point observations per second. The helper checks the current driving link, desktop, layout,
process and frame. WindowFromPoint distinguishes a root, child or another
window. A time-limited WM_NCHITTEST on the target root supplies the
native region. The button path never waits for a reply. A sample expires
after 500 ms and only applies to the same surface, window, process,
layout and guest pixel. Controls and recognized tabs take precedence
over a root caption. A measured empty title or rail can start a host move
over a child client when the linked stack is clear. An ambiguous client
drag still requires matching movement of the native frame.

The latest press observation per live surface stays in memory with its
native and visual classifications and any confirmed frame movement.
Closing the surface, changing desktop or reconnecting discards it.
No screenshots or pointer trails are stored. A missing or invalid sample
leaves the linked stack and local geometry available. This describes
Windows' window hierarchy. Individual elements painted inside one
client surface may have no distinct window or hit code.

## Control translation

On a plane advertising `elements`, a hit can also supply `element` as
`[ControlTypeId, x, y, width, height]` in visible native frame pixels.
Standard child controls can answer immediately. On a stationary client
or caption hit the viewer can ask once per observation for `detail: 1`.
The viewer refreshes the hit before it expires while the pointer is still.
A prior control remains eligible only until its original deadline and
only for an identical hit, process pair, point and geometry. The helper uses
one bounded worker for UI Automation with an element-only cache. It
checks the process, target window, point and frame before and after
querying the provider. For text, graphics and groups it can inspect
up to two containing controls within the same process under the point.
It skips password and offscreen elements. No
control names, values, document contents or action handles are sent.
A late detail cannot replace the primary hit or change a running grab.

The viewer maps the type to Qt accessibility role names for routing.
KWin handles window moves, resize and cursor shapes. The original
application handles controls, tab reordering and splitter movement.
An edit or link can supply a text or pointing-hand cursor. Passive
panes, groups and documents leave the existing hit test in charge.
This is an internal mapping. It does not publish an accessibility tree
or recreate application widgets. Older helpers keep the basic hit path.

## Document surfaces and live controls

A separate bounded UI Automation worker observes layout within the
window and its hosted application process. The optional `workspace` array
contains the menu bottom, viewport top and bottom, and the four edges
of the visible document in frame-local pixels. A preferences page can
supply `settings_page`. A tab control with a visible tab item can supply
`tab_strip`. These measurements expire when the frame changes. They
depend on control roles and geometry and work across application names
and locales. A missing layout cannot authorize full-window transparency.

When an editor exposes the required geometry, the viewer reads the
margins and protects the document even if it touches the viewport edges.
KWin blurs behind the surrounding material. During a resize the retained
document, margins and pointer mapping temporarily use the new dimensions
together. A zoom can change the protected area while the frame stays the
same, so the viewer allows a bounded wait for the matching image.

A small native or XAML value label can follow a captured control inside
its owner's picture. The helper checks the owner, process, pointer state
and bounds. On a new owned surface or label movement it can check whether
the capture shows only the overlay backing. It registers and configures
the replacements in stacking order before releasing any previous
thumbnail. Failure discards the candidates and leaves the old group in
place. This recovery requires the updated Windows helper.

## Popup roles and drag previews

A Chromium browser menu needs a matching process and parent, a separate
input plane and a command-sized surface. A one-line link status strip
stays separate. A blank intermediate frame at dismissal cannot replace
the last readable command list for the same popup.

The viewer recognizes interactive WinUI, XAML and classic menu windows
using their process, native class, owner, Z order and capture placement.
When the command bar and list share a window owner and touch vertically,
their common edge stays square. Each part keeps its own input destination.
An application frame may publish the PID of its hosted CoreWindow as
`plane.appPid`. The point reader still verifies the native root HWND.
For older helpers, the viewer may sample an attached XAML popup visually
without treating its process as the owner's input target.

The viewer looks for a continuous boundary on all four sides of a
standalone or cascading sheet, checking the relative depths of the
shadow. Only the measured exterior becomes transparent. The command
coordinates, surface dimensions and native hit targets are unchanged.
The viewer measures the outer arcs independently. Side menus follow the
placement of their parent when KWin moves or flips it. Small access key
labels, disabled windows and passive overlays keep their existing path.
The viewer retains the last readable text while the same menu fades.
The guest still owns command availability, keyboard navigation and actions.

When both ends support file previews, the viewer requests `filePreview`
along with window planes. Explorer reports the drag image as metadata.
A valid image must belong to the pressed window and lie above it in the
same process. Plasma shows one preview for that press, initially using a
placeholder if the icon is still loading. Older helpers keep drawing
their own drag image inside the source window.

A viewer that can draw a local preview for an embedded file view also offers
`shellPreview`. Windows checks the focus or capture ancestry for
`SHELLDLL_DefView` and reports its active root as `shellSource` on the drag
image. The viewer checks the root, process and stacking order before
displaying a themed placeholder. Only a real Explorer window can supply
an Explorer selection. Actual file delivery still requires a drop.

A client hit can include `pointerShape`, the public resource ID of the
shared Windows cursor under the probe. This hint selects a Wayland cursor.
An internal canvas handle keeps sending input to the application. Only
the outer frame and native window resize hits start a KWin resize.
A hidden or custom cursor supplies no such hint.

## Custom chrome

A separate worker reads a bounded portion of the left side of Zen. It
measures short contrast changes across a persistent page boundary.
A smooth gradient can span the rail. Dragging the gap below the last tab
or the clear space between the bottom buttons moves the window. The
toolbar buttons, divider and resize border retain their own actions.
The Plasma pointer indicates horizontal resize at the measured divider.
While the divider moves, the viewer locates the page edge again in each
paired frame. Only tab drags pin the previous rail width. A static frame
does not count against the readback timeout. The blur region follows the
full height of the sidebar up to the scaled page boundary. A late pair
can keep the last blurred frame for up to 115 ms during divider movement,
without delaying frames that are ready.
Windows Settings uses the measured search field and the reported caption metrics. These hit tests work
independently of the transparency preference. A custom drag can also
be detected when a focused guest frame follows the pointer while the
atlas crop and dimensions stay fixed. The short motion history is local
to one button press. Moving a tab or selecting text normally leaves the
window frame stationary.

When Zen is resized, the viewer keeps space for the caption buttons,
navigation and one row of content at the current scale. A change in width
triggers a fresh divider measurement. Very short windows can keep a
visible sidebar without inferring a blank caption below the tabs. During a drag
a newer size can replace an unanswered request after 96 ms. The last
complete picture remains visible while the replacement is being painted.
Button release sends the final size immediately. An embedded window may
cover the resize strip even when the native frame reports a client hit.
KWin owns the unobstructed perimeter. The cursor and the press follow
one rim derived from the logical caption height. A child that expands
Close into this strip cannot turn a diagonal resize into a close click.
Hover projects to the edge of the native frame. The button interiors
retain their native actions and covering windows retain their input. Once both sides confirm
the new size, a quick return to the old size starts a new request.
During a free resize the viewer acknowledges the newest KWin geometry
immediately. The compositor places the last committed subsurfaces and
their alpha together. In equivalent mode their aspect ratio is preserved.
Windows receives coalesced targets. A native reply only supplies pixels
and cannot restore an earlier position of the moving edge. A drag from a maximized title
can restore the window even if a child covers the native top frame.
A native resize inside a maximized window triggers one request to restore
the host allocation.

The viewer can reuse the measured sidebar width for the same native window
and caption metrics during a resize. The new material is staged before replacing
the retained buffers. Only maximize, restore and tile transitions defer
the parent commit until the layout arrives or the deadline expires. The first rail measurement
also receives resize priority. A missing initial rail has a bounded wait.
During transitions the viewer pairs the rail with its source video slot.
An older rail cannot authorize a later empty backing. It measures the
separator again after a divider drag even when the window size is stable.
A confirmed rail can keep its last complete presentation during a drag.
A cursor handoff invalidates only pixels belonging to the affected surface.

Settings has readback priority when the requested size changes. A
verified header or painted sidebar in the first post-layout frame can
complete a live preview after one repaint interval. An unverified image
keeps the static retry deadline. The viewer tracks the destination of a
retained alpha sheet to avoid uploading it again on a viewport change.
Once per gesture the log summarizes requests, matching layouts and
material submissions. The reported microsecond means cover request
to matching layout, layout to source frame, and source frame to submission.
These timings exclude the compositor's eventual display time. The viewer keeps existing compositor blur during
an interactive resize, including when the buffer pool is busy. Geometry
may advance while a readback is pending. A stalled intermediate size
can be superseded without showing the guest wallpaper. On release the
viewer can recover once the resize settles. Without compositor support
the readback grace is 115 ms. The log records each observed resize path once
per source transfer mode, including any native fallback.
The dark background retains a reduced amount of guest wallpaper tint
so the local desktop supplies the changing blur.

During a resize, the floating bar follows each KWin configure along with
the previously presented view. For tabbed captions the next guest crop
and its processed title must come from the same frame. The viewer waits
for that pair before accepting another intermediate size. Releasing the
edge sends the final dimensions immediately.

For Settings, a row can have two different background tints. Each inner
margin supplies five samples at the caption scale. At least three must
agree. Each pixel is compared with both accepted tints so the scroll
thumb cannot change the opacity of one half of the window. Smooth
runs connected to the measured margins share an opacity so small colour
changes in the background do not become steps in transparency. Where
labels interrupt the horizontal runs, both vertical directions supply
evidence for the same material without crossing a contrast edge.

With transparency enabled, the viewer can approximate the tint of Zen's
sidebar and the Settings background. The effect retains at least 81%
opacity in the interior, keeps the web view on its original surface and
uses an SDR preview for recomposed chrome. It cannot recover the original
alpha of a backdrop already mixed by Windows. A translucent rail uses a
single surface for its full height, including both outer corners. The
horizontal edge strips and the document share one rounded boundary.
Their original HDR values never sit underneath the translucent rail.
For Zen, the same two GPU submissions sample the opposite edges in pairs.
The lower page edge selects the wide sample on the left or right. Input,
corners and blur follow that side. The viewer measures the top margin
independently of the lower and opposite margins, since the system buttons
can change its height. When address suggestions cover the centre, the
exposed ends of the header give its height. The popup stays opaque. When all three
boundaries agree with a framed page, KWin blurs the area around the
measured page. Its center retains the original HDR signal. An ambiguous
boundary leaves the native edges intact.

KWin 6.8 can reuse pixels from a previous frame under an opaque child
when it samples the bounding rectangle of a blur region. Subtracting the
page clips the result but can still leave a flickering halo. When the
filter's input overlaps a separate content surface and Wayland offers
`wp_alpha_modifier_v1`, the viewer keeps that background repaintable.
One step below full opacity in the protocol rounds to full opacity in
KWin's OpenGL shader. The original buffer and HDR values stay intact.
This can increase repaint work behind the content. Disjoint strips,
single-surface sheets and windows with blur off skip the adjustment.

To check for regressions, record the composited output while moving
a white document over a dark desktop. Compare both margins close to
the paper and farther away. Repeat with a navigation rail and a
fractionally scaled title bar. Capturing the isolated window misses
the desktop blur and cannot verify this behavior.

A submenu next to a Zen menu follows the displacement of its sibling
when KWin flips or slides the first menu. The viewer checks the process,
parent and touching edges even when Windows reports square corners.
Compact Zen menus qualify when Windows reports an interactive popup.
The viewer checks for text before the first paint, with a 115 ms limit
if a readable sample never arrives. A legible frame can appear immediately.
An isolated menu carries its matching source frame until presentation.
A popup sharing the owner's pixels still protects the page beneath it.
Only a readable sample of that popup may replace a readable frame at
the same location, size and transfer mode while DWM clears the backing.

Parent and child use the same SDR preview. Each dark menu retains a
muted accent measured on its first readable frame. The accent belongs to
that surface, process, HWND, crop and transfer mode. Hover reads fresh
labels, separators, icons and highlighted rows. A temporary loss of
cursor pixels keeps the committed sheet visible. If the first readback
times out, the native menu keeps its rendering path for that crop.
An isolated submenu can follow the same native path at the same transfer
mode. The anchor selected for placement also supplies that choice. Each
child still reads and verifies its own pixels and receives its own input.
The log reports each menu path once per source transfer mode.
Focus and item availability remain under the browser's control.

Opening a menu, moving over it or dismissing a child can hold the page
under that chain for up to 650 ms to cover the submenu opening delay.
Closing the last menu shortens the hold to 48 ms. The individual menus
and input stay live. Other menus retain the existing fallback.
A new menu, size, position or HDR format invalidates the retained menu.
The sidebar hit area can survive a cursor change or a translation of the
complete cell at the same size and DPI. Stale pixels are discarded. When dragging
a tab from the sidebar, the viewer pairs a tinted rail with the page from
the same frame. It reuses only the measured boundary of that window. An
unavailable measurement or late readback falls back to a single native crop.

## HDR on Plasma

The viewer describes PQ frames in BT.2020 using the guest's reference
white by default. The optional video white setting selects 203 cd/m² for
all PQ frames on the machine. Both modes use available HDR10 mastering
and light level metadata. When neither
a mastering peak nor a content peak is available, it assumes a nominal
1,000 cd/m² source. This estimate can differ from the original video.
KWin maps the source to the current output using that display's settings.
Moving between outputs or changing the reference white refreshes the
description. The plugin leaves the monitor's peak and SDR brightness
settings under Plasma's control.

## Limits and fallback

- The helper caches geometry for up to 150 ms, inspects at most 32 cells per
  layout and sends at most 256 rectangles per window and 64 KiB of extra
  layout data. It skips popups, hidden windows, excluded content and shapes
  it cannot describe. Guesthouse reserves alpha 254 for its visibility fix.
- The viewer checks the window id, process, frame and crop before applying a
  mask. Missing or invalid data, secure desktops, unsupported frames and
  oversized windows use the ordinary rendering path.
- The shared-memory path supports linear AR24 and XR24 up to 4,096 × 2,160
  pixels in area. Its admission budget is 64 MiB for one set of buffers.
  Each surface can have up to three buffers in flight. Busy buffers remain
  untouched. There is no separate VRAM reservation.
- A zero-opacity window reported as `[0]` has no host surface or input
  target. A new Windows helper is required to report this state. Visible
  windows with an explicit region or uniform opacity take precedence over
  visual approximations.
- The optional Vulkan reader imports a completed DMA-BUF on the guest GPU.
  A worker handles one request at a time. Masks, the translucent Explorer
  title and tab analysis use an SDR copy at the guest white level. The
  original shared frame supplies the center of ordinary rounded windows.
- Explorer's Mica background is already part of the captured image. The
  viewer estimates the background of the tab strip from a narrow margin
  above the tabs and below the caption buttons to preserve hover feedback.
  On resize the viewer retains the last valid title for the same window
  until the replacement is ready or the resize settles. The tint uses
  the actual Linux background. Where the compositor advertises blur via
  ext-background-effect-v1, the viewer requests it for the title strip
  only. Otherwise the background remains translucent without blur.
  Other applications do not use this color comparison.
- An arbitrary flattened image does not describe its original per-pixel
  opacity. Color keys, Acrylic and other per-pixel effects without shape
  or opacity information can still show the guest background. Unsupported
  formats and unavailable Vulkan devices keep the original capture.

## Verification

Run the plugin tests and build the viewer from the repository root.

```sh
python3 -B -m unittest discover -s plugins/Windows/app-fit/tests
bash plugins/Windows/app-fit/pack.sh
```

For an end-to-end check, use a Windows helper from this fork and a restored
window with constant opacity. Move it across two Linux windows with distinct
backgrounds and check the contents behind it. Repeat with an explicit region,
an opaque black window and the toggle off. Confirm the stock viewer still
works after disabling the plugin. A synthetic composition test alone cannot
validate a particular Windows application's DWM output.


With Guesthouse HDR enabled, confirm the viewer reports an HDR source.
Play the same PQ ramp in a native player with HDR passthrough and in
the guest. Compare highlight steps on the same monitor. Check the panel
directly as a desktop screenshot can have its own tone mapping.
Open a resizable window wider than the smaller monitor. Check that the
Windows frame follows the initial host allocation without dragging a border.
Move the window between monitors with different scales and open a nested
menu near each screen edge. A menu should appear once. Compare the flat
background at the top, middle and bottom of the same menu on each display.
Repeat with an SDR source.

For Explorer, put a striped Linux window behind the unused part of its tab
strip. Check the stripes through the strip, confirm the active tab and
buttons remain legible, and move the Linux window away. Check both SDR and
HDR sources. Check the button edges on hover and resize repeatedly.
Disable the setting and verify that the original strip returns.

## Material hints and frame cost

A negotiated plane can carry an optional numeric `backdrop` hint from
DWM. The helper caches the result, including unavailable attributes,
for at most 150 ms per window identity. A value of 1 disables added menu
glass. Values 2 and 4 can qualify an ordinary restored caption with real
buttons for a bounded material test. Value 3 identifies transient material.
The hint does not grant ownership, report per-pixel alpha or make a
document, video, or entire window translucent.

Where KWin offers blur, a verified menu can use a small amount of
translucency on the measured background alone. The blur region excludes
the measured shadow. Text, icons, selections and antialiased outer edges
retain their previous coverage. Without the protocol, the readable menu
and the exterior cutout remain usable.

The viewer narrows steady sidebar reads using the last measured divider
for that exact window. Every steady frame still checks for the seam. A
miss restores the wide search. Flat panel runs share colour calculations
and identical horizontal rows share classification before vertical
propagation. A committed menu or settings surface skips the next upload
only when its target, transfer, material and pixels agree. Each HDR
reader reuses its transfer table until the SDR reference white changes.

During a free resize, a confirmed sidebar and document use their measured
divider and output scale. On compositors with single-pixel buffers the
viewer clips the retained document to the smaller rectangle. While growing,
two non-interactive extensions under the window use colours sampled from the
same page and sidebar. They disappear when the paired picture fills the
window. The browser can prepare its strips after the layout arrives while
the existing presentation fence still checks the frame and crop.
