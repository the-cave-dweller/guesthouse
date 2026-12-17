use super::*;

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
