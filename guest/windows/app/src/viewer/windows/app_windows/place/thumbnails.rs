//! DWM thumbnail crops, grouped registration and refresh.

use super::super::native::*;
use super::super::popups;
use super::super::scan::{register_thumbnail, unregister_thumbnail};
use super::super::state::{Helper, SETTLE_MS};
use super::site_window;
use windows_sys::Win32::Graphics::Dwm::{DWM_THUMBNAIL_PROPERTIES, DwmUpdateThumbnailProperties};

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

impl Helper {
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
                .and_then(|u| popups::owner_crop(c, u));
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
