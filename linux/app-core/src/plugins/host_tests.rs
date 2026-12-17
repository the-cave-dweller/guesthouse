use super::*;
use crate::clock::stand_in::Ticking;
use crate::plugins::link::Received;
use crate::plugins::state::read_state;
use crate::processes::stand_in::fake_process;
use crate::testing::{Scratch, scratch_context};
use guesthouse_plugins_core::link::{
    Answer, GuesthouseMessage, Level, Request, parse_guesthouse_packet, plugin_hello_packet, status_packet,
};
use guesthouse_plugins_core::{MachinePlugins, folder_sha256};
use std::fs;
use std::sync::Arc;

const QEMU_PID: u32 = 4100;
const EXTERNAL: &str = "api = 1\nid = \"watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\nrun = \"external\"\n\
                        capabilities = [\"events\"]\n";
const FAILING: &str = "api = 1\nid = \"failing\"\nname = \"Failing\"\nversion = \"1.0.0\"\nrun = \"bin/run\"\n\
                       capabilities = [\"events\"]\n";

fn context(scratch: &Scratch) -> Context {
    let mut context = scratch_context(scratch);
    context.clock = Arc::new(Ticking::default());
    context
}

/// A Windows machine running in the context's slot, as its QEMU's words in the scratch `/proc` say.
fn running_machine(context: &Context) -> Machine {
    let machine = Machine::new("win", "Win 11", "/d/win.qcow2", "/v");
    fs::create_dir_all(machine.folder(context)).unwrap();
    machine.save(context).unwrap();
    context.make_run_folder(None).unwrap();
    let qemu = context.paths.qemu.display().to_string();
    let monitor = format!("unix:{}/qmp.sock,server=on", context.run_folder(None).display());
    let disk = format!("file={},format=qcow2", machine.disk);
    fake_process(context, QEMU_PID, &[&qemu, "-qmp", &monitor, &disk], &[], "");
    machine
}

/// Adds a plugin to the user's plugins and has the machine agree to it as it is.
fn agreed(context: &Context, machine: &Machine, manifest: &str, program: Option<&str>, scratch: &Scratch) {
    let id = manifest.split("id = \"").nth(1).unwrap().split('"').next().unwrap();
    let folder = context.paths.your_plugins().join(id);
    scratch.write(&format!("download-{id}/plugin.toml"), manifest);
    if let Some(program) = program {
        scratch.program(&format!("download-{id}/bin/run"), program);
    }
    let entry = crate::plugins::install(context, &scratch.path(&format!("download-{id}"))).unwrap();
    let mut record = MachinePlugins::read(&machine.folder(context));
    record.agree(&entry.manifest, &folder_sha256(&folder).unwrap());
    record.write(&machine.folder(context)).unwrap();
}

/// Whether the host closed this connection, as a peer whose packet was never read hears it.
fn closed(plugin: &Connection) -> bool {
    !matches!(plugin.receive_with_fds(true), Ok((Received::Packet(_) | Received::Nothing, _)))
}

fn connect(context: &Context, id: &str) -> Connection {
    Connection::connect(&socket_path(&context.notes_folder(None), id)).unwrap()
}

/// What the host sent next, waiting for it while the host takes turns.
fn heard(host: &mut Host, plugin: &Connection) -> GuesthouseMessage {
    for _ in 0..50 {
        host.turn(Duration::from_millis(10));
        if let Received::Packet(packet) = plugin.receive().unwrap() {
            return parse_guesthouse_packet(&packet).unwrap();
        }
    }
    panic!("the host said nothing");
}

#[test]
fn a_program_the_user_starts_says_hello_and_hears_what_it_subscribed_to() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, EXTERNAL, None, &scratch);
    let mut host = Host::new(&context, machine);
    assert!(host.serves_any());
    assert_eq!(read_state(&context.notes_folder(None)).plugins["watcher"].state, RunState::Waiting);
    // As the start leaves it for a plugin whose payload the guest has.
    fs::write(crate::plugins::key_file(&context.notes_folder(None), "watcher"), "0123abcd\n").unwrap();
    let plugin = connect(&context, "watcher");
    plugin.send(&plugin_hello_packet("watcher"), &[]).unwrap();
    let GuesthouseMessage::Hello(hello) = heard(&mut host, &plugin) else { panic!("no hello") };
    assert_eq!((hello.machine.id.as_str(), hello.machine.os.as_str()), ("win", "windows"));
    assert_eq!(hello.granted, ["events"]);
    assert_eq!(hello.key.as_deref(), Some("0123abcd"));
    assert!(read_state(&context.notes_folder(None)).plugins["watcher"].connected);

    let bogus = Request::Subscribe { kinds: vec!["start-finished".into(), "bogus".into()] };
    plugin.send(&bogus.packet(1), &[]).unwrap();
    let GuesthouseMessage::Answer(answer) = heard(&mut host, &plugin) else { panic!("no answer") };
    assert_eq!(
        (answer.id, answer.ok, answer.error.as_str()),
        (1, false, "\"bogus\" is not an event this Guesthouse sends.")
    );
    plugin.send(&Request::WatchScreen.packet(2), &[]).unwrap();
    let GuesthouseMessage::Answer(answer) = heard(&mut host, &plugin) else { panic!("no answer") };
    assert_eq!(answer.error, "The plugin was not granted watch-screen on this machine.");
    plugin.send(b"{\"t\":\"move-vcpus\",\"id\":3,\"to\":\"/etc\"}", &[]).unwrap();
    let GuesthouseMessage::Answer(answer) = heard(&mut host, &plugin) else { panic!("no answer") };
    assert_eq!(answer.id, 3, "a request that can't be read is still answered");
    plugin.send(b"{\"t\":\"teleport\",\"id\":4}", &[]).unwrap();
    let GuesthouseMessage::Answer(answer) = heard(&mut host, &plugin) else { panic!("no answer") };
    assert_eq!(answer.error, "This Guesthouse doesn't know the request \"teleport\".");

    let wanted = Request::Subscribe { kinds: vec!["start-finished".into(), "stopped".into()] };
    plugin.send(&wanted.packet(5), &[]).unwrap();
    let GuesthouseMessage::Answer(answer) = heard(&mut host, &plugin) else { panic!("no answer") };
    assert!(answer.ok && answer.id == 5);
    let GuesthouseMessage::Event(event) = heard(&mut host, &plugin) else { panic!("no event") };
    assert_eq!(event.kind, EventKind::StartFinished, "what holds now comes at once");
    plugin.send(&status_packet(Level::Ok, "Watching"), &[]).unwrap();
    host.turn(Duration::from_millis(10));
    let run = &read_state(&context.notes_folder(None)).plugins["watcher"];
    assert_eq!(run.sentence(), "Running. Watching");

    // The machine goes.
    fs::remove_dir_all(context.processes.join(QEMU_PID.to_string())).unwrap();
    context.clock.sleep(LOOK_EVERY);
    assert!(!host.turn(Duration::ZERO), "the host ends with the machine");
    host.end();
    let Received::Packet(packet) = plugin.receive_with_fds(true).unwrap().0 else { panic!("nothing came") };
    let GuesthouseMessage::Event(event) = parse_guesthouse_packet(&packet).unwrap() else {
        panic!("no event")
    };
    assert_eq!((event.kind, event.reason.as_deref()), (EventKind::Stopped, Some("The machine is off.")));
    assert!(closed(&plugin), "its socket closed");
    assert!(!socket_path(&context.notes_folder(None), "watcher").exists());
    assert_eq!(read_state(&context.notes_folder(None)), HostState::default());
}

/// A plugin linked and subscribed to `stopped`, on a host serving it.
fn told_of_stops<'a>(context: &'a Context, scratch: &Scratch) -> (Host<'a>, Connection) {
    let machine = running_machine(context);
    agreed(context, &machine, EXTERNAL, None, scratch);
    let mut host = Host::new(context, machine);
    let plugin = connect(context, "watcher");
    plugin.send(&plugin_hello_packet("watcher"), &[]).unwrap();
    assert!(matches!(heard(&mut host, &plugin), GuesthouseMessage::Hello(_)));
    plugin.send(&Request::Subscribe { kinds: vec!["stopped".into()] }.packet(1), &[]).unwrap();
    assert!(matches!(heard(&mut host, &plugin), GuesthouseMessage::Answer(_)));
    (host, plugin)
}

/// The reason of the `stopped` the host sent as it ended.
fn stopped_reason(plugin: &Connection) -> Option<String> {
    let Received::Packet(packet) = plugin.receive_with_fds(true).unwrap().0 else { panic!("nothing came") };
    let GuesthouseMessage::Event(event) = parse_guesthouse_packet(&packet).unwrap() else {
        panic!("no event")
    };
    assert_eq!(event.kind, EventKind::Stopped);
    event.reason
}

#[test]
fn a_host_ended_by_a_stop_says_the_machine_stopped_and_one_ended_while_it_runs_says_so() {
    use crate::tasks::{TaskRecord, write_task};
    let scratch = Scratch::new();
    let stopping = context(&scratch);
    let (host, plugin) = told_of_stops(&stopping, &scratch);
    // The stop's task runs, and has just ended QEMU, as it sends the host TERM.
    fake_process(&stopping, 4200, &["guesthouse-task", "stop", "win"], &[], "");
    let record = TaskRecord { action: "stop".into(), machine: "win".into(), pid: 4200, ..Default::default() };
    write_task(&stopping, None, &record).unwrap();
    fs::remove_dir_all(stopping.processes.join(QEMU_PID.to_string())).unwrap();
    host.end();
    assert_eq!(stopped_reason(&plugin).as_deref(), Some("The machine is off."));

    let scratch = Scratch::new();
    let running = context(&scratch);
    let (host, plugin) = told_of_stops(&running, &scratch);
    host.end();
    assert_eq!(stopped_reason(&plugin).as_deref(), Some(ENDED), "its QEMU still runs");
}

#[test]
fn a_setting_set_while_the_machine_runs_reaches_the_plugin_at_once() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    let row = "[[setting]]\nkey = \"greeting\"\nlabel = \"Greeting\"\nkind = \"text\"\ndefault = \"hi\"\n";
    agreed(&context, &machine, &asking("greeter", "\"events\"", row), None, &scratch);
    let mut host = Host::new(&context, machine.clone());
    let plugin = connect(&context, "greeter");
    plugin.send(&plugin_hello_packet("greeter"), &[]).unwrap();
    let GuesthouseMessage::Hello(hello) = heard(&mut host, &plugin) else { panic!("no hello") };
    assert_eq!(hello.settings["greeting"], guesthouse_plugins_core::SettingValue::Text("hi".into()));
    crate::plugins::set_setting(&context, &machine, "greeter", "greeting", "hello there").unwrap();
    context.clock.sleep(LOOK_EVERY);
    let GuesthouseMessage::Settings(settings) = heard(&mut host, &plugin) else { panic!("no settings") };
    assert_eq!(settings["greeting"], guesthouse_plugins_core::SettingValue::Text("hello there".into()));
    host.end();
}

#[test]
fn a_connection_that_says_it_is_another_plugin_or_nothing_gets_nothing() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, EXTERNAL, None, &scratch);
    let mut host = Host::new(&context, machine);
    let other = connect(&context, "watcher");
    other.send(&plugin_hello_packet("someone-else"), &[]).unwrap();
    let silent = connect(&context, "watcher");
    for _ in 0..5 {
        host.turn(Duration::from_millis(10));
    }
    assert!(closed(&other));
    context.clock.sleep(Duration::from_secs(6));
    host.turn(Duration::ZERO);
    assert!(closed(&silent), "it said nothing in time");
    assert!(!read_state(&context.notes_folder(None)).plugins["watcher"].connected);
    host.end();
}

#[test]
fn a_program_that_keeps_stopping_starts_again_after_a_wait_and_only_it_may_connect() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, FAILING, Some("#!/bin/sh\necho broken\nexit 1\n"), &scratch);
    let mut host = Host::new(&context, machine);
    let stranger = connect(&context, "failing");
    stranger.send(&plugin_hello_packet("failing"), &[]).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while read_state(&context.notes_folder(None)).plugins["failing"].state == RunState::Running {
        assert!(std::time::Instant::now() < until, "it never stopped");
        context.clock.sleep(LOOK_EVERY);
        host.turn(Duration::from_millis(10));
    }
    let run = &read_state(&context.notes_folder(None)).plugins["failing"];
    assert_eq!(run.state, RunState::Restarting);
    assert_eq!(run.reason, "its program stopped with code 1, so it starts again in 1 s.");
    assert!(closed(&stranger), "the test isn't its program");
    let log = fs::read_to_string(log_file(&context, "win", "failing")).unwrap_or_default();
    assert!(log.contains("[Guesthouse: "), "{log}");
    host.end();
}

#[test]
fn a_program_whose_files_changed_is_not_started_again_and_a_replaced_folder_ends_it() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, FAILING, Some("#!/bin/sh\nexit 1\n"), &scratch);
    let mut host = Host::new(&context, machine.clone());
    let program = context.paths.your_plugins().join("failing/bin/run");
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while read_state(&context.notes_folder(None)).plugins["failing"].state == RunState::Running {
        assert!(std::time::Instant::now() < until, "it never stopped");
        context.clock.sleep(LOOK_EVERY);
        host.turn(Duration::from_millis(10));
    }
    let marker = scratch.path("ran-unseen");
    fs::write(&program, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
    context.clock.sleep(Duration::from_secs(2));
    host.turn(Duration::ZERO);
    let run = &read_state(&context.notes_folder(None)).plugins["failing"];
    assert_eq!(run.state, RunState::Failed);
    assert_eq!(
        run.reason,
        "Failing has changed since you said yes to it, so it waits for you to say yes again."
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(!marker.exists(), "the changed program never ran");

    scratch.write("download-failing/notes.txt", "a newer copy");
    crate::plugins::install(&context, &scratch.path("download-failing")).unwrap();
    context.clock.sleep(LOOK_EVERY);
    host.turn(Duration::ZERO);
    assert!(!host.serves_any(), "a folder installed again ends its plugin");
    host.end();
}

#[test]
fn a_program_that_ends_by_itself_leaves_nothing_it_started_running() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    let child = scratch.path("child");
    let program = format!("#!/bin/sh\nsleep 60 &\necho $! > {}\nexit 0\n", child.display());
    agreed(&context, &machine, &FAILING.replace("failing", "leaver"), Some(&program), &scratch);
    let mut host = Host::new(&context, machine);
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while read_state(&context.notes_folder(None)).plugins["leaver"].state != RunState::Ended {
        assert!(std::time::Instant::now() < until, "it never ended");
        context.clock.sleep(LOOK_EVERY);
        host.turn(Duration::from_millis(10));
    }
    let sleeper = fs::read_to_string(&child).unwrap().trim().to_owned();
    let gone = || {
        crate::process_stat::has_ended(fs::read_to_string(format!("/proc/{sleeper}/stat")).ok().as_deref())
    };
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while !gone() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(gone(), "what it started was left running");
    host.end();
}

#[test]
fn a_plugin_turned_off_while_the_machine_runs_ends() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, EXTERNAL, None, &scratch);
    let mut host = Host::new(&context, machine.clone());
    let socket = socket_path(&context.notes_folder(None), "watcher");
    assert!(socket.exists());
    crate::plugins::disable(&context, &machine, "watcher").unwrap();
    context.clock.sleep(LOOK_EVERY);
    host.turn(Duration::ZERO);
    assert!(!socket.exists());
    assert!(!host.serves_any());
    host.end();
}

const PORTS: &str = "api = 1\nid = \"porter\"\nname = \"Porter\"\nversion = \"1.0.0\"\nrun = \"external\"\n\
                     capabilities = [\"guest-port\"]\n[[guest_port]]\nname = \"control\"\nkind = \"serial\"\n\
                     [[guest_port]]\nname = \"bulk\"\nkind = \"tcp\"\nguest = 43241\n";

/// The next answer, with the descriptors that came beside it.
fn answered(host: &mut Host, plugin: &Connection) -> (Answer, Vec<std::os::fd::OwnedFd>) {
    for _ in 0..50 {
        host.turn(Duration::from_millis(10));
        if let (Received::Packet(packet), fds) = plugin.receive_with_fds(false).unwrap() {
            let GuesthouseMessage::Answer(answer) = parse_guesthouse_packet(&packet).unwrap() else {
                panic!("not an answer")
            };
            return (answer, fds);
        }
    }
    panic!("the host said nothing");
}

#[test]
fn a_guest_port_is_the_port_qemu_picked_or_the_connection_to_its_socket() {
    use std::io::{Read, Write};
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = Machine::new("vm", "vm", "/d/vm.qcow2", "/v");
    machine.save(&context).unwrap();
    agreed(&context, &machine, PORTS, None, &scratch);
    let qemu = crate::testing::act_as_qemu(&context, &machine, None, &[(43241, 40999)]);
    let planned = crate::plugins::planned_ports(&context, &machine);
    crate::plugins::keep_started_ports(&context.notes_folder(None), &planned).unwrap();
    let mut host = Host::new(&context, machine);
    let plugin = connect(&context, "porter");
    plugin.send(&plugin_hello_packet("porter"), &[]).unwrap();
    assert!(matches!(heard(&mut host, &plugin), GuesthouseMessage::Hello(_)));

    plugin.send(&Request::GuestPort { name: "nope".into() }.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert_eq!(answer.error, "The plugin declares no guest port called \"nope\".");
    plugin.send(&Request::GuestPort { name: "bulk".into() }.packet(2), &[]).unwrap();
    let (answer, fds) = answered(&mut host, &plugin);
    assert_eq!((answer.ok, answer.port, fds.len()), (true, Some(40999), 0));

    plugin.send(&Request::GuestPort { name: "control".into() }.packet(3), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert!(answer.error.contains("from its next start"), "{}", answer.error);
    let control = planned.iter().find(|planned| planned.port.name == "control").unwrap();
    qemu.add_chardev(&control.chardev());
    let socket = context.run_folder(None).join(control.socket_file());
    let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    plugin.send(&Request::GuestPort { name: "control".into() }.packet(4), &[]).unwrap();
    let (answer, mut fds) = answered(&mut host, &plugin);
    assert_eq!((answer.ok, answer.fds, fds.len()), (true, 1, 1));
    let mut port = std::os::unix::net::UnixStream::from(fds.remove(0));
    port.write_all(b"hello guest").unwrap();
    drop(port);
    let mut heard_there = String::new();
    listener.accept().unwrap().0.read_to_string(&mut heard_there).unwrap();
    assert_eq!(heard_there, "hello guest");
    for asked in 5..=super::requests::MOST_ASKS as u64 {
        plugin.send(&Request::GuestPort { name: "bulk".into() }.packet(asked), &[]).unwrap();
        let (answer, _) = answered(&mut host, &plugin);
        assert!(answer.ok, "{}", answer.error);
    }
    plugin.send(&Request::GuestPort { name: "bulk".into() }.packet(99), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert!(answer.error.contains("in the last minute"), "a guest port counts too: {}", answer.error);
    host.end();
}

#[test]
fn a_guest_port_turned_on_while_the_machine_runs_waits_for_its_next_start() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = Machine::new("vm", "vm", "/d/vm.qcow2", "/v");
    machine.save(&context).unwrap();
    let tcp = "[[guest_port]]\nname = \"bulk\"\nkind = \"tcp\"\nguest = 43241\n";
    agreed(&context, &machine, &asking("bravo", "\"guest-port\"", tcp), None, &scratch);
    let _qemu = crate::testing::act_as_qemu(&context, &machine, None, &[(43241, 40999)]);
    let planned = crate::plugins::planned_ports(&context, &machine);
    crate::plugins::keep_started_ports(&context.notes_folder(None), &planned).unwrap();
    let mut host = Host::new(&context, machine.clone());
    // Turned on while it runs, and first by id, so a plan made now would give it bravo's port.
    agreed(&context, &machine, &asking("alpha", "\"guest-port\"", tcp), None, &scratch);
    context.clock.sleep(LOOK_EVERY);
    host.turn(Duration::ZERO);
    let alpha = linked(&mut host, &context, "alpha");
    let bravo = linked(&mut host, &context, "bravo");
    alpha.send(&Request::GuestPort { name: "bulk".into() }.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &alpha);
    assert_eq!(answer.error, "TCP port 43241 in the guest is the plugin bravo's on this machine.");
    bravo.send(&Request::GuestPort { name: "bulk".into() }.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &bravo);
    assert_eq!((answer.ok, answer.port), (true, Some(40999)), "{}", answer.error);
    host.end();
}

/// A plugin the user starts, granted these capabilities, with these lines after them.
fn asking(id: &str, capabilities: &str, more: &str) -> String {
    format!(
        "api = 1\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\nrun = \"external\"\n\
         capabilities = [{capabilities}]\n{more}"
    )
}

/// The plugin's link, once it said hello and heard the host's.
fn linked(host: &mut Host, context: &Context, id: &str) -> Connection {
    let plugin = connect(context, id);
    plugin.send(&plugin_hello_packet(id), &[]).unwrap();
    assert!(matches!(heard(host, &plugin), GuesthouseMessage::Hello(_)));
    plugin
}

#[test]
fn one_plugin_at_a_time_watches_the_screen_on_a_machine_that_serves_it_a_mirror() {
    use crate::plugins::link::Listener;
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    assert!(!crate::plugins::wants_mirror(&context, &machine));
    agreed(&context, &machine, &asking("first", "\"watch-screen\"", ""), None, &scratch);
    agreed(&context, &machine, &asking("second", "\"watch-screen\"", ""), None, &scratch);
    assert!(crate::plugins::wants_mirror(&context, &machine), "the next start serves a mirror");
    let mut host = Host::new(&context, machine);
    let first = linked(&mut host, &context, "first");
    let second = linked(&mut host, &context, "second");

    first.send(&Request::WatchScreen.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &first);
    assert_eq!(answer.error, "The machine serves its mirror from its next start.");
    let daemon = Listener::bind(&context.run_folder(None).join("mirror.sock")).unwrap();
    first.send(&Request::WatchScreen.packet(2), &[]).unwrap();
    let (answer, mut fds) = answered(&mut host, &first);
    assert_eq!((answer.ok, answer.fds, fds.len()), (true, 1, 1));
    let mirror = std::os::unix::net::UnixDatagram::from(fds.remove(0));
    mirror.send(b"GHFR").unwrap();
    let (_, there) = daemon.accept().unwrap().expect("the host connected to the mirror");
    assert!(matches!(there.receive().unwrap(), Received::Packet(bytes) if bytes == b"GHFR"));

    second.send(&Request::WatchScreen.packet(3), &[]).unwrap();
    let (answer, _) = answered(&mut host, &second);
    assert_eq!(answer.error, "first watches the screen, and one plugin watches it at a time.");
    drop(first);
    for _ in 0..5 {
        host.turn(Duration::from_millis(10));
    }
    second.send(&Request::WatchScreen.packet(4), &[]).unwrap();
    let (answer, fds) = answered(&mut host, &second);
    assert_eq!((answer.ok, fds.len()), (true, 1), "the first let go with its link");
    host.end();
}

#[test]
fn a_plugin_moves_the_vcpus_as_pin_does_a_few_times_a_minute() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    agreed(&context, &machine, &asking("mover", "\"move-vcpus\"", ""), None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = linked(&mut host, &context, "mover");
    plugin.send(&Request::MoveVcpus { to: "9000-9001".into() }.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert_eq!(answer.error, "\"9000-9001\" is not CPUs this PC could have.");
    for asked in 2..=super::requests::MOST_ASKS as u64 {
        plugin.send(&Request::MoveVcpus { to: "all".into() }.packet(asked), &[]).unwrap();
        let (answer, _) = answered(&mut host, &plugin);
        // As `pin` says it, from a QEMU that is only this test's look of one.
        assert!(answer.error.starts_with("The vCPUs of Win 11 were not moved: "), "{}", answer.error);
    }
    plugin.send(&Request::MoveVcpus { to: "all".into() }.packet(99), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert!(answer.error.contains("in the last minute"), "{}", answer.error);
    context.clock.sleep(Duration::from_secs(60));
    plugin.send(&Request::MoveVcpus { to: "all".into() }.packet(100), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert!(!answer.error.contains("last minute"), "a minute on, it may ask again");
    host.end();
}

#[test]
fn a_plugin_gives_the_machine_only_the_usb_devices_its_list_matches() {
    use crate::monitor::stand_in::RecordingMonitor;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    let monitor = Arc::new(RecordingMonitor::answering(Some(json!({"return": {}}))));
    context.monitor = monitor.clone();
    context.usb_devices = scratch.path("usb");
    context.usb_nodes = scratch.path("nodes");
    for (name, bus, address, vendor, product, title, interface) in [
        ("2-2", 2, 9, "abcd", "0001", "Gadget", "ff"),
        ("1-2", 1, 3, "046d", "c54d", "Receiver", "03"),
        ("1-3", 1, 4, "1234", "5678", "Other", "ff"),
    ] {
        let fields = [
            ("busnum", bus.to_string()),
            ("devnum", address.to_string()),
            ("idVendor", vendor.to_owned()),
            ("idProduct", product.to_owned()),
            ("product", title.to_owned()),
            ("bDeviceClass", "00".to_owned()),
        ];
        for (field, value) in fields {
            scratch.write(&format!("usb/{name}/{field}"), format!("{value}\n"));
        }
        scratch.write(&format!("usb/{name}:1.0/bInterfaceClass"), format!("{interface}\n"));
        scratch.write(&format!("usb/{name}:1.0/bInterfaceProtocol"), "01\n");
        let node = scratch.write(&format!("nodes/{bus:03}/{address:03}"), "");
        fs::set_permissions(&node, fs::Permissions::from_mode(0o666)).unwrap();
    }
    let machine = running_machine(&context);
    let list = "[[usb_devices]]\nmatch = \"abcd:0001\"\n[[usb_devices]]\nmatch = \"046d:*\"\n";
    agreed(&context, &machine, &asking("pads", "\"usb-devices\"", list), None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = linked(&mut host, &context, "pads");

    plugin.send(&Request::UsbList.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    let ids: Vec<(String, bool)> =
        answer.devices.unwrap().into_iter().map(|device| (device.id, device.attached)).collect();
    assert_eq!(ids, [("usb-1-3".to_owned(), false), ("usb-2-9".to_owned(), false)]);
    let mut ask = |request: Request, asked: u64| {
        plugin.send(&request.packet(asked), &[]).unwrap();
        answered(&mut host, &plugin).0
    };
    let answer = ask(Request::UsbAttach { device: "usb-1-4".into() }, 2);
    assert_eq!(answer.error, "Other (1234:5678) is not on the plugin's list of USB devices.");
    let answer = ask(Request::UsbAttach { device: "usb-1-3".into() }, 3);
    assert!(answer.error.starts_with("This PC is using Receiver: keyboard."), "{}", answer.error);
    let answer = ask(Request::UsbAttach { device: "usb-9-9".into() }, 4);
    assert_eq!(answer.error, "No USB device \"usb-9-9\" is plugged in.");
    assert!(monitor.asked().iter().all(|command| command.name == "qom-list"), "QEMU was asked nothing");
    let answer = ask(Request::UsbAttach { device: "usb-2-9".into() }, 5);
    assert!(answer.ok, "{}", answer.error);
    assert!(monitor.asked().iter().any(|command| command.name == "device_add"));
    monitor.set_answer(Some(json!({"return": [{"name": "usb-2-9", "type": "child<usb-host>"}]})));
    let answer = ask(Request::UsbDetach { device: "usb-2-9".into() }, 6);
    assert!(answer.ok, "{}", answer.error);
    let last = monitor.asked().pop().unwrap();
    assert_eq!((last.name.as_str(), &last.arguments), ("device_del", &json!({"id": "usb-2-9"})));
    drop(ask);
    host.end();
}

#[test]
fn a_plugin_opens_the_machines_screen_on_the_monitor_it_names() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let said = scratch.path("said");
    let screen = format!("#!/bin/sh\necho \"$@\" > {}\n", said.display());
    scratch.program(&format!("program/{}", crate::screen::PROGRAM), &screen);
    let machine = running_machine(&context);
    agreed(&context, &machine, &asking("shower", "\"show-screen\"", ""), None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = linked(&mut host, &context, "shower");
    let alone = Request::ShowScreen { fullscreen: false, output: Some("DP-1".into()) };
    plugin.send(&alone.packet(1), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert_eq!(answer.error, "output names the monitor the screen fills, so it comes with fullscreen.");
    let filling = Request::ShowScreen { fullscreen: true, output: Some("DP-1".into()) };
    plugin.send(&filling.packet(2), &[]).unwrap();
    let (answer, _) = answered(&mut host, &plugin);
    assert!(answer.ok, "{}", answer.error);
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while fs::read_to_string(&said).unwrap_or_default().is_empty() {
        assert!(std::time::Instant::now() < until, "the screen never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read_to_string(&said).unwrap(), "win --fullscreen --output DP-1\n");
    host.end();
}

#[test]
fn memory_requires_a_separate_grant_and_an_explicit_switch_for_the_next_boot() {
    use crate::monitor::stand_in::RecordingMonitor;
    use crate::slots;
    use crate::vm_args::{Boot, VmPlan};
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    let monitor = Arc::new(RecordingMonitor::default());
    context.monitor = monitor.clone();
    let mut machine = running_machine(&context);
    machine.ram_gib = 24;
    let plan = || VmPlan::new(&context, &machine, Boot::Gpu, slots::first(), 0).qemu_arguments();
    let before = plan();
    let setting = "[[setting]]\nkey = \"dynamic_memory\"\nkind = \"toggle\"\nlabel = \"Dynamic memory\"\ndefault = false\n";
    agreed(&context, &machine, &asking("cpu", "\"move-vcpus\"", setting), None, &scratch);
    crate::plugins::set_setting(&context, &machine, "cpu", "dynamic_memory", "on").unwrap();
    agreed(&context, &machine, &asking("memory", "\"adjust-memory\"", setting), None, &scratch);
    assert_eq!(before, plan());
    let mut host = Host::new(&context, machine.clone());
    for name in ["cpu", "memory"] {
        let plugin = linked(&mut host, &context, name);
        plugin.send(&Request::MemoryStatus.packet(1), &[]).unwrap();
        let (answer, _) = answered(&mut host, &plugin);
        assert!(!answer.ok);
        assert!(answer.error.contains(if name == "cpu" { "adjust-memory" } else { "dynamic memory" }));
    }
    host.end();
    crate::plugins::set_setting(&context, &machine, "memory", "dynamic_memory", "on").unwrap();
    let mut enabled = plan();
    let device = enabled.iter().position(|s| s == "hv-balloon,status-report=on").unwrap();
    assert_eq!(enabled[device - 1], "-device");
    enabled.drain(device - 1..=device);
    assert_eq!(enabled, before);
    let mut host = Host::new(&context, machine);
    let plugin = linked(&mut host, &context, "memory");
    plugin.send(&Request::MemoryStatus.packet(2), &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
    monitor.set_answer(Some(
        serde_json::json!({"return": {"base-memory":24u64<<30,"actual":24u64<<30,"available":10u64<<30}}),
    ));
    plugin.send(&Request::MemoryStatus.packet(3), &[]).unwrap();
    let status = answered(&mut host, &plugin).0.memory.unwrap();
    assert_eq!(
        (status.maximum, status.minimum, status.actual, status.available),
        (24576, 18432, 24576, 10240)
    );
    for mib in [0, 16384, 24577, 24064] {
        // Even a valid target requires confirmation of the guest's visible total.
        plugin.send(&Request::MemoryTarget { mib }.packet(4), &[]).unwrap();
        assert!(!answered(&mut host, &plugin).0.ok);
    }
    assert!(monitor.asked().iter().all(|c| c.name != "balloon"));
    host.end();
}

#[test]
fn memory_restores_on_a_partial_change_in_visible_total_low_free_or_missing_lease() {
    use crate::agent::{make_token, stand_in::ScriptedAgent};
    use crate::monitor::stand_in::RecordingMonitor;
    for cause in [
        "changed",
        "low",
        "timeout",
        "disabled",
        "no reply",
        "expanded",
        "host pressure",
        "paging",
        "high commit",
        "missing counters",
    ] {
        let scratch = Scratch::new();
        let mut context = context(&scratch);
        let monitor = Arc::new(RecordingMonitor::default());
        context.monitor = monitor.clone();
        let normal = if cause == "expanded" {
            "51448385536\n10737418240\n0\n49"
        } else {
            "25678581760\r\n10737418240\r\n0\r\n49\r\n"
        };
        let base = if cause == "expanded" { 49152u64 } else { 24576 };
        let second = match cause {
            "changed" => "25678577664\n10737418240",
            "low" => "25678581760\n4294967296",
            "no reply" => "unavailable",
            _ => normal,
        };
        let first = match cause {
            "paging" => "25678581760\n10737418240\n64\n42",
            "high commit" => "25678581760\n10737418240\n0\n85",
            "missing counters" => "25678581760\n10737418240",
            _ => normal,
        };
        context.agent = Arc::new(ScriptedAgent::answering(&[first, second]));
        let mut machine = running_machine(&context);
        machine.ram_gib = 24;
        machine.save(&context).unwrap();
        make_token(&context, &machine).unwrap();
        let setting = "[[setting]]\nkey = \"dynamic_memory\"\nkind = \"toggle\"\nlabel = \"Dynamic memory\"\ndefault = false\n";
        agreed(&context, &machine, &asking("memory", "\"adjust-memory\"", setting), None, &scratch);
        let toggle =
            |v| crate::plugins::set_setting(&context, &machine, "memory", "dynamic_memory", v).unwrap();
        toggle("on");
        let mut host = Host::new(&context, machine.clone());
        let plugin = linked(&mut host, &context, "memory");
        let actual = |mib: u64| {
            monitor.set_answer(Some(serde_json::json!({
                "return": {"base-memory":base<<20,"actual":mib<<20,"available":10u64<<30}
            })))
        };
        actual(base);
        plugin.send(&Request::MemoryTarget { mib: base as u32 - 512 }.packet(2), &[]).unwrap();
        let answer = answered(&mut host, &plugin).0;
        if matches!(cause, "paging" | "high commit" | "missing counters") {
            assert!(!answer.ok && answer.error.contains("Reclaim paused"), "{cause} {}", answer.error);
            assert!(monitor.asked().iter().all(|c| c.name != "balloon"));
            host.end();
            continue;
        }
        assert!(answer.ok, "{}", answer.error);
        actual(base - 256);
        plugin.send(&Request::MemoryStatus.packet(3), &[]).unwrap();
        let answer = answered(&mut host, &plugin).0;
        assert_eq!(answer.ok, !matches!(cause, "changed" | "no reply"), "{cause} {}", answer.error);
        if cause == "host pressure" {
            // While a game is taking Linux RAM, revocation cancels the
            // remaining cut. Recovery can finish once there is room.
            fs::write(&context.meminfo, "MemTotal: 67108864 kB\nMemAvailable: 1048576 kB\n").unwrap();
            toggle("off");
            context.clock.sleep(LOOK_EVERY);
            host.turn(Duration::ZERO);
            fs::write(&context.meminfo, "MemTotal: 67108864 kB\nMemAvailable: 33554432 kB\n").unwrap();
            context.clock.sleep(Duration::from_secs(6));
            host.turn(Duration::ZERO);
        } else if cause == "disabled" {
            toggle("off");
            context.clock.sleep(LOOK_EVERY);
            host.turn(Duration::ZERO);
        } else if cause == "timeout" || cause == "expanded" {
            context.clock.sleep(Duration::from_secs(26));
            host.turn(Duration::ZERO);
        }
        let sent: Vec<_> = monitor
            .asked()
            .into_iter()
            .filter(|c| c.name == "balloon")
            .map(|c| c.arguments["value"].as_u64().unwrap() >> 20)
            .collect();
        if cause == "host pressure" {
            assert_eq!(sent, [base - 512, base - 256, base]);
        } else {
            assert_eq!(sent, [base - 512, base], "{cause}");
        }
        host.end();
    }
}

#[test]
fn automatic_start_measures_the_current_desktop_on_the_same_pc() {
    use crate::slots;
    use crate::vm_args::{Boot, VmPlan};
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    context.ram_limit = Some(8);
    let mut machine = running_machine(&context);
    machine.ram_gib = 8;
    let settings = r#"
[[setting]]
key = "dynamic_memory"
kind = "toggle"
label = "Dynamic memory"
default = false
[[setting]]
key = "startup_memory"
kind = "choice"
label = "Startup size"
choices = ["Full ceiling", "Automatic"]
default = "Full ceiling"
[[setting]]
key = "memory_ceiling"
kind = "choice"
label = "Ceiling"
choices = ["Configured", "Host budget"]
default = "Configured"
"#;
    agreed(&context, &machine, &asking("memory", "\"adjust-memory\"", settings), None, &scratch);
    for (key, value) in
        [("dynamic_memory", "on"), ("startup_memory", "Automatic"), ("memory_ceiling", "Host budget")]
    {
        crate::plugins::set_setting(&context, &machine, "memory", key, value).unwrap();
    }
    for (free, expected) in [(12, 8), (10, 6), (8, 4)] {
        context.meminfo =
            scratch.write("pc", format!("MemTotal: 16777216 kB\nMemAvailable: {} kB\n", free << 20));
        let plan = VmPlan::new(&context, &machine, Boot::Gpu, slots::first(), 0);
        let layout = plan.dynamic_memory.unwrap();
        assert_eq!((layout.initial, layout.ceiling), (expected, 16));
    }
}

#[test]
fn managed_start_ignores_manual_ram_and_turning_it_off_restores_it() {
    use crate::slots;
    use crate::vm_args::{Boot, VmPlan};
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    context.ram_limit = None;
    let mut machine = running_machine(&context);
    let settings = r#"
[[setting]]
key = "dynamic_memory"
kind = "toggle"
label = "Dynamic memory"
default = false
[[setting]]
key = "startup_memory"
kind = "choice"
label = "Startup"
choices = ["Automatic", "8 GiB", "16 GiB", "Full ceiling"]
default = "Automatic"
[[setting]]
key = "memory_ceiling"
kind = "choice"
label = "Ceiling"
choices = ["Automatic", "32 GiB", "48 GiB", "Host budget"]
default = "Automatic"
"#;
    agreed(&context, &machine, &asking("managed", "\"adjust-memory\"", settings), None, &scratch);
    for manual in [4, 24, 64] {
        machine.ram_gib = manual;
        let set = |ctx: &Context, key, value| {
            crate::plugins::set_setting(ctx, &machine, "managed", key, value).unwrap();
        };
        let plan = |ctx: &Context| VmPlan::new(ctx, &machine, Boot::Gpu, slots::first(), 0);
        set(&context, "dynamic_memory", "on");
        for (total, free, boot, maximum) in [
            (16, 12, 8, 16),
            (16, 10, 6, 16),
            (20, 16, 10, 20),
            (24, 20, 12, 24),
            (32, 26, 16, 32),
            (48, 38, 16, 48),
            (64, 48, 16, 48),
            (96, 80, 16, 48),
        ] {
            context.meminfo = scratch
                .write("host", format!("MemTotal: {} kB\nMemAvailable: {} kB\n", total << 20, free << 20));
            let next = plan(&context);
            assert!(next.qemu_arguments().iter().any(|v| v == "ICH9-LPC.disable_s4=1"));
            let layout = next.dynamic_memory.unwrap();
            assert_eq!((layout.initial, layout.ceiling), (boot, maximum));
            assert_eq!(next.ram, format!("{boot}G"));
        }
        set(&context, "memory_ceiling", "Host budget");
        for total_mib in [15872u64, 20140, 24576, 31923, 47120, 63994, 96057] {
            context.meminfo = scratch.write(
                "host",
                format!(
                    "MemTotal: {} kB\nMemAvailable: {} kB\n",
                    total_mib * 1024,
                    (total_mib - 3584) * 1024
                ),
            );
            let layout = plan(&context).dynamic_memory.unwrap();
            assert_eq!(u64::from(layout.ceiling), total_mib.div_ceil(1024));
            assert!(layout.initial <= crate::host::demand_budget(&context, &machine));
            assert!(layout.initial <= 16 && layout.initial < layout.ceiling);
        }
        set(&context, "memory_ceiling", "Automatic");
        // An enabled setting cannot attach the loan device during setup.
        // A setup boot and an incomplete machine each have their own guard.
        let setup = Boot::Install { iso: "setup.iso".into(), answer: "answer.img".into() };
        let installer = VmPlan::new(&context, &machine, setup, slots::first(), 0);
        assert_eq!(installer.ram, format!("{manual}G"));
        assert!(installer.dynamic_memory.is_none());
        assert!(!installer.qemu_arguments().iter().any(|v| v.contains("disable_s4")));
        let incomplete = crate::machine::Machine { installing: true, ..machine.clone() };
        assert!(crate::vm_args::DynamicRam::for_machine(&context, &incomplete).is_none());

        // Even a mostly empty 8 GiB PC cannot fit the guest, GPU and Linux
        // floor. Never fall back to the saved manual amount or count swap.
        let previous = context.meminfo.clone();
        context.meminfo =
            scratch.write("small", "MemTotal: 8388608 kB\nMemAvailable: 7340032 kB\nSwapFree: 33554432 kB\n");
        assert_eq!(crate::host::demand_budget(&context, &machine), 0);
        let refused = crate::start_checks::start_problems(&context, &machine).unwrap();
        assert!(refused.iter().any(|s| s.contains("Dynamic RAM needs 4 GiB")), "{refused:?}");
        context.meminfo = previous;
        set(&context, "memory_ceiling", "32 GiB");
        set(&context, "startup_memory", "Full ceiling");
        let full = plan(&context).dynamic_memory.unwrap();
        assert_eq!((full.initial, full.ceiling, full.file_gib()), (32, 32, 32));
        set(&context, "startup_memory", "Automatic");
        set(&context, "memory_ceiling", "Automatic");
        set(&context, "dynamic_memory", "off");
        assert!(plan(&context).dynamic_memory.is_none());
        assert!(!plan(&context).qemu_arguments().iter().any(|v| v.contains("disable_s4")));
        assert_eq!(plan(&context).ram, format!("{manual}G"));
        assert_eq!(machine.ram_gib, manual);
    }
}

#[test]
fn a_reused_pid_in_the_same_slot_cannot_receive_a_scheduling_request() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    let host = Host::new(&context, machine);
    assert_eq!(host.scheduling_target(), Some(QEMU_PID));
    crate::process_stat::stand_in::write_stat(&context, QEMU_PID, 'S', 987654);
    assert_eq!(host.scheduling_target(), None);
}

#[test]
fn scheduling_permissions_are_independent_and_checked_before_touching_workers() {
    let scratch = Scratch::new();
    let context = context(&scratch);
    let machine = running_machine(&context);
    let manifest = EXTERNAL.replace("\"events\"", "\"schedule-vcpus\"");
    agreed(&context, &machine, &manifest, None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = connect(&context, "watcher");
    plugin.send(&plugin_hello_packet("watcher"), &[]).unwrap();
    let GuesthouseMessage::Hello(hello) = heard(&mut host, &plugin) else { panic!("no hello") };
    assert_eq!(hello.granted, ["schedule-vcpus"]);
    plugin.send(&Request::ScheduleIo { background: true }.packet(1), &[]).unwrap();
    let (refused, _) = answered(&mut host, &plugin);
    assert!(!refused.ok && refused.error.contains("not granted schedule-io"));
    plugin.send(&Request::ScheduleVcpus { background: false }.packet(2), &[]).unwrap();
    assert!(answered(&mut host, &plugin).0.ok);
    plugin.send(&Request::ScheduleVcpus { background: true }.packet(3), &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
}

#[test]
fn media_is_separately_granted_and_revoked_on_disconnect() {
    use crate::monitor::stand_in::RecordingMonitor;
    use guesthouse_plugins_core::link::MediaKind;
    use serde_json::json;
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    let monitor = Arc::new(RecordingMonitor::answering(Some(json!({"return":[]}))));
    context.monitor = monitor.clone();
    let machine = running_machine(&context);
    agreed(&context, &machine, EXTERNAL, None, &scratch);
    let manifest = EXTERNAL.replace("watcher", "source").replace("\"events\"", "\"virtual-media\"");
    agreed(&context, &machine, &manifest, None, &scratch);
    let mut host = Host::new(&context, machine);
    let other = connect(&context, "watcher");
    let plugin = connect(&context, "source");
    for (id, link) in [("watcher", &other), ("source", &plugin)] {
        link.send(&plugin_hello_packet(id), &[]).unwrap();
        assert!(matches!(heard(&mut host, link), GuesthouseMessage::Hello(_)));
    }
    let open =
        Request::MediaOpen { kind: MediaKind::Camera, name: "Cámara".into(), serial: "abc123".into() }
            .packet(1);
    other.send(&open, &[]).unwrap();
    assert!(!answered(&mut host, &other).0.ok);
    plugin.send(&Request::UsbList.packet(2), &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
    assert!(monitor.asked().is_empty());
    plugin.send(&open, &[]).unwrap();
    let (reply, fds) = answered(&mut host, &plugin);
    assert!(reply.ok && reply.fds == 1 && fds.len() == 1);
    let commands = monitor.asked();
    let add = commands.iter().find(|c| c.name == "device_add").unwrap();
    assert_eq!(add.arguments["driver"], "guesthouse-usb-camera");
    assert_eq!(add.arguments["product-name"], "Cámara");
    assert_eq!(add.arguments["serial"], "abc123");
    plugin.send(&open, &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
    assert_eq!(commands, monitor.asked());
    drop(plugin);
    host.turn(Duration::from_millis(5));
    assert_eq!(monitor.asked().last().unwrap().name, "query-chardev");
    assert!(monitor.asked().len() > commands.len());
    assert!(monitor.asked().iter().all(|c| !c.arguments.to_string().contains("usb-host")));
}

#[test]
#[ignore = "requires the packaged media-enabled QEMU with qtest, no guest or hardware"]
fn virtual_media_qemu_roundtrip() {
    use guesthouse_plugins_core::link::MediaKind;
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command};
    struct Quit(Child);
    impl Drop for Quit {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    context.monitor = Arc::new(crate::monitor::QmpMonitor);
    let machine = running_machine(&context);
    let path = context.run_folder(None).join(crate::monitor::MAIN_SOCKET);
    let _child = Quit(
        Command::new(std::env::var_os("GUESTHOUSE_QTEST_QEMU").unwrap())
            .arg("-L")
            .arg(std::env::var_os("GUESTHOUSE_QTEST_BIOS").unwrap())
            .args([
                "-nodefaults",
                "-nic",
                "none",
                "-audio",
                "none",
                "-display",
                "none",
                "-accel",
                "qtest",
                "-machine",
                "pc,pit=off",
                "-device",
                "qemu-xhci,id=xhci,p2=7,p3=7",
                "-qmp",
            ])
            .arg(format!("unix:{},server=on,wait=off", path.display()))
            .spawn()
            .unwrap(),
    );
    for _ in 0..100 {
        if path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let manifest = EXTERNAL.replace("\"events\"", "\"virtual-media\"");
    agreed(&context, &machine, &manifest, None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = connect(&context, "watcher");
    plugin.send(&plugin_hello_packet("watcher"), &[]).unwrap();
    assert!(matches!(heard(&mut host, &plugin), GuesthouseMessage::Hello(_)));
    // Building in the models, booting, granting permission and opening the
    // control link are all passive. Only media-open may create USB devices.
    let assert_idle = || {
        let peripherals = context
            .ask_monitor(
                None,
                &crate::monitor::Command::new("qom-list", serde_json::json!({"path":"/machine/peripheral"})),
            )
            .unwrap();
        let channels = context.ask_monitor(None, &crate::monitor::Command::bare("query-chardev")).unwrap();
        for list in [peripherals, channels] {
            for device in list["return"].as_array().unwrap() {
                for field in ["label", "name", "type"] {
                    let value = device[field].as_str().unwrap_or_default();
                    assert!(!value.starts_with("gh-media-") && !value.contains("guesthouse-usb-"), "{value}");
                }
            }
        }
    };
    assert_idle();
    let open = |host: &mut Host<'_>, kind, id| {
        let name = match kind {
            MediaKind::Mic => "Micrófono",
            MediaKind::Camera => "Vídeo",
        };
        plugin
            .send(&Request::MediaOpen { kind, name: name.into(), serial: format!("GH{id}") }.packet(id), &[])
            .unwrap();
        let (reply, mut fds) = answered(host, &plugin);
        assert!(reply.ok, "{reply:?}");
        let mut socket = UnixStream::from(fds.pop().unwrap());
        socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut byte = [0];
        socket.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [b'0']);
        socket
    };
    // Both inputs must work together. Removing either one must leave the
    // other channel available until its owner disconnects.
    let mut camera = open(&mut host, MediaKind::Camera, 3);
    let mut mic = open(&mut host, MediaKind::Mic, 4);
    for (id, kind, socket) in [(5, MediaKind::Camera, &mut camera), (6, MediaKind::Mic, &mut mic)] {
        plugin.send(&Request::MediaClose { kind }.packet(id), &[]).unwrap();
        assert!(answered(&mut host, &plugin).0.ok);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        if kind == MediaKind::Camera {
            let channels =
                context.ask_monitor(None, &crate::monitor::Command::bare("query-chardev")).unwrap();
            let live = channels["return"].as_array().unwrap();
            assert!(live.iter().any(|c| c["label"] == "gh-media-audio"));
            assert!(!live.iter().any(|c| c["label"] == "gh-media-video"));
        }
    }
    // A crashed plugin can leave duplicated descriptors with its helpers.
    // Losing the control link must revoke both even if those copies survive.
    assert_idle();
    let mut mic_copy = open(&mut host, MediaKind::Mic, 7).try_clone().unwrap();
    let mut camera_copy = open(&mut host, MediaKind::Camera, 8).try_clone().unwrap();
    drop(plugin);
    host.turn(Duration::from_millis(10));
    assert_eq!(mic_copy.read(&mut [0]).unwrap(), 0);
    assert_eq!(camera_copy.read(&mut [0]).unwrap(), 0);
    assert_idle();
    host.end();
}
