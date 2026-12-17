//! Overlays, overlapping windows and the placement of their popups.

use super::super::{link, native, planes, popups, state};
use super::*;

#[test]
fn overlay_uses_clear_edges_and_skips_occupied_or_unreadable_pixels() {
    let mut h = helper();
    h.vx = -1000;
    h.vy = 120;
    h.pack_b = 800;
    let mut c = cell(1, 1000, 760);
    c.placed = true;
    h.cells.insert(c);
    let mut calls = 0;
    assert_eq!(
        h.overlay_visible(|x, y| {
            calls += 1;
            assert!((-1000..0).contains(&x) && (880..920).contains(&y));
            Some(if calls == 1 { 0x786543 } else { 0xff282931 })
        }),
        Some(true)
    );
    assert_eq!(calls, 2);
    assert_eq!(h.overlay_visible(|x, _| (x == -500).then_some(0x456789)), None);
    assert_eq!(h.overlay_visible(|_, _| Some(0x456789)), Some(false));
    h.cells[1].cell_h = 800;
    assert_eq!(h.overlay_visible(|_, _| panic!("occupied pixel")), None);
}

#[test]
fn shell_over_one_edge_does_not_hide_new_windows() {
    let mut h = helper();
    h.vx = -1000;
    h.vy = 120;
    h.pack_l = 46;
    h.pack_t = 20;
    let mut calls = 0;
    let result = h.overlay_visible(|x, y| {
        // Never sample the taskbar. Search covers the first clear point
        // at the bottom of the work area, but the right side is intact.
        assert!((-954..0).contains(&x) && (140..880).contains(&y));
        calls += 1;
        Some(if x == -4 { 0xff282830 } else { 0xff1f1f23 })
    });
    assert_eq!(result, Some(true));
    assert_eq!(calls, 2);
    assert_eq!(OverlayHealth::Lost.observe(result), OverlayHealth::Ready);
    let mut c = cell(1, 1000, 760);
    c.placed = true;
    h.cells.insert(c);
    assert_eq!(h.overlay_visible(|_, _| panic!("cell or taskbar")), None);
}

#[test]
fn missing_overlay_allows_one_repaint_then_covers_until_a_good_sample() {
    use OverlayHealth::*;
    assert_eq!(Ready.observe(None), Ready);
    assert_eq!(Ready.observe(Some(false)), Retry);
    assert_eq!(Retry.observe(Some(true)), Ready);
    assert_eq!(Retry.observe(None), Ready);
    assert_eq!(Retry.observe(Some(false)), Lost);
    assert_eq!(Lost.observe(None), Lost);
    assert_eq!(Lost.observe(Some(false)), Lost);
    assert_eq!(Lost.observe(Some(true)), Ready);
    let mut c = cell(1, 100, 100);
    c.placed = true;
    assert_eq!(state_of(&c, true), "covered");
    assert_eq!(state_of(&c, false), "shown");
    c.iconic = true;
    assert_eq!(state_of(&c, true), "minimized");
}

#[test]
fn player_icon_tile_is_excluded_until_the_source_matches_again() {
    let mut h = helper();
    let mut player = cell(1, 915, 674);
    player.exe = "WMPLAYER.EXE".into();
    player.cls = "WMP Skin Host".into();
    player.placed = true;
    player.ever_placed = true;
    player.in_done = true;
    player.id_settled = true;
    player.told = true;
    let mut layer = player.clone();
    layer.popup = true;
    layer.src = 2;
    layer.parent = 1;
    layer.frame = Rect { l: 1, t: 86, r: 914, b: 602 };
    layer.src_w = 200;
    layer.src_h = 110;
    assert!(layer.player_placeholder());
    layer.src_w = 300;
    layer.src_h = 165;
    assert!(layer.player_placeholder());
    layer.exe = "other.exe".into();
    assert!(!layer.player_placeholder());
    layer.exe = player.exe.clone();
    h.cells.insert(player);
    h.cells.insert(layer);
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1]);
    h.on_src_size(2, 913, 516, 4200);
    h.cells[2].in_done = true;
    assert!(!h.cells[2].player_placeholder());
    assert!(h.cells[2].thumb_dirty);
    assert_eq!(layout_cells(&mut h.cells, 4200, 1000, 800), vec![1, 2]);
}

#[test]
fn only_a_player_tip_entirely_in_its_owner_is_already_drawn() {
    let mut h = helper();
    let mut player = cell(1, 800, 650);
    player.exe = "wmplayer.exe".into();
    player.cls = "WMP Skin Host".into();
    player.pid = 41;
    player.placed = true;
    player.ever_placed = true;
    player.in_done = true;
    player.id_settled = true;
    player.told = true;
    let mut tip = cell(2, 220, 30);
    tip.pid = 41;
    tip.cls = "tooltips_class32".into();
    tip.placed = true;
    tip.in_done = true;
    tip.id_settled = true;
    tip.popup = true;
    tip.on_site = true;
    tip.site_under = 1;
    tip.parent = 1;
    h.cells.insert(player);
    h.cells.insert(tip);
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1]);
    h.cells[2].x = 590;
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1, 2]);
    h.cells[2].x = 0;
    h.cells[2].on_site = false;
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1, 2]);
    h.cells[2].on_site = true;
    h.cells[2].cls = "#32768".into();
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1, 2]);
}

#[test]
fn corners_follow_caption_dpi_and_keep_video_overlays_square() {
    use link::corner_radius;
    use native::{DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWCP_ROUNDSMALL};
    let mut c = cell(1, 800, 600);
    for dpi in [96, 120, 144, 168, 192, 216, 240, 288] {
        c.dpi = dpi;
        assert_eq!(corner_radius(&c, Some(DWMWCP_DEFAULT)), (dpi / 12) as i32);
        assert_eq!(corner_radius(&c, Some(DWMWCP_ROUNDSMALL)), (dpi / 24) as i32);
        assert_eq!(corner_radius(&c, Some(DWMWCP_DONOTROUND)), 0);
        assert_eq!(corner_radius(&c, None), 0);
    }
    c.popup = true;
    c.cls = "WMP Skin Host".into();
    assert_eq!(corner_radius(&c, Some(0)), 0);
    c.cls = "Chrome_WidgetWin_2".into();
    assert_eq!(corner_radius(&c, Some(0)), 24);
}

#[test]
fn cascading_menu_is_presented_once_even_when_space_runs_out() {
    for class in ["Chrome_WidgetWin_1", "MozillaDropShadowWindowClass", "UnknownFlyout", "#32768"] {
        exercise_popup_placement(class);
    }
}

fn exercise_popup_placement(class: &str) {
    let mut h = helper();
    let mut browser = cell(1, 700, 550);
    browser.pid = 41;
    browser.frame = Rect { l: 0, t: 0, r: 700, b: 550 };
    browser.placed = true;
    browser.ever_placed = true;
    browser.in_done = true;
    browser.id_settled = true;
    browser.told = true;
    let mut submenu = cell(2, 270, 96);
    submenu.pid = 41;
    submenu.cls = class.into();
    submenu.owner = 1;
    submenu.style = WS_POPUP;
    submenu.ex_style = WS_EX_TOOLWINDOW;
    submenu.frame = Rect { l: 320, t: 200, r: 590, b: 296 };
    submenu.popup = true;
    submenu.independent_popup = class != "Chrome_WidgetWin_1" && submenu.interactive_popup();
    submenu.in_done = true;
    submenu.id_settled = true;
    submenu.parent = 1;
    h.cells.insert(browser);
    h.cells.insert(submenu);
    h.place_cell(2);
    assert!(h.cells[2].placed && !h.cells[2].on_site);
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1, 2]);
    h.pack_r = 700;
    h.pack_b = 550;
    h.place_cell(2);
    assert!(h.cells[2].on_site);
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1]);
    h.cells[2].x = 500;
    assert_eq!(layout_cells(&mut h.cells, 4000, 1000, 800), vec![1, 2]);
}

#[test]
fn ordinary_dialogs_and_passive_layers_keep_the_existing_path() {
    let mut c = cell(2, 255, 150);
    c.popup = true;
    c.owner = 1;
    c.style = WS_POPUP;
    c.ex_style = WS_EX_NOACTIVATE;
    assert!(c.interactive_popup());
    for style in [WS_THICKFRAME, WS_CAPTION, WS_DISABLED] {
        c.style = WS_POPUP | style;
        assert!(!c.interactive_popup());
    }
    c.style = WS_POPUP;
    c.ex_style |= WS_EX_TRANSPARENT;
    assert!(!c.interactive_popup());
    c.ex_style = WS_EX_TOOLWINDOW;
    c.cls = "tooltips_class32".into();
    assert!(!c.interactive_popup());
    c.cls = "WMP Skin Host".into();
    c.exe = "wmplayer.exe".into();
    assert!(!c.interactive_popup());
}

#[test]
fn explorer_preview_needs_both_capabilities_and_uses_no_atlas_pixels() {
    let mut h = helper();
    h.ov_w = 1920;
    h.ov_h = 1080;
    let mut owner = cell(1, 900, 600);
    owner.pid = 7;
    owner.placed = true;
    owner.ever_placed = true;
    owner.id_settled = true;
    owner.in_done = true;
    let mut sprite = cell(2, 100, 100);
    sprite.cls = "SysDragImage".into();
    sprite.exe = "Explorer.exe".into();
    sprite.popup = true;
    sprite.pid = 7;
    sprite.z = 1;
    sprite.parent = 1;
    sprite.id_settled = true;
    sprite.on_site = true;
    sprite.site_under = 1;
    sprite.placed = true;
    sprite.update_popup_mode(false, true, 99);
    assert!(!sprite.host_file_preview());
    sprite.update_popup_mode(true, false, 100);
    assert!(!sprite.host_file_preview());
    sprite.update_popup_mode(true, true, 101);
    assert!(sprite.host_file_preview() && sprite.in_done && sprite.separate_popup());
    h.cells.insert(owner);
    h.cells.insert(sprite);
    h.place_todo();
    assert!(!h.cells[2].placed && !h.cells[2].on_site);
    let mut wire = String::new();
    planes::describe(&mut wire, &h.cells[2]);
    assert!(wire.contains(r#""filePreview":true"#) && wire.contains(r#""under":"0""#));
    assert_eq!(link::state_of(&h.cells[2], false), "shown");
    h.cells[2].update_popup_mode(true, false, 102);
    assert!(!h.cells[2].host_file_preview() && !h.cells[2].drag_image);
}

#[test]
fn native_drag_is_clipped_in_owner_coordinates_through_an_edge() {
    let mut h = helper();
    h.ov_w = 3840;
    h.ov_h = 2160;
    let mut owner = cell(1, 1280, 1440);
    owner.pid = 7;
    owner.placed = true;
    owner.x = 1205;
    owner.y = 636;
    owner.frame = Rect { l: 1205, t: 636, r: 2485, b: 2076 };
    let mut sprite = cell(2, 176, 48);
    sprite.cls = "SysDragImage".into();
    sprite.popup = true;
    sprite.pid = 7;
    sprite.win = Rect { l: 1139, t: 882, r: 1315, b: 930 };
    sprite.frame = sprite.win;
    sprite.update_popup_mode(false, false, 100);
    assert!(!sprite.drag_image);
    sprite.exe = "Explorer.exe".into();
    sprite.update_popup_mode(true, false, 101);
    assert!(!sprite.drag_image);
    sprite.exe = "browser.exe".into();
    sprite.update_popup_mode(true, false, 102);
    assert!(sprite.drag_image && sprite.in_done && sprite.separate_popup());
    assert_eq!(
        popups::owner_crop(&sprite, &owner),
        Some((Rect { l: 1205, t: 882, r: 1315, b: 930 }, Rect { l: 66, t: 0, r: 176, b: 48 }))
    );
    h.cells.insert(owner);
    h.cells.insert(sprite);
    h.place_cell(2);
    assert!(h.cells[2].on_site && h.cells[2].site_under == 1);
    h.on_src_size(2, 166, 42, 103);
    assert!(h.cells[2].in_done && !h.cells[2].placed);
    let sprite = &mut h.cells[2];
    sprite.frame = Rect { l: 1000, t: 910, r: 1166, b: 952 };
    sprite.win = sprite.frame;
    assert!(popups::owner_crop(&h.cells[2], &h.cells[1]).is_none());
}

#[test]
fn only_matching_host_resize_bypasses_repack_delay() {
    for (target, expected) in [
        (Some((800, 600, 2000)), 1000),
        (Some((801, 600, 2000)), 1000 + SETTLE_MS),
        (Some((800, 600, 999)), 1000 + SETTLE_MS),
        (None, 1000 + SETTLE_MS),
    ] {
        let mut h = helper();
        let mut c = cell(1, 400, 300);
        c.placed = true;
        c.x = 500;
        c.host_size = target;
        h.cells.insert(c);
        h.on_src_size(1, 800, 600, 1000);
        assert_eq!(h.cells[1].move_at, expected);
        if expected == 1000 {
            assert!(h.cells[1].host_size.is_none());
            h.settle(1000);
            assert_eq!(h.cells[1].cell_w, 800);
        }
    }
}

#[test]
fn independent_readback_never_samples_a_parent_or_clipped_area() {
    use popups::{has_detail, independent_capture};
    let mut c = cell(2, 300, 220);
    c.placed = true;
    c.popup = true;
    c.cls = "MozillaDropShadowWindowClass".into();
    c.update_popup_mode(true, false, 100);
    assert!(independent_capture(&c));
    c.hidden = true;
    assert!(!independent_capture(&c));
    c.hidden = false;
    c.on_site = true;
    assert!(!independent_capture(&c));
    c.on_site = false;
    c.cell_w -= 1;
    assert!(!independent_capture(&c));
    let mut sample = [0x121212u32; 60];
    assert!(!has_detail(&sample));
    sample[13] = 0xff131313;
    assert!(!has_detail(&sample));
    sample[26] = 0xffefefef;
    assert!(has_detail(&sample));
}

#[test]
fn independent_menu_retries_are_bounded_without_changing_passive_popups() {
    let mut menu = cell(1, 100, 50);
    menu.popup = true;
    menu.cls = "#32768".into();
    menu.in_at = 100 + INSET_FIRST_MS;
    menu.update_popup_mode(true, false, 100);
    assert_eq!(menu.in_at, 116);
    for i in 1..5 {
        assert!(popups::retry_insets(&mut menu, 100 + 16 * i));
        assert_eq!(menu.in_at, 100 + 16 * (i + 1));
    }
    assert!(!popups::retry_insets(&mut menu, 180));
    menu.update_popup_mode(false, false, 181);
    menu.in_tries = 0;
    assert!(popups::retry_insets(&mut menu, 181));
    assert_eq!(menu.in_at, 181 + INSET_RETRY_MS);
}

#[test]
fn embedded_shell_drag_is_owned_by_the_dialog_even_over_another_window() {
    let mut h = helper();
    let mut dialog = cell(1, 700, 440);
    dialog.cls = "#32770".into();
    dialog.pid = 9;
    dialog.placed = true;
    let mut sprite = cell(2, 100, 100);
    sprite.cls = "SysDragImage".into();
    sprite.popup = true;
    sprite.exe = "editor.exe".into();
    sprite.pid = 9;
    sprite.update_popup_mode(true, true, 20);
    assert!(!sprite.host_file_preview());
    sprite.on_site = true;
    sprite.site_under = 3;
    sprite.placed = true;
    sprite.set_shell_source(1);
    h.cells.insert(dialog);
    h.cells.insert(sprite);
    h.place_todo();
    h.compute_parents();
    assert_eq!(h.cells[2].parent, 1);
    assert!(!h.cells[2].placed && !h.cells[2].on_site);
    let mut wire = String::new();
    planes::describe(&mut wire, &h.cells[2]);
    assert!(wire.contains(r#""filePreview":true"#) && wire.contains(r#""shellSource":"1""#));
    h.cells[2].update_popup_mode(true, false, 21);
    assert!(!h.cells[2].host_file_preview() && h.cells[2].drag_image);
}

#[test]
fn command_peers_share_only_the_initial_measurement() {
    let a = state::Cell {
        src: 1,
        cls: "Xaml_WindowedPopupClass".into(),
        pid: 18,
        owner: 3,
        parent: 3,
        popup: true,
        active: true,
        placed: true,
        independent_popup: true,
        in_done: true,
        style: native::WS_POPUP,
        frame: native::Rect { l: 60, t: 30, r: 360, b: 95 },
        src_w: 300,
        src_h: 65,
        born_at: 100,
        ..Default::default()
    };
    let mut b = a.clone();
    b.src = 2;
    b.frame.t = 94;
    b.frame.b = 415;
    b.src_h = 321;
    b.in_done = false;
    assert!(a.interactive_popup());
    assert!(link::measuring_peer(&a, &b, 150));
    assert!(!link::measuring_peer(&a, &b, 200));
    b.clear_wait = 250;
    assert!(!link::measuring_peer(&a, &b, 150));
    b.clear_wait = 0;
    b.frame.l = 346;
    assert!(!link::measuring_peer(&a, &b, 150));
    b.frame.l = 60;
    b.pid = 45;
    assert!(!link::measuring_peer(&a, &b, 150));
}

#[test]
fn minimizing_an_overlap_releases_only_the_cells_it_covered() {
    let mut h = helper();
    for id in 1..=3 {
        let mut c = cell(id, 120, 100);
        c.placed = true;
        c.overflow = id != 1;
        c.stamp = id as _;
        h.cells.insert(c);
    }
    h.update_hidden();
    assert!(h.cells[1].hidden && h.cells[2].hidden && !h.cells[3].hidden);
    h.cells[3].iconic = true;
    h.cells[2].thumb_dirty = false;
    h.update_hidden();
    assert!(h.cells[1].hidden && !h.cells[2].hidden && h.cells[2].thumb_dirty);
    h.cells[2].iconic = true;
    h.update_hidden();
    assert!(!h.cells[1].hidden);
    h.cells[3].iconic = false;
    h.update_hidden();
    assert!(h.cells[1].hidden && h.cells[2].hidden);
}
