//! Tests of what has no Windows in it: the messages, the JSON and XML read, the cells' order and
//! placement, the screen a layout needs, popups' margins, and the proof on a loopback connection.

use super::apps::{
    app_id, app_json, combine, is_minor, logo_score, manifest_display_name, manifest_logos,
    ordinal_ignore_case,
};
use super::display::{display_line, need_of, offered_from};
use super::json::{Value, num, parse_object, text};
use super::link::{
    Lines, answer_caller, answer_line, cell_json, hello_line, js, layout_cells, state_of, still,
};
use super::native::{Hwnd, Rect, WS_THICKFRAME};
use super::native::{
    WS_CAPTION, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};
use super::place::{hit, packs_into};
use super::popups::{is_blank, reads_light};
use super::state::*;
use crate::viewer::popup_edges::{edge_margin, lum, margins_of};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize};
use std::sync::{Arc, Mutex};

fn quoted(s: &str) -> String {
    let mut out = String::new();
    js(&mut out, s);
    out
}

fn helper() -> Helper {
    let shared = Arc::new(Shared {
        key: "k".repeat(64),
        links: Mutex::new(Links::default()),
        host_maximizes: AtomicBool::new(false),
        unauthenticated: AtomicI32::new(0),
        window: AtomicIsize::new(0),
        jobs: Mutex::new(None),
    });
    let mut helper = Helper::new(shared, "0".repeat(32), 1);
    helper.ov_w = 1000;
    helper.ov_h = 800;
    helper.pack_r = 1000;
    helper.pack_b = 760;
    helper
}

fn cell(src: Hwnd, w: i32, h: i32) -> Cell {
    Cell { src, active: true, cell_w: w, cell_h: h, src_w: w, src_h: h, ..Cell::default() }
}

#[test]
fn fullscreen_keeps_the_original_window_and_cancels_stale_menu_measurement() {
    let mut h = helper();
    let screen = Rect { l: 0, t: 0, r: h.ov_w, b: h.ov_h };
    let mut p = Probe {
        h: 1,
        pid: 44,
        cls: "ApplicationFrameWindow".into(),
        owner: 0,
        style: 0x940b0000,
        ex: 0x200008,
        popup: false,
        stray: false,
        iconic: false,
        frame: screen,
    };
    let mut c = cell(1, h.ov_w, h.ov_h);
    c.pid = p.pid;
    c.cls = p.cls.clone();
    c.told = true;
    c.ever_placed = true;
    c.id_settled = true;
    c.popup = true;
    c.in_done = false;
    c.in_t = 12;
    c.on_site = true;
    c.clear_wait = 50;
    c.z = 2;
    let full = super::scan::fullscreen_window(&p, Some(&c), screen);
    assert!(full);
    c.surface_role(&p, full, 200, h.ov_w, h.ov_h);
    assert!(c.in_done && !c.popup && !c.on_site && !c.placed);
    assert_eq!((c.in_t, c.clear_wait), (0, 0));
    h.cells.insert(c);
    h.place_todo();
    assert!(h.cells[1].overflow);
    assert_eq!(layout_cells(&mut h.cells, 201, h.ov_w, h.ov_h), vec![1]);
    let mut out = String::new();
    cell_json(&mut out, &h.cells[1], 0, 0, 0, None, true, false);
    assert!(out.contains(r#""fullscreen":true"#) && parse_object(&out).is_some());
    p.owner = 3;
    assert!(!super::scan::fullscreen_window(&p, None, screen));
    p.owner = 0;
    p.ex |= WS_EX_NOACTIVATE;
    assert!(!super::scan::fullscreen_window(&p, None, screen));
    p.ex = 0;
    p.frame.l += 2;
    assert!(!super::scan::fullscreen_window(&p, None, screen));
    h.cells[1].surface_role(&p, false, 300, h.ov_w, h.ov_h);
    assert!(!h.cells[1].native_fullscreen && h.cells[1].in_done);
}

#[test]
fn restored_toplevel_never_waits_for_a_popup_sample() {
    let mut c = cell(1, 500, 300);
    let p = Probe {
        h: 1,
        pid: 44,
        cls: "App".into(),
        owner: 0,
        style: WS_CAPTION,
        ex: 0,
        popup: false,
        stray: false,
        iconic: false,
        frame: Rect::default(),
    };
    c.in_done = false;
    c.in_r = 8;
    c.surface_role(&p, false, 100, 900, 600);
    assert!(c.in_done && c.in_r == 0);
}

#[test]
fn player_surface_rebind_waits_for_quiet_and_skips_controls_and_other_apps() {
    let mut c = cell(1, 500, 300);
    c.cls = "WMP Skin Host".into();
    c.schedule_rebind(4);
    assert_eq!(c.rebind_at, 0);
    c.exe = "WMPLAYER.EXE".into();
    c.popup = true;
    c.schedule_rebind(4);
    assert_eq!(c.rebind_at, 0);
    c.popup = false;
    c.schedule_rebind(4);
    c.schedule_rebind(19);
    assert_eq!(c.rebind_at, 19 + PARK_SETTLE_MS);
    let mut h = helper();
    c.active = false;
    h.cells.insert(c);
    h.rebind_pictures(18 + PARK_SETTLE_MS);
    assert_ne!(h.cells[1].rebind_at, 0);
    h.rebind_pictures(19 + PARK_SETTLE_MS);
    assert_eq!(h.cells[1].rebind_at, 0);
}

#[test]
fn player_checks_only_exact_backdrop_and_yields_to_new_resize() {
    use super::place::player_backdrop;
    assert!(player_backdrop(&[0xff282830; 16]));
    assert!(!player_backdrop(&[0; 16]));
    assert!(!player_backdrop(&[0x302828; 16]));
    assert!(!player_backdrop(&[]));
    let mut picture = [0x282830; 16];
    picture[15] = 0x282831;
    assert!(!player_backdrop(&picture));
    let mut c = cell(1, 40, 40);
    c.placed = true;
    c.cls = "WMP Skin Host".into();
    c.exe = "wmplayer.exe".into();
    c.check_player(100);
    let first = c.rebind_at;
    c.check_player(130);
    assert_eq!(first, c.rebind_at);
    let mut h = helper();
    h.cells.insert(c);
    h.rebind_pictures(first);
    assert_eq!(h.cells[1].rebind_checks, 1);
    h.rebind_pictures(first + 2 * SETTLE_MS);
    assert_eq!(h.cells[1].rebind_at, 0);
    h.cells[1].check_player(2000);
    h.cells[1].schedule_rebind(2001);
    assert_eq!(h.cells[1].rebind_checks, 0);
    assert_eq!(h.cells[1].rebind_at, 2001 + PARK_SETTLE_MS);
}

// ================================================================ JSON
#[test]
fn json_reads_as_javascript_serializer() {
    let r =
        parse_object(r#"{"t":"resize","n":7,"id":"123","w":640.5,"h":481.5,"icons":false,"x":"a\"b\u0041"}"#)
            .unwrap();
    assert_eq!(text(&r, "t"), "resize");
    assert_eq!(num(&r, "n", -1), 7);
    // ties to even, as Convert.ToInt64
    assert_eq!(num(&r, "w", 0), 640);
    assert_eq!(num(&r, "h", 0), 482);
    assert_eq!(text(&r, "icons"), "False");
    assert_eq!(text(&r, "x"), "a\"bA");
    assert_eq!(text(&r, "missing"), "");
    assert_eq!(num(&r, "missing", 64), 64);
    // a number as text is read, text that is no number takes the fallback
    let r = parse_object(r#"{"n":"12","m":"twelve"}"#).unwrap();
    assert_eq!(num(&r, "n", -1), 12);
    assert_eq!(num(&r, "m", -1), -1);
}

#[test]
fn json_refuses_what_is_no_object() {
    assert!(parse_object("[1,2]").is_none());
    assert!(parse_object("{\"a\":").is_none());
    assert!(parse_object("nonsense").is_none());
    assert!(parse_object("{\"a\":1} x").is_none());
    assert!(matches!(parse_object("{\"a\":{\"b\":[1,{}]}}"), Some(Value::Object(_))));
}

#[test]
fn json_has_a_depth_limit() {
    let deep = format!("{{\"a\":{}1{}}}", "[".repeat(200), "]".repeat(200));
    assert!(parse_object(&deep).is_none());
}

// ================================================================ Messages
#[test]
fn strings_are_escaped_as_the_csharp_did() {
    assert_eq!(quoted("a\"b\\c\nd\re\tf"), r#""a\"b\\c\nd\re\tf""#);
    assert_eq!(quoted("\u{1}\u{1f}"), r#""\u0001\u001f""#);
    assert_eq!(quoted("é/<>"), "\"é/<>\"");
}

#[test]
fn hello_answer_and_display_lines() {
    assert_eq!(
        hello_line("ab", 1920, 1080, 150),
        r#"{"t":"hello","v":1,"session":"ab","screen":{"w":1920,"h":1080},"scale":150}"#
    );
    assert_eq!(answer_line(3, true, "ignored"), r#"{"t":"answer","re":3,"ok":true}"#);
    assert_eq!(
        answer_line(-1, false, "no \"window\""),
        r#"{"t":"answer","re":-1,"ok":false,"error":"no \"window\""}"#
    );
    assert_eq!(
        display_line(125, &[100, 125, 150], None),
        r#"{"t":"display","scale":125,"steps":[100,125,150]}"#
    );
    assert_eq!(
        display_line(100, &[], Some((2000, 1200))),
        r#"{"t":"display","scale":100,"steps":[],"need":{"w":2000,"h":1200}}"#
    );
    assert_eq!(super::form::desktop_line("secure"), r#"{"t":"desktop","kind":"secure"}"#);
}

#[test]
fn a_cell_in_the_layout() {
    let mut c = cell(42, 300, 200);
    c.pid = 9;
    c.exe = "notepad.exe".into();
    c.app = r"C:\Windows\notepad.exe".into();
    c.name = "Notepad".into();
    c.cls = "Notepad".into();
    c.title = "a \"b\"".into();
    c.placed = true;
    c.x = 10;
    c.y = 20;
    c.frame = Rect { l: 100, t: 50, r: 400, b: 250 };
    c.style = WS_THICKFRAME;
    c.fg = true;
    c.caption_h = 31;
    c.buttons_w = 138;
    c.owner_cell = 7;
    c.maximized = 2;
    let mut out = String::new();
    cell_json(&mut out, &c, 1, 2, 8, None, false, false);
    assert_eq!(
        out,
        concat!(
            r#"{"id":"42","pid":9,"exe":"notepad.exe","app":"C:\\Windows\\notepad.exe","name":"Notepad","cls":"Notepad","#,
            r#""title":"a \"b\"","cell":{"x":11,"y":22,"w":300,"h":200},"frame":{"x":100,"y":50,"w":300,"h":200},"#,
            r#""popup":false,"parent":"","owner":"7","rel":{"x":0,"y":0},"state":"shown","overflow":false,"focus":true,"#,
            r#""caption":{"h":31,"buttons_w":138},"resizable":true,"corner":8,"maximized":2}"#
        )
    );
}

#[test]
fn coverage_is_only_an_extra_field_for_opted_in_viewers() {
    let c = cell(5, 300, 200);
    let (mut old, mut new) = (String::new(), String::new());
    cell_json(&mut old, &c, 1, 2, 0, None, false, false);
    cell_json(&mut new, &c, 1, 2, 0, Some("[96]"), false, false);
    assert!(!old.contains("coverage"));
    assert_eq!(new.replace(r#","coverage":[96]"#, ""), old);
}

#[test]
fn a_cell_not_placed_has_no_size() {
    let c = cell(5, 300, 200);
    let mut out = String::new();
    cell_json(&mut out, &c, 1, 2, 0, None, false, false);
    assert!(out.contains(r#""cell":{"x":0,"y":0,"w":0,"h":0}"#), "{out}");
    assert!(out.contains(r#""state":"covered""#), "{out}");
}

#[test]
fn the_state_of_a_cell() {
    let mut c = cell(1, 10, 10);
    assert_eq!(state_of(&c, false), "covered");
    c.placed = true;
    assert_eq!(state_of(&c, false), "shown");
    c.hidden = true;
    assert_eq!(state_of(&c, false), "covered");
    c.iconic = true;
    assert_eq!(state_of(&c, false), "minimized");
    let mut popup = cell(2, 10, 10);
    popup.popup = true;
    assert_eq!(state_of(&popup, false), "shown");
}

// ================================================================ What the layout tells
#[test]
fn a_new_size_is_told_once_it_stood() {
    let mut c = cell(1, 300, 200);
    c.born_at = 1000;
    assert!(!still(&mut c, 1000, 1000, 800));
    assert!(!still(&mut c, 1000 + NEW_SIZE_STILL_MS_FOR_TEST - 1, 1000, 800));
    assert!(still(&mut c, 1000 + NEW_SIZE_STILL_MS_FOR_TEST, 1000, 800));
    // once told, always
    c.src_w = 900;
    assert!(still(&mut c, 1000 + NEW_SIZE_STILL_MS_FOR_TEST, 1000, 800));
}

#[test]
fn a_cell_not_whole_waits_at_most_the_limit() {
    let mut c = cell(1, 300, 200);
    c.born_at = 0;
    c.cell_w = 100;
    assert!(!still(&mut c, 1000, 1000, 800));
    assert!(still(&mut c, super::link::NEW_SIZE_MOST_MS, 1000, 800));
}

const NEW_SIZE_STILL_MS_FOR_TEST: i64 = super::link::NEW_SIZE_STILL_MS;

#[test]
fn the_layout_takes_popups_only_with_their_windows() {
    let mut cells = Cells::default();
    let mut window = cell(10, 300, 200);
    window.in_done = true;
    window.id_settled = true;
    window.ever_placed = true;
    window.told = true;
    window.order = 2;
    let mut popup = cell(11, 50, 50);
    popup.popup = true;
    popup.in_done = true;
    popup.id_settled = true;
    popup.parent = 10;
    popup.order = 3;
    let mut popup_of_popup = popup.clone();
    popup_of_popup.src = 12;
    popup_of_popup.parent = 11;
    popup_of_popup.order = 1;
    let mut stray = popup.clone();
    stray.src = 13;
    stray.parent = 99;
    let mut stray_child = popup.clone();
    stray_child.src = 14;
    stray_child.parent = 13;
    for c in [stray_child, popup_of_popup, window, popup, stray] {
        cells.insert(c);
    }
    assert_eq!(layout_cells(&mut cells, 0, 1000, 800), vec![12, 10, 11]);
    // the window goes, and its popups with it
    cells[10].active = false;
    assert_eq!(layout_cells(&mut cells, 0, 1000, 800), Vec::<Hwnd>::new());
}

// ================================================================ The cells' order
#[test]
fn cells_enumerate_as_a_dictionary_does() {
    let mut cells = Cells::default();
    for h in [1, 2, 3, 4] {
        cells.insert(cell(h, 1, 1));
    }
    cells.remove(2);
    cells.remove(4);
    // the last removed place is taken first
    cells.insert(cell(5, 1, 1));
    cells.insert(cell(6, 1, 1));
    cells.insert(cell(7, 1, 1));
    assert_eq!(cells.keys(), vec![1, 6, 3, 5, 7]);
    assert!(cells.contains(6) && !cells.contains(2));
    // inserting a cell that is there replaces it in its place
    let mut again = cell(3, 9, 9);
    again.x = 77;
    cells.insert(again);
    assert_eq!(cells.keys(), vec![1, 6, 3, 5, 7]);
    assert_eq!(cells[3].x, 77);
}

// ================================================================ Placement
#[test]
fn rectangles_hit() {
    assert!(hit((0, 0, 10, 10), (9, 9, 10, 10)));
    assert!(!hit((0, 0, 10, 10), (10, 0, 10, 10)));
    assert!(!hit((0, 0, 10, 10), (0, 10, 10, 10)));
}

#[test]
fn boxes_pack_corner_to_corner() {
    assert!(packs_into(&[(500, 400), (498, 400)], 1000, 400));
    assert!(!packs_into(&[(500, 400), (499, 400)], 1000, 400));
    // the second goes below the first
    assert!(packs_into(&[(600, 300), (600, 300)], 600, 602));
    assert!(!packs_into(&[(600, 300), (600, 300)], 600, 601));
    assert!(packs_into(&[], 0, 0));
}

#[test]
fn a_cell_takes_the_first_free_spot() {
    let mut helper = helper();
    let mut a = cell(1, 400, 300);
    a.placed = true;
    helper.cells.insert(a);
    helper.cells.insert(cell(2, 400, 300));
    assert!(helper.try_spot(2));
    assert_eq!((helper.cells[2].x, helper.cells[2].y), (400 + CELL_GAP, 0));
    // one too wide for the rest of the row goes below
    helper.cells.insert(cell(3, 300, 300));
    assert!(helper.try_spot(3));
    assert_eq!((helper.cells[3].x, helper.cells[3].y), (0, 300 + CELL_GAP));
    // and one that fits nowhere finds no spot
    helper.cells.insert(cell(4, 900, 700));
    assert!(!helper.try_spot(4));
    assert!(!helper.cells[4].placed);
}

#[test]
fn overflow_and_closed_menus_take_no_space() {
    let mut helper = helper();
    let mut over = cell(1, 1000, 760);
    over.placed = true;
    over.overflow = true;
    helper.cells.insert(over);
    let mut menu = cell(2, 1000, 760);
    menu.placed = true;
    menu.popup = true;
    menu.active = false;
    helper.cells.insert(menu);
    assert!(!helper.collides(3, false, 0, 0, 100, 100));
    // an overflow cell is in a popup's way
    assert!(helper.collides(3, true, 0, 0, 100, 100));
}

#[test]
fn a_settled_resize_keeps_its_place_when_it_fits() {
    let mut helper = helper();
    let mut a = cell(1, 400, 300);
    a.placed = true;
    a.move_at = 5;
    a.want_w = 450;
    a.want_h = 300;
    helper.cells.insert(a);
    let mut b = cell(2, 400, 300);
    b.placed = true;
    b.x = 600;
    helper.cells.insert(b);
    helper.settle(10);
    assert!(helper.cells[1].placed);
    assert_eq!(helper.cells[1].cell_w, 450);
    // grown into its neighbour, it gives its place up
    helper.cells[1].move_at = 5;
    helper.cells[1].want_w = 700;
    helper.settle(10);
    assert!(!helper.cells[1].placed);
    assert_eq!(helper.cells[1].cell_w, 700);
}

#[test]
fn a_move_not_due_waits() {
    let mut helper = helper();
    let mut a = cell(1, 400, 300);
    a.placed = true;
    a.move_at = 50;
    a.want_w = 2000;
    a.want_h = 300;
    helper.cells.insert(a);
    helper.settle(10);
    assert_eq!(helper.cells[1].cell_w, 400);
    assert_eq!(helper.cells[1].move_at, 50);
}

// ================================================================ The screen a layout needs, and Windows' scales
#[test]
fn the_screen_needed_is_even_and_packs_the_windows() {
    // one window: its size and the taskbar's, rounded up to even
    assert_eq!(need_of(&[(1261, 701)], (0, 0), (0, 0), (0, 48)), (1262, 750));
    // two that do not fit side by side in the floor's width: wider by steps of 16 until they do
    assert_eq!(need_of(&[(800, 600), (800, 600)], (1024, 768), (0, 0), (0, 0)), (1616, 768));
    // never past the ceiling
    assert_eq!(need_of(&[(5000, 5000)], (0, 0), (3840, 2160), (0, 0)), (3840, 2160));
    // no windows: the floor
    assert_eq!(need_of(&[], (1280, 720), (0, 0), (0, 40)), (1280, 760));
}

#[test]
fn the_steps_windows_offers() {
    assert_eq!(offered_from(0, 3), (vec![100, 125, 150, 175], 0));
    assert_eq!(offered_from(-2, 1), (vec![100, 125, 150, 175], 2));
    assert_eq!(offered_from(1, 2), (Vec::new(), -1));
    assert_eq!(offered_from(0, 40), (super::display::DPI_STEPS.to_vec(), 0));
}

// ================================================================ Popups' margins
#[test]
fn the_brightness_of_a_pixel() {
    assert_eq!(lum(0), 0);
    assert_eq!(lum(0x00FF_FFFF), 76 + 153 + 25);
    assert_eq!(lum(0x00FF_0000), 76);
}

#[test]
fn a_margin_is_where_the_shadow_ends() {
    let dark = 0x0010_1010;
    let light = 0x00F0_F0F0;
    let mut line = vec![dark; 6];
    line.extend(vec![light; 30]);
    assert_eq!(edge_margin(&line), 6);
    // a light edge has no margin
    assert_eq!(edge_margin(&[light; 20]), 0);
    // all dark says nothing
    assert_eq!(edge_margin(&[dark; 20]), -1);
}

#[test]
fn margins_of_a_picture() {
    let (w, h) = (40, 30);
    let mut px = vec![0x0010_1010u32; (w * h) as usize];
    for y in 3..h - 5 {
        for x in 2..w - 4 {
            px[(y * w + x) as usize] = 0x00F0_F0F0;
        }
    }
    assert_eq!(margins_of(&px, w, h), (2, 3, 4, 5));
    assert!(reads_light(&px, w, h, 2, 3, 4, 5));
    assert!(!is_blank(&px));
    assert!(is_blank(&vec![0xFF00_0000; 100]));
}

// ================================================================ The Start menu and packages
#[test]
fn programs_have_ids_by_their_shortcuts() {
    let folder = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs";
    assert_eq!(app_id(folder, &format!(r"{folder}\Tools\Paint.lnk")).as_deref(), Some("Tools/Paint"));
    assert_eq!(app_id(folder, &format!(r"{folder}\a\b\c\d\e\f.lnk")).as_deref(), Some("a/b/c/d/e/f"));
    assert_eq!(app_id(folder, &format!(r"{folder}\a\b\c\d\e\f\g.lnk")), None);
    assert_eq!(combine(r"C:\x", "y"), r"C:\x\y");
    assert_eq!(combine(r"C:\x\", "y"), r"C:\x\y");
    assert_eq!(combine(r"C:\x", r"D:\y"), r"D:\y");
}

#[test]
fn minor_shortcuts_and_the_order() {
    assert!(is_minor("Uninstall Foo"));
    assert!(is_minor("Foo Release Notes"));
    assert!(!is_minor("Foo"));
    assert_eq!(ordinal_ignore_case("abc", "ABD"), std::cmp::Ordering::Less);
    assert_eq!(ordinal_ignore_case("Zeta", "alpha"), std::cmp::Ordering::Greater);
    // '_' lies between the upper and the lower case letters: upper case first
    assert_eq!(ordinal_ignore_case("a_", "aB"), std::cmp::Ordering::Greater);
    let mut out = String::new();
    app_json(&mut out, "Tools/Paint", "Paint", r"C:\p.exe", "", false);
    assert_eq!(out, r#"{"id":"Tools/Paint","name":"Paint","target":"C:\\p.exe","icon":"","minor":false}"#);
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10">
  <Properties>
    <DisplayName>ms-resource:PackageName</DisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Applications>
    <Application Id="First">
      <uap:VisualElements DisplayName="First app" Square44x44Logo="Assets\Small.png" Square150x150Logo="Assets\Big.png"/>
    </Application>
    <Application Id="Second">
      <uap:VisualElements DisplayName="Second &amp; more"/>
    </Application>
    <Application Id="Third"/>
  </Applications>
</Package>"#;

#[test]
fn a_manifest_names_its_apps() {
    let document = super::xml::parse(MANIFEST).unwrap();
    assert_eq!(manifest_display_name(&document, "First"), "First app");
    assert_eq!(manifest_display_name(&document, "Second"), "Second & more");
    assert_eq!(manifest_display_name(&document, ""), "First app");
    // an app with no name of its own has the package's
    assert_eq!(manifest_display_name(&document, "Third"), "ms-resource:PackageName");
    assert_eq!(manifest_display_name(&document, "Missing"), "ms-resource:PackageName");
    assert_eq!(manifest_logos(&document), vec![r"Assets\Small.png", r"Assets\Big.png"]);
    assert!(super::xml::parse("<a><b></a>").is_none());
}

#[test]
fn the_logo_nearest_the_size() {
    // at or above the size wins over below it, unplated wins a tie
    assert!(logo_score(64, 48, "x.png") < logo_score(44, 48, "x.png"));
    assert!(
        logo_score(48, 48, "Small.targetsize-48_altform-unplated.png")
            < logo_score(48, 48, "Small.targetsize-48.png")
    );
    assert!(logo_score(48, 48, "x.png") < logo_score(64, 48, "x.png"));
}

// ================================================================ The proof, on a loopback connection
#[test]
fn the_proof_on_a_connection() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    let key = "ab".repeat(32);
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return };
    let address = listener.local_addr().unwrap();
    let caller_key = key.clone();
    let caller = std::thread::spawn(move || {
        let stream = TcpStream::connect(address).unwrap();
        let mut writer = stream.try_clone().unwrap();
        let mut lines = Lines::new(stream);
        let helper_nonce = lines.read_line(256, None).unwrap();
        let mine = "c".repeat(32);
        let proof = crate::viewer::proof(&caller_key, &format!("caller {helper_nonce} {mine}"));
        writer.write_all(format!("{mine} {proof} side\n").as_bytes()).unwrap();
        let answer = lines.read_line(256, None).unwrap();
        crate::viewer::proof_holds(&caller_key, &format!("helper {mine} {helper_nonce}"), &answer)
    });
    let (mut stream, _) = listener.accept().unwrap();
    let mut lines = Lines::new(stream.try_clone().unwrap());
    let more = answer_caller(&mut stream, &mut lines, &key, &"d".repeat(32));
    assert_eq!(more, Some(vec!["side".to_owned()]));
    assert!(caller.join().unwrap());
}

#[test]
fn a_wrong_proof_is_refused() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return };
    let address = listener.local_addr().unwrap();
    let caller = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(format!("{} {}\n", "c".repeat(32), "0".repeat(64)).as_bytes()).unwrap();
        stream
    });
    let (mut stream, _) = listener.accept().unwrap();
    let mut lines = Lines::new(stream.try_clone().unwrap());
    assert_eq!(answer_caller(&mut stream, &mut lines, &"ab".repeat(32), &"d".repeat(32)), None);
    drop(caller.join());
}

#[test]
fn a_line_too_long_is_refused() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return };
    let address = listener.local_addr().unwrap();
    let caller = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(b"short\r\n").unwrap();
        stream.write_all(&[b'x'; 300]).unwrap();
        stream.write_all(b"\n").unwrap();
        stream
    });
    let (stream, _) = listener.accept().unwrap();
    let mut lines = Lines::new(stream);
    assert_eq!(lines.read_line(256, None).as_deref(), Some("short"));
    assert_eq!(lines.read_line(256, None), None);
    drop(caller.join());
}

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
    use super::link::corner_radius;
    use super::native::{DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWCP_ROUNDSMALL};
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
    super::planes::describe(&mut wire, &h.cells[2]);
    assert!(wire.contains(r#""filePreview":true"#) && wire.contains(r#""under":"0""#));
    assert_eq!(super::link::state_of(&h.cells[2], false), "shown");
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
        super::popups::owner_crop(&sprite, &owner),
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
    assert!(super::popups::owner_crop(&h.cells[2], &h.cells[1]).is_none());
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
    use super::popups::{has_detail, independent_capture};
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
        assert!(super::popups::retry_insets(&mut menu, 100 + 16 * i));
        assert_eq!(menu.in_at, 100 + 16 * (i + 1));
    }
    assert!(!super::popups::retry_insets(&mut menu, 180));
    menu.update_popup_mode(false, false, 181);
    menu.in_tries = 0;
    assert!(super::popups::retry_insets(&mut menu, 181));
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
    super::planes::describe(&mut wire, &h.cells[2]);
    assert!(wire.contains(r#""filePreview":true"#) && wire.contains(r#""shellSource":"1""#));
    h.cells[2].update_popup_mode(true, false, 21);
    assert!(!h.cells[2].host_file_preview() && h.cells[2].drag_image);
}

#[test]
fn command_peers_share_only_the_initial_measurement() {
    let a = super::state::Cell {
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
        style: super::native::WS_POPUP,
        frame: super::native::Rect { l: 60, t: 30, r: 360, b: 95 },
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
    assert!(super::link::measuring_peer(&a, &b, 150));
    assert!(!super::link::measuring_peer(&a, &b, 200));
    b.clear_wait = 250;
    assert!(!super::link::measuring_peer(&a, &b, 150));
    b.clear_wait = 0;
    b.frame.l = 346;
    assert!(!super::link::measuring_peer(&a, &b, 150));
    b.frame.l = 60;
    b.pid = 45;
    assert!(!super::link::measuring_peer(&a, &b, 150));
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
