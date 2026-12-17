//! Optional native stacking information and read-only point observations.
//! The atlas is in packing order. Only frame coordinates address real HWNDs.
use super::elements::{self, Target};
use super::json::{Value, num, text};
use super::link::answer;
use super::native::*;
use super::state::*;
use std::sync::{Arc, atomic::Ordering};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

fn pass_through(ex: i64) -> bool {
    let required = WS_EX_TRANSPARENT | WS_EX_LAYERED;
    ex & required == required
}

// Bound DWM queries to one per layout thread per second. A neutral system
// blue is used if colorization is temporarily unavailable during sign-in.
pub(super) fn accent() -> u32 {
    use std::cell::Cell as Cache;
    thread_local! { static LAST: Cache<(i64, u32)> = const { Cache::new((0, 0x0078d4)) }; }
    LAST.with(|cache| {
        let (deadline, old) = cache.get();
        let time = now();
        if time < deadline {
            return old;
        }
        let (mut color, mut opaque) = (0, 0);
        // SAFETY: both DWM outputs are stack scalars of the requested types.
        let result =
            unsafe { windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut color, &mut opaque) };
        let rgb = if result >= 0 { color & 0x00ff_ffff } else { old };
        cache.set((time + 1000, rgb));
        rgb
    })
}

// A WS_CAPTION bit and a nonempty DWM rectangle can both survive a
// client-drawn title. Require a real non-client caption. For extended
// content accept only system frames whose button group is measured below.
pub(super) fn standard_frame(c: &Cell) -> bool {
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    if c.popup
        || c.native_fullscreen
        || c.style & style != style
        || c.buttons_w <= 0
        || !(20..=100).contains(&c.caption_h)
        || c.cls.starts_with("Mozilla")
        || c.cls.starts_with("Chrome_WidgetWin")
        || c.exe.eq_ignore_ascii_case("zen.exe")
    {
        return false;
    }
    if let Some([client, left, _, right, bottom]) = c.caption_layout
        && client >= bottom
        && client >= c.caption_h * 3 / 4
        && right > left
    {
        return true;
    }
    [
        ("CabinetWClass", "explorer.exe"),
        ("Notepad", "notepad.exe"),
        ("ApplicationFrameWindow", "ApplicationFrameHost.exe"),
        ("MSPaintApp", "mspaint.exe"),
        ("TaskManagerWindow", "taskmgr.exe"),
        ("WinUIDesktopWin32WindowClass", "taskmgr.exe"),
    ]
    .iter()
    .any(|(class, exe)| c.cls == *class && c.exe.eq_ignore_ascii_case(exe))
}

#[test]
fn client_buttons_are_not_evidence_of_a_system_frame() {
    let mut c = Cell {
        style: WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
        caption_h: 31,
        buttons_w: 146,
        caption_layout: Some([0, 754, 0, 900, 30]),
        ..Default::default()
    };
    assert!(!standard_frame(&c));
    c.caption_layout = Some([31, 754, 0, 900, 30]);
    assert!(standard_frame(&c));
    c.cls = "MozillaWindowClass".into();
    assert!(!standard_frame(&c));
    c.cls = "CabinetWClass".into();
    c.exe = "explorer.exe".into();
    c.caption_layout = Some([0, 754, 0, 900, 30]);
    assert!(standard_frame(&c));
    c.style &= !WS_SYSMENU;
    assert!(!standard_frame(&c));
}

// MINMAXINFO reports outer track extents. The atlas and the resize
// protocol use the visible DWM frame. Zero means no application hint.
fn visible_limits(lo: i32, hi: i32, border: i32) -> (i32, i32) {
    if !(0..=512).contains(&border) {
        return (0, 0);
    }
    let visible = |v: i32| if (border + 1..=65535).contains(&v) { v - border } else { 0 };
    let (lo, hi) = (visible(lo), visible(hi));
    if hi != 0 && hi < lo { (0, 0) } else { (lo, hi) }
}

pub(super) fn track_limits(c: &mut Cell, at: i64, budget: &mut bool) {
    if c.popup || c.native_fullscreen || c.style & WS_THICKFRAME == 0 {
        c.track = None;
        c.track_due = 0;
        return;
    }
    if c.iconic
        || c.hidden
        || !*budget
        || c.src == 0
        || c.pid == 0
        || c.host_size.is_some()
        || (c.track_due > 0 && c.track_dpi == c.dpi && (at < c.track_due || !c.fg || c.move_at != 0))
    {
        return;
    }
    *budget = false;
    c.track_due = at + 3000;
    c.track_dpi = c.dpi;
    let mut info = wm::MINMAXINFO::default();
    let mut result = 0usize;
    // SAFETY: WM_GETMINMAXINFO is a system-marshalled, synchronous query.
    // Only one bounded query per pass, never sent to the helper's own HWND.
    if thread_process(c.src).1 != c.pid
        || unsafe {
            wm::SendMessageTimeoutW(
                hwnd(c.src),
                wm::WM_GETMINMAXINFO,
                0,
                (&raw mut info) as isize,
                wm::SMTO_ABORTIFHUNG | wm::SMTO_BLOCK | wm::SMTO_ERRORONEXIT,
                4,
                &mut result,
            )
        } == 0
    {
        return;
    }
    let (x, y) = (info.ptMinTrackSize, info.ptMaxTrackSize);
    let (a, cx) = visible_limits(x.x, y.x, (c.win.r - c.win.l) - (c.frame.r - c.frame.l));
    let (b, cy) = visible_limits(x.y, y.y, (c.win.b - c.win.t) - (c.frame.b - c.frame.t));
    let sizes = [a, b, cx, cy];
    c.track = (sizes != [0; 4]).then_some(sizes);
}

#[test]
fn outer_size_converts_once_and_missing_limits_are_not_zero_caps() {
    assert_eq!(visible_limits(242, 0, 22), (220, 0));
    assert_eq!(visible_limits(300, 300, 10), (290, 290));
    assert_eq!(visible_limits(400, 1300, 0), (400, 1300));
    assert_eq!(visible_limits(400, 100, 0), (0, 0));
    assert_eq!(visible_limits(0, i32::MAX, 0), (0, 0));
}

pub(super) fn describe(out: &mut String, c: &Cell) {
    use std::fmt::Write;
    let under = if c.on_site { c.site_under } else { 0 };
    let preview = if c.host_file_preview() { r#","filePreview":true"# } else { "" };
    let full = if c.native_fullscreen { r#","fullscreen":true"# } else { "" };
    let _ = write!(
        out,
        r#","plane":{{"elements":true,"z":{},"topmost":{},"disabled":{},"pass":{},"owner":"{}","under":"{}"{full}{preview}"#,
        c.z,
        c.ex_style & WS_EX_TOPMOST != 0,
        c.style & WS_DISABLED != 0,
        pass_through(c.ex_style),
        c.owner,
        under
    );
    if let Some(track) = c.track {
        let _ = write!(out, r#","track":{track:?}"#);
    }
    if c.host_file_preview() && c.shell_source != 0 {
        let _ = write!(out, r#","shellSource":"{}""#, c.shell_source);
    }
    if c.app_pid != 0 && c.app_pid != c.pid {
        let _ = write!(out, r#","appPid":{}"#, c.app_pid);
    }
    let area = c.workspace.as_ref().and_then(|w| w.current(c.frame));
    if c.workspace.as_ref().is_some_and(|w| w.caption_pending(c.frame)) {
        out.push_str(r#","caption_pending":true"#);
    }
    let caption = match area {
        Some(elements::Layout::Caption(layout, rows)) => {
            if let Some(height) = rows {
                let _ = write!(out, r#","header_rows":{height}"#);
            }
            Some(layout)
        }
        _ => c.caption_layout,
    };
    if let Some(layout) = caption {
        let _ = write!(out, r#","caption_layout":{layout:?}"#);
    }
    if let Some(rgb) = c.floating_accent
        && caption.is_some_and(|[_, left, _, right, _]| right > left)
    {
        let _ = write!(out, r#","caption_accent":{rgb}"#);
    }
    let material = super::coverage::backdrop(c);
    if let Some(material) = material {
        let _ = write!(out, r#","backdrop":{material}"#);
    }
    match area {
        Some(elements::Layout::Tabs(bounds, items, selected)) => {
            let n = items.iter().take_while(|r| r[2] > 0).count();
            let _ = write!(out, r#","tab_strip":{bounds:?},"tab_items":{:?}"#, &items[..n]);
            if let Some(index) = selected.filter(|i| usize::from(*i) < n) {
                let _ = write!(out, r#","tab_selected":{index}"#);
            }
        }
        Some(elements::Layout::Document(bounds)) if matches!(material, Some(2 | 4)) => {
            let _ = write!(out, r#","workspace":{bounds:?}"#);
        }
        Some(elements::Layout::Preferences) if matches!(material, Some(2 | 4)) => {
            out.push_str(r#","settings_page":true"#)
        }
        _ => {}
    }
    out.push('}');
}

// A canvas grip changes the application cursor but still returns HTCLIENT.
// Return only a standard cursor resource ID for this exact observation.
// No handles, bitmaps or extra guest round trip cross the connection.
fn client_pointer(t: Target) -> Option<u16> {
    // SAFETY: CURSORINFO is a plain output structure with cbSize set.
    let mut info: wm::CURSORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of_val(&info) as u32;
    // SAFETY: info is live and writable for this call.
    if unsafe { wm::GetCursorInfo(&mut info) } == 0
        || info.flags != wm::CURSOR_SHOWING
        || info.hCursor.is_null()
        || info.ptScreenPos.x.abs_diff(t.x) > 1
        || info.ptScreenPos.y.abs_diff(t.y) > 1
    {
        return None;
    }
    // SAFETY: all resources below are shared system cursors. They are
    // owned by Windows and never freed by the caller.
    for id in [
        wm::IDC_ARROW,
        wm::IDC_IBEAM,
        wm::IDC_HAND,
        wm::IDC_SIZEWE,
        wm::IDC_SIZENS,
        wm::IDC_SIZENWSE,
        wm::IDC_SIZENESW,
        wm::IDC_SIZEALL,
        wm::IDC_CROSS,
        wm::IDC_NO,
    ] {
        if unsafe { wm::LoadCursorW(std::ptr::null_mut(), id) } == info.hCursor {
            return (id != wm::IDC_ARROW).then_some(id as usize as u16);
        }
    }
    None
}

fn point_in(c: &Cell, x: i32, y: i32) -> bool {
    (c.frame.l.saturating_add(c.in_l)..c.frame.r.saturating_sub(c.in_r)).contains(&x)
        && (c.frame.t.saturating_add(c.in_t)..c.frame.b.saturating_sub(c.in_b)).contains(&y)
}

impl Helper {
    pub(super) fn point_answer(&self, link: &Arc<Link>, n: i64, r: &Value) {
        let Some(t) = self.point_target(link, r) else {
            answer(link, n, true, "");
            return;
        };
        let detail = num(r, "detail", 0) == 1;
        if detail {
            if t.belongs() {
                elements::submit(link, n, t);
            } else {
                answer(link, n, true, "");
            }
        } else {
            let mut hit = Self::hit(t);
            // WinUI titles can delegate the non-client hit test to a child
            // while the root reports HTCLIENT. Query just that child, only
            // over the measured caption. Never turn a child into a resize
            // border, a drag strip, or an input destination.
            if hit == Some((wm::HTCLIENT as i32, 1))
                && t.y.saturating_sub(t.frame.t) < self.cells[t.root].caption_h
                && t.belongs()
                && t.at_point() == t.child
                && let Some(button) = Self::hit_code(t.child, t.x, t.y).filter(|&code| caption_button(code))
                && t.belongs()
                && t.at_point() == t.child
            {
                hit = Some((button, 1));
            }
            let element = hit.filter(|&(code, _)| matches!(code, 1 | 2)).and_then(|_| t.native());
            let pointer = hit.filter(|&(code, layer)| code == 1 && layer < 2).and_then(|_| client_pointer(t));
            elements::respond(link, n, hit, element, pointer);
        }
    }

    fn point_target(&self, link: &Arc<Link>, r: &Value) -> Option<Target> {
        if link.side
            || !link.wants_planes.load(Ordering::Relaxed)
            || self.desktop_kind != "normal"
            || self.held_back
            || now() < self.hold_until
            || self.greeting
            || !self.current().is_some_and(|l| Arc::ptr_eq(&l, link))
            || self.seq <= 0
            || i64::from(self.seq) != num(r, "seq", -1)
        {
            return None;
        }
        let h = self.cell_of(&text(r, "id"))?;
        let c = &self.cells[h];
        // WM_NCHITTEST packs signed 16-bit screen coordinates in LPARAM.
        let x = i32::from(i16::try_from(num(r, "x", i64::MAX)).ok()?);
        let y = i32::from(i16::try_from(num(r, "y", i64::MAX)).ok()?);
        if !c.active
            || c.hidden
            || c.iconic
            || !c.placed
            || c.popup
            // Overflow describes atlas placement, not visibility. Probe
            // the actual top HWND at this exact point below. Returning a
            // foreign hit keeps occluded content out of the gesture.
            || c.pid == 0
            || i64::from(c.pid) != num(r, "pid", -1)
            || !point_in(c, x, y)
            || thread_process(h).1 != c.pid
            || frame_or_rect(h) != Some(c.frame)
            || c.style & WS_DISABLED != 0
            || pass_through(c.ex_style)
        {
            return None;
        }
        let mut t = Target { root: h, child: 0, pid: c.pid, app_pid: c.app_pid, frame: c.frame, x, y };
        t.child = t.at_point();
        (t.child != 0 && t.child != self.hwnd).then_some(t)
    }

    fn hit(t: Target) -> Option<(i32, i32)> {
        let Target { root: h, child: w, x, y, .. } = t;
        if !t.belongs() {
            return Some((0, 2));
        }
        Self::hit_code(h, x, y).map(|code| (code, i32::from(w != h)))
    }
    fn hit_code(h: Hwnd, x: i32, y: i32) -> Option<i32> {
        let mut result = 0usize;
        let packed = ((x as u16 as u32) | ((y as u16 as u32) << 16)) as isize;
        // SAFETY: scalar parameters, writable result on our stack. Never
        // resend a button, change focus, move the pointer or wait on a hung UI.
        if unsafe {
            wm::SendMessageTimeoutW(
                hwnd(h),
                wm::WM_NCHITTEST,
                0,
                packed,
                wm::SMTO_ABORTIFHUNG | wm::SMTO_BLOCK | wm::SMTO_ERRORONEXIT,
                4,
                &mut result,
            )
        } == 0
        {
            return None;
        }
        Some(result as i32)
    }
}

fn caption_button(code: i32) -> bool {
    [wm::HTMINBUTTON, wm::HTMAXBUTTON, wm::HTCLOSE, wm::HTHELP].contains(&(code as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plane_reports_only_a_distinct_hosted_process_as_a_number() {
        for (app_pid, expected) in [(0, None), (42, None), (77, Some(Value::Number("77".into())))] {
            let mut line = String::from(r#"{"pid":42"#);
            describe(&mut line, &Cell { pid: 42, app_pid, ..Cell::default() });
            line.push('}');
            let message = super::super::json::parse_object(&line).unwrap();
            assert_eq!(message.get("plane").unwrap().get("appPid"), expected.as_ref());
        }
    }

    #[test]
    fn only_caption_commands_can_override_a_client_hit() {
        for i in -2..=22 {
            assert_eq!(caption_button(i), matches!(i, 8 | 9 | 20 | 21));
        }
    }
    #[test]
    fn signed_coordinates_and_visible_insets() {
        let c =
            Cell { frame: Rect { l: -110, t: -20, r: 95, b: 120 }, in_l: 10, in_b: 5, ..Default::default() };
        assert!(point_in(&c, -100, -20));
        assert!(!point_in(&c, -101, -20));
        assert!(!point_in(&c, 95, 10));
        assert!(!point_in(&c, 0, 115));
        assert!(!pass_through(WS_EX_TRANSPARENT));
        assert!(pass_through(WS_EX_TRANSPARENT | WS_EX_LAYERED));
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires an isolated interactive desktop"]
fn native_point_distinguishes_windows_on_a_private_desktop() {
    use super::json::parse_object;
    use std::net::{TcpListener, TcpStream};
    use std::ptr::null_mut;
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicIsize},
    };

    struct Window(Hwnd);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: each test window belongs to this thread.
            unsafe {
                wm::DestroyWindow(hwnd(self.0));
            }
        }
    }
    fn make(parent: Hwnd, pos: i32, size: i32) -> Window {
        let class: Vec<u16> = "BUTTON\0".encode_utf16().collect();
        let style = if parent == 0 { wm::WS_POPUP } else { wm::WS_CHILD };
        // SAFETY: a built-in control, valid optional parent, no user data.
        let h = unsafe {
            wm::CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                style | wm::WS_VISIBLE,
                pos,
                pos,
                size,
                size,
                hwnd(parent),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            )
        } as Hwnd;
        assert_ne!(h, 0);
        Window(h)
    }
    let root = make(0, 40, 360);
    let h = root.0;
    let pid = thread_process(h).1;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (_peer, _) = listener.accept().unwrap();
    let link = Arc::new(Link::new(Output::Tcp(stream), false));
    let shared = Arc::new(Shared {
        key: String::new(),
        links: Mutex::new(Links { current: Some(link.clone()), side_links: 0 }),
        host_maximizes: AtomicBool::new(false),
        unauthenticated: AtomicI32::new(0),
        window: AtomicIsize::new(0),
        jobs: Mutex::new(None),
    });
    let mut helper = Helper::new(shared, String::new(), pid);
    helper.cells.insert(Cell {
        src: h,
        active: true,
        pid,
        placed: true,
        frame: frame_or_rect(h).unwrap(),
        ..Cell::default()
    });
    // Simulate replacing the helper while this HWND stays alive. Only
    // layers we installed and the app hasn't changed may be removed.
    {
        use super::native::{GWL_EXSTYLE, WS_EX_LAYERED, set_layered_alpha, set_window_long, window_long};
        let original = window_long(h, GWL_EXSTYLE);
        assert_eq!(original & WS_EX_LAYERED, 0);
        helper.cure(h);
        assert!(helper.cells[h].cured);
        helper.cells[h].cured = false;
        helper.cure(h);
        helper.uncure(h);
        assert_eq!(window_long(h, GWL_EXSTYLE), original);
        set_window_long(h, GWL_EXSTYLE, original | WS_EX_LAYERED);
        set_layered_alpha(h, super::state::ALPHA_FOR_CURE);
        helper.cure(h);
        assert!(!helper.cells[h].cured);
        helper.uncure(h);
        assert_ne!(window_long(h, GWL_EXSTYLE) & WS_EX_LAYERED, 0);
        set_window_long(h, GWL_EXSTYLE, original);
        helper.cure(h);
        set_layered_alpha(h, 190);
        helper.uncure(h);
        assert_ne!(window_long(h, GWL_EXSTYLE) & WS_EX_LAYERED, 0);
        set_window_long(h, GWL_EXSTYLE, original);
    }
    helper.seq = 8;
    let request = parse_object(&format!(r#"{{"id":"{h}","seq":8,"pid":{pid},"x":100,"y":100}}"#)).unwrap();
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), None);
    link.wants_planes.store(true, Ordering::Relaxed);
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), Some((1, 0)));
    helper.cells[h].overflow = true;
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), Some((1, 0)));
    helper.cells[h].overflow = false;
    let child = make(h, 20, 100);
    let target = helper.point_target(&link, &request).unwrap();
    assert_eq!(target.native(), Some([50000, 20, 20, 100, 100]));
    let foreign = Target { pid: pid + 1, ..target };
    assert!(foreign.native().is_none());
    assert_eq!(Helper::hit(foreign), Some((0, 2)));
    let hosted = Target { app_pid: pid, ..foreign };
    assert_eq!(Helper::hit(hosted), Some((1, 1)));
    assert!(!Target { root: child.0, ..hosted }.belongs());
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), Some((1, 1)));
    let _above = make(0, 60, 120);
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), Some((0, 2)));
    helper.seq += 1;
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), None);
    helper.seq = 8;
    helper.desktop_kind = "secure";
    assert_eq!(helper.point_target(&link, &request).and_then(Helper::hit), None);
}
