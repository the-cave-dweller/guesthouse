//! Optional geometry for viewers that composite top-level windows.
//! The overlay already transports the colour image. Never sample the screen
//! or infer holes from the colour of a pixel.
use super::native::{self, hwnd, window_rect};
use super::state::{ALPHA_FOR_CURE, Cell};
use std::fmt::Write;
use std::sync::OnceLock;
use windows_sys::Win32::Graphics::Dwm::DWMWA_SYSTEMBACKDROP_TYPE;
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetRegionData, GetWindowRgn};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetLayeredWindowAttributes, GetWindowDisplayAffinity};

const MAX_RECTS: usize = 256;

// A new frame rectangle invalidates the mask immediately. A move or
// resize of this same window must not turn into a DWM query per frame.
#[derive(Clone, Debug)]
pub struct Sample {
    at: i64,
    frame: native::Rect,
    source: Source,
    value: Option<String>,
    backdrop: OnceLock<Option<i32>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    src: native::Hwnd,
    pid: u32,
    app_pid: u32,
    owner: native::Hwnd,
    parent: native::Hwnd,
    popup: bool,
    overflow: bool,
}

impl Source {
    fn of(c: &Cell) -> Self {
        Self {
            src: c.src,
            pid: c.pid,
            app_pid: c.app_pid,
            owner: c.owner,
            parent: c.parent,
            popup: c.popup,
            overflow: c.overflow,
        }
    }
}

pub fn refresh(c: &mut Cell, at: i64) {
    if c.hidden
        || !c.placed
        || c.iconic
        || c.cloaked
        || (c.overflow && (!c.fg || c.popup || c.on_site))
        || c.pid == 0
    {
        c.coverage = None;
        return;
    }
    let frame = native::Rect {
        l: c.frame.l + c.in_l,
        t: c.frame.t + c.in_t,
        r: c.frame.r - c.in_r,
        b: c.frame.b - c.in_b,
    };
    let source = Source::of(c);
    let cached = c.coverage.as_ref().filter(|s| s.source == source && at - s.at < 150);
    if cached.is_some_and(|s| c.popup || s.frame == frame) {
        return;
    }
    // Popup pixels belong to their own composition path. They can have
    // a system backdrop, but must never acquire a top-level region mask.
    // Defer popup eligibility until a viewer actually asks for planes.
    let allowed = c.popup || permitted(c);
    let value = if allowed && !c.popup && !c.overflow { describe(c, frame) } else { None };
    let backdrop =
        if allowed { cached.map(|s| s.backdrop.clone()).unwrap_or_default() } else { OnceLock::from(None) };
    // Keep the original expiry through a continuous resize.
    c.coverage = Some(Sample { at: cached.map_or(at, |s| s.at), frame, source, value, backdrop });
}

fn permitted(c: &Cell) -> bool {
    if native::thread_process(c.src).1 != c.pid {
        return false;
    }
    let mut affinity = 0;
    // SAFETY: a read-only query with a correctly sized output.
    unsafe { GetWindowDisplayAffinity(hwnd(c.src), &mut affinity) != 0 && affinity == 0 }
}

// Only the negotiated plane writer asks for this property. Capture
// changes the corner preference, never the system backdrop attribute.
// An automatic or unsupported value provides no usable material hint.
pub(super) fn backdrop(c: &Cell) -> Option<i32> {
    let s = c.coverage.as_ref().filter(|s| s.source == Source::of(c))?;
    s.material(|| {
        if c.popup && !permitted(c) {
            return None;
        }
        native::dwm_int(c.src, DWMWA_SYSTEMBACKDROP_TYPE as u32)
    })
}

impl Sample {
    fn material(&self, query: impl FnOnce() -> Option<i32>) -> Option<i32> {
        *self.backdrop.get_or_init(|| query().filter(|v| (1..=4).contains(v)))
    }
}

pub fn current(c: &Cell) -> Option<&str> {
    c.coverage.as_ref()?.value.as_deref()
}

/// The optional array carries opacity followed by visible rectangles in
/// guest pixels relative to the frame. Missing data means ordinary capture.
fn describe(c: &Cell, frame: native::Rect) -> Option<String> {
    let h = hwnd(c.src);
    let (mut alpha, mut flags) = (255, 0);
    // SAFETY: no colour key is requested. A per-pixel layered window
    // has no constant opacity and can still have an explicit region.
    if unsafe { GetLayeredWindowAttributes(h, std::ptr::null_mut(), &mut alpha, &mut flags) } != 0 {
        if flags != native::LWA_ALPHA {
            return None;
        }
        if alpha == 0 {
            return Some("[0]".into());
        }
        if alpha == ALPHA_FOR_CURE {
            alpha = 255;
        }
    } else {
        alpha = 255;
    }
    let win = window_rect(c.src)?;
    let (x, y) = (frame.l.checked_sub(win.l)?, frame.t.checked_sub(win.t)?);
    let (w, hgt) = (frame.r.checked_sub(frame.l)?, frame.b.checked_sub(frame.t)?);
    if x < 0
        || y < 0
        || win.r < frame.r
        || win.b < frame.b
        || w != c.cell_w
        || hgt != c.cell_h
        || !(1..=8192).contains(&w)
        || !(1..=8192).contains(&hgt)
    {
        return None;
    }
    // SAFETY: this scratch region belongs to this call. GetRegionData
    // writes at most the supplied byte count to an aligned DWORD buffer.
    let mut words = [0i32; 8 + MAX_RECTS * 4];
    let (kind, size) = unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_null() {
            return None;
        }
        let kind = GetWindowRgn(h, region);
        let size = if matches!(kind, 2 | 3) {
            GetRegionData(region, std::mem::size_of_val(&words) as u32, words.as_mut_ptr().cast())
        } else {
            0
        };
        DeleteObject(region);
        (kind, size)
    };
    let mut out = format!("[{alpha}");
    if kind != 0 {
        let n = usize::try_from(words[2]).ok()?;
        if words[0] != 32 || words[1] != 1 || !(1..=MAX_RECTS).contains(&n) || size as usize != 32 + 16 * n {
            return None;
        }
        let mut visible = 0i64;
        for r in words[8..8 + 4 * n].chunks_exact(4) {
            let l = r[0].checked_sub(x)?.max(0);
            let t = r[1].checked_sub(y)?.max(0);
            let right = r[2].checked_sub(x)?.min(w);
            let bottom = r[3].checked_sub(y)?.min(hgt);
            if right <= l || bottom <= t {
                continue;
            }
            visible += i64::from(right - l) * i64::from(bottom - t);
            write!(out, ",{l},{t},{},{}", right - l, bottom - t).ok()?;
        }
        if visible == 0 {
            return None;
        }
        if visible == i64::from(w) * i64::from(hgt) {
            out = format!("[{alpha}");
        }
    }
    out.push(']');
    (out != "[255]").then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_unsupported_and_failed_hints_are_cached_without_a_fabricated_material() {
        for value in [None, Some(0), Some(-1), Some(5), Some(2)] {
            let sample = Sample {
                at: 0,
                frame: native::Rect::default(),
                source: Source::of(&Cell::default()),
                value: None,
                backdrop: OnceLock::new(),
            };
            let wanted = if value == Some(2) { value } else { None };
            assert_eq!(sample.material(|| value), wanted);
            assert_eq!(sample.material(|| panic!("duplicate query")), wanted);
        }
    }

    #[test]
    fn popup_material_has_no_region_and_follows_its_source() {
        let mut c = Cell { pid: 21, src: 55, owner: 13, popup: true, placed: true, ..Cell::default() };
        assert_eq!(backdrop(&c), None);
        for material in 1..=4 {
            c.coverage = Some(Sample {
                at: 100,
                frame: c.frame,
                source: Source::of(&c),
                value: None,
                backdrop: OnceLock::from(Some(material)),
            });
            c.frame.r += 8;
            refresh(&mut c, 230);
            assert_eq!(current(&c), None);
            assert_eq!(backdrop(&c), Some(material));
            let mut other = c.clone();
            other.owner += 1;
            assert_eq!(backdrop(&other), None);
            other.owner = c.owner;
            other.pid += 1;
            assert_eq!(backdrop(&other), None);
            let mut wire = String::new();
            super::super::planes::describe(&mut wire, &c);
            assert!(wire.ends_with(&format!(r#","backdrop":{material}}}"#)));
        }
        c.hidden = true;
        refresh(&mut c, 240);
        assert_eq!(backdrop(&c), None);
    }
}
