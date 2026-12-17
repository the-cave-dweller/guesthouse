//! Reading windows and the scan that decides which have cells.

use super::native::*;
use super::state::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetTitleBarInfo, TITLEBARINFO};

// ================================================================ Reading windows
unsafe extern "system" fn enum_collect(h: HWND, list: LPARAM) -> i32 {
    // SAFETY: the list is the one top_windows lent for the call.
    unsafe { (*(list as *mut Vec<Hwnd>)).push(h as Hwnd) };
    1
}

/// The top-level windows, from the top of the z-order.
pub fn top_windows() -> Vec<Hwnd> {
    let mut list: Vec<Hwnd> = Vec::new();
    // SAFETY: the list outlives the call, which is all the callback sees it in.
    unsafe { EnumWindows(Some(enum_collect), (&raw mut list) as LPARAM) };
    list
}

// A system chooser may have no GW_OWNER, even when it disabled its caller.
// Only admit an interactive top-level tool that actually took the foreground.
// Menus, notifications, drag visuals and shell background windows stay filtered.
pub(super) fn interactive_tool(style: i64, ex: i64, foreground: bool, admitted: bool) -> bool {
    let required = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    (foreground || admitted)
        && style & WS_CAPTION == WS_CAPTION
        && style & WS_DISABLED == 0
        && ex & required == required
        && ex & (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) == 0
}

fn dialog_origin(cells: &Cells, dialog: Hwnd, now: i64) -> Option<(Hwnd, i32)> {
    // Atlas coordinates are unrelated to interaction. Prefer the last active
    // caller and keep its creation stamp so a recycled HWND cannot inherit it.
    cells
        .values()
        .filter(|c| c.src != dialog && c.active && !c.popup && !c.iconic && c.dialog_origin.is_none())
        .filter_map(|c| c.last_active_at.map(|at| (at, c)))
        .filter(|(at, _)| (0..=1800).contains(&(now - at)))
        .max_by_key(|(at, c)| (*at, c.style & WS_DISABLED != 0))
        .map(|(_, c)| (c.src, c.stamp))
}

#[test]
fn a_foreground_chooser_is_a_dialog_even_without_a_win32_owner() {
    let tool = 0x200188;
    let caption = 0x14c00000;
    assert!(interactive_tool(caption, tool, true, false));
    assert!(interactive_tool(caption, tool, false, true));
    assert!(!interactive_tool(caption, tool, false, false));
    for reject in [WS_EX_NOACTIVATE, WS_EX_TRANSPARENT] {
        assert!(!interactive_tool(caption, tool | reject, true, false));
    }
    assert!(!interactive_tool(WS_POPUP, tool, true, false));
    assert!(!interactive_tool(caption, WS_EX_TOOLWINDOW, true, false));
    let mut cells = Cells::default();
    for (src, at) in [(4, 1000), (6, 1150), (7, 1200)] {
        cells.insert(Cell {
            src,
            stamp: 2,
            active: true,
            last_active_at: Some(at),
            popup: src == 7,
            ..Cell::default()
        });
    }
    assert_eq!(dialog_origin(&cells, 12, 1250), Some((6, 2)));
    assert_eq!(dialog_origin(&cells, 12, 3000), None);
}

pub fn is_known_popup_class(cls: &str) -> bool {
    let cls = cls.to_lowercase();
    POPUP_CLASS_PARTS.iter().any(|part| cls.contains(&part.to_lowercase()))
}

/// The size DWM gives the window's picture, or None.
pub fn thumbnail_size(thumb: isize) -> Option<(i32, i32)> {
    let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
    // SAFETY: the size is a local.
    (unsafe { DwmQueryThumbnailSourceSize(thumb, &mut size) } == 0).then_some((size.cx, size.cy))
}

/// A thumbnail of the window on the overlay, or None.
pub fn register_thumbnail(overlay: Hwnd, h: Hwnd) -> Option<isize> {
    let mut thumb = 0isize;
    // SAFETY: the id is written to a local.
    (unsafe { DwmRegisterThumbnail(hwnd(overlay), hwnd(h), &mut thumb) } == 0).then_some(thumb)
}

pub fn unregister_thumbnail(thumb: isize) {
    // SAFETY: a thumbnail this helper registered.
    unsafe { DwmUnregisterThumbnail(thumb) };
}

// A borderless program can change its styles in several events on the
// same HWND. Size alone also matches tool windows and shell overlays.
pub(super) fn fullscreen_window(p: &Probe, previous: Option<&Cell>, desktop: Rect) -> bool {
    !p.iconic
        && p.owner == 0
        && p.pid != 0
        && desktop.r > desktop.l
        && desktop.b > desktop.t
        && p.frame == desktop
        && p.style & (WS_POPUP | WS_CAPTION) == WS_POPUP
        && p.ex & (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW) == 0
        && !is_known_popup_class(&p.cls)
        && (p.style & WS_SYSMENU != 0
            || previous.is_some_and(|old| old.src == p.h && old.pid == p.pid && old.cls == p.cls && old.told))
}

impl Cell {
    pub(super) fn surface_role(&mut self, p: &Probe, full: bool, now: i64, w: i32, h: i32) {
        let popup = p.popup && !full;
        let changed = self.popup != popup || self.native_fullscreen != full;
        self.stray = p.stray && !full;
        self.popup = popup;
        self.native_fullscreen = full;
        if changed || (!popup && !self.in_done) {
            // A toplevel can never finish an outstanding popup measurement.
            // Discard it, including placement against the old parent.
            self.in_done = !popup;
            self.in_at = now + INSET_FIRST_MS;
            self.in_tries = 0;
            self.have_cand = false;
            self.clear_wait = 0;
            self.in_l = 0;
            self.in_t = 0;
            self.in_r = 0;
            self.in_b = 0;
            self.pre_until = 0;
            self.menu_radius = 0;
            self.light = false;
            self.placed = false;
            self.on_site = false;
            self.overflow = false;
            self.move_at = 0;
            self.host_size = None;
            self.cell_w = self.src_w.min(w);
            self.cell_h = self.src_h.min(h);
            self.thumb_dirty = true;
        }
    }
}

impl Helper {
    // The program's file name, as the host lists it. Cached; the cache is dropped every 30 s so reused process ids are looked up again.
    pub fn exe_of(&mut self, pid: u32) -> String {
        let now = now();
        if now - self.exe_names_at > 30000 {
            self.exe_names.clear();
            self.exe_names_at = now;
        }
        if let Some(name) = self.exe_names.get(&pid) {
            return name.clone();
        }
        let path = full_path_of(pid);
        let name = if path.is_empty() { "?".to_owned() } else { file_name(&path).to_owned() };
        self.exe_names.insert(pid, name.clone());
        name
    }

    // Decides whether a top-level window is one a cell is made for. Cheap tests first.
    fn probe_window(&self, h: Hwnd, foreground: bool, planes: bool) -> Option<Probe> {
        let iconic = is_iconic(h);
        if !is_window_visible(h) && !iconic {
            return None;
        }
        let (_, pid) = thread_process(h);
        if pid == self.my_pid {
            return None;
        }
        let cls = class_of(h);
        // Notification presenters have no owner and can intersect any
        // cell in the packed desktop. Never attach one as an app popup.
        if planes
            && (cls.eq_ignore_ascii_case("ToastWnd")
                || cls.eq_ignore_ascii_case("ToastWindowClass")
                || (matches!(
                    cls.as_str(),
                    "Windows.UI.Core.CoreWindow"
                        | "XamlExplorerHostIslandWindow"
                        | "Windows.UI.Composition.DesktopWindowContentBridge"
                ) && file_name(&full_path_of(pid)).eq_ignore_ascii_case("ShellExperienceHost.exe")))
        {
            return None;
        }
        if ALWAYS_SKIP.contains(&cls.as_str()) {
            return None;
        }
        if cloaked(h) && !iconic {
            return None;
        }

        let st = window_long(h, GWL_STYLE) & MASK32;
        let ex = window_long(h, GWL_EXSTYLE) & MASK32;
        let owner = get_window(h, GW_OWNER);
        let known = is_known_popup_class(&cls);
        let caption = (st & WS_CAPTION) == WS_CAPTION;
        let toolish = (ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE)) != 0;
        // A popup is a menu, tip or drop-down: a known class, or a window with no title bar that is a tool window,
        // never activates, or is an owned WS_POPUP. A heuristic.
        let popup = known || (!caption && (toolish || (owner != 0 && (st & WS_POPUP) != 0)));
        let stray = (ex & WS_EX_TOOLWINDOW) != 0 && owner == 0 && !known;
        let dialog = stray
            && planes
            && interactive_tool(
                st,
                ex,
                foreground,
                self.cells.get(h).is_some_and(|c| c.active && !c.popup && c.pid == pid && c.cls == cls),
            );
        let stray = stray && !dialog;
        if stray && (caption || (st & WS_POPUP) == 0) {
            return None;
        }

        let mut frame = Rect::default();
        if !iconic {
            frame = frame_or_rect(h)?;
            if frame.r - frame.l < MIN_CELL_SIDE || frame.b - frame.t < MIN_CELL_SIDE {
                return None;
            }
        }
        Some(Probe { h, owner, pid, cls, style: st, ex, popup, stray, iconic, frame })
    }

    // ================================================================ Scan: which windows have cells
    pub fn scan(&mut self, now: i64) {
        self.last_scan = now;
        self.raise_overlay();
        let mut list = top_windows();
        let fg = foreground_window();
        let mut seen = std::collections::HashSet::new();
        let planes = self.desktop_kind == "normal"
            && self.current().is_some_and(|l| l.wants_planes.load(std::sync::atomic::Ordering::Relaxed));
        // Some system surfaces aren't returned by EnumWindows. Only add the
        // actual foreground dialog, after the same visibility and style checks.
        if planes
            && fg != 0
            && !list.contains(&fg)
            && let Some(p) = self.probe_window(fg, true, planes)
            && interactive_tool(p.style, p.ex, true, false)
        {
            list.insert(0, fg);
        }
        let file_preview = planes
            && self
                .current()
                .is_some_and(|l| l.wants_file_preview.load(std::sync::atomic::Ordering::Relaxed));
        let shell_preview = file_preview
            && self
                .current()
                .is_some_and(|l| l.wants_shell_preview.load(std::sync::atomic::Ordering::Relaxed));
        let mut z = 0;
        let desktop = Rect { l: self.vx, t: self.vy, r: self.vx + self.ov_w, b: self.vy + self.ov_h };
        for h in list {
            z += 1;
            let Some(p) = self.probe_window(h, h == fg, planes) else { continue };
            let fresh = self.cells.get(h).is_none_or(|c| !c.active);
            let origin = if fresh
                && planes
                && p.owner == 0
                && !p.popup
                && interactive_tool(p.style, p.ex, h == fg, false)
            {
                dialog_origin(&self.cells, h, now)
            } else {
                None
            };
            if !self.cells.contains(h) {
                // a window first seen minimized has no known size yet; it gets its cell when restored
                if p.iconic {
                    continue;
                }
                if !self.new_cell(&p, now) {
                    continue;
                }
            } else if !self.cells[h].active && !self.wake(h, now) {
                // thumbnail could not be registered; stays dormant, tried again next scan
                continue;
            }
            seen.insert(h);
            {
                let c = &mut self.cells[h];
                c.z = z;
                c.fg = h == fg;
                if fresh {
                    c.dialog_origin = origin;
                }
                if c.fg && !p.popup {
                    c.last_active_at = Some(now);
                }
                c.style = p.style;
                c.ex_style = p.ex;
                c.owner = p.owner;
                let full = planes && fullscreen_window(&p, Some(c), desktop);
                c.surface_role(&p, full, now, self.ov_w, self.ov_h);
                c.update_popup_mode(planes, file_preview, now);
                if !shell_preview || fresh {
                    c.set_shell_source(0);
                }
                if shell_preview && c.drag_image && !c.host_file_preview() {
                    c.set_shell_source(super::place::shell_drag_source(c.pid));
                }
            }
            self.read_state(h, now);
            self.cells[h].loc_dirty = false;
            if now - self.cells[h].title_at >= TITLE_MS {
                let c = &mut self.cells[h];
                c.title = text_of(h);
                c.title_at = now;
                c.name_dirty = false;
            }
            if self.cells[h].needs_identity(now) {
                self.identify(h, now);
            }
            if !self.cells[h].popup {
                self.keep_cured(h);
            }
            if !self.cells[h].popup {
                self.unzoom(h);
            }
        }
        // Cells whose window did not qualify this time.
        for h in self.cells.keys() {
            if seen.contains(&h) {
                continue;
            }
            if !is_window(h) {
                self.release(h);
                continue;
            }
            let c = &self.cells[h];
            if c.active {
                self.sleep(h, now);
            } else if now - c.dormant_at >= (if c.popup { POPUP_GRACE_MS } else { GRACE_MS }) {
                self.release(h);
            }
        }
    }

    fn new_cell(&mut self, p: &Probe, now: i64) -> bool {
        let Some(thumb) = register_thumbnail(self.hwnd, p.h) else { return false };
        let (mut sw, mut sh) = (p.frame.r - p.frame.l, p.frame.b - p.frame.t);
        if let Some((w, h)) = thumbnail_size(thumb).filter(|&(w, h)| w > 0 && h > 0) {
            sw = w;
            sh = h;
        }
        if sw <= 0 || sh <= 0 {
            unregister_thumbnail(thumb);
            return false;
        }
        self.order_counter += 1;
        let exe = self.exe_of(p.pid);
        let c = Cell {
            src: p.h,
            thumb,
            order: self.order_counter,
            stamp: self.order_counter,
            pid: p.pid,
            born_at: now,
            exe,
            ..Cell::default()
        };
        self.cells.insert(c);
        self.identify(p.h, now);
        let (ov_w, ov_h) = (self.ov_w, self.ov_h);
        let c = &mut self.cells[p.h];
        c.cls = p.cls.clone();
        c.title = text_of(p.h);
        c.title_at = now;
        c.style = p.style;
        c.ex_style = p.ex;
        c.owner = p.owner;
        c.popup = p.popup;
        c.stray = p.stray;
        c.frame = p.frame;
        c.win = p.frame;
        c.active = true;
        c.thumb_dirty = true;
        c.in_done = !c.popup;
        c.in_at = now + INSET_FIRST_MS;
        c.schedule_rebind(now);
        c.src_w = sw;
        c.src_h = sh;
        c.cell_w = sw.min(ov_w);
        c.cell_h = sh.min(ov_h);
        let popup = c.popup;
        self.read_caption(p.h);
        if !popup {
            self.cut_to_monitor(p.h);
            // "when it first appears": before it can be covered
            self.cure(p.h);
        }
        self.square(p.h);
        true
    }

    fn wake(&mut self, h: Hwnd, now: i64) -> bool {
        let Some(thumb) = register_thumbnail(self.hwnd, self.cells[h].src) else { return false };
        let c = &mut self.cells[h];
        c.thumb = thumb;
        c.active = true;
        c.thumb_dirty = true;
        c.thumb_applied = false;
        // shown anew, it may have something in it
        if c.clear_wait != 0 {
            c.clear_wait = 0;
            c.in_tries = 0;
            c.in_at = now + INSET_FIRST_MS;
        }
        // its place was given to another meanwhile: it is placed again
        let (popup, placed, x, y, w, height) = (c.popup, c.placed, c.x, c.y, c.cell_w, c.cell_h);
        self.read_caption(h);
        if popup && placed && self.collides(h, popup, x, y, w, height) {
            self.cells[h].placed = false;
        }
        true
    }

    // The window stopped qualifying (hidden, cloaked, filtered) but still exists: keep its place for a grace period.
    fn sleep(&mut self, h: Hwnd, now: i64) {
        self.drop_preview(h);
        self.unback(h);
        let c = &mut self.cells[h];
        if c.thumb != 0 {
            unregister_thumbnail(c.thumb);
            c.thumb = 0;
        }
        c.active = false;
        c.dormant_at = now;
        c.thumb_applied = false;
    }

    pub fn release(&mut self, h: Hwnd) {
        self.drop_preview(h);
        self.unback(h);
        let c = &mut self.cells[h];
        if c.thumb != 0 {
            unregister_thumbnail(c.thumb);
            c.thumb = 0;
        }
        self.uncure(h);
        self.unsquare(h);
        self.cells.remove(h);
    }

    pub fn release_all(&mut self) {
        for h in self.cells.keys() {
            self.release(h);
        }
    }

    // Reads the window's real rectangles, minimized state and picture size.
    pub fn read_state(&mut self, h: Hwnd, now: i64) {
        let sizes_guard_until = self.sizes_guard_until;
        let c = &mut self.cells[h];
        let iconic = is_iconic(h);
        if c.iconic != iconic {
            c.iconic = iconic;
            c.thumb_dirty = true;
        }
        c.cloaked = cloaked(h);
        // GetWindowRect says -32000 and the thumbnail size means nothing: keep the last values
        if c.iconic {
            return;
        }
        let read = window_rect(h);
        if let Some(w) = read.filter(|_| c.away_w > 0) {
            // Its size from before the screen changed is on its way back to it (PutSizesBack). Until it has it, the size Windows
            // left it at is not taken, only its place: taken, its host window followed it down and up again.
            if (w.r - w.l != c.away_w || w.b - w.t != c.away_h) && !is_zoomed(h) {
                let (dx, dy) = (w.l - c.win.l, w.t - c.win.t);
                c.win.l += dx;
                c.win.r += dx;
                c.win.t += dy;
                c.win.b += dy;
                c.frame.l += dx;
                c.frame.r += dx;
                c.frame.t += dy;
                c.frame.b += dy;
                return;
            }
            // kept a while after a scale of Windows' own
            if !(c.told && now < sizes_guard_until) {
                c.away_w = 0;
                c.away_h = 0;
            }
        }
        if let Some(w) = read {
            c.win = w;
        }
        let placeholder = c.player_placeholder();
        let previous_frame = c.frame;
        c.frame = dwm_rect(h, DWMWA_EXTENDED_FRAME_BOUNDS).unwrap_or(c.win);
        // The frame can change before DWM reports a new source size.
        c.thumb_dirty |= placeholder != c.player_placeholder();
        if previous_frame != c.frame
            && !c.popup
            && (c.native_fullscreen
                || (c.frame.l == self.vx
                    && c.frame.t == self.vy
                    && c.frame.r == self.vx + self.ov_w
                    && c.frame.b == self.vy + self.ov_h))
        {
            // Location changes can arrive without a show or style event.
            self.scan_due = true;
        }
        if c.drag_image && !c.host_file_preview() && c.frame != previous_frame {
            c.placed = false;
            c.thumb_dirty = true;
        }
        let (mut sw, mut sh) = (0, 0);
        if c.thumb != 0
            && let Some((w, height)) = thumbnail_size(c.thumb)
        {
            sw = w;
            sh = height;
        }
        if sw <= 0 || sh <= 0 {
            sw = c.frame.r - c.frame.l;
            sh = c.frame.b - c.frame.t;
        }
        if sw > 0 && sh > 0 && (sw != c.src_w || sh != c.src_h) {
            self.on_src_size(h, sw, sh, now);
        }
    }

    // The title bar as Windows reports it for this window: its height down from the top of the frame, and the width of the
    // caption buttons at its right end. A window that has no title bar, or reports none, gets 0. Read when the window is
    // first seen and when its size changes, which is when a title bar changes.
    pub fn read_caption(&mut self, h: Hwnd) {
        let c = &mut self.cells[h];
        // SAFETY: a read-only query. A disappearing window can return zero.
        c.dpi = match unsafe { GetDpiForWindow(hwnd(c.src)) } {
            0 => 96,
            dpi => dpi,
        };
        c.caption_layout = None;
        if c.popup {
            c.caption_h = 0;
            c.buttons_w = 0;
            return;
        }
        let (mut height, mut buttons) = (0, 0);
        // SAFETY: the info is a local of the size it says.
        let mut info: TITLEBARINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<TITLEBARINFO>() as u32;
        if (c.style & WS_CAPTION) == WS_CAPTION
            // SAFETY: as above.
            && unsafe { GetTitleBarInfo(hwnd(c.src), &mut info) } != 0
            && (info.rgstate[0] & (STATE_SYSTEM_INVISIBLE | STATE_SYSTEM_OFFSCREEN)) == 0
        {
            height = 0.max(info.rcTitleBar.bottom - c.frame.t);
            if let Some(b) = dwm_rect(c.src, DWMWA_CAPTION_BUTTON_BOUNDS) {
                buttons = 0.max(b.r - b.l);
                // ClientToScreen measures how much of the caption is really
                // outside the client area. Extended tabs can start at y=0.
                // Report only measured DWM controls, never the estimate below.
                let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                // SAFETY: origin is a writable point, hwnd belongs to this scan.
                if unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd(c.src), &mut origin) } != 0
                {
                    let dx = c.win.l - c.frame.l;
                    let dy = c.win.t - c.frame.t;
                    c.caption_layout = Some([origin.y - c.frame.t, b.l + dx, b.t + dy, b.r + dx, b.b + dy]);
                }
            }
            // Store apps (Calculator, Settings) draw their title bar in a frame window that reports no button bounds. Without a width the
            // host's drag strip would cover the buttons, so the width is worked out from the style, as Windows' own buttons are 46 px
            // (at 100%) wide, and a little more is left for the border at the right.
            if buttons == 0 && (c.style & WS_SYSMENU) != 0 {
                let count = 1 + if (c.style & (WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) != 0 { 2 } else { 0 };
                buttons = (count * 46 + 8) * c.dpi as i32 / 96;
            }
        }
        c.caption_h = height;
        c.buttons_w = buttons;
    }
}
