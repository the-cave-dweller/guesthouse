//! A popup's pictures, its margins, what lies beneath it, and which window it belongs to.

use super::form::{invalidate, set_backed, update};
use super::native::*;
use super::place::{thumbnail_properties, update_thumbnail};
use super::scan::{register_thumbnail, unregister_thumbnail};
use super::state::*;
use crate::viewer::popup_edges::{lum, margins_of, menu_radius};
use windows_sys::Win32::Graphics::Dwm::DWM_THUMBNAIL_PROPERTIES;
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, HDC, ReleaseDC, SelectObject,
};

// Intersect in the owner's coordinates before translating the source.
// Clamping just the destination would move the sprite at the screen edge.
pub(super) fn owner_crop(c: &Cell, u: &Cell) -> Option<(Rect, Rect)> {
    let bx = 0.max(c.frame.l - c.win.l);
    let by = 0.max(c.frame.t - c.win.t);
    let l = u.x + c.frame.l - u.frame.l;
    let t = u.y + c.frame.t - u.frame.t;
    let d = Rect {
        l: l.max(u.x),
        t: t.max(u.y),
        r: (l + c.src_w - bx).min(u.x + u.cell_w),
        b: (t + c.src_h - by).min(u.y + u.cell_h),
    };
    if d.r <= d.l || d.b <= d.t {
        return None;
    }
    let x = bx + d.l - l;
    let y = by + d.t - t;
    Some((d, Rect { l: x, t: y, r: x + (d.r - d.l), b: y + (d.b - d.t) }))
}

// Keep the blank-surface guard. Sample independent menus at frame
// intervals so two matching margins need not cost another 100 ms.
// Only the complete, separately packed picture can be measured this way.
// Asking an interactive app to paint synchronously blocks input while its
// menu is opening and can return an empty surface on GPU-backed widgets.
pub(super) fn independent_capture(c: &Cell) -> bool {
    c.independent_popup
        && c.placed
        && !c.hidden
        && !c.on_site
        && !c.overflow
        && c.cell_w == c.src_w
        && c.cell_h == c.src_h
}

pub(super) fn has_detail(pixels: &[u32]) -> bool {
    let Some(first) = pixels.first() else { return false };
    pixels.iter().step_by(13).any(|p| {
        [0, 8, 16].into_iter().any(|shift| ((first >> shift) & 255u32).abs_diff((p >> shift) & 255u32) > 12)
    })
}

pub(super) fn retry_insets(c: &mut Cell, now: i64) -> bool {
    c.in_tries += 1;
    let (limit, delay) = if c.independent_popup { (5, 16) } else { (INSET_TRIES_MAX, INSET_RETRY_MS) };
    if c.in_tries >= limit {
        return false;
    }
    c.in_at = now + delay;
    true
}

// ================================================================ Popup margins
// Whether a popup's picture, read over the overlay's dark, is a light one: its middle row and column inside its margins.
pub fn reads_light(px: &[u32], w: i32, h: i32, l: i32, t: i32, r: i32, b: i32) -> bool {
    let (mut sum, mut n) = (0i64, 0i64);
    for x in l..w - r {
        sum += i64::from(lum(px[((h / 2) * w + x) as usize]));
        n += 1;
    }
    for y in t..h - b {
        sum += i64::from(lum(px[(y * w + w / 2) as usize]));
        n += 1;
    }
    n > 0 && sum / n >= LIGHT_MIN_LUM
}

/// Whether a picture is all black, looked at every 37th pixel.
pub fn is_blank(px: &[u32]) -> bool {
    px.iter().step_by(37).all(|&pixel| (pixel & 0xFF_FFFF) == 0)
}

/// A bitmap's 32-bit pixels, from the top row down.
fn read_bits(dc: HDC, bitmap: *mut std::ffi::c_void, w: i32, h: i32) -> Option<Vec<u32>> {
    // SAFETY: the info is a local; the pixels go to a buffer of w x h.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut bits = vec![0u32; (w as usize) * (h as usize)];
        (GetDIBits(dc, bitmap, 0, h as u32, bits.as_mut_ptr().cast(), &mut info, 0) != 0).then_some(bits)
    }
}

// The popup's own picture on black, as large as its thumbnail's source and from the same corner (its frame's), or None.
fn print_popup(c: &Cell, w: i32, h: i32) -> Option<Vec<u32>> {
    let win = c.src;
    if is_hung(win) {
        return None;
    }
    let wr = window_rect(win)?;
    let (ww, wh) = (wr.r - wr.l, wr.b - wr.t);
    let ox = 0.max(c.frame.l - wr.l);
    let oy = 0.max(c.frame.t - wr.t);
    if ww < ox + w || wh < oy + h || ww > 8192 || wh > 8192 {
        return None;
    }
    // SAFETY: the device contexts and bitmap are made and freed here.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, ww, wh);
        let mut bits = None;
        if !dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            let printed = PrintWindow(hwnd(win), dc, PW_RENDERFULLCONTENT) != 0;
            // GetDIBits wants a bitmap that no device context holds
            SelectObject(dc, old);
            if printed && let Some(all) = read_bits(dc, bitmap, ww, wh) {
                let mut part = vec![0u32; (w as usize) * (h as usize)];
                for y in 0..h as usize {
                    let from = (oy as usize + y) * ww as usize + ox as usize;
                    part[y * w as usize..(y + 1) * w as usize].copy_from_slice(&all[from..from + w as usize]);
                }
                bits = Some(part);
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        bits
    }
}

pub(super) fn capture_overlay(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u32>> {
    // SAFETY: as above.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let mut bits = None;
        if !dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            let copied = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            // GetDIBits wants a bitmap that no device context holds
            SelectObject(dc, old);
            if copied {
                bits = read_bits(dc, bitmap, w, h);
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        bits
    }
}

impl Helper {
    // ================================================================ A popup's pictures
    // A new popup's margins are measured in a spot of its own, on the overlay's dark, and until they are known the host is not
    // told of it. That takes as long as the popup takes to open (0.45 s for a menu of Notepad, measured), and all that time
    // its window's picture showed nothing of it, or a grey form of it that was not ours. So a second picture of the popup, whole,
    // lies over its window's picture meanwhile: where the popup really is, and as far as that picture reaches. It stays a moment
    // longer than the measuring: the first picture moves over the window then, and DWM took the second away a frame before it
    // showed the first there (measured: one picture in about fifty of a menu just opened had no menu in it).
    pub fn preview(&mut self, h: Hwnd) {
        let c = &self.cells[h];
        let meanwhile = if c.in_done { now() < c.pre_until } else { !c.on_site };
        let crop = (c.popup && !c.live_value && !c.separate_popup() && c.active && c.placed && meanwhile)
            .then(|| self.site_cell(h))
            .flatten()
            .and_then(|under| owner_crop(c, &self.cells[under]));
        let Some((d, s)) = crop else {
            self.drop_preview(h);
            return;
        };
        if self.cells[h].pre == 0 {
            match register_thumbnail(self.hwnd, self.cells[h].src) {
                Some(pre) => self.cells[h].pre = pre,
                None => return,
            }
        }
        update_thumbnail(self.cells[h].pre, &thumbnail_properties(d, s, true));
    }

    pub fn drop_preview(&mut self, h: Hwnd) {
        let c = &mut self.cells[h];
        if c.pre != 0 {
            unregister_thumbnail(c.pre);
            c.pre = 0;
        }
    }

    // A popup that hid has no picture from that moment. Until the next pass took its picture away, DWM drew in its place what it
    // draws for a window with nothing to show: a grey box with the program's icon (measured, for a frame or two).
    pub fn hide_pictures(&mut self, h: Hwnd) {
        self.drop_preview(h);
        self.unback(h);
        let c = &mut self.cells[h];
        if c.thumb == 0 {
            return;
        }
        // SAFETY: plain values.
        let mut properties: DWM_THUMBNAIL_PROPERTIES = unsafe { std::mem::zeroed() };
        properties.dwFlags = DWM_TNP_VISIBLE;
        properties.fVisible = 0;
        update_thumbnail(c.thumb, &properties);
        // one that shows again before the pass has its picture again
        c.thumb_dirty = true;
    }

    // Finds the margins of the popups whose picture is up. A picture that is not there yet (all black) is tried again shortly.
    // The picture is the popup's own, as DWM has it, on black (PrintPopup): what the popup leaves clear is black in it wherever
    // the popup is shown. Read from the screen it was only so in a spot of its own on the overlay's dark, and a popup with no
    // such spot (a menu of a window nearly as wide as the screen) was shown whole, its shadow's room as part of it, and, pushed
    // in from the screen's edge by that room, beside itself in its window's picture (measured at 1920x1080 and 125 %).
    pub fn measure_insets(&mut self, now: i64) {
        for h in self.cells.keys() {
            let c = &self.cells[h];
            if c.in_done
                || !c.active
                || !c.popup
                || !c.placed
                || c.thumb == 0
                || c.thumb_dirty
                || c.player_placeholder()
                || (c.independent_popup && c.hidden)
                || now < c.in_at
            {
                continue;
            }
            let (w, height) = (c.src_w, c.src_h);
            let sized = (8..=4096).contains(&w) && (8..=4096).contains(&height);
            let independent = sized && independent_capture(c);
            let mut px = if independent {
                capture_overlay(self.vx + c.x, self.vy + c.y, w, height)
            } else if sized {
                print_popup(c, w, height)
            } else {
                None
            };
            // Some composited popups print their background without the
            // shadow. Only a separately packed, complete thumbnail has
            // a known backing. Never sample the parent or a neighbour.
            let mut measured = px.as_deref().map(|picture| margins_of(picture, w, height));
            if sized
                && !independent
                && !c.on_site
                && w == c.cell_w
                && height == c.cell_h
                && measured.is_none_or(|(l, t, r, b)| {
                    [l, t, r, b].iter().all(|&n| n <= 0) || [l, t, r, b].contains(&-1)
                })
                && let Some(image) = capture_overlay(self.vx + c.x, self.vy + c.y, w, height)
            {
                let edges @ (l, t, r, b) = margins_of(&image, w, height);
                let confirmed = [l, t, r, b].iter().filter(|&&n| n > 0).count() >= 3;
                if px.is_none() || confirmed {
                    px = Some(image);
                    measured = Some(edges);
                }
            }
            let unread = px.is_none();
            let blank = px
                .as_deref()
                .is_none_or(|image| if independent { !has_detail(image) } else { is_blank(image) });
            let c = &mut self.cells[h];
            if blank && c.clear_wait == 0 && retry_insets(c, now) {
                continue;
            }
            // A popup whose picture was read and still has nothing in it shows nothing. File Explorer keeps such a window over
            // its right-click menu, as room for a row of buttons that a click on no file does not have: shown, it covered the
            // menu's upper half with the window beneath it (measured). It gets no cell until something is in it, and is looked
            // at again, more and more rarely.
            if blank && !unread {
                c.clear_wait = if c.clear_wait == 0 {
                    CLEAR_RETRY_MS
                } else {
                    (c.clear_wait * 2).min(CLEAR_RETRY_MAX_MS)
                };
                // A late first GPU frame should not inherit the exponential
                // backoff of a permanently empty decoration.
                c.in_at = now + if independent && c.clear_wait == CLEAR_RETRY_MS { 48 } else { c.clear_wait };
                continue;
            }
            // something is in it now: read as a popup that just came
            if c.clear_wait != 0 {
                c.clear_wait = 0;
                c.in_tries = 0;
                c.have_cand = false;
            }
            let (mut l, mut t, mut r, mut b) = (0, 0, 0, 0);
            if let Some((ml, mt, mr, mb)) = measured.filter(|_| !blank) {
                let all = ml >= 0 && mr >= 0 && mt >= 0 && mb >= 0;
                // A WinUI menu opens with an animation, and its picture is not the final one until that is over. Two readings
                // of the same margins, a beat apart, are taken as the real ones; a menu that never settles is shown whole.
                let same = all
                    && c.have_cand
                    && c.cand_l == ml
                    && c.cand_t == mt
                    && c.cand_r == mr
                    && c.cand_b == mb;
                // A separately packed, detailed WinUI surface with no
                // margins needs no second crop. Never accept empty pixels.
                let flush = independent && c.command_surface() && (ml, mt, mr, mb) == (0, 0, 0, 0);
                if !same && !flush && retry_insets(c, now) {
                    if all {
                        c.have_cand = true;
                        c.cand_l = ml;
                        c.cand_t = mt;
                        c.cand_r = mr;
                        c.cand_b = mb;
                    } else {
                        c.have_cand = false;
                    }
                    continue;
                }
                if same {
                    l = ml;
                    r = mr;
                    t = mt;
                    b = mb;
                }
            }
            if l + r >= w - MIN_CELL_SIDE || t + b >= height - MIN_CELL_SIDE {
                l = 0;
                t = 0;
                r = 0;
                b = 0;
            }
            c.menu_radius = px
                .as_deref()
                .filter(|_| l > 0 && r > 0)
                .map_or(0, |image| menu_radius(image, w, height, (l, t, r, b)));
            c.in_l = l;
            c.in_t = t;
            c.in_r = r;
            c.in_b = b;
            c.light = !blank && px.as_deref().is_some_and(|px| reads_light(px, w, height, l, t, r, b));
            c.cell_w = (w - l - r).min(self.ov_w);
            c.cell_h = (height - t - b).min(self.ov_h);
            if c.on_site {
                // the menu alone, still where it really is
                let (x, y) = (self.site_x(&self.cells[h]), self.site_y(&self.cells[h]));
                let c = &mut self.cells[h];
                c.x = x;
                c.y = y;
            } else {
                // its margins known, it may lie wholly over its window
                self.place_inside(h);
            }
            let c = &mut self.cells[h];
            c.in_done = true;
            c.thumb_dirty = true;
            if c.pre != 0 {
                c.pre_until = now + PREVIEW_HOLD_MS;
            }
            self.apply_thumbs();
            // what Back painted is on the screen before the host hears of the popup
            update(self.hwnd);
        }
    }

    // ================================================================ What lies beneath a popup
    // What a popup lets through (the acrylic of a WinUI menu, its round corners) shows what lies under its picture on the overlay.
    // Over its window that is the window (PlaceInside). In a spot of its own it was the overlay's dark: a light menu that hangs
    // out of its window came out grey, with dark wedges at its corners (measured). So a popup that reads light has white beneath
    // it there, as it has over a white window: it is its own colour, and its corners are square in it. A dark one keeps the dark.
    pub fn back(&mut self, h: Hwnd) {
        let c = &self.cells[h];
        let mut want = Rect::default();
        if c.active && c.popup && c.light && c.in_done && c.placed && !c.on_site && !c.hidden {
            // and the pixel beyond (CellGap)
            want = Rect { l: c.x, t: c.y, r: c.x + c.cell_w + 1, b: c.y + c.cell_h + 1 };
        }
        if want == c.backed {
            return;
        }
        self.unback(h);
        self.cells[h].backed = want;
        set_backed(h, want);
        if want.r > want.l {
            invalidate(self.hwnd, want);
        }
    }

    pub fn unback(&mut self, h: Hwnd) {
        let backed = self.cells[h].backed;
        if backed.r > backed.l {
            invalidate(self.hwnd, backed);
        }
        self.cells[h].backed = Rect::default();
        set_backed(h, Rect::default());
    }

    // ================================================================ Popup parents
    // Owner chain first: the outermost owner that is an app window here. An owner the user never sees (a toolkit's hidden
    // window that owns every window of the program) has no cell and would leave the popup with nothing to hang on. Failing
    // that, the app window the popup lies over the most, windows of the same process before others.
    pub fn compute_parents(&mut self) {
        for h in self.cells.keys() {
            if !self.cells[h].active {
                continue;
            }
            let owner_cell = if self.cells[h].popup { 0 } else { self.owner_cell_of(&self.cells[h]) };
            {
                let c = &mut self.cells[h];
                c.parent = 0;
                c.has_rel = false;
                c.owner_cell = owner_cell;
                if !c.popup {
                    continue;
                }
            }
            let c = &self.cells[h];
            let mut root = 0;
            let mut o = c.owner;
            let mut depth = 0;
            while o != 0 && depth < 8 {
                if self.cells.get(o).is_some_and(|oc| oc.active) {
                    root = o;
                }
                o = get_window(o, GW_OWNER);
                depth += 1;
            }
            let mut parent = 0;
            if c.host_file_preview()
                && c.shell_source != 0
                && self
                    .cells
                    .get(c.shell_source)
                    .is_some_and(|p| p.active && !p.popup && !p.iconic && p.pid == c.pid)
            {
                parent = c.shell_source;
            } else if root != 0 {
                parent = root;
            } else {
                let mut best = 0i64;
                let mut best_h: Hwnd = 0;
                for b in self.cells.values() {
                    if b.src == c.src || !b.active || b.popup || b.iconic {
                        continue;
                    }
                    let same_app = c.pid != 0 && (b.pid == c.pid || b.app_pid == c.pid);
                    if c.stray && !same_app {
                        continue;
                    }
                    let ix = i64::from(c.frame.r.min(b.frame.r)) - i64::from(c.frame.l.max(b.frame.l));
                    let iy = i64::from(c.frame.b.min(b.frame.b)) - i64::from(c.frame.t.max(b.frame.t));
                    if ix <= 0 || iy <= 0 {
                        continue;
                    }
                    let score = ix * iy + if same_app { 1i64 << 40 } else { 0 };
                    if score > best || (score == best && b.z < self.z_of(best_h)) {
                        best = score;
                        best_h = b.src;
                    }
                }
                if best_h != 0 {
                    parent = best_h;
                }
            }
            self.cells[h].parent = parent;
            if parent != 0 {
                let pf = match self.cells.get(parent) {
                    Some(pc) if !pc.iconic => {
                        // The parent surface begins at its visible edge, too.
                        let mut frame = pc.frame;
                        frame.l += pc.in_l;
                        frame.t += pc.in_t;
                        Some(frame)
                    }
                    _ => frame_or_rect(parent),
                };
                let Some(pf) = pf else { continue };
                let c = &mut self.cells[h];
                c.has_rel = true;
                c.rel_x = c.frame.l + c.in_l - pf.l;
                c.rel_y = c.frame.t + c.in_t - pf.t;
            }
        }
    }

    fn z_of(&self, h: Hwnd) -> i32 {
        self.cells.get(h).map_or(i32::MAX, |c| c.z)
    }
}

#[test]
fn a_hosted_popup_prefers_the_frame_over_a_larger_unrelated_overlap() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicIsize},
    };
    let shared = Arc::new(Shared {
        key: String::new(),
        links: Mutex::new(Links::default()),
        host_maximizes: AtomicBool::new(false),
        unauthenticated: AtomicI32::new(0),
        window: AtomicIsize::new(0),
        jobs: Mutex::new(None),
    });
    let mut helper = Helper::new(shared, String::new(), 1);
    let frame = Rect { l: 0, t: 0, r: 250, b: 200 };
    for (src, pid, app_pid, popup, r) in
        [(1, 11, 77, false, 30), (2, 12, 12, false, 250), (3, 77, 77, true, 250)]
    {
        helper.cells.insert(Cell {
            src,
            pid,
            app_pid,
            popup,
            active: true,
            frame: Rect { r, ..frame },
            ..Cell::default()
        });
    }
    helper.compute_parents();
    assert_eq!(helper.cells[3].parent, 1);
    helper.cells[1].app_pid = 0;
    helper.compute_parents();
    assert_eq!(helper.cells[3].parent, 2);
}
