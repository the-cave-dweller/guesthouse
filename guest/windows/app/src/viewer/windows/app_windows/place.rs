//! Placing cells: where each goes, packing them, and the pictures of hidden ones.

use super::native::*;
use super::scan::{register_thumbnail, unregister_thumbnail};
use super::state::*;
use windows_sys::Win32::Graphics::Dwm::{DWM_THUMBNAIL_PROPERTIES, DwmUpdateThumbnailProperties};
use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};

// the host grows the screen after 0.5 s; the new mode takes about a second more
pub const NEWCOMER_WAIT_MS: i64 = 3000;

impl Cell {
    // A cascading menu may be flipped or moved by the compositor. Never
    // bake it into an owner's pixels while a separate cell is available.
    pub(super) fn chromium_menu(&self) -> bool {
        self.popup && self.cls.starts_with("Chrome_WidgetWin_")
    }

    // A menu already drawn over the owner's atlas pixels can be covered
    // by a cached title or sidebar. Give it one independent picture from
    // measurement through dismissal. Keep passive hints and skin parts
    // in their original composition path.
    pub(super) fn command_surface(&self) -> bool {
        self.popup
            && self.style & WS_POPUP != 0
            && self.style & (WS_CAPTION | WS_THICKFRAME | WS_DISABLED) == 0
            && self.ex_style & WS_EX_TRANSPARENT == 0
            && matches!(
                self.cls.as_str(),
                "Microsoft.UI.Content.PopupWindowSiteBridge" | "Xaml_WindowedPopupClass"
            )
            && self.src_w >= 64
            && self.src_h >= 24
    }
    // Windows Forms wraps the native tooltip class with a version prefix
    // and an assembly suffix. Don't identify the application by its title.
    fn native_tip(&self) -> bool {
        self.cls.eq_ignore_ascii_case("tooltips_class32")
            || (self.cls.starts_with("WindowsForms")
                && self
                    .cls
                    .split('.')
                    .nth(1)
                    .is_some_and(|name| name.eq_ignore_ascii_case("tooltips_class32")))
    }

    pub(super) fn interactive_popup(&self) -> bool {
        if !self.popup
            || self.player_skin()
            || self.style & WS_DISABLED != 0
            || self.ex_style & WS_EX_TRANSPARENT != 0
            || self.native_tip()
        {
            return false;
        }
        self.cls == "MozillaDropShadowWindowClass"
            || self.cls == "#32768"
            || self.command_surface()
            || (self.owner != 0
                && self.style & WS_POPUP != 0
                && self.style & (WS_CAPTION | WS_THICKFRAME) == 0
                && self.ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0)
    }
    pub(super) fn separate_popup(&self) -> bool {
        self.chromium_menu() || (self.popup && (self.independent_popup || self.drag_image))
    }

    // Only a viewer with a local preview can own a file drag. Tabs
    // and other application sprites stay clipped to their native owner.
    pub(super) fn host_file_preview(&self) -> bool {
        self.drag_image && (self.shell_source != 0 || self.exe.eq_ignore_ascii_case("explorer.exe"))
    }

    pub(super) fn set_shell_source(&mut self, source: Hwnd) {
        if self.shell_source != source {
            self.shell_source = source;
            self.on_site = false;
            self.site_under = 0;
            self.placed = false;
            self.thumb_dirty = true;
        }
    }

    pub(super) fn update_popup_mode(&mut self, planes: bool, file_preview: bool, now: i64) {
        self.translate_popup = planes && self.popup;
        if !self.translate_popup && self.live_value {
            self.live_value = false;
            self.placed = false;
        }
        let drag = planes
            && self.popup
            && self.cls.eq_ignore_ascii_case("SysDragImage")
            && (file_preview || !self.exe.eq_ignore_ascii_case("explorer.exe"));
        self.independent_popup = planes && !drag && self.interactive_popup();
        if !drag || !file_preview {
            self.set_shell_source(0);
        }
        if drag != self.drag_image {
            self.drag_image = drag;
            self.on_site = false;
            self.site_under = 0;
            self.in_done = drag || !self.popup;
            self.in_l = 0;
            self.in_t = 0;
            self.in_r = 0;
            self.in_b = 0;
            self.in_tries = 0;
            self.have_cand = false;
            self.clear_wait = 0;
            self.in_at = now + INSET_FIRST_MS;
            self.light = false;
            self.move_at = 0;
            self.placed = false;
            self.thumb_dirty = true;
        }
        if self.independent_popup && !self.in_done && self.in_tries == 0 && self.clear_wait == 0 {
            self.in_at = self.in_at.min(now + 16);
        }
    }

    // Only the matching host request may skip the interactive resize delay.
    fn host_size_arrived(&mut self, w: i32, h: i32, now: i64) -> bool {
        let Some((tw, th, until)) = self.host_size else { return false };
        let matched = (w, h) == (tw, th) && now <= until;
        if matched || now > until {
            self.host_size = None;
        }
        matched
    }

    // Legacy Media Player replaces its video surface when the skin is
    // resized. DWM can keep accepting updates to the old thumbnail while
    // showing only the backing colour and the separate playback controls.
    pub(super) fn player(&self) -> bool {
        !self.popup && self.player_skin()
    }

    fn player_skin(&self) -> bool {
        self.cls == "WMP Skin Host" && self.exe.eq_ignore_ascii_case("wmplayer.exe")
    }

    // The video is already present in the owner. While the child has no
    // surface DWM substitutes a small icon tile for its full-size picture.
    // Compare the uncropped source and the actual frame in guest pixels.
    // The title and transport strips have their own matching dimensions.
    pub(super) fn player_placeholder(&self) -> bool {
        self.popup
            && self.player_skin()
            && self.src_w < self.frame.r - self.frame.l
            && self.src_h < self.frame.b - self.frame.t
    }

    pub fn schedule_rebind(&mut self, at: i64) {
        if self.player() {
            self.rebind_at = at + PARK_SETTLE_MS;
            self.rebind_checks = 0;
        }
    }

    // The display mode or the final placement can change after the
    // source size settles. Verify at most twice, never once per frame.
    pub fn check_player(&mut self, now: i64) {
        if self.rebind_at == 0 && self.player() {
            self.rebind_checks = 2;
            self.rebind_at = now + SETTLE_MS + PARK_SETTLE_MS;
        }
    }

    // New control surfaces and changing labels may invalidate the parent
    // even if its geometry didn't change. Never sample during ordinary
    // repaints or for an unrelated or independently placed popup.
    fn owner_to_check(&self) -> Option<Hwnd> {
        (self.translate_popup
            && self.on_site
            && self.site_under != 0
            && self.active
            && self.placed
            && !self.hidden
            && !self.iconic
            && self.thumb_dirty
            && !self.drag_image
            && (self.live_value || (!self.thumb_applied && self.owner == self.site_under)))
            .then_some(self.site_under)
    }

    fn check_owner(&mut self, now: i64) {
        if self.rebind_at == 0
            && !self.player()
            && !self.popup
            && self.placed
            && !self.hidden
            && self.active
            && !self.iconic
        {
            self.rebind_at = now + 16;
            self.rebind_checks = 2;
        }
    }

    fn showing_backdrop(&self, vx: i32, vy: i32) -> bool {
        if self.cell_w < 48 || self.cell_h < 48 {
            return false;
        }
        // Avoid the transport, replay controls, title and letterboxing.
        [1, 2].into_iter().all(|i| {
            let x = vx + self.x + i * self.cell_w / 3;
            let y = vy + self.y + self.cell_h / 3;
            super::popups::capture_overlay(x, y, 8, 2).as_deref().is_some_and(player_backdrop)
        })
    }
}

pub(super) fn player_backdrop(pixels: &[u32]) -> bool {
    // The overlay brush in form::paint, in the DIB's BGR byte order.
    pixels.len() == 16 && pixels.iter().all(|p| p & 0xff_ffff == 0x282830)
}

// ================================================================ Placement
/// Whether two rectangles, each (x, y, w, h), overlap.
pub fn hit((ax, ay, aw, ah): (i32, i32, i32, i32), (bx, by, bw, bh): (i32, i32, i32, i32)) -> bool {
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

// System pickers can live above even our topmost DWM surface. A
// centered picker left in place while waiting for more space would
// become part of every unrelated crop it intersects. Only an admitted
// interactive tool in a planes session needs the immediate slot.
pub(super) fn system_dialog(c: &Cell) -> bool {
    c.active
        && !c.popup
        && !c.iconic
        && !c.cloaked
        && super::scan::interactive_tool(c.style, c.ex_style, c.fg, true)
}

// Whether a window with no spot still waits for the screen to grow for it.
// One that has been shown already does not go out of sight again for this.
pub fn waiting(c: &Cell, now: i64) -> bool {
    !c.popup && !c.ever_placed && now - c.born_at < NEWCOMER_WAIT_MS
}

// A window a popup or dialog can be shown on site against: a shown window of the same program.
pub fn site_window(c: &Cell, b: &Cell) -> bool {
    b.src != c.src
        && (b.pid == c.pid || b.app_pid == c.pid)
        && b.active
        && !b.popup
        && b.placed
        && !b.hidden
        && !b.iconic
        && !b.on_site
}

// A common file dialog embeds the same shell view as Explorer. Use
// the focused control's ancestry, not the caption, locale or program.
// Never inspect file paths or synchronously message the UI thread.
pub(super) fn shell_drag_source(pid: u32) -> Hwnd {
    // SAFETY: initialize the output structure with its documented size.
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    // SAFETY: thread zero requests the foreground GUI thread.
    if pid == 0 || unsafe { GetGUIThreadInfo(0, &mut info) } == 0 {
        return 0;
    }
    let root = info.hwndActive as Hwnd;
    if root == 0 || thread_process(root).1 != pid {
        return 0;
    }
    for start in [info.hwndFocus, info.hwndCapture] {
        let mut h = start as Hwnd;
        let mut shell = false;
        for _ in 0..16 {
            if h == 0 {
                break;
            }
            if h == root {
                if shell {
                    return root;
                }
                break;
            }
            shell |= class_of(h).eq_ignore_ascii_case("SHELLDLL_DefView");
            h = get_ancestor(h, GA_PARENT);
        }
    }
    0
}

pub fn in_move_size(h: Hwnd) -> bool {
    let (thread, _) = thread_process(h);
    // SAFETY: the info is a local of the size it says.
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    // SAFETY: as above.
    (unsafe { GetGUIThreadInfo(thread, &mut info) } != 0) && (info.flags & GUI_INMOVESIZE) != 0
}

pub fn covers_screen(c: &Cell) -> bool {
    (c.frame.r - c.frame.l) >= metric(SM_CXSCREEN) && (c.frame.b - c.frame.t) >= metric(SM_CYSCREEN)
}

pub fn thumbnail_properties(dest: Rect, source: Rect, visible: bool) -> DWM_THUMBNAIL_PROPERTIES {
    DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION
            | DWM_TNP_RECTSOURCE
            | DWM_TNP_OPACITY
            | DWM_TNP_VISIBLE
            | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: dest.win32(),
        rcSource: source.win32(),
        opacity: 255,
        fVisible: i32::from(visible),
        fSourceClientAreaOnly: 0,
    }
}

pub fn update_thumbnail(thumb: isize, properties: &DWM_THUMBNAIL_PROPERTIES) -> bool {
    // SAFETY: the properties are a local.
    unsafe { DwmUpdateThumbnailProperties(thumb, properties) == 0 }
}

// Registering a DWM thumbnail and supplying its visible crop are separate
// operations. Keep the previous group intact until every update succeeds.
// A popup can disappear between either call, even during one placement pass.
fn stage_pictures(
    ids: impl Iterator<Item = Hwnd>,
    mut register: impl FnMut(Hwnd) -> Option<isize>,
    mut apply: impl FnMut(Hwnd, isize) -> bool,
    mut discard: impl FnMut(isize),
) -> Option<Vec<(Hwnd, isize)>> {
    let mut next = Vec::new();
    for id in ids {
        if let Some(t) = register(id) {
            next.push((id, t));
            if apply(id, t) {
                continue;
            }
        }
        for (_, t) in next {
            discard(t);
        }
        return None;
    }
    Some(next)
}

// A live value tip belongs to the captured control. Moving it to
// a separate atlas slot recreates the popup on every slider step.
fn value_tip(c: &Cell, owner: &Cell, capture: Hwnd) -> bool {
    let unit = owner.caption_h;
    c.popup
        && !owner.popup
        && !owner.hidden
        && capture != 0
        && capture == owner.src
        && !c.drag_image
        && c.style & (WS_CAPTION | WS_THICKFRAME) == 0
        && c.pid != 0
        && (c.pid == owner.pid || c.pid == owner.app_pid)
        && (c.owner == owner.src || (c.owner == 0 && c.parent == owner.src))
        && (c.parent == 0 || c.parent == owner.src)
        && !c.fg
        && (16..=100).contains(&unit)
        && (c.native_tip()
            || matches!(
                c.cls.as_str(),
                "Microsoft.UI.Content.PopupWindowSiteBridge" | "Xaml_WindowedPopupClass"
            ))
        && (1..=unit * 5).contains(&c.src_w)
        && (1..=unit * 2).contains(&c.src_h)
        && c.src_w < owner.cell_w
        && c.src_h < owner.cell_h
}

pub(super) fn left_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // SAFETY: only the current primary mouse button state, no event history.
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0 }
}

fn captured_root() -> Hwnd {
    // SAFETY: the foreground thread supplies the current capture HWND.
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    // SAFETY: info is writable and initialized with its size.
    if unsafe { GetGUIThreadInfo(0, &mut info) } == 0 || info.hwndCapture.is_null() {
        return 0;
    }
    get_ancestor(info.hwndCapture as Hwnd, windows_sys::Win32::UI::WindowsAndMessaging::GA_ROOT)
}

// Some XAML islands use pointer capture without exposing an HWND
// capture to GetGUIThreadInfo. In that case require an active press,
// an edge-adjacent value label and its foreground owner.
fn tracking_value(c: &Cell, owner: &Cell) -> bool {
    if !value_tip(c, owner, owner.src) || !site_window(c, owner) {
        return false;
    }
    let capture = captured_root();
    if capture != 0 {
        return capture == owner.src;
    }
    if !owner.fg || !left_held() {
        return false;
    }
    let mut pt = windows_sys::Win32::Foundation::POINT::default();
    // SAFETY: pt is writable. No coordinates leave the window helper.
    if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) } == 0 {
        return false;
    }
    let gap = owner.caption_h * 2;
    (c.frame.l.saturating_sub(gap)..=c.frame.r.saturating_add(gap)).contains(&pt.x)
        && (c.frame.t.saturating_sub(gap)..=c.frame.b.saturating_add(gap)).contains(&pt.y)
}

// Keep an edge label in its owner's crop. An additional atlas slot
// moves every time the number changes width and flashes in KWin.
fn value_axis(point: i32, size: i32, start: i32, extent: i32) -> i32 {
    let last = start.saturating_add(extent.saturating_sub(size).max(0));
    if point < start {
        start.saturating_add(size).min(last)
    } else if point > last {
        last.saturating_sub(size).max(start)
    } else {
        point
    }
}

impl Helper {
    // Where a popup's picture goes in the overlay to be at the same point of its window's picture as the popup really is over
    // that window: its real place, moved as far as the window's cell lies from the window (nothing for a parked window). One
    // that reaches past an edge (Word opens its dialogs 5 px above the screen, then moves them) is shown that much inside it.
    pub fn site_x(&self, c: &Cell) -> i32 {
        let x = c.frame.l + c.in_l - self.vx + c.site_dx;
        let x = if c.live_value
            && let Some(u) = self.cells.get(c.site_under)
        {
            value_axis(x, c.cell_w, u.x, u.cell_w)
        } else {
            x
        };
        0.max(x.min(self.ov_w - c.cell_w))
    }

    pub fn site_y(&self, c: &Cell) -> i32 {
        let y = c.frame.t + c.in_t - self.vy + c.site_dy;
        let y = if c.live_value
            && let Some(u) = self.cells.get(c.site_under)
        {
            value_axis(y, c.cell_h, u.y, u.cell_h)
        } else {
            y
        };
        0.max(y.min(self.ov_h - c.cell_h))
    }

    // Does a box of the given size at (x, y) collide with another cell's box? Overflow cells take no space of their own.
    pub fn collides(&self, me: Hwnd, popup: bool, x: i32, y: i32, bw: i32, bh: i32) -> bool {
        self.cells.values().any(|o| {
            // A menu that closed keeps its place only so it can come back, not against other windows. A cell on site lies over its
            // program's window and takes no space of its own either, or that window could not have its place back after a change of mode.
            // An overflow cell takes no space either, as a window under it is only hidden; a popup there would never be seen.
            if o.src == me || !o.placed || (o.overflow && !popup) || o.on_site || (o.popup && !o.active) {
                return false;
            }
            hit((x, y, bw + CELL_GAP, bh + CELL_GAP), (o.x, o.y, o.cell_w + CELL_GAP, o.cell_h + CELL_GAP))
        })
    }

    // The window's picture changed size. The cell keeps its place when the new size still fits there, otherwise
    // it keeps showing the part that fits and moves once after SettleMs (so a drag-resize moves it once, not per step).
    pub fn on_src_size(&mut self, h: Hwnd, sw: i32, sh: i32, now: i64) {
        {
            let c = &mut self.cells[h];
            c.src_w = sw;
            c.src_h = sh;
            c.schedule_rebind(now);
        }
        self.read_caption(h);
        if self.cells[h].popup {
            let c = &mut self.cells[h];
            if c.drag_image {
                c.cell_w = sw.min(self.ov_w);
                c.cell_h = sh.min(self.ov_h);
                c.placed = false;
                c.thumb_dirty = true;
                return;
            }
            if c.in_done {
                // a new size has new margins
                c.in_done = false;
                c.in_tries = 0;
                c.have_cand = false;
                c.in_at = now + INSET_FIRST_MS;
                c.in_l = 0;
                c.in_t = 0;
                c.in_r = 0;
                c.in_b = 0;
            } else if c.clear_wait != 0 {
                c.clear_wait = 0;
                c.in_tries = 0;
                c.in_at = now + INSET_FIRST_MS;
            }
        }
        let (ov_w, ov_h) = (self.ov_w, self.ov_h);
        let c = &mut self.cells[h];
        let host_size = c.host_size_arrived(sw, sh, now);
        if c.independent_popup {
            c.in_at = now + 16;
        }
        let want_w = (sw - c.in_l - c.in_r).min(ov_w);
        let want_h = (sh - c.in_t - c.in_b).min(ov_h);
        c.thumb_dirty = true;
        if !c.placed {
            c.cell_w = want_w;
            c.cell_h = want_h;
            return;
        }
        // it never fits "in place": it lies over its window
        if c.on_site {
            c.cell_w = want_w;
            c.cell_h = want_h;
            c.move_at = 0;
            c.placed = false;
            return;
        }
        if want_w == c.cell_w && want_h == c.cell_h && c.move_at == 0 {
            return;
        }
        let overflow = c.overflow;
        if overflow || !self.fits_in_place(h, want_w, want_h) {
            let c = &mut self.cells[h];
            c.cell_w = c.cell_w.min(want_w);
            c.cell_h = c.cell_h.min(want_h);
            c.want_w = want_w;
            c.want_h = want_h;
            c.move_at = if host_size || c.independent_popup || c.native_fullscreen {
                now.max(1)
            } else {
                now + SETTLE_MS
            };
        } else {
            let c = &mut self.cells[h];
            c.cell_w = want_w;
            c.cell_h = want_h;
            c.move_at = 0;
        }
    }

    pub fn fits_in_place(&self, h: Hwnd, w: i32, height: i32) -> bool {
        let c = &self.cells[h];
        if c.x + w > self.pack_r || c.y + height > self.pack_b {
            return false;
        }
        !self.collides(h, c.popup, c.x, c.y, w, height)
    }

    // Moves cells whose resize settled. This is the only time a cell moves because of its own size.
    pub fn settle(&mut self, now: i64) {
        let (ov_w, ov_h) = (self.ov_w, self.ov_h);
        for h in self.cells.keys() {
            {
                let c = &mut self.cells[h];
                if c.move_at == 0 || now < c.move_at {
                    continue;
                }
                c.move_at = 0;
                c.thumb_dirty = true;
                // Unmaximize and HoldZoomed ask for a move with no size of their own: the window's picture is the size. A size wanted
                // before and left over made the cell that size for good, as the picture's size did not change again (the cell of
                // Word at 0x0, measured; a left-over size is the inferred cause of Word left an overflow cell once).
                if c.want_w <= 0 || c.want_h <= 0 {
                    c.want_w = (c.src_w - c.in_l - c.in_r).min(ov_w);
                    c.want_h = (c.src_h - c.in_t - c.in_b).min(ov_h);
                }
            }
            let (overflow, want_w, want_h) = {
                let c = &self.cells[h];
                (c.overflow, c.want_w, c.want_h)
            };
            let c_fits = !overflow && self.fits_in_place(h, want_w, want_h);
            let c = &mut self.cells[h];
            c.cell_w = want_w;
            c.cell_h = want_h;
            if !c_fits {
                // PlaceAll finds a new spot
                c.placed = false;
            }
        }
    }

    // First spot (top to bottom, left to right) where the cell's box fits among the cells that are already placed.
    // Candidates are the corners next to existing boxes, so cells pack against each other and the edge of the work area.
    pub fn try_spot(&mut self, h: Hwnd) -> bool {
        let (bw, bh, popup) = {
            let c = &self.cells[h];
            (c.cell_w, c.cell_h, c.popup)
        };
        let mut xs = vec![self.pack_l];
        let mut ys = vec![self.pack_t];
        for o in self.cells.values() {
            if o.src == h || !o.placed || o.overflow || o.on_site || (o.popup && !o.active) {
                continue;
            }
            xs.push(o.x + o.cell_w + CELL_GAP);
            ys.push(o.y + o.cell_h + CELL_GAP);
        }
        xs.sort_unstable();
        ys.sort_unstable();
        for &y in &ys {
            if y + bh > self.pack_b {
                break;
            }
            for &x in &xs {
                if x + bw > self.pack_r {
                    break;
                }
                if !self.collides(h, popup, x, y, bw, bh) {
                    let c = &mut self.cells[h];
                    c.x = x;
                    c.y = y;
                    c.placed = true;
                    c.overflow = false;
                    return true;
                }
            }
        }
        false
    }

    // Place a cell: a free spot; else an overflow cell at the corner of the work area that hides the cells it lies over.
    // A popup never overflows (it would hide real cells for a moment). With no free spot, which is the case whenever a window
    // fills the screen (a maximized one does, after Unzoom), it is shown where it really is (PlaceOnSite); else it has no picture.
    // The layout resolves parent chains after placement. The native
    // owner already exists on the very first frame of a changing value.
    fn value_owner(&self, h: Hwnd) -> Option<Hwnd> {
        let c = &self.cells[h];
        if !c.translate_popup {
            return None;
        }
        let owner = if c.owner != 0 { c.owner } else { c.parent };
        self.cells.get(owner).filter(|o| tracking_value(c, o)).map(|o| o.src)
    }

    pub fn place_cell(&mut self, h: Hwnd) {
        self.cells[h].on_site = false;
        let (popup, in_done, owner) = {
            let c = &self.cells[h];
            (c.popup, c.in_done, c.owner)
        };
        if self.cells[h].drag_image {
            // The cropped image belongs exclusively to its owner, including
            // while it straddles an edge. Never pack it over another window.
            self.place_on_site(h);
            return;
        }
        let label = self.value_owner(h);
        self.cells[h].live_value = label.is_some();
        if let Some(under) = label {
            let c = &mut self.cells[h];
            c.site_under = under;
            c.in_done = true;
            c.clear_wait = 0;
            c.pre_until = 0;
        }
        if popup && (in_done || label.is_some()) && self.place_inside(h) {
            return;
        }
        self.cells[h].live_value = false;
        if self.try_spot(h) {
            return;
        }
        // A dialog comes up before the screen has grown for it. As an overflow cell it would hide its own program's window,
        // whose host window would go and come back over it. Where it really is, it hides nothing until the screen has grown.
        if (popup || owner != 0) && self.place_on_site(h) {
            return;
        }
        let (pack_l, pack_t) = (self.pack_l, self.pack_t);
        let immediate = system_dialog(&self.cells[h])
            && self.desktop_kind == "normal"
            && self.current().is_some_and(|l| l.wants_planes.load(std::sync::atomic::Ordering::Relaxed));
        let c = &mut self.cells[h];
        // A window that just came gets the screen grown for it (NeedJson counts it) before it would hide the others: as an overflow
        // cell it closed every host window it lay over for the second the screen took to grow, and they opened again after (measured).
        if !immediate && waiting(c, now()) {
            c.placed = false;
            c.overflow = false;
            return;
        }
        if !c.popup {
            c.x = pack_l;
            c.y = pack_t;
            c.placed = true;
            c.overflow = true;
        } else {
            c.placed = false;
            c.overflow = false;
        }
    }

    // The window of its own program a popup belongs to: the one its owners lead to, else the one it lies over the most.
    pub fn site_cell(&self, h: Hwnd) -> Option<Hwnd> {
        let c = &self.cells[h];
        let mut o = c.owner;
        while o != 0 {
            if let Some(oc) = self.cells.get(o)
                && site_window(c, oc)
            {
                return Some(o);
            }
            o = get_window(o, GW_OWNER);
        }
        let mut under = None;
        let mut best = 0i64;
        for b in self.cells.values() {
            if !site_window(c, b) {
                continue;
            }
            let ix = i64::from(c.frame.r.min(b.frame.r)) - i64::from(c.frame.l.max(b.frame.l));
            let iy = i64::from(c.frame.b.min(b.frame.b)) - i64::from(c.frame.t.max(b.frame.t));
            if ix > 0 && iy > 0 && ix * iy > best {
                best = ix * iy;
                under = Some(b.src);
            }
        }
        under
    }

    // A popup with no free spot is shown on site, against the window of its own program it belongs to: the one its owners lead
    // to, else the one it lies over the most. Its picture then sits at the same point of that window's cell as in the window the
    // app drew it over, so the window's host window shows it where the popup's host surface is anyway. A window that covers the
    // screen and is not parked (a maximized one Windows keeps so) counts too: the offset of its cell is taken along.
    pub fn place_on_site(&mut self, h: Hwnd) -> bool {
        let (w, height) = (self.cells[h].cell_w, self.cells[h].cell_h);
        if w <= 0 || height <= 0 || w > self.ov_w || height > self.ov_h {
            return false;
        }
        let under = if self.cells[h].live_value {
            self.cells[h].site_under
        } else {
            let Some(under) = self.site_cell(h) else { return false };
            under
        };
        let u = self.cells[under].clone();
        let (vx, vy) = (self.vx, self.vy);
        {
            let c = &mut self.cells[h];
            c.site_dx = vx + u.x - u.frame.l;
            c.site_dy = vy + u.y - u.frame.t;
            c.site_under = u.src;
        }
        let (x, y) = (self.site_x(&self.cells[h]), self.site_y(&self.cells[h]));
        let c = &mut self.cells[h];
        c.x = x;
        c.y = y;
        if !hit((c.x, c.y, w, height), (u.x, u.y, u.cell_w, u.cell_h)) {
            c.site_dx = 0;
            c.site_dy = 0;
            return false;
        }
        c.placed = true;
        c.overflow = false;
        c.on_site = true;
        true
    }

    // A popup that lies wholly over a window of its own program is shown there, over that window's picture, and not on a spot of
    // its own. DWM then draws it over the window as on a real desktop: what it lets through (a WinUI menu's acrylic, its round
    // corners, its shadow) has the window behind it and not the overlay's dark (measured: such a menu was grey with dark wedges
    // at its corners), and when it opens or closes its cell shows the window, never an empty spot. Its margins have to be known
    // first, as they say where the popup itself lies; until then it has a spot of its own, where they are measured, and a
    // second picture over its window (Preview).
    pub fn place_inside(&mut self, h: Hwnd) -> bool {
        if self.cells[h].separate_popup() && !self.cells[h].live_value {
            return false;
        }
        let (x, y, placed, overflow) = {
            let c = &self.cells[h];
            (c.x, c.y, c.placed, c.overflow)
        };
        if self.place_on_site(h) {
            let c = &self.cells[h];
            if let Some(u) = self.cells.get(c.site_under)
                // not moved in from an edge of the screen
                && (c.live_value || (c.x == c.frame.l + c.in_l - self.vx + c.site_dx
                && c.y == c.frame.t + c.in_t - self.vy + c.site_dy))
                && c.x >= u.x
                && c.y >= u.y
                && c.x + c.cell_w <= u.x + u.cell_w
                && c.y + c.cell_h <= u.y + u.cell_h
            {
                return true;
            }
        }
        let c = &mut self.cells[h];
        c.x = x;
        c.y = y;
        c.placed = placed;
        c.overflow = overflow;
        c.on_site = false;
        c.site_dx = 0;
        c.site_dy = 0;
        false
    }

    // Whether the window a cell on site is shown against is still there, with its cell as far from it as when it was placed.
    pub fn site_holds(&self, c: &Cell) -> bool {
        self.cells.get(c.site_under).is_some_and(|u| {
            site_window(c, u)
                && self.vx + u.x - u.frame.l == c.site_dx
                && self.vy + u.y - u.frame.t == c.site_dy
        })
    }

    pub fn place_all(&mut self) {
        // A popup shown on site goes where the popup went, and gets a free spot again if one has come up meanwhile.
        for h in self.cells.keys() {
            let c = &self.cells[h];
            if c.placed
                && c.active
                && ((c.on_site && (c.x != self.site_x(c) || c.y != self.site_y(c) || !self.site_holds(c)))
                    || (c.popup && !c.live_value && self.value_owner(h).is_some()))
            {
                self.cells[h].placed = false;
            }
        }
        // A dialog first shows up where it cannot be on site (off the screen, before its program moves it over itself), so an
        // overflow dialog tries again on each pass rather than hide its program's window until the screen has grown.
        for h in self.cells.keys() {
            let c = &self.cells[h];
            if c.overflow && c.placed && c.active && !c.popup && c.owner != 0 && self.place_on_site(h) {
                self.cells[h].thumb_dirty = true;
            }
        }
        // An overflow cell takes a free spot as soon as there is one: a window that closed, or a work area that grew after the
        // change of mode had placed every cell (the taskbar settles after WM_DISPLAYCHANGE, measured), frees one without any change
        // of mode, and the screen the windows need is then the one they have, so nothing else would place it again.
        let mut over: Vec<(i32, Hwnd)> = self
            .cells
            .values()
            .filter(|c| c.overflow && c.placed && c.active && !c.popup)
            .map(|c| (c.order, c.src))
            .collect();
        over.sort_by_key(|&(order, _)| order);
        for (_, h) in over {
            if self.try_spot(h) {
                self.cells[h].thumb_dirty = true;
            }
        }
        self.place_todo();
        if self.pack_again() {
            self.place_todo();
        }
    }

    pub fn place_todo(&mut self) {
        let mut todo: Vec<(i32, Hwnd)> = self
            .cells
            .values()
            .filter(|c| !c.placed && c.active && !c.host_file_preview())
            .map(|c| (c.order, c.src))
            .collect();
        if todo.is_empty() {
            return;
        }
        todo.sort_by_key(|&(order, _)| order);
        for (_, h) in todo {
            self.place_cell(h);
            let c = &mut self.cells[h];
            c.thumb_dirty = true;
            if c.placed {
                c.ever_placed = true;
            }
        }
    }

    // A window with no spot on a screen that has room for all of them, packed anew: the room is in pieces, left by a window
    // that closed or became smaller. The screen the windows need is worked out for a fresh packing, so it does not grow, and
    // the window stayed an overflow cell over another, whose host window was gone for good (measured: four windows on a screen
    // wide enough for them, one hidden). Every window is placed again then, in order, as after a change of mode: once for
    // the windows and the screen there are, so that one a popup keeps from its spot is not tried over and over.
    pub fn pack_again(&mut self) -> bool {
        let mut stuck = false;
        let mut all: Vec<&Cell> = Vec::new();
        for c in self.cells.values() {
            if !c.active || c.popup || c.on_site || c.cell_w <= 0 || c.cell_h <= 0 {
                continue;
            }
            all.push(c);
            if c.owner == 0 && (c.overflow || !c.placed) {
                stuck = true;
            }
        }
        if !stuck {
            return false;
        }
        all.sort_by_key(|c| c.order);
        let (w, h) = (self.pack_r - self.pack_l, self.pack_b - self.pack_t);
        let mut what = format!("{w}x{h}");
        let mut sizes = Vec::new();
        for c in &all {
            sizes.push((c.cell_w, c.cell_h));
            what.push_str(&format!(" {}:{}x{}", c.src, c.cell_w, c.cell_h));
        }
        if what == self.packed_again_for || !packs_into(&sizes, w, h) {
            return false;
        }
        let keys: Vec<Hwnd> = all.iter().map(|c| c.src).collect();
        self.packed_again_for = what;
        for k in keys {
            let c = &mut self.cells[k];
            c.placed = false;
            c.overflow = false;
            c.thumb_dirty = true;
        }
        true
    }

    // An overflow cell hides (not moves) every cell it lies over; of two overflow cells the one raised last wins.
    pub fn update_hidden(&mut self) {
        for h in self.cells.keys() {
            let a = &self.cells[h];
            let mut hid = false;
            // one on site lies over its own window by design
            if a.active && a.placed && !a.on_site {
                hid = self.cells.values().any(|b| {
                    !(b.src == a.src
                        || !b.active
                        || !b.placed
                        || b.iconic
                        || !b.overflow
                        || (a.overflow && b.stamp < a.stamp))
                        && hit((a.x, a.y, a.cell_w, a.cell_h), (b.x, b.y, b.cell_w, b.cell_h))
                });
            }
            let a = &mut self.cells[h];
            if hid != a.hidden {
                a.hidden = hid;
                a.thumb_dirty = true;
            }
        }
    }

    // No allocation for the common case of a steady frame. Resolve the
    // owner from the actual placement, not from the foreground window.
    pub fn rebind_pictures(&mut self, now: i64) {
        let mut owners = Vec::new();
        for c in self.cells.values_mut() {
            if let Some(h) = c.owner_to_check() {
                owners.push(h);
            } else if c.thumb_dirty && c.active && c.placed && !c.hidden && !c.iconic {
                c.check_player(now);
            }
        }
        for h in owners {
            if let Some(parent) = self.cells.get_mut(h) {
                parent.check_owner(now);
            }
        }
        if !self.cells.values().any(|c| c.rebind_at > 0 && c.rebind_at <= now) {
            return;
        }
        for h in self.cells.keys() {
            let c = &self.cells[h];
            if c.rebind_at == 0 || c.rebind_at > now {
                continue;
            }
            let c = &mut self.cells[h];
            c.rebind_at = 0;
            if !c.active
                || !c.placed
                || c.iconic
                || c.hidden
                || c.popup
                || (!c.player() && c.rebind_checks == 0)
            {
                continue;
            }
            if c.rebind_checks == 0 {
                c.check_player(now);
            } else {
                c.rebind_checks -= 1;
                if c.rebind_checks > 0 {
                    c.rebind_at = now + if c.player() { 2 * SETTLE_MS } else { 52 };
                }
                if !c.showing_backdrop(self.vx, self.vy) {
                    continue;
                }
            }
            let mut group: Vec<_> = self
                .cells
                .values()
                .filter(|p| p.active && p.placed && p.popup && p.on_site && p.site_under == h)
                .map(|p| (std::cmp::Reverse(p.z), p.src))
                .collect();
            group.sort_unstable();
            // Back to front, using exactly the same clipping as a normal
            // frame. Keep previews hidden for control placeholders.
            let ids = std::iter::once(h).chain(group.into_iter().map(|(_, id)| id));
            let replacements = stage_pictures(
                ids.filter(|&id| {
                    let c = &self.cells[id];
                    !c.host_file_preview() && !c.player_placeholder()
                }),
                |id| register_thumbnail(self.hwnd, id),
                |id, thumb| update_thumbnail(thumb, &self.picture_properties(id)),
                unregister_thumbnail,
            );
            let Some(next) = replacements else { continue };
            for (id, t) in next {
                let c = &mut self.cells[id];
                let old = std::mem::replace(&mut c.thumb, t);
                if old != 0 {
                    unregister_thumbnail(old);
                }
                c.thumb_applied = true;
                c.thumb_dirty = false;
                self.preview(id);
                self.back(id);
            }
        }
    }

    fn picture_properties(&self, h: Hwnd) -> DWM_THUMBNAIL_PROPERTIES {
        let c = &self.cells[h];
        let w = c.cell_w.min(c.src_w - c.in_l - c.in_r);
        let height = c.cell_h.min(c.src_h - c.in_t - c.in_b);
        // The source rectangle is measured from the window rectangle's corner, which on Windows 10 and 11 lies in the
        // invisible resize border, about 7 px left of what DWM calls the frame. Start at the frame, or the picture
        // sits that much to the right with the border's emptiness on its left (seen on a GPU guest).
        let ox = 0.max(c.frame.l - c.win.l) + c.in_l;
        let oy = 0.max(c.frame.t - c.win.t) + c.in_t;
        // A popup on site shows its margins too, as far as they lie over its window: its shadow, in that window's picture.
        let (mut ml, mut mt, mut mr, mut mb) = (0, 0, 0, 0);
        if c.popup
            && c.on_site
            && let Some(u) = self.cells.get(c.site_under)
        {
            ml = 0.max(c.in_l.min(c.x - u.x));
            mt = 0.max(c.in_t.min(c.y - u.y));
            mr = 0.max(c.in_r.min(u.x + u.cell_w - c.x - w));
            mb = 0.max(c.in_b.min(u.y + u.cell_h - c.y - height));
        }
        let dest = Rect { l: c.x - ml, t: c.y - mt, r: c.x + w + mr, b: c.y + height + mb };
        let source = Rect { l: ox - ml, t: oy - mt, r: ox + w + mr, b: oy + height + mb };
        if c.drag_image {
            let clipped = self
                .cells
                .get(c.site_under)
                .filter(|u| c.on_site && c.placed && !c.hidden && site_window(c, u))
                .and_then(|u| super::popups::owner_crop(c, u));
            match clipped {
                Some((d, s)) => thumbnail_properties(d, s, true),
                None => thumbnail_properties(dest, source, false),
            }
        } else {
            thumbnail_properties(dest, source, c.placed && !c.hidden)
        }
    }

    // Writes the thumbnail properties of cells that changed. Destination = source size = cell size, so nothing is scaled.
    pub fn apply_thumbs(&mut self) {
        for h in self.cells.keys() {
            let c = &self.cells[h];
            if !c.active || c.thumb == 0 || !c.thumb_dirty {
                continue;
            }
            // A minimized overlap no longer owns its pixels in the capture atlas.
            if c.host_file_preview() || c.player_placeholder() || (c.iconic && (c.overflow || c.hidden)) {
                // This also removes the second picture used during inset measurement.
                self.hide_pictures(h);
                self.cells[h].thumb_applied = false;
                self.cells[h].thumb_dirty = false;
                continue;
            }
            // keep what a minimized window last showed
            if c.iconic {
                self.cells[h].thumb_dirty = false;
                continue;
            }
            let properties = self.picture_properties(h);
            if update_thumbnail(c.thumb, &properties) {
                let c = &mut self.cells[h];
                c.thumb_dirty = false;
                c.thumb_applied = true;
            }
            self.preview(h);
            self.back(h);
        }
    }
}

// Whether boxes of these sizes, in this order, all find a spot in a pack area of w x h, by the same rule as TrySpot: the first
// spot, top to bottom and left to right, among the corners next to boxes already placed.
pub fn packs_into(sizes: &[(i32, i32)], w: i32, h: i32) -> bool {
    let mut placed: Vec<(i32, i32, i32, i32)> = Vec::new();
    for &(sw, sh) in sizes {
        let mut xs = vec![0];
        let mut ys = vec![0];
        for b in &placed {
            xs.push(b.0 + b.2 + CELL_GAP);
            ys.push(b.1 + b.3 + CELL_GAP);
        }
        xs.sort_unstable();
        ys.sort_unstable();
        let mut found = None;
        'rows: for &y in &ys {
            if y + sh > h {
                break;
            }
            for &x in &xs {
                if x + sw > w {
                    break;
                }
                let blocked = placed.iter().any(|b| {
                    hit((x, y, sw + CELL_GAP, sh + CELL_GAP), (b.0, b.1, b.2 + CELL_GAP, b.3 + CELL_GAP))
                });
                if !blocked {
                    found = Some((x, y, sw, sh));
                    break 'rows;
                }
            }
        }
        match found {
            Some(spot) => placed.push(spot),
            None => return false,
        }
    }
    true
}

#[test]
fn value_tip_stays_only_with_the_current_capture_owner() {
    let owner = Cell { src: 42, pid: 9, caption_h: 31, cell_w: 1312, cell_h: 628, ..Default::default() };
    let mut tip = Cell {
        src: 43,
        parent: 42,
        pid: 9,
        popup: true,
        independent_popup: true,
        cls: "Microsoft.UI.Content.PopupWindowSiteBridge".into(),
        src_w: 72,
        src_h: 41,
        ..Default::default()
    };
    assert!(value_tip(&tip, &owner, 42));
    assert!(!value_tip(&tip, &owner, 0));
    assert!(!value_tip(&tip, &owner, 43));
    tip.pid = 8;
    assert!(!value_tip(&tip, &owner, 42));
    tip.pid = 9;
    tip.src_h = 330;
    assert!(!value_tip(&tip, &owner, 42));
}

#[test]
fn anchored_value_label_stays_in_its_own_cell_across_edges_and_size_changes() {
    for size in [28, 45, 48, 72] {
        for x in [1264, 1267, 1309, 1500, 3312, 3341] {
            let dest = value_axis(x, size, 1309, 2032);
            assert!(dest >= 1309 && dest + size <= 3341);
            if x == 1500 {
                assert_eq!(x, dest);
            }
        }
    }
    assert_eq!(value_axis(1754, 28, 619, 1147), 1710);
}

#[test]
fn small_value_labels_can_arrive_before_parent_resolution() {
    let owner = Cell { src: 42, pid: 8, caption_h: 31, cell_w: 1662, cell_h: 922, ..Default::default() };
    let mut tip = Cell {
        src: 51,
        owner: 42,
        pid: 8,
        popup: true,
        cls: "Microsoft.UI.Content.PopupWindowSiteBridge".into(),
        src_w: 48,
        src_h: 29,
        ..Default::default()
    };
    assert!(!tip.command_surface());
    assert!(value_tip(&tip, &owner, 42));
    tip.parent = 62;
    assert!(!value_tip(&tip, &owner, 42));
    tip.parent = 42;
    tip.owner = 61;
    assert!(!value_tip(&tip, &owner, 42));
}

#[test]
fn owner_checks_coalesce_for_a_burst_of_value_changes() {
    let mut c = Cell { active: true, placed: true, ..Default::default() };
    c.check_owner(50);
    c.check_owner(59);
    assert_eq!((c.rebind_at, c.rebind_checks), (66, 2));
    c.rebind_at = 0;
    c.hidden = true;
    c.check_owner(100);
    assert_eq!(c.rebind_at, 0);
}

#[test]
fn partial_dwm_group_never_replaces_an_existing_owner() {
    for (missing, invalid, expected) in
        [(2, 0, vec![101]), (0, 2, vec![101, 102]), (0, 3, vec![101, 102, 103])]
    {
        let mut removed = vec![];
        let staged = stage_pictures(
            [1, 2, 3].into_iter(),
            |h| (h != missing).then_some(100 + h),
            |h, t| {
                assert_eq!(t, 100 + h);
                h != invalid
            },
            |t| removed.push(t),
        );
        assert!(staged.is_none());
        assert_eq!(removed, expected);
    }
    let ordered = stage_pictures(
        [7, 3, 5].into_iter(),
        |h| Some(h + 10),
        |_, _| true,
        |_| panic!("discarded a live picture"),
    );
    assert_eq!(ordered, Some(vec![(7, 17), (3, 13), (5, 15)]));
}

#[test]
fn passive_control_labels_follow_the_captured_application_at_each_scale() {
    for unit in [31, 39, 46, 62] {
        let owner = Cell {
            src: 42,
            pid: 11,
            app_pid: 9,
            caption_h: unit,
            cell_w: 1280,
            cell_h: 720,
            ..Default::default()
        };
        let mut tip = Cell {
            src: 43,
            owner: 42,
            pid: 9,
            popup: true,
            style: WS_POPUP,
            ex_style: WS_EX_NOACTIVATE,
            src_w: unit * 2,
            src_h: unit + 7,
            ..Default::default()
        };
        for class in [
            "tooltips_class32",
            "WindowsForms10.tooltips_class32.app.0.123",
            "Xaml_WindowedPopupClass",
            "Microsoft.UI.Content.PopupWindowSiteBridge",
        ] {
            tip.cls = class.into();
            assert!(value_tip(&tip, &owner, 42));
            assert!(!value_tip(&tip, &owner, 9));
            tip.drag_image = true;
            assert!(!value_tip(&tip, &owner, 42));
            tip.drag_image = false;
        }
        for class in ["#32768", "SysDragImage", "ComboLBox", "not.tooltips_class32", "Chrome_WidgetWin_1"] {
            tip.cls = class.into();
            assert!(!value_tip(&tip, &owner, 42));
        }
    }
}

#[test]
fn only_translated_surfaces_can_schedule_a_check_of_their_own_picture() {
    let mut tip = Cell {
        src: 43,
        owner: 42,
        popup: true,
        active: true,
        placed: true,
        on_site: true,
        site_under: 42,
        thumb_dirty: true,
        ..Default::default()
    };
    assert_eq!(tip.owner_to_check(), None);
    tip.update_popup_mode(true, false, 0);
    assert_eq!(tip.owner_to_check(), Some(42));
    tip.site_under = 99;
    assert_eq!(tip.owner_to_check(), None);
    tip.site_under = 42;
    tip.thumb_applied = true;
    assert_eq!(tip.owner_to_check(), None);
    tip.live_value = true;
    assert_eq!(tip.owner_to_check(), Some(42));
    tip.hidden = true;
    assert_eq!(tip.owner_to_check(), None);
    tip.hidden = false;
    tip.update_popup_mode(false, false, 12);
    assert!(!tip.live_value && !tip.placed);
    assert_eq!(tip.owner_to_check(), None);
}
