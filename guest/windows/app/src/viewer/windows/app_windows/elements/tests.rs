use super::super::state::Cell;
use super::*;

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

#[test]
fn only_a_header_search_field_can_extend_the_painted_rows() {
    let frame = Rect { l: 929, t: 0, r: 1894, b: 659 };
    let buttons = [0, 826, 1, 964, 33];
    let edit = Rect { l: 1154, t: 9, r: 1670, b: 41 };
    assert_eq!(header_rows(frame, buttons, edit, 31), Some(50));
    assert_eq!(header_rows(frame, buttons, Rect { t: 60, b: 92, ..edit }, 31), None);
    assert_eq!(header_rows(frame, buttons, Rect { r: 1820, ..edit }, 31), None);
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
    let mut c = Cell {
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
    let mut c = Cell { caption_h: 31, ..Default::default() };
    assert_eq!(probe_for(&c, true), Some(Probe::Caption(31)));
    c.caption_layout = Some([0, 972, 0, 972, 30]);
    assert_eq!(probe_for(&c, true), Some(Probe::Caption(31)));
    c.caption_layout = Some([0, 788, 0, 934, 30]);
    assert_eq!(probe_for(&c, true), Some(Probe::Tabs));
    c.caption_layout = Some([31, 788, 0, 934, 30]);
    assert_eq!(probe_for(&c, true), None);
}

#[test]
fn selected_tab_indexes_visible_items_only() {
    assert_eq!(selected_tab(0), None);
    assert_eq!(selected_tab(1), Some(0));
    assert_eq!(selected_tab(1 << 11), Some(11));
    assert_eq!(selected_tab(0b110), None);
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
