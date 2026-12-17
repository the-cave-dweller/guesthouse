//! Read-only window geometry and point observations. Never read names,
//! values or document contents or request actions from any provider.
use super::link::answer;
use super::native::*;
use super::state::Link;
use std::sync::{Arc, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::POINT, System::Com::*, UI::Accessibility as uia};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

#[derive(Clone, Copy)]
pub(super) struct Target {
    pub root: Hwnd,
    pub child: Hwnd,
    pub pid: u32,
    // Helper::identify resolves this from the frame's CoreWindow. It
    // never comes from the request or from an arbitrary child window.
    pub app_pid: u32,
    pub frame: Rect,
    pub x: i32,
    pub y: i32,
}

impl Target {
    // Give the viewer visible, frame-local pixels. A provider may report
    // the whole scroll extent or a rectangle in another coordinate space.
    fn bounded(&self, kind: i32, bounds: Rect) -> Option<[i32; 5]> {
        let f = self.frame;
        let (l, t) = (bounds.l.max(f.l), bounds.t.max(f.t));
        let (r, b) = (bounds.r.min(f.r), bounds.b.min(f.b));
        if !(l..r).contains(&self.x) || !(t..b).contains(&self.y) || !(50000..=50040).contains(&kind) {
            return None;
        }
        Some([kind, l.checked_sub(f.l)?, t.checked_sub(f.t)?, r.checked_sub(l)?, b.checked_sub(t)?])
    }

    pub fn at_point(&self) -> Hwnd {
        // SAFETY: the screen point is passed by value.
        unsafe { wm::WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: self.x, y: self.y }) as Hwnd }
    }
    fn accepts_pid(&self, pid: u32) -> bool {
        pid != 0 && (pid == self.pid || pid == self.app_pid)
    }

    pub fn belongs(&self) -> bool {
        get_ancestor(self.child, wm::GA_ROOT) == self.root && self.accepts_pid(thread_process(self.child).1)
    }

    fn current(&self) -> bool {
        self.at_point() == self.child
            && thread_process(self.root).1 == self.pid
            && self.belongs()
            && frame_or_rect(self.root) == Some(self.frame)
    }

    // Win32 controls already distinguish themselves without starting an
    // accessibility provider. Leave owner-drawn and container HWNDs to UIA.
    pub fn native(&self) -> Option<[i32; 5]> {
        if self.child == self.root || !self.belongs() {
            return None;
        }
        let kind = match class_of(self.child).to_ascii_lowercase().as_str() {
            "button" => match window_long(self.child, wm::GWL_STYLE) as i32 & wm::BS_TYPEMASK {
                wm::BS_RADIOBUTTON | wm::BS_AUTORADIOBUTTON => uia::UIA_RadioButtonControlTypeId,
                wm::BS_CHECKBOX | wm::BS_AUTOCHECKBOX | wm::BS_3STATE | wm::BS_AUTO3STATE => {
                    uia::UIA_CheckBoxControlTypeId
                }
                wm::BS_GROUPBOX => return None,
                _ => uia::UIA_ButtonControlTypeId,
            },
            "edit" | "richedit" | "richedit20w" | "richedit20a" | "richedit50w" | "richeditd2dpt" => {
                uia::UIA_EditControlTypeId
            }
            "combobox" | "comboboxex32" => uia::UIA_ComboBoxControlTypeId,
            "syslink" => uia::UIA_HyperlinkControlTypeId,
            "scrollbar" => uia::UIA_ScrollBarControlTypeId,
            "msctls_trackbar32" => uia::UIA_SliderControlTypeId,
            "msctls_updown32" => uia::UIA_SpinnerControlTypeId,
            "sysdatetimepick32" => uia::UIA_CalendarControlTypeId,
            _ => return None,
        };
        self.bounded(kind.0, window_rect(self.child)?)
    }
}

pub(super) fn respond(
    link: &Link,
    n: i64,
    hit: Option<(i32, i32)>,
    element: Option<[i32; 5]>,
    pointer: Option<u16>,
) {
    use std::fmt::Write;
    let mut line = format!(r#"{{"t":"answer","re":{n},"ok":true"#);
    if let Some((code, layer)) = hit {
        let _ = write!(line, r#","hit":[{code},{layer}]"#);
    }
    if let Some([kind, x, y, w, h]) = element {
        let _ = write!(line, r#","element":[{kind},{x},{y},{w},{h}]"#);
    }
    if let Some(shape) = pointer {
        let _ = write!(line, r#","pointerShape":{shape}"#);
    }
    line.push('}');
    link.send(line);
}

// Keep COM objects on one MTA thread. A slow application can cost at
// most one active call and one queued observation, never an input stall.
struct Job {
    target: Target,
    link: Weak<Link>,
    n: i64,
    sent: Instant,
}
struct Reader {
    api: uia::IUIAutomation2,
    cache: uia::IUIAutomationCacheRequest,
}
impl Reader {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: called only on the worker after CoInitializeEx. Both
        // interfaces stay here until they are dropped before CoUninitialize.
        unsafe {
            let api: uia::IUIAutomation2 =
                CoCreateInstance(&uia::CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            api.SetConnectionTimeout(100)?;
            api.SetTransactionTimeout(100)?;
            let cache = api.CreateCacheRequest()?;
            cache.SetAutomationElementMode(uia::AutomationElementMode_Full)?;
            cache.SetTreeScope(uia::TreeScope_Element)?;
            for property in [
                uia::UIA_ProcessIdPropertyId,
                uia::UIA_ControlTypePropertyId,
                uia::UIA_BoundingRectanglePropertyId,
                uia::UIA_IsOffscreenPropertyId,
                uia::UIA_IsPasswordPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            Ok(Self { api, cache })
        }
    }
    fn control(t: Target, e: &uia::IUIAutomationElement) -> Option<(u32, [i32; 5])> {
        // SAFETY: this worker requested these five properties in the cache.
        unsafe {
            let pid = u32::try_from(e.CachedProcessId().ok()?).ok()?;
            if !t.accepts_pid(pid) || e.CachedIsOffscreen().ok()?.as_bool() {
                return None;
            }
            // A secure edit still consumes a press. Never request its
            // value, label or contents, and retain only the tested point.
            if e.CachedIsPassword().ok()?.as_bool() {
                return Some((
                    pid,
                    t.bounded(
                        50004,
                        Rect { l: t.x, t: t.y, r: t.x.checked_add(1)?, b: t.y.checked_add(1)? },
                    )?,
                ));
            }
            let kind = e.CachedControlType().ok()?.0;
            let r = e.CachedBoundingRectangle().ok()?;
            Some((pid, t.bounded(kind, Rect { l: r.left, t: r.top, r: r.right, b: r.bottom })?))
        }
    }

    fn read(&self, t: Target) -> Option<[i32; 5]> {
        if !t.current() {
            return None;
        }
        let start = Instant::now();
        // SAFETY: all COM references are apartment-local and discarded
        // after this point query. Only cache entries are inspected.
        unsafe {
            let point = POINT { x: t.x, y: t.y };
            let mut e = self.api.ElementFromPointBuildCache(point, &self.cache).ok()?;
            let (pid, mut chosen) = Self::control(t, &e)?;
            // A point can land on the label or glyph inside a command.
            // Stop at the first control or container boundary. Never walk
            // siblings, enumerate documents or act on any UIA reference.
            if matches!(chosen[0], 50006 | 50020 | 50025 | 50026 | 50033)
                && let Ok(walker) = self.api.ControlViewWalker()
            {
                for _ in 0..4 {
                    if start.elapsed() >= Duration::from_millis(65) {
                        break;
                    }
                    let Ok(parent) = walker.GetParentElementBuildCache(&e, &self.cache) else { break };
                    let Some((provider, hit)) = Self::control(t, &parent) else { break };
                    if provider != pid {
                        break;
                    }
                    match hit[0] {
                        50006 | 50020 | 50025 | 50026 | 50033 => e = parent,
                        50000
                        | 50002..=50005
                        | 50007
                        | 50011
                        | 50013..=50016
                        | 50019
                        | 50024
                        | 50027
                        | 50029
                        | 50031
                        | 50035 => {
                            chosen = hit;
                            break;
                        }
                        _ => break,
                    }
                }
            }
            t.current().then_some(chosen)
        }
    }
}

fn run(rx: mpsc::Receiver<Job>) {
    let mut joined = false;
    let mut reader = None;
    let mut retry_at = Instant::now();
    for job in rx {
        let Some(link) = job.link.upgrade().filter(|l| !l.is_closed()) else { continue };
        let live = || {
            job.sent.elapsed() < Duration::from_millis(200)
                && link.wants_planes.load(std::sync::atomic::Ordering::Relaxed)
        };
        // Startup can race the session's accessibility service. Retry on
        // demand with a cooldown, never sleep or delay the native hit.
        if reader.is_none() && live() && Instant::now() >= retry_at {
            if !joined {
                // SAFETY: no successful initialization yet. Balance even S_FALSE.
                joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            }
            if joined {
                reader = Reader::new().ok();
            }
            retry_at = Instant::now() + Duration::from_secs(2);
        }
        let element = reader.as_ref().filter(|_| live()).and_then(|r| r.read(job.target)).filter(|_| live());
        respond(&link, job.n, None, element, None);
    }
    drop(reader);
    if joined {
        // SAFETY: all apartment objects have been released.
        unsafe { CoUninitialize() };
    }
}

pub(super) fn submit(link: &Arc<Link>, n: i64, target: Target) {
    static TX: OnceLock<mpsc::SyncSender<Job>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = std::thread::Builder::new().name("window-control".into()).spawn(move || run(rx));
        tx
    });
    let job = Job { target, link: Arc::downgrade(link), n, sent: Instant::now() };
    if tx.try_send(job).is_err() {
        answer(link, n, true, "");
    }
}

#[test]
fn bounds_belong_to_the_visible_frame_and_include_the_sample() {
    let t = Target {
        root: 1,
        child: 2,
        pid: 8,
        app_pid: 0,
        x: -45,
        y: 42,
        frame: Rect { l: -72, t: 25, r: 150, b: 460 },
    };
    let r = Rect { l: -85, t: 35, r: -20, b: 60 };
    assert_eq!(t.bounded(50019, r), Some([50019, 0, 10, 52, 25]));
    assert_eq!(t.bounded(50019, Rect { r: -45, ..r }), None);
    assert_eq!(t.bounded(50019, Rect { t: 43, ..r }), None);
    assert_eq!(t.bounded(70000, r), None);
}

#[test]
fn hosted_controls_only_accept_the_frame_and_its_identified_app() {
    let target = Target { root: 1, child: 2, pid: 8, app_pid: 15, x: 0, y: 0, frame: Rect::default() };
    assert!(target.accepts_pid(8));
    assert!(target.accepts_pid(15));
    assert!(!target.accepts_pid(16));
    let plain = Target { app_pid: 0, ..target };
    assert!(!plain.accepts_pid(0));
    assert!(!plain.accepts_pid(15));
}

// Inspect only the containers framing a document. The worker stops at the
// document boundary and returns frame-local geometry, never names or data.
type Area = [i32; 7];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    Document(Area),
    Caption([i32; 5], Option<i32>),
    Preferences,
    Tabs([i32; 4], [[i32; 4]; 12], Option<u8>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe {
    Document,
    Tabs,
    Caption(i32),
}
type ResultSlot = Arc<OnceLock<Option<Layout>>>;
#[derive(Clone, Debug)]
pub(super) struct Workspace {
    frame: Rect,
    pid: u32,
    at: i64,
    pending: Option<ResultSlot>,
    sampled: bool,
    previous: Option<Layout>,
    pressed: bool,
    probe: Probe,
    app_pid: u32,
    floating: bool,
}

impl Workspace {
    // Poll only while a layout request is in flight. The worker runs
    // independently and a still window may have no further WinEvents.
    pub(super) fn poll_delay(&self, now: i64) -> Option<i64> {
        // A worker may finish between serializing the plane and scheduling
        // the timer. Stop polling only after observe has seen the answer.
        let deadline = if self.floating { 500 } else { 120 };
        (!self.sampled && now - self.at < deadline).then_some(if self.previous.is_some() { 16 } else { 24 })
    }

    pub(super) fn caption_pending(&self, frame: Rect) -> bool {
        self.floating && (self.frame != frame || (self.previous.is_none() && !self.sampled))
    }

    pub(super) fn current(&self, frame: Rect) -> Option<Layout> {
        if self.frame != frame {
            return None;
        }
        self.previous
    }
}

fn probe_for(c: &super::state::Cell, floating: bool) -> Option<Probe> {
    if floating {
        return match c.caption_layout {
            Some([_, l, _, r, _]) if r == l => Some(Probe::Caption(c.caption_h)),
            None => Some(Probe::Caption(c.caption_h)),
            Some([0, l, _, r, _]) if r > l => Some(Probe::Tabs),
            _ => None,
        };
    }
    match super::coverage::backdrop(c) {
        Some(4) => Some(Probe::Tabs),
        Some(2) => Some(Probe::Document),
        _ if c.fg && c.caption_layout.is_none_or(|a| a[0] == 0) => Some(Probe::Tabs),
        _ => None,
    }
}

pub(super) fn observe(c: &mut super::state::Cell, now: i64, floating: bool) {
    if c.popup
        || c.iconic
        || c.hidden
        || (c.overflow && (!c.fg || c.on_site))
        || c.native_fullscreen
        || c.pid == 0
        || c.buttons_w <= 0
        || !(20..=100).contains(&c.caption_h)
        || c.cell_w < c.caption_h * 8
        || c.cell_h <= c.caption_h * 4
    {
        c.workspace = None;
        return;
    }
    let Some(probe) = probe_for(c, floating) else {
        c.workspace = None;
        return;
    };
    if c.workspace.as_ref().is_some_and(|w| {
        w.pid != c.pid || w.app_pid != c.app_pid || w.probe != probe || w.floating != floating
    }) {
        c.workspace = None;
    }
    if c.cell_w != c.frame.r - c.frame.l || c.cell_h != c.frame.b - c.frame.t {
        return;
    }
    if let Some(w) = &mut c.workspace
        && !w.sampled
        && let Some(answer) = w.pending.as_ref().and_then(|slot| slot.get())
    {
        w.previous = *answer;
        w.sampled = true;
    }
    let previous = c.workspace.as_ref().and_then(|w| w.current(c.frame));
    // A validated button group is stable until its frame or owner changes.
    if matches!(previous, Some(Layout::Caption(..))) {
        return;
    }
    // Follow live canvas changes and refresh once at release even when
    // the HWND itself did not move. Keep idle and background work bounded.
    let pressed = c.fg && super::place::left_held();
    if let Some(old) = &c.workspace {
        // A live resize may never become still. Probe at most once per
        // 32 ms; an answer can be consumed only at exactly its own size.
        let reshaping =
            old.frame != c.frame || c.move_at != 0 || now - c.still_at < 100 || c.host_size.is_some();
        let interval = if old.pending.is_none() {
            16
        } else if reshaping {
            32
        } else if old.pressed != pressed {
            0
        } else {
            match (previous, pressed) {
                (Some(Layout::Document(_)), true) => 48,
                (Some(Layout::Tabs(..)), _) => 500,
                (Some(_), _) => 120,
                (None, _) => 1800,
            }
        };
        if (old.pending.is_some()
            && !old.sampled
            && now - old.at < 500
            && (!floating || old.frame == c.frame))
            || (!c.fg && previous.is_some())
            || now - old.at < interval
        {
            return;
        }
    }
    // Bounded work independent of the pointer reader. A hung provider
    // cannot stall input, window enumeration or the desktop compositor.
    static TX: OnceLock<mpsc::SyncSender<(Target, ResultSlot, Probe)>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<(Target, ResultSlot, Probe)>(2);
        let _ = std::thread::Builder::new().name("workspace-geometry".into()).spawn(move || {
            // SAFETY: initialize COM only on this dedicated thread.
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                return;
            }
            if let Ok(reader) = Reader::new() {
                for (target, result, request) in rx {
                    if Arc::strong_count(&result) > 1 {
                        let _ = result.set(match request {
                            Probe::Tabs => reader.tabs(target),
                            Probe::Document => reader.workspace(target),
                            Probe::Caption(h) => reader.caption(target, h),
                        });
                    }
                }
            }
            // SAFETY: the reader has dropped and initialization succeeded.
            unsafe { CoUninitialize() };
        });
        tx
    });
    let target = Target {
        root: c.src,
        child: c.src,
        pid: c.pid,
        app_pid: c.app_pid,
        frame: c.frame,
        x: c.frame.l + c.cell_w / 2,
        y: c.frame.t + c.cell_h / 2,
    };
    let pending = ResultSlot::default();
    let pending = match tx.try_send((target, pending.clone(), probe)) {
        Ok(()) => Some(pending),
        // The queue is intentionally short. Arrange another work step for
        // skipped windows even when the desktop has no more events.
        Err(mpsc::TrySendError::Full(_)) if floating && previous.is_none() => None,
        Err(_) => return,
    };
    c.workspace = Some(Workspace {
        frame: c.frame,
        pid: c.pid,
        at: now,
        pending,
        sampled: false,
        previous,
        pressed,
        probe,
        app_pid: c.app_pid,
        floating,
    });
}

fn workspace_area(f: Rect, menu: Rect, view: Rect, doc: Rect) -> Option<Area> {
    let width = f.r.checked_sub(f.l)?;
    let height = f.b.checked_sub(f.t)?;
    if !(1..=8192).contains(&width)
        || !(1..=8192).contains(&height)
        || !(f.t..view.t).contains(&menu.b)
        || !(f.t..f.b).contains(&view.t)
        || !(view.t..=f.b).contains(&view.b)
        || view.l < f.l
        || view.r > f.r
        || view.r.checked_sub(view.l)? < width * 3 / 4
        || view.b - view.t < height / 5
        // UIA clips the document to the visible pane while scrolling or
        // shrinking the window. Equality on any edge is a valid crop.
        // A zoomed drawing may fill the view. In that case protect all of it.
        || doc.l < view.l
        || doc.r > view.r
        || doc.t < view.t
        || doc.b > view.b
        || doc.r.checked_sub(doc.l)? < 16
        || doc.b.checked_sub(doc.t)? < 16
        || !(doc.l..doc.r).contains(&(f.l + width / 2))
        || !(doc.t..doc.b).contains(&(view.t + (view.b - view.t) / 2))
    {
        return None;
    }
    Some([menu.b - f.t, view.t - f.t, view.b - f.t, doc.l - f.l, doc.t - f.t, doc.r - f.l, doc.b - f.t])
}

// A back button aligned with a title, followed by a section label
// and an options card in a full-page container. Never read labels.
#[derive(Default)]
struct Page {
    panel: Option<Rect>,
    back: Option<Rect>,
    heading: Option<Rect>,
    section: Option<Rect>,
}
impl Page {
    fn push(&mut self, frame: Rect, id: uia::UIA_CONTROLTYPE_ID, r: Rect) -> bool {
        let w = r.r.saturating_sub(r.l);
        let h = r.b.saturating_sub(r.t);
        if r.l < frame.l || r.t < frame.t || r.r > frame.r || r.b > frame.b || w < 1 || h < 1 {
            return false;
        }
        if matches!(id, uia::UIA_PaneControlTypeId | uia::UIA_CustomControlTypeId)
            && w >= (frame.r - frame.l) * 3 / 4
            && h >= (frame.b - frame.t) * 3 / 4
        {
            *self = Self { panel: Some(r), ..Default::default() };
            return false;
        }
        let Some(p) = self.panel else { return false };
        if self.back.is_none()
            && id == uia::UIA_ButtonControlTypeId
            && (20..=160).contains(&h)
            && (h * 3 / 4..=h * 5 / 4).contains(&w)
            && r.l.abs_diff(p.l) <= w as u32
            && r.t.abs_diff(p.t) <= h as u32
        {
            self.back = Some(r);
        } else if let Some(b) = self.back {
            let unit = b.b - b.t;
            if self.heading.is_none()
                && id == uia::UIA_TextControlTypeId
                && r.l >= b.r
                && r.l - b.r <= unit
                && r.t < b.b
                && r.b > b.t
                && h <= unit
            {
                self.heading = Some(r);
            } else if let Some(t) = self.heading {
                if id == uia::UIA_TextControlTypeId
                    && r.t >= t.b
                    && r.t - t.b < unit * 3
                    && r.l.abs_diff(t.l) <= unit as u32
                    && h <= unit
                {
                    self.section = Some(r);
                } else if let Some(section) = self.section
                    && matches!(id, uia::UIA_GroupControlTypeId | uia::UIA_ButtonControlTypeId)
                    && r.l.abs_diff(section.l) <= unit as u32
                    && r.t >= section.b
                    && r.t - section.b < unit
                    && w >= unit * 4
                    && h >= unit
                {
                    return true;
                }
            }
        }
        false
    }
}

#[test]
fn preferences_require_a_back_header_section_and_card() {
    use uia::*;
    let frame = Rect { l: 0, t: 0, r: 2560, b: 1440 };
    let mut page = Page::default();
    for (kind, l, t, w, h) in [
        (UIA_PaneControlTypeId, 1, 31, 2558, 1408),
        (UIA_ButtonControlTypeId, 1, 45, 48, 48),
        (UIA_TextControlTypeId, 57, 55, 1340, 27),
        (UIA_TextControlTypeId, 57, 106, 1000, 19),
    ] {
        assert!(!page.push(frame, kind, Rect { l, t, r: l + w, b: t + h }));
    }
    let card = Rect { l: 57, t: 129, r: 1057, b: 330 };
    assert!(!page.push(frame, UIA_DocumentControlTypeId, card));
    assert!(!page.push(frame, UIA_GroupControlTypeId, Rect { l: 501, ..card }));
    assert!(page.push(frame, UIA_ButtonControlTypeId, card));
    assert!(!Page::default().push(frame, UIA_ButtonControlTypeId, card));
}

// Read a title strip independently of mouse timing. Only descend through
// shallow title containers, never through the document or a menu. The
// list must belong to a tab control and expose actual tab items. Its
// bounds exclude adjacent commands such as the new-tab button.
fn tab_list(frame: Rect, list: Rect, first: Rect) -> Option<[i32; 4]> {
    let width = frame.r.checked_sub(frame.l)?;
    let height = frame.b.checked_sub(frame.t)?;
    let x = list.l.checked_sub(frame.l)?;
    let y = list.t.checked_sub(frame.t)?;
    let w = list.r.checked_sub(list.l)?;
    let h = list.b.checked_sub(list.t)?;
    let horizontal = (12..=180).contains(&h) && y <= 2 * h && h <= height / 3;
    let vertical = h > height / 3
        && (16..=width / 2).contains(&w)
        && (x <= width / 8 || frame.r.saturating_sub(list.r) <= width / 8)
        && first.b.saturating_sub(first.t) <= 180;
    if x < 0
        || y < 0
        || !(horizontal || vertical)
        || w < 16
        || w > width
        || list.r > frame.r
        || list.b > frame.b
        || first.l >= list.r
        || first.r <= list.l
        || first.t >= list.b
        || first.b <= list.t
        || first.r <= first.l
        || first.b <= first.t
    {
        return None;
    }
    Some([x, y, w, h])
}

fn visible_tab(strip: [i32; 4], frame: Rect, item: Rect) -> Option<[i32; 4]> {
    let [x, y, w, h] = strip;
    let l = item.l.checked_sub(frame.l)?.max(x);
    let t = item.t.checked_sub(frame.t)?.max(y);
    let r = item.r.checked_sub(frame.l)?.min(x.checked_add(w)?);
    let b = item.b.checked_sub(frame.t)?.min(y.checked_add(h)?);
    (r > l && b > t).then(|| [l, t, r - l, b - t])
}

// Extended frames sometimes expose a zero-width button cluster through
// DWM. Accept only a small, top-right native window with three adjacent
// system-sized buttons. A search box or a tab must never become a close hit.
fn caption_group(f: Rect, group: Rect, cap: i32, buttons: [Rect; 3]) -> Option<[i32; 5]> {
    if !(20..=100).contains(&cap)
        || group.l < f.l
        || group.r > f.r
        || group.t < f.t
        || group.b > f.b
        || group.r.abs_diff(f.r) > (cap / 4) as u32
        || group.t.abs_diff(f.t) > (cap / 4) as u32
        || !(cap * 3 / 4..=cap * 3 / 2).contains(&group.b.checked_sub(group.t)?)
        || group.r.checked_sub(group.l)? > 8 * cap
    {
        return None;
    }
    let [first, middle, last] = buttons;
    let width = first.r.checked_sub(first.l)?;
    let tolerance = (cap / 12) as u32;
    if !(cap..=2 * cap).contains(&width)
        || first.l < group.l
        || last.r != group.r
        || first.r != middle.l
        || middle.r != last.l
        || buttons
            .iter()
            .any(|b| b.t != group.t || b.b != group.b || b.r.saturating_sub(b.l).abs_diff(width) > tolerance)
    {
        return None;
    }
    Some([
        0,
        first.l.checked_sub(f.l)?,
        group.t.checked_sub(f.t)?,
        last.r.checked_sub(f.l)?,
        group.b.checked_sub(f.t)?,
    ])
}

fn header_rows(frame: Rect, layout: [i32; 5], field: Rect, cap: i32) -> Option<i32> {
    let top = field.t.checked_sub(frame.t)?;
    let bottom = field.b.checked_sub(frame.t)?;
    let width = frame.r.checked_sub(frame.l)?;
    let rows = bottom.checked_add(top)?;
    ((0..=cap / 2).contains(&top)
        && (layout[4]..=cap * 2).contains(&rows)
        && field.r.checked_sub(field.l)? >= width / 4
        && field.l >= frame.l
        && field.r.checked_sub(frame.l)? <= layout[1]
        && field.b <= frame.b
        && (cap / 2..=cap * 3 / 2).contains(&field.b.checked_sub(field.t)?))
    .then_some(rows)
}

#[test]
fn only_a_header_search_field_can_extend_the_painted_rows() {
    let frame = Rect { l: 929, t: 0, r: 1894, b: 659 };
    let buttons = [0, 826, 1, 964, 33];
    let edit = Rect { l: 1154, t: 9, r: 1670, b: 41 };
    assert_eq!(header_rows(frame, buttons, edit, 31), Some(50));
    assert_eq!(header_rows(frame, buttons, Rect { t: 60, b: 92, ..edit }, 31), None);
    assert_eq!(header_rows(frame, buttons, Rect { r: 1820, ..edit }, 31), None);
}

impl Reader {
    fn caption(&self, t: Target, cap: i32) -> Option<Layout> {
        let valid = || thread_process(t.root).1 == t.pid && frame_or_rect(t.root) == Some(t.frame);
        if !valid() {
            return None;
        }
        let start = Instant::now();
        // SAFETY: all objects and their property cache belong to this worker.
        unsafe {
            // A hosted caption can be a raw child absent from the
            // control view. Read only the direct children at each level.
            let all = self.api.CreateTrueCondition().ok()?;
            let cache = self.cache.Clone().ok()?;
            cache.SetTreeFilter(&all).ok()?;
            let root = self
                .api
                .ElementFromHandleBuildCache(windows::Win32::Foundation::HWND(t.root as _), &self.cache)
                .ok()?;
            let bounds = |element: &uia::IUIAutomationElement| {
                let b = element.CachedBoundingRectangle().ok()?;
                Some(Rect { l: b.left, t: b.top, r: b.right, b: b.bottom })
            };
            let visible = |element: &uia::IUIAutomationElement| {
                element.CachedIsOffscreen().is_ok_and(|v| !v.as_bool())
                    && element.CachedIsPassword().is_ok_and(|v| !v.as_bool())
            };
            let groups = root.FindAllBuildCache(uia::TreeScope_Children, &all, &cache).ok()?;
            for index in 0..groups.Length().ok()?.min(8) {
                let group = groups.GetElement(index).ok()?;
                if start.elapsed() >= Duration::from_millis(90) {
                    return None;
                }
                let pid = group.CachedProcessId().ok()? as u32;
                if t.accepts_pid(pid)
                    && visible(&group)
                    && matches!(
                        group.CachedControlType().ok()?,
                        uia::UIA_WindowControlTypeId | uia::UIA_TitleBarControlTypeId
                    )
                    && let Some(r) = bounds(&group)
                    && r.t.abs_diff(t.frame.t) <= (cap / 4) as u32
                    && r.r.abs_diff(t.frame.r) <= (cap / 4) as u32
                    && (cap * 3 / 4..=cap * 3 / 2).contains(&r.b.saturating_sub(r.t))
                {
                    let mut buttons = [Rect::default(); 3];
                    let children = group.FindAllBuildCache(uia::TreeScope_Children, &all, &cache).ok()?;
                    let n = children.Length().ok()?;
                    if !(3..=8).contains(&n) {
                        continue;
                    }
                    let mut count = 0;
                    for i in 0..n {
                        let button = children.GetElement(i).ok()?;
                        let b = bounds(&button)?;
                        // Some hosted captions expose an empty menu before
                        // the three controls. It has no visible hit target.
                        if b.r == b.l && b.b == b.t {
                            continue;
                        }
                        if start.elapsed() >= Duration::from_millis(90)
                            || !visible(&button)
                            || button.CachedProcessId().ok()? as u32 != pid
                            || button.CachedControlType().ok()? != uia::UIA_ButtonControlTypeId
                        {
                            return None;
                        }
                        *buttons.get_mut(count)? = b;
                        count += 1;
                    }
                    if count != 3 {
                        continue;
                    }
                    let layout = caption_group(t.frame, r, cap, buttons)?;
                    // A hosted search field can extend below the buttons.
                    // Its height affects painting only, never button input.
                    let rows = (|| {
                        for j in 0..groups.Length().ok()?.min(8) {
                            if j == index {
                                continue;
                            }
                            let g = groups.GetElement(j).ok()?;
                            if !t.accepts_pid(g.CachedProcessId().ok()? as u32)
                                || g.CachedControlType().ok()? != uia::UIA_WindowControlTypeId
                                || !visible(&g)
                                || start.elapsed() >= Duration::from_millis(90)
                            {
                                continue;
                            }
                            let walker = self.api.ControlViewWalker().ok()?;
                            let mut next = walker.GetFirstChildElementBuildCache(&g, &self.cache);
                            for _ in 0..4 {
                                let Ok(el) = next else {
                                    break;
                                };
                                if start.elapsed() >= Duration::from_millis(90) {
                                    return None;
                                }
                                if el.CachedControlType().ok()? == uia::UIA_EditControlTypeId
                                    && t.accepts_pid(el.CachedProcessId().ok()? as u32)
                                    && visible(&el)
                                    && let Some(h) = header_rows(t.frame, layout, bounds(&el)?, cap)
                                {
                                    return Some(h);
                                }
                                next = walker.GetNextSiblingElementBuildCache(&el, &self.cache);
                            }
                        }
                        None
                    })();
                    return valid().then_some(Layout::Caption(layout, rows));
                }
            }
        }
        None
    }
}

#[test]
fn caption_cluster_excludes_the_unused_part_of_the_host_window() {
    let frame = Rect { l: 2638, t: 0, r: 3603, b: 659 };
    let group = Rect { l: 3414, t: 1, r: 3602, b: 33 };
    let buttons = [3464, 3510, 3556].map(|l| Rect { l, r: l + 46, ..group });
    assert_eq!(caption_group(frame, group, 31, buttons), Some([0, 826, 1, 964, 33]));
    let mut broken = buttons;
    broken[1].l += 1;
    assert_eq!(caption_group(frame, group, 31, broken), None);
    assert_eq!(caption_group(Rect { r: 3700, ..frame }, group, 31, buttons), None);
    assert_eq!(caption_group(frame, Rect { t: 19, ..group }, 31, buttons), None);
}

#[test]
fn deferred_caption_waits_for_an_observed_answer_before_stopping_the_timer() {
    let frame = Rect { l: 2050, t: 0, r: 3015, b: 659 };
    let mut c = super::state::Cell {
        frame,
        cell_w: 965,
        cell_h: 659,
        pid: 8612,
        app_pid: 19696,
        caption_h: 31,
        buttons_w: 146,
        caption_layout: Some([0, 972, 0, 972, 30]),
        ..Default::default()
    };
    let mut w = Workspace {
        frame,
        pid: c.pid,
        app_pid: c.app_pid,
        floating: true,
        at: 20,
        pressed: false,
        probe: Probe::Caption(31),
        previous: None,
        pending: None,
        sampled: false,
    };
    assert!(w.caption_pending(frame));
    assert!(w.poll_delay(40).is_some());
    let slot = ResultSlot::default();
    let layout = Layout::Caption([0, 826, 1, 964, 33], None);
    slot.set(Some(layout)).unwrap();
    w.pending = Some(slot);
    assert!(w.poll_delay(170).is_some());
    c.workspace = Some(w);
    observe(&mut c, 190, true);
    let w = c.workspace.unwrap();
    assert_eq!(w.current(frame), Some(layout));
    assert_eq!(w.poll_delay(190), None);
    assert!(!w.caption_pending(frame));
    let resized = Rect { r: 3100, ..frame };
    assert!(w.caption_pending(resized));
    assert!(w.current(resized).is_none());
}

#[test]
fn floating_probes_use_geometry_even_without_a_material_or_region() {
    let mut c = super::state::Cell { caption_h: 31, ..Default::default() };
    assert_eq!(probe_for(&c, true), Some(Probe::Caption(31)));
    c.caption_layout = Some([0, 972, 0, 972, 30]);
    assert_eq!(probe_for(&c, true), Some(Probe::Caption(31)));
    c.caption_layout = Some([0, 788, 0, 934, 30]);
    assert_eq!(probe_for(&c, true), Some(Probe::Tabs));
    c.caption_layout = Some([31, 788, 0, 934, 30]);
    assert_eq!(probe_for(&c, true), None);
}

// An absent or ambiguous selection cannot identify an active tab.
fn selected_tab(mask: u16) -> Option<u8> {
    mask.is_power_of_two().then(|| mask.trailing_zeros() as u8)
}

#[test]
fn selected_tab_indexes_visible_items_only() {
    assert_eq!(selected_tab(0), None);
    assert_eq!(selected_tab(1), Some(0));
    assert_eq!(selected_tab(1 << 11), Some(11));
    assert_eq!(selected_tab(0b110), None);
}

impl Reader {
    fn tabs(&self, t: Target) -> Option<Layout> {
        let valid = || thread_process(t.root).1 == t.pid && frame_or_rect(t.root) == Some(t.frame);
        if !valid() {
            return None;
        }
        let start = Instant::now();
        let f = t.frame;
        // SAFETY: all calls stay in the same COM apartment. Only request
        // selection state on children of tab containers, never document text.
        unsafe {
            let walker = self.api.ControlViewWalker().ok()?;
            let root = self
                .api
                .ElementFromHandleBuildCache(windows::Win32::Foundation::HWND(t.root as _), &self.cache)
                .ok()?;
            let selection = self.cache.Clone().ok().filter(|cache| {
                cache.AddPattern(uia::UIA_SelectionItemPatternId).is_ok()
                    && cache.AddProperty(uia::UIA_SelectionItemIsSelectedPropertyId).is_ok()
            });
            let mut stack = vec![(root, 0, None, None)];
            let mut budget = 36;
            while let Some((parent, depth, tab, list)) = stack.pop() {
                let cache =
                    if tab.is_some() { selection.as_ref().unwrap_or(&self.cache) } else { &self.cache };
                let mut next = walker.GetFirstChildElementBuildCache(&parent, cache);
                let mut selected = 0u16;
                let mut strip = None;
                let mut items = [[0; 4]; 12];
                let mut count = 0;
                while let Ok(child) = next {
                    if budget == 0 || start.elapsed() >= Duration::from_millis(90) {
                        if strip.is_some() {
                            break;
                        }
                        return None;
                    }
                    budget -= 1;
                    if t.accepts_pid(child.CachedProcessId().ok()? as u32)
                        && !child.CachedIsPassword().ok()?.as_bool()
                        && !child.CachedIsOffscreen().ok()?.as_bool()
                    {
                        let id = child.CachedControlType().ok()?;
                        let b = child.CachedBoundingRectangle().ok()?;
                        let r = Rect { l: b.left, t: b.top, r: b.right, b: b.bottom };
                        let h = r.b.saturating_sub(r.t);
                        if id == uia::UIA_TabItemControlTypeId
                            && let Some(container) = list.or(tab)
                            && let Some(bounds) = tab_list(f, container, r)
                            && let Some(item) = visible_tab(bounds, f, r)
                        {
                            // Collect only visible siblings of this tab, within
                            // the existing traversal and time limits.
                            strip = Some(bounds);
                            items[count] = item;
                            if child
                                .GetCachedPatternAs::<uia::IUIAutomationSelectionItemPattern>(
                                    uia::UIA_SelectionItemPatternId,
                                )
                                .and_then(|selection| selection.CachedIsSelected())
                                .is_ok_and(|v| v.as_bool())
                            {
                                selected |= 1 << count;
                            }
                            count += 1;
                            if count == items.len() {
                                break;
                            }
                        }
                        if depth < 6
                            && (((12..=180).contains(&h) && r.t.saturating_sub(f.t) < 2 * h)
                                || (h > 180
                                    && r.t.saturating_sub(f.t) < (f.b - f.t) / 2
                                    && r.l >= f.l
                                    && r.r <= f.r))
                            && r.r.saturating_sub(r.l) >= 32
                            && matches!(
                                id,
                                uia::UIA_PaneControlTypeId
                                    | uia::UIA_CustomControlTypeId
                                    | uia::UIA_GroupControlTypeId
                                    | uia::UIA_TabControlTypeId
                                    | uia::UIA_ListControlTypeId
                            )
                        {
                            let tab = if id == uia::UIA_TabControlTypeId { Some(r) } else { tab };
                            let list = if tab.is_some() && id == uia::UIA_ListControlTypeId {
                                Some(r)
                            } else {
                                list
                            };
                            stack.push((child.clone(), depth + 1, tab, list));
                        }
                    }
                    next = walker.GetNextSiblingElementBuildCache(&child, cache);
                }
                if let Some(bounds) = strip {
                    return valid().then_some(Layout::Tabs(bounds, items, selected_tab(selected)));
                }
            }
        }
        None
    }
}

#[test]
fn native_tab_strip_is_local_to_the_frame_and_excludes_the_adjacent_button() {
    let f = Rect { l: 1167, t: 462, r: 2332, b: 1086 };
    let list = Rect { l: 1210, t: 472, r: 1458, b: 504 };
    let item = Rect { l: 1212, ..list };
    assert_eq!(tab_list(f, list, item), Some([43, 10, 248, 32]));
    let rail = Rect { l: f.l, t: f.t + 52, r: f.l + 188, b: f.b };
    let first = Rect { l: f.l + 12, t: f.t + 90, r: f.l + 172, b: f.t + 123 };
    assert_eq!(tab_list(f, rail, first), Some([0, 52, 188, f.b - f.t - 52]));
    assert_eq!(tab_list(f, list, Rect { l: 1461, r: 1493, ..item }), None);
    assert_eq!(tab_list(f, Rect { b: 1087, ..list }, item), None);
    assert_eq!(tab_list(f, Rect { l: 0, ..list }, item), None);
}

impl Reader {
    fn workspace(&self, t: Target) -> Option<Layout> {
        let valid = || thread_process(t.root).1 == t.pid && frame_or_rect(t.root) == Some(t.frame);
        if !valid() {
            return None;
        }
        let started = Instant::now();
        let f = t.frame;
        let width = f.r - f.l;
        let height = f.b - f.t;
        // SAFETY: this apartment owns the walker and cache. Only read
        // geometry, control type, visibility, protection and provider PID.
        unsafe {
            let walker = self.api.ControlViewWalker().ok()?;
            let mut parent = self
                .api
                .ElementFromHandleBuildCache(windows::Win32::Foundation::HWND(t.root as _), &self.cache)
                .ok()?;
            let mut menu = None;
            let mut viewport = None;
            let mut page = Page::default();
            let mut child = walker.GetFirstChildElementBuildCache(&parent, &self.cache).ok()?;
            for _ in 0..28 {
                if started.elapsed() > Duration::from_millis(90) {
                    return None;
                }
                if t.accepts_pid(child.CachedProcessId().ok()? as u32)
                    && !child.CachedIsPassword().ok()?.as_bool()
                    && !child.CachedIsOffscreen().ok()?.as_bool()
                {
                    let id = child.CachedControlType().ok()?;
                    let r = child.CachedBoundingRectangle().ok()?;
                    let rect = Rect { l: r.left, t: r.top, r: r.right, b: r.bottom };
                    if menu.is_none() && page.push(f, id, rect) && valid() {
                        return Some(Layout::Preferences);
                    }
                    if let Some(view) = viewport {
                        if matches!(
                            id,
                            uia::UIA_GroupControlTypeId
                                | uia::UIA_ImageControlTypeId
                                | uia::UIA_DocumentControlTypeId
                        ) && let Some(area) = workspace_area(f, menu?, view, rect)
                            && valid()
                        {
                            return Some(Layout::Document(area));
                        }
                    } else if id == uia::UIA_MenuBarControlTypeId && (f.t..t.y).contains(&r.bottom) {
                        menu = Some(rect);
                    } else if matches!(id, uia::UIA_PaneControlTypeId | uia::UIA_CustomControlTypeId)
                        && r.right.saturating_sub(r.left) >= width * 3 / 4
                        && r.bottom.saturating_sub(r.top) >= height / 5
                    {
                        if let Some(m) = menu
                            && r.top > m.b
                        {
                            viewport = Some(rect)
                        } else if menu.is_some() || r.bottom.saturating_sub(r.top) < height * 3 / 4 {
                            return None;
                        }
                        parent = child;
                        child = walker.GetFirstChildElementBuildCache(&parent, &self.cache).ok()?;
                        continue;
                    }
                }
                child = walker.GetNextSiblingElementBuildCache(&child, &self.cache).ok()?;
            }
        }
        None
    }
}

#[test]
fn editor_geometry_is_local_to_a_valid_document_and_its_viewport() {
    let f = Rect { l: -800, t: 300, r: 800, b: 900 };
    let menu = Rect { l: -799, t: 331, r: -640, b: 371 };
    let view = Rect { l: -799, t: 480, r: 799, b: 862 };
    let doc = Rect { l: -300, t: 600, r: 300, b: 742 };
    assert_eq!(workspace_area(f, menu, view, doc), Some([71, 180, 562, 500, 300, 1100, 442]));
    assert_eq!(workspace_area(f, menu, view, Rect { l: -900, ..doc }), None);
    assert_eq!(workspace_area(f, menu, view, Rect { b: 630, ..doc }), None);
    assert!(workspace_area(f, menu, view, view).is_some());
    let clipped = Rect { l: -767, t: 512, r: view.r, b: view.b };
    assert_eq!(workspace_area(f, menu, view, clipped), Some([71, 180, 562, 33, 212, 1599, 562]));
    assert!(workspace_area(f, menu, view, Rect { r: view.r, ..doc }).is_some());
    assert!(workspace_area(f, menu, view, Rect { b: view.b, ..doc }).is_some());
}

#[test]
fn visible_tabs_are_clipped_to_their_strip_without_adjacent_commands() {
    let f = Rect { l: -1020, t: 300, r: 50, b: 800 };
    let strip = [20, 4, 492, 38];
    assert_eq!(visible_tab(strip, f, Rect { l: -1016, t: 301, r: -790, b: 341 }), Some([20, 4, 210, 37]));
    assert_eq!(visible_tab(strip, f, Rect { l: -508, t: 301, r: -400, b: 341 }), None);
}
