//! The Devices area's model tests: feed its `UiAction`s to `super::app_with`, look at
//! `view_model::build`. `display.rs` is the pattern.

use super::{act, app_with, machines, run_jobs};
use crate::actions::devices::facts::{DevicesFacts, RecipeFacts};
use crate::app::{App, Message};
use guesthouse_app_core::machine::load;
use guesthouse_app_core::tasks::State;
use guesthouse_app_core::testing::Scratch;
use guesthouse_ui::areas::devices::{
    CardVm, ChoiceVm, DevicesAction, DevicesArea, DevicesChoice, DevicesRow, DevicesStepper, DevicesSwitch,
    NoteVm, PluginVm, StepperVm,
};
use guesthouse_ui::{GuestKind, MachineGlyph, MachineIcon, MachineTint, TabId, UiAction};

fn area(app: &App, n: usize) -> DevicesArea {
    crate::view_model::build(app).machines[n].areas.devices.clone()
}

fn devices(action: DevicesAction) -> UiAction {
    UiAction::Devices(action)
}

fn stepper(card: &CardVm<DevicesRow>, key: DevicesStepper) -> StepperVm {
    card.rows
        .iter()
        .find_map(|row| match row {
            DevicesRow::Stepper(vm) if vm.key == key => Some(vm.clone()),
            _ => None,
        })
        .expect("the stepper")
}

fn switch(card: &CardVm<DevicesRow>, key: DevicesSwitch) -> Option<(bool, bool)> {
    card.rows.iter().find_map(|row| match row {
        DevicesRow::Switch(vm) if vm.key == key => Some((vm.on, vm.can_edit)),
        _ => None,
    })
}

fn note(card: &CardVm<DevicesRow>, id: &str) -> Option<NoteVm<DevicesAction>> {
    card.rows.iter().find_map(|row| match row {
        DevicesRow::Note(vm) if vm.id == id => Some(vm.clone()),
        _ => None,
    })
}

#[test]
fn cores_and_ram_wait_for_what_this_pc_allows_then_step_within_it() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    let figures = area(&app, 0).processor.unwrap();
    assert_eq!(figures.title, "Processor and Memory");
    let cores = stepper(&figures, DevicesStepper::Cores);
    assert!(!cores.can_less && !cores.can_more, "nothing to step within until the facts are read");
    let cores_now = app.entry("w11").unwrap().machine.cores;
    let mut facts = DevicesFacts::unknown("w11");
    facts.most_cores = cores_now + 1;
    app.areas.devices.facts = Some(facts);
    let cores = stepper(&area(&app, 0).processor.unwrap(), DevicesStepper::Cores);
    assert!(cores.can_less && cores.can_more);
    assert_eq!(cores.subtitle, "This PC has 16");
    act(&mut app, devices(DevicesAction::Step(DevicesStepper::Cores, 1)));
    run_jobs(&mut app);
    assert_eq!(load(&app.context, "w11").unwrap().cores, cores_now + 1);
    // At the top, a step more does nothing.
    act(&mut app, devices(DevicesAction::Step(DevicesStepper::Cores, 1)));
    assert!(app.jobs.whats().is_empty());
    act(&mut app, devices(DevicesAction::Step(DevicesStepper::Ram, -1)));
    run_jobs(&mut app);
    assert_eq!(load(&app.context, "w11").unwrap().ram_gib, machines(&scratch)[0].ram_gib - 1);
}

#[test]
fn a_running_machine_s_figures_cannot_change_and_say_so() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    app.areas.devices.facts = Some(DevicesFacts::unknown("w11"));
    app.entry_mut("w11").unwrap().status.state = State::Running;
    let figures = area(&app, 0).processor.unwrap();
    assert_eq!(figures.note, "The VM must be off to change these.");
    let ram = stepper(&figures, DevicesStepper::Ram);
    assert!(!ram.can_less && !ram.can_more);
    let sound = area(&app, 0).sound.unwrap();
    assert_eq!(switch(&sound, DevicesSwitch::Sound).map(|(_, edit)| edit), Some(false));
    act(&mut app, devices(DevicesAction::Step(DevicesStepper::Ram, -1)));
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::Sound)));
    assert!(app.jobs.whats().is_empty(), "nothing is saved while it runs");
    // Starting with the PC can change whenever.
    let startup = area(&app, 0).startup.unwrap();
    assert_eq!(switch(&startup, DevicesSwitch::StartWithPc).map(|(_, edit)| edit), Some(true));
}

#[test]
fn the_switches_save_and_only_a_gpu_machine_has_sound() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    assert!(area(&app, 1).sound.is_none(), "Ubuntu has none");
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::StartWithPc)));
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::NoJail)));
    run_jobs(&mut app);
    let machine = load(&app.context, "w11").unwrap();
    assert!(machine.start_with_pc);
    assert!(machine.start_without_jail);
    let processor = area(&app, 0).processor.unwrap();
    assert!(!switch(&processor, DevicesSwitch::VcachePin).unwrap().1, "no V-Cache cores were found");
    let video_memory = area(&app, 0).video_memory.unwrap();
    assert_eq!(stepper(&video_memory, DevicesStepper::Vram).subtitle, "In GiB, 0 for none");
    assert!(area(&app, 1).video_memory.is_none(), "only Windows has a cap");
}

#[test]
fn the_account_row_names_the_password_file_and_copies_its_path() {
    let scratch = Scratch::new();
    let app = app_with(&scratch, machines(&scratch));
    let account = note(&area(&app, 0).guest.unwrap(), "account").unwrap();
    let file = app.entry("w11").unwrap().machine.password_file(&app.context);
    assert!(account.subtitle.ends_with(&format!("with its password in {}", file.display())));
    assert_eq!(account.buttons[0].action, DevicesAction::Copy(file.display().to_string()));
}

#[test]
fn run_again_needs_a_machine_that_runs() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    let mut facts = DevicesFacts::unknown("w11");
    facts.recipe =
        Some(RecipeFacts { name: "Steam".into(), said: "From the shelf".into(), runs: "steam".into() });
    app.areas.devices.facts = Some(facts);
    let guest = area(&app, 0).guest.unwrap();
    assert!(!note(&guest, "recipe").unwrap().buttons[1].enabled);
    assert_eq!(guest.note, "The machine has to be running: the steps run in the guest.");
    act(&mut app, devices(DevicesAction::RunRecipeAgain));
    assert!(app.jobs.whats().is_empty());
    app.entry_mut("w11").unwrap().status.state = State::Running;
    act(&mut app, devices(DevicesAction::RunRecipeAgain));
    assert_eq!(app.jobs.whats(), ["recipe w11", "look"]);
}

#[test]
fn remove_asks_in_its_card_and_then_the_machine_leaves_the_library() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    act(&mut app, UiAction::SelectTab(TabId::Advanced));
    app.update(Message::Tick);
    assert!(app.jobs.whats().contains(&"devices facts w11".to_owned()), "{:?}", app.jobs.whats());
    run_jobs(&mut app);
    let card = area(&app, 0).machine.expect("the Machine card once the facts are read");
    // The test's disks are outside the machines' folders: only the entry can go.
    assert_eq!(note(&card, "remove").unwrap().title, "Remove From Library");
    act(&mut app, devices(DevicesAction::Remove));
    let card = area(&app, 0).machine.unwrap();
    assert!(card.rows.iter().any(|row| matches!(row, DevicesRow::Question(_))));
    act(&mut app, devices(DevicesAction::Answer(false)));
    assert!(area(&app, 0).machine.unwrap().rows.len() == 1);
    act(&mut app, devices(DevicesAction::Remove));
    act(&mut app, devices(DevicesAction::Answer(true)));
    // The look the tick ran also has the Storage area read the shown machine's disk.
    assert!(app.jobs.whats().contains(&"remove w11".to_owned()), "{:?}", app.jobs.whats());
    run_jobs(&mut app);
    assert!(app.entry("w11").is_none());
    assert!(load(&app.context, "w11").is_err());
}

#[test]
fn the_menu_s_delete_asks_in_the_machine_card_on_advanced() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    act(&mut app, UiAction::SelectTab(TabId::Network));
    act(&mut app, UiAction::ToggleMoreMenu);
    assert!(crate::view_model::build(&app).machines[0].can_delete);
    let model = act(&mut app, UiAction::AskDeleteMachine("w11".into()));
    assert!(model.active_tab == TabId::Advanced && !model.more_menu_open);
    // Asked once the machine's facts are read, and the page scrolled to the card.
    app.update(Message::Tick);
    run_jobs(&mut app);
    let card = area(&app, 0).machine.unwrap();
    assert!(card.rows.iter().any(|row| matches!(row, DevicesRow::Question(_))));
    assert_eq!(crate::view_model::build(&app).page_to_end, 1);
}

/// A device in a scratch `/sys/bus/usb/devices`, with one interface of `class`.
fn plug(root: &std::path::Path, name: &str, (bus, address): (u32, u32), product: &str, class: &str) {
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    for (field, value) in [
        ("busnum", bus.to_string()),
        ("devnum", address.to_string()),
        ("idVendor", "abcd".to_owned()),
        ("idProduct", "0001".to_owned()),
        ("product", product.to_owned()),
        ("bDeviceClass", "00".to_owned()),
    ] {
        std::fs::write(folder.join(field), value).unwrap();
    }
    let interface = root.join(format!("{name}:1.0"));
    std::fs::create_dir_all(&interface).unwrap();
    std::fs::write(interface.join("bInterfaceClass"), class).unwrap();
    std::fs::write(interface.join("bInterfaceProtocol"), "01").unwrap();
}

#[test]
fn usb_devices_are_read_on_the_devices_tab_and_attach_needs_a_running_machine() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    let mut context = (*app.context).clone();
    context.usb_devices = scratch.path("usb");
    context.usb_nodes = scratch.path("nodes");
    plug(&context.usb_devices, "1-1", (1, 2), "Gadget", "ff");
    plug(&context.usb_devices, "1-2", (1, 3), "Keyboard", "03");
    app.context = std::sync::Arc::new(context);
    act(&mut app, UiAction::SelectTab(TabId::Hardware));
    app.update(Message::Tick);
    assert!(app.jobs.whats().contains(&"usb devices w11".to_owned()), "{:?}", app.jobs.whats());
    run_jobs(&mut app);
    let card = area(&app, 0).usb.unwrap();
    assert_eq!(card.note, "The VM must be running to attach one");
    let gadget = note(&card, "usb-usb-1-2").unwrap();
    assert_eq!(gadget.title, "Gadget");
    assert_eq!(gadget.subtitle, "abcd:0001");
    assert!(!gadget.buttons[0].enabled, "off, nothing can be attached");
    let keyboard = note(&card, "usb-usb-1-3").unwrap();
    assert_eq!(keyboard.subtitle, "abcd:0001. This PC is using it: keyboard");
    // Running, a device this user can't open asks for the step as root, in the card.
    app.entry_mut("w11").unwrap().status.state = State::Running;
    act(&mut app, devices(DevicesAction::AttachUsb("usb-1-2".into())));
    let question = area(&app, 0).usb.unwrap().rows.into_iter().find_map(|row| match row {
        DevicesRow::Question(vm) => Some(vm),
        _ => None,
    });
    let question = question.expect("the step as root");
    assert_eq!(question.title, "One Step Needs Root");
    // It is the page's last row, so the page goes to it (issue 872: it landed under the window).
    assert_eq!(crate::view_model::build(&app).page_to_end, 1);
    assert!(question.block.unwrap().contains("udevadm"));
    assert!(question.confirm.is_none());
    act(&mut app, devices(DevicesAction::Answer(false)));
    assert!(area(&app, 0).usb.unwrap().rows.iter().all(|row| !matches!(row, DevicesRow::Question(_))));
}

#[test]
fn the_apps_tab_follows_the_switch_and_the_machine() {
    use guesthouse_app_core::app_windows::page;
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    assert!(area(&app, 1).apps.is_none(), "only a Windows machine has app windows");
    act(&mut app, UiAction::SelectTab(TabId::Apps));
    let apps = area(&app, 0).apps.unwrap();
    assert!(!apps.switch.can_edit, "the switch waits for its file to be read");
    app.update(Message::Tick);
    assert!(app.jobs.whats().contains(&"apps w11".to_owned()), "{:?}", app.jobs.whats());
    run_jobs(&mut app);
    let apps = area(&app, 0).apps.unwrap();
    assert!(!apps.switch.on && apps.switch.can_edit);
    assert_eq!(apps.message.as_deref(), Some(page::SWITCH_OFF_BODY));
    assert_eq!(apps.count, None);
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::AppWindows)));
    assert!(!area(&app, 0).apps.unwrap().switch.can_edit, "greyed while it is written");
    run_jobs(&mut app);
    app.update(Message::Tick);
    run_jobs(&mut app);
    let apps = area(&app, 0).apps.unwrap();
    assert!(apps.switch.on);
    assert_eq!(apps.heading, page::HEADING_LAUNCHER);
    assert_eq!(apps.message, Some(page::off_and_none("Windows 11")));
    assert_eq!(apps.count, Some(page::launcher_count_text(0)));
    // Running, the guest is asked; with no guest there, the page says why and offers Try Again.
    app.entry_mut("w11").unwrap().status.state = State::Running;
    app.update(Message::Tick);
    run_jobs(&mut app);
    let apps = area(&app, 0).apps.unwrap();
    assert_eq!(apps.heading, page::HEADING_FOUND);
    assert!(apps.try_again, "{:?}", apps.message);
    // As the GTK page, a problem goes to the log once.
    assert_eq!(app.jobs.whats(), ["log apps page"]);
    act(&mut app, devices(DevicesAction::LookAtApps));
    assert!(area(&app, 0).apps.unwrap().looking);
}

#[test]
fn a_program_s_icon_from_the_launcher_shows_and_one_with_none_has_the_letter() {
    use crate::actions::devices::apps::solid_png;
    use guesthouse_app_core::app_windows::Launch;
    use guesthouse_app_core::app_windows::launcher::{self, Program};
    use guesthouse_app_core::app_windows::set_on;
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    let machine = app.entry("w11").unwrap().machine.clone();
    set_on(&app.context, &machine, true).unwrap();
    let program = |name: &str, icon: Option<Vec<u8>>| Program {
        name: name.into(),
        exe: format!("{name}.exe"),
        launch: Launch::App(format!("{name}.exe")),
        icon,
    };
    launcher::add(&app.context, &machine, &program("Steam", Some(solid_png(32, [9, 9, 9, 255])))).unwrap();
    launcher::add(&app.context, &machine, &program("Notepad", None)).unwrap();
    act(&mut app, UiAction::SelectTab(TabId::Apps));
    app.update(Message::Tick);
    run_jobs(&mut app);
    let apps = area(&app, 0).apps.unwrap();
    let icon = |name: &str| {
        apps.programs.iter().find(|row| row.name.starts_with(name)).map(|row| row.icon.is_some())
    };
    assert_eq!(icon("Steam"), Some(true), "{:?}", apps.programs);
    assert_eq!(icon("Notepad"), Some(false));
}

fn profile_row(app: &App) -> ChoiceVm<DevicesChoice> {
    let card = area(app, 0).processor.unwrap();
    match &card.rows[0] {
        DevicesRow::Choice(vm) => vm.clone(),
        other => panic!("the profiles come first, not {other:?}"),
    }
}

#[test]
fn a_profile_writes_cores_memory_and_pinning_and_is_chosen_while_they_stay() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    assert!(area(&app, 0).processor.unwrap().rows.iter().all(|row| !matches!(row, DevicesRow::Choice(_))));
    // Sixteen cores, eight of them a set to pin to, and 64 GiB.
    let mut facts = DevicesFacts::unknown("w11");
    facts.pc.pin_cores = 8;
    app.areas.devices.facts = Some(facts);
    let row = profile_row(&app);
    assert_eq!(row.labels, ["Light", "Balanced", "Gaming"]);
    assert!(row.info.ends_with(
        "On this PC: Light: 4 cores, 8 GiB. Balanced: 8 cores, 16 GiB. Gaming: 8 cores, 32 GiB, pinned."
    ));
    act(&mut app, devices(DevicesAction::Choose(DevicesChoice::Profile, 2)));
    run_jobs(&mut app);
    let saved = load(&app.context, "w11").unwrap();
    assert_eq!((saved.cores, saved.ram_gib, saved.vcache_pin), (8, 32, true));
    let row = profile_row(&app);
    assert_eq!((row.chosen, row.subtitle.as_str()), (2, "8 cores, 32 GiB, pinned"));
    // Choosing what it has saves nothing.
    act(&mut app, devices(DevicesAction::Choose(DevicesChoice::Profile, 2)));
    assert!(app.jobs.whats().is_empty());
    // A step by hand, and it has a profile of its own.
    act(&mut app, devices(DevicesAction::Step(DevicesStepper::Ram, -1)));
    run_jobs(&mut app);
    let row = profile_row(&app);
    assert_eq!((row.chosen, row.subtitle.as_str()), (usize::MAX, "Custom: 8 cores, 31 GiB, pinned"));
    // A running machine keeps what it has.
    app.entry_mut("w11").unwrap().status.state = State::Running;
    assert!(!profile_row(&app).can_edit);
    act(&mut app, devices(DevicesAction::Choose(DevicesChoice::Profile, 0)));
    assert!(app.jobs.whats().is_empty(), "nothing is saved while it runs");
}

#[test]
fn an_icon_picked_on_its_card_is_saved_shown_in_the_sidebar_and_reset_to_the_kind_s() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    let windows = MachineIcon::default_for(GuestKind::Windows);
    let picker = area(&app, 0).icon.unwrap();
    assert_eq!((picker.current, picker.default), (windows, windows));
    assert_eq!(picker.reset_label, "Reset to the Windows Icon");
    assert_eq!(crate::view_model::build(&app).machines[1].icon, MachineIcon::default_for(GuestKind::Linux));
    // A running machine's icon changes too: it is only how the app shows it.
    app.entry_mut("w11").unwrap().status.state = State::Running;
    act(&mut app, devices(DevicesAction::IconGlyph(MachineGlyph::Gamepad)));
    act(&mut app, devices(DevicesAction::IconTint(MachineTint::Mauve)));
    run_jobs(&mut app);
    let machine = load(&app.context, "w11").unwrap();
    assert_eq!((machine.icon.as_deref(), machine.icon_color.as_deref()), (Some("gamepad"), Some("mauve")));
    let gamepad = MachineIcon { glyph: MachineGlyph::Gamepad, tint: MachineTint::Mauve };
    assert_eq!(crate::view_model::build(&app).machines[0].icon, gamepad);
    assert_eq!(area(&app, 0).icon.unwrap().current, gamepad);
    act(&mut app, devices(DevicesAction::ResetIcon));
    run_jobs(&mut app);
    let machine = load(&app.context, "w11").unwrap();
    assert_eq!((machine.icon, machine.icon_color), (None, None));
    assert_eq!(crate::view_model::build(&app).machines[0].icon, windows);
}

const WATCHER: &str = "api = 1\nid = \"watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\nrun = \"external\"\n\
                       capabilities = [\"events\"]\n";

#[test]
fn plugin_requirements_lock_only_the_affected_controls_until_disabled() {
    use guesthouse_app_core::{app_windows, plugins};

    let scratch = Scratch::new();
    let mut machines = machines(&scratch);
    std::fs::create_dir_all(scratch.path("shared")).unwrap();
    machines[0].share = scratch.path("shared").display().to_string();
    machines[0].share_read_only = false;
    let mut app = app_with(&scratch, machines);
    let machine = app.current().unwrap().machine.clone();
    let folder = scratch.write("download/watcher/plugin.toml", WATCHER);
    scratch.write(
        "download/watcher/requirements.toml",
        r#"[[requirement]]
key = "app-windows"
[[requirement]]
key = "writable-share"
"#,
    );
    plugins::install(&app.context, folder.parent().unwrap()).unwrap();
    let plugins::Enabling::Asks { sha256, .. } =
        plugins::enable(&app.context, &machine, "watcher", None).unwrap()
    else {
        panic!("new plugin needs approval");
    };
    plugins::enable(&app.context, &machine, "watcher", Some(&sha256)).unwrap();

    act(&mut app, UiAction::SelectTab(TabId::Apps));
    app.update(Message::Tick);
    run_jobs(&mut app);
    let switch = area(&app, 0).apps.unwrap().switch;
    assert!(!switch.on && switch.can_edit, "allow repairing an incompatible setting");
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::AppWindows)));
    run_jobs(&mut app);
    app.update(Message::Tick);
    run_jobs(&mut app);
    let switch = area(&app, 0).apps.unwrap().switch;
    assert!(switch.on && !switch.can_edit && switch.subtitle.contains("Watcher"));

    let sharing =
        |app: &App| crate::view_model::build(app).machines[0].areas.network.sharing.clone().unwrap();
    act(&mut app, UiAction::SelectTab(TabId::Sharing));
    run_jobs(&mut app);
    let vm = sharing(&app);
    assert!(vm.can_edit && vm.folder_lock.unwrap().contains("Watcher"));
    assert!(vm.read_only_lock.unwrap().contains("Watcher"));
    app.entry_mut("w11").unwrap().machine.share_read_only = true;
    assert!(sharing(&app).read_only_lock.is_none(), "write access can be restored");

    plugins::disable(&app.context, &machine, "watcher").unwrap();
    for _ in 0..3 {
        app.update(Message::Tick);
        run_jobs(&mut app);
    }
    assert!(sharing(&app).folder_lock.is_none());
    assert!(area(&app, 0).apps.unwrap().switch.can_edit);
    assert!(app_windows::is_on(&app.context, &machine), "unlocking preserves the user's choice");
}

fn plugins_card(app: &App) -> CardVm<DevicesRow> {
    area(app, 0).plugins.expect("the Plugins card once the shelf is read")
}

fn plugin(card: &CardVm<DevicesRow>, id: &str) -> Option<PluginVm> {
    card.rows.iter().find_map(|row| match row {
        DevicesRow::Plugin(vm) if vm.header.id == id => Some(vm.clone()),
        _ => None,
    })
}

fn question(card: &CardVm<DevicesRow>) -> Option<guesthouse_ui::areas::devices::QuestionVm> {
    card.rows.iter().find_map(|row| match row {
        DevicesRow::Question(vm) | DevicesRow::PluginReview { question: vm, .. } => Some(vm.clone()),
        _ => None,
    })
}

#[test]
fn a_plugin_is_added_from_a_folder_and_turned_on_only_once_the_user_says_yes() {
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    act(&mut app, UiAction::SelectTab(TabId::Plugins));
    app.update(Message::Tick);
    assert!(app.jobs.whats().contains(&"plugins w11".to_owned()), "{:?}", app.jobs.whats());
    run_jobs(&mut app);
    let card = plugins_card(&app);
    assert_eq!(card.rows.len(), 1, "only the row that adds one");
    act(&mut app, devices(DevicesAction::AddPlugin));
    let request = crate::view_model::build(&app).path_request.expect("a chooser");
    assert!(matches!(request.kind, guesthouse_ui::PathKind::Open { folders: true, .. }));
    let folder = scratch.write("download/watcher/plugin.toml", WATCHER).parent().unwrap().to_owned();
    let model = act(&mut app, UiAction::PathsChosen { id: request.id, paths: vec![folder] });
    assert!(model.path_request.is_none());
    run_jobs(&mut app);
    run_jobs(&mut app);
    let watcher = |app: &App| plugin(&plugins_card(app), "plugin-watcher").expect("its row");
    let vm = watcher(&app);
    let row = vm.header;
    assert_eq!((row.title.as_str(), row.subtitle.as_str()), ("Watcher 1.0.0", "Off for this machine."));
    assert_eq!(row.buttons.len(), 1);
    assert_eq!(row.buttons[0].label, "Show Options");
    assert!(!vm.on && vm.can_edit);
    act(&mut app, devices(vm.action));
    let asked = question(&plugins_card(&app)).expect("it asks first");
    assert_eq!(asked.title, "Turn On Watcher for Windows 11?");
    assert!(asked.body.contains("runs as you"), "{}", asked.body);
    assert!(app.jobs.whats().is_empty(), "nothing changes until the user says yes");
    assert!(!watcher(&app).can_edit);
    act(&mut app, devices(DevicesAction::Answer(false)));
    assert!(!watcher(&app).on && watcher(&app).can_edit);
    assert!(note(&plugins_card(&app), "plugin-actions/watcher").is_none());
    let action = watcher(&app).action;
    act(&mut app, devices(action));
    act(&mut app, devices(DevicesAction::Answer(true)));
    assert!(!watcher(&app).can_edit, "wait for the write");
    run_jobs(&mut app);
    run_jobs(&mut app);
    let vm = watcher(&app);
    assert!(vm.on && vm.can_edit);
    assert_eq!(vm.header.subtitle, "On. It runs while the machine does.");
    assert_eq!(vm.header.buttons[0].label, "Show Options");
    act(&mut app, devices(vm.header.buttons[0].action.clone()));
    let vm = watcher(&app);
    assert!(vm.on);
    assert_eq!(vm.header.buttons[0].label, "Hide Options");
    let actions = note(&plugins_card(&app), "plugin-actions/watcher").unwrap();
    assert_eq!(actions.buttons.len(), 3);
    assert_eq!(actions.buttons[0].label, "Log");
    assert!(
        matches!(&actions.buttons[1].action, DevicesAction::RestorePluginSettings(id) if id == "watcher")
    );
    assert_eq!(actions.buttons[2].label, "Remove");
    act(&mut app, devices(vm.action));
    run_jobs(&mut app);
    run_jobs(&mut app);
    let vm = watcher(&app);
    assert!(!vm.on);
    assert_eq!(vm.header.buttons[0].label, "Hide Options");
    act(&mut app, devices(vm.action));
    assert!(question(&plugins_card(&app)).is_none(), "what was agreed to is kept");
    run_jobs(&mut app);
    run_jobs(&mut app);
    assert!(watcher(&app).on);

    act(&mut app, devices(DevicesAction::RemovePlugin("watcher".into())));
    assert_eq!(question(&plugins_card(&app)).unwrap().title, "Remove Watcher?");
    act(&mut app, devices(DevicesAction::Answer(true)));
    run_jobs(&mut app);
    run_jobs(&mut app);
    assert!(plugin(&plugins_card(&app), "plugin-watcher").is_none());
}

const SETTINGS: &str = "[[setting]]\nkey = \"sound\"\nlabel = \"Sound\"\nkind = \"toggle\"\ndefault = true\n\
                        [[setting]]\nkey = \"look\"\nlabel = \"Look\"\nkind = \"choice\"\nchoices = [\"plain\", \"bold\"]\n\
                        default = \"plain\"\nscope = \"app\"\n\
                        [[setting]]\nkey = \"every\"\nlabel = \"Every\"\nkind = \"number\"\nmin = 1\nmax = 60\ndefault = 5\n";

#[test]
fn a_plugin_that_is_on_has_a_row_for_each_setting_which_sets_it() {
    use guesthouse_plugins_core::{AppPlugins, MachinePlugins, SettingValue};
    use guesthouse_ui::areas::devices::DevicesField;
    use guesthouse_ui::text_input::TextFieldId;
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    act(&mut app, UiAction::SelectTab(TabId::Plugins));
    app.update(Message::Tick);
    run_jobs(&mut app);
    let folder = scratch.write("download/watcher/plugin.toml", format!("{WATCHER}{SETTINGS}"));
    guesthouse_app_core::plugins::install(&app.context, folder.parent().unwrap()).unwrap();
    app.areas.devices.plugins.facts = None;
    crate::actions::devices::plugins::read(&mut app);
    run_jobs(&mut app);
    let rows = |app: &App| plugins_card(app).rows.len();
    assert_eq!(rows(&app), 2, "one that is off has no setting rows");
    act(&mut app, devices(DevicesAction::PluginMenu("watcher".into())));
    act(&mut app, devices(DevicesAction::PluginOn("watcher".into())));
    act(&mut app, devices(DevicesAction::Answer(true)));
    run_jobs(&mut app);
    run_jobs(&mut app);
    let card = plugins_card(&app);
    assert_eq!(switch(&card, DevicesSwitch::PluginSetting(0)), Some((true, true)));
    let chips = card.rows.iter().find_map(|row| match row {
        DevicesRow::Choice(vm) if vm.key == DevicesChoice::PluginSetting(1) => Some(vm.clone()),
        _ => None,
    });
    assert_eq!(chips.map(|vm| (vm.labels, vm.chosen)), Some((vec!["plain".into(), "bold".into()], 0)));
    let field = |app: &App| {
        plugins_card(app).rows.iter().find_map(|row| match row {
            DevicesRow::Field(vm) if vm.field == DevicesField::PluginSetting(2) => Some(vm.value.clone()),
            _ => None,
        })
    };
    assert_eq!(field(&app).as_deref(), Some("5"));

    let machine = app.current().unwrap().machine.clone();
    let saved = |app: &App, key: &str| {
        MachinePlugins::read(&machine.folder(&app.context)).plugins["watcher"].settings.get(key).cloned()
    };
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::PluginSetting(0))));
    run_jobs(&mut app);
    run_jobs(&mut app);
    assert_eq!(saved(&app, "sound"), Some(SettingValue::Toggle(false)));
    assert_eq!(switch(&plugins_card(&app), DevicesSwitch::PluginSetting(0)), Some((false, true)));
    act(&mut app, devices(DevicesAction::Choose(DevicesChoice::PluginSetting(1), 1)));
    run_jobs(&mut app);
    run_jobs(&mut app);
    let app_file = AppPlugins::read(&app.context.paths.plugin_settings());
    assert_eq!(app_file.settings["watcher"]["look"], SettingValue::Text("bold".into()));
    let typed = TextFieldId::Devices(DevicesField::PluginSetting(2));
    act(&mut app, UiAction::TextChanged { field: typed, value: "12".into() });
    assert_eq!(field(&app).as_deref(), Some("12"), "what is typed shows until it is taken");
    act(&mut app, devices(DevicesAction::PluginMenu("watcher".into())));
    assert!(field(&app).is_none());
    assert!(note(&plugins_card(&app), "plugin-actions/watcher").is_none());
    act(&mut app, devices(DevicesAction::Toggle(DevicesSwitch::PluginSetting(0))));
    run_jobs(&mut app);
    assert_eq!(saved(&app, "sound"), Some(SettingValue::Toggle(false)), "hidden controls ignore stale input");
    act(&mut app, devices(DevicesAction::PluginMenu("watcher".into())));
    assert_eq!(field(&app).as_deref(), Some("12"));
    act(&mut app, devices(DevicesAction::Take(DevicesField::PluginSetting(2))));
    run_jobs(&mut app);
    run_jobs(&mut app);
    assert_eq!(saved(&app, "every"), Some(SettingValue::Number(12)));
    assert_eq!(field(&app).as_deref(), Some("12"));
    for confirm in [false, true] {
        act(&mut app, devices(DevicesAction::RestorePluginSettings("watcher".into())));
        assert_eq!(question(&plugins_card(&app)).unwrap().id, "plugin-restore-settings");
        act(&mut app, devices(DevicesAction::Answer(confirm)));
        run_jobs(&mut app);
        run_jobs(&mut app);
        assert_eq!(saved(&app, "sound").is_none(), confirm);
        assert_eq!(AppPlugins::read(&app.context.paths.plugin_settings()).settings.is_empty(), confirm);
        assert_eq!(switch(&plugins_card(&app), DevicesSwitch::PluginSetting(0)), Some((confirm, true)));
    }
}

fn read_license(app: &mut App, action: DevicesAction) {
    use guesthouse_ui::areas::dialogs::DialogsSheet;

    let card = plugins_card(app);
    let view = act(app, devices(action));
    let Some(DialogsSheet::PluginLicense(terms)) = view.areas.dialogs.open else {
        panic!("expected a separate license dialog");
    };
    assert_eq!(terms.name, "Watcher 1.0.0");
    assert_eq!(&*terms.text, "LICENSE\nTerms for Watcher\n\nNOTICE\nAcknowledgements");
    assert!(act(app, UiAction::CloseModal).areas.dialogs.open.is_none());
    assert_eq!(plugins_card(app), card, "closing the license leaves the same controls and consent");
}

#[test]
fn zip_install_reviews_first_and_enables_only_the_selected_machine() {
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};
    let scratch = Scratch::new();
    let mut app = app_with(&scratch, machines(&scratch));
    act(&mut app, UiAction::SelectTab(TabId::Plugins));
    app.update(Message::Tick);
    run_jobs(&mut app);
    for yes in [false, true] {
        let file = scratch.path("watcher.zip");
        let mut w = ZipWriter::new(std::fs::File::create(&file).unwrap());
        w.start_file("plugin.toml", SimpleFileOptions::default()).unwrap();
        w.write_all(WATCHER.as_bytes()).unwrap();
        w.start_file("LICENSE", SimpleFileOptions::default()).unwrap();
        w.write_all(b"Terms for Watcher").unwrap();
        w.start_file("NOTICE", SimpleFileOptions::default()).unwrap();
        w.write_all(b"Acknowledgements").unwrap();
        w.finish().unwrap();
        act(&mut app, devices(DevicesAction::AddPluginZip));
        let request = crate::view_model::build(&app).path_request.unwrap();
        assert!(matches!(request.kind, guesthouse_ui::PathKind::Open { folders: false, .. }));
        act(&mut app, UiAction::PathsChosen { id: request.id, paths: vec![file.clone()] });
        run_jobs(&mut app);
        let ask = question(&plugins_card(&app)).expect("review before import");
        assert!(ask.title.contains("Watcher") && ask.body.contains("runs as you"));
        assert!(guesthouse_app_core::plugins::listing(&app.context).find("watcher").is_none());
        std::fs::remove_file(file).unwrap();
        assert!(matches!(
            plugins_card(&app).rows.first(),
            Some(DevicesRow::PluginReview { has_license: true, .. })
        ));
        assert!(ask.block.is_none());
        if !yes {
            read_license(&mut app, DevicesAction::PluginZipLicense);
        }
        // Installing directly requires no visit to the license or scroll to its end.
        act(&mut app, devices(DevicesAction::Answer(yes)));
        run_jobs(&mut app);
        run_jobs(&mut app);
        assert_eq!(guesthouse_app_core::plugins::listing(&app.context).find("watcher").is_some(), yes);
    }
    act(&mut app, devices(DevicesAction::PluginMenu("watcher".into())));
    let row = plugin(&plugins_card(&app), "plugin-watcher").unwrap().header;
    assert!(row.block.is_none());
    let license = row.buttons.iter().find(|b| b.label == "License").unwrap();
    read_license(&mut app, license.action.clone());
    assert!(plugin(&plugins_card(&app), "plugin-watcher").unwrap().on);
    let update = scratch.path("another-file-name.zip");
    let mut w = ZipWriter::new(std::fs::File::create(&update).unwrap());
    w.start_file("plugin.toml", SimpleFileOptions::default()).unwrap();
    w.write_all(WATCHER.replace("Watcher", "Observer").replace("1.0.0", "1.1.0").as_bytes()).unwrap();
    w.finish().unwrap();
    act(&mut app, devices(DevicesAction::AddPluginZip));
    let request = crate::view_model::build(&app).path_request.unwrap();
    act(&mut app, UiAction::PathsChosen { id: request.id, paths: vec![update] });
    run_jobs(&mut app);
    let review = question(&plugins_card(&app)).unwrap();
    assert!(review.body.contains("Watcher 1.0.0 → Observer 1.1.0"));
    assert!(matches!(
        plugins_card(&app).rows.first(),
        Some(DevicesRow::PluginReview { has_license: false, .. })
    ));
    act(&mut app, devices(DevicesAction::Answer(true)));
    run_jobs(&mut app);
    run_jobs(&mut app);
    assert_eq!(plugin(&plugins_card(&app), "plugin-watcher").unwrap().header.title, "Observer 1.1.0");
    assert!(plugin(&plugins_card(&app), "plugin-watcher").unwrap().on);
    act(&mut app, UiAction::SelectMachine("ubuntu".into()));
    act(&mut app, UiAction::SelectTab(TabId::Plugins));
    crate::actions::devices::plugins::read(&mut app);
    run_jobs(&mut app);
    assert!(note(&area(&app, 1).plugins.unwrap(), "plugin-actions/watcher").is_none());
    let vm = plugin(&area(&app, 1).plugins.unwrap(), "plugin-watcher").unwrap();
    assert!(!vm.on && vm.can_edit);
    assert_eq!(vm.action, DevicesAction::PluginOn("watcher".into()));
}

#[test]
fn plugins_follow_the_selected_machine_even_during_another_read() {
    use guesthouse_app_core::machine::Kind;
    let scratch = Scratch::new();
    let mut guests = machines(&scratch);
    guests[1].kind = Kind::Linux;
    let mut app = app_with(&scratch, guests);
    for id in ["app-fit", "linux-tool", "watcher"] {
        let mut contents = WATCHER.replace("watcher", id);
        if id == "linux-tool" {
            contents.insert_str(0, "target = \"linux\"\n");
        }
        let file = scratch.write(&format!("download/{id}/plugin.toml"), contents);
        guesthouse_app_core::plugins::install(&app.context, file.parent().unwrap()).unwrap();
    }
    act(&mut app, UiAction::SelectTab(TabId::Plugins));
    assert!(app.jobs.whats().contains(&"plugins w11".to_owned()));
    act(&mut app, UiAction::SelectMachine("ubuntu".into()));
    assert_eq!(app.tab, TabId::Plugins);
    run_jobs(&mut app);
    run_jobs(&mut app);
    let linux = area(&app, 1).plugins.unwrap();
    assert!(linux.note.contains("2 plugins for Linux"), "{linux:?}");
    assert!(plugin(&linux, "plugin-linux-tool").is_some());
    assert!(plugin(&linux, "plugin-app-fit").is_none());
    assert!(plugin(&linux, "plugin-watcher").is_some());
    act(&mut app, UiAction::SelectMachine("w11".into()));
    assert_eq!(app.tab, TabId::Plugins);
    run_jobs(&mut app);
    let windows = plugins_card(&app);
    assert!(windows.note.contains("2 plugins for Windows"));
    assert!(plugin(&windows, "plugin-linux-tool").is_none());
    assert!(plugin(&windows, "plugin-app-fit").is_some());
}
