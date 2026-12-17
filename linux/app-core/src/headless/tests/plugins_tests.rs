use super::*;
use guesthouse_plugins_core::{MachinePlugins, SettingValue};

const WATCHER: &str = "api = 1\nid = \"watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\nrun = \"external\"\n\
                       capabilities = [\"events\"]\n";

/// The SHA-256 a refused `plugins enable` names, for its `--yes`.
fn named_sha256(failure: &str) -> &str {
    let after = failure.rsplit_once("--sha256 ").expect("a SHA-256").1;
    after.split_once(' ').expect("the end of the sentence").0
}

fn with_plugin(scratch: &Scratch) -> (Context, Machine) {
    let context = scratch_context(scratch);
    scratch.write("download/watcher/plugin.toml", WATCHER);
    let machine = make(&context, "win", "Win 11", Kind::Windows);
    (context, machine)
}

#[test]
fn a_plugin_is_added_listed_and_turned_on_only_once_the_user_says_yes() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let (text, result) = said(&context, "plugins list");
    result.unwrap();
    assert!(text.starts_with("There are no plugins yet."), "{text}");
    let folder = scratch.path("download/watcher");
    let (text, result) = said(&context, &format!("plugins install {}", folder.display()));
    result.unwrap();
    assert_eq!(
        text,
        "Added Watcher 1.0.0 as watcher.\nIt asks for events.\nplugins enable MACHINE watcher turns it on for a machine.\n"
    );
    let (text, _) = said(&context, "plugins list win");
    assert_eq!(text, "watcher  1.0.0  yours  Off for this machine.\n");

    let (_, result) = said(&context, "plugins enable win watcher");
    let Err(Problem::Failed(failure)) = result else { panic!("it went ahead without a yes") };
    assert!(
        failure.0.starts_with("Watcher hasn't been added to this machine.\n")
            && failure.0.contains("runs as you"),
        "{failure}"
    );
    assert!(failure.0.ends_with(" to turn it on."), "{failure}");
    assert!(MachinePlugins::read(&machine.folder(&context)).plugins.is_empty(), "nothing changed");
    let sha256 = named_sha256(&failure.0).to_owned();
    assert_eq!(sha256.len(), 64, "{failure}");
    let (_, result) = said(&context, "plugins enable win watcher --yes");
    assert!(result.is_err(), "a yes goes with the SHA-256 it is for");

    let (text, result) = said(&context, &format!("plugins enable win watcher --yes --sha256 {sha256}"));
    result.unwrap();
    assert_eq!(text, "watcher is on for Win 11.\n");
    let (text, _) = said(&context, "plugins list win");
    assert_eq!(text, "watcher  1.0.0  yours  On. It runs while the machine does.\n");
    let (text, _) = said(&context, "plugins list win --json");
    let listed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listed["plugins"][0]["run"], "external");
    assert_eq!(listed["plugins"][0]["machine"]["enabled"], true);

    let (text, result) = said(&context, "plugins disable win watcher");
    result.unwrap();
    assert_eq!(text, "watcher is off for Win 11.\n");
    let (text, result) = said(&context, "plugins enable win watcher");
    result.unwrap();
    assert_eq!(text, "watcher is on for Win 11.\n", "what was agreed to is kept");
}

#[test]
fn a_changed_plugin_asks_again_and_removing_takes_it_off() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let folder = scratch.path("download/watcher");
    said(&context, &format!("plugins install {}", folder.display())).1.unwrap();
    let Err(Problem::Failed(asked)) = said(&context, "plugins enable win watcher").1 else { panic!() };
    said(&context, &format!("plugins enable win watcher --yes --sha256 {}", named_sha256(&asked.0)))
        .1
        .unwrap();
    scratch.write("download/watcher/notes.txt", "new");
    let (text, _) = said(&context, &format!("plugins install {}", folder.display()));
    assert!(text.contains("takes the place of the copy before"), "{text}");
    let (text, _) = said(&context, "plugins list win");
    assert!(text.contains("Watcher has changed since you said yes to it"), "{text}");
    let (_, result) = said(&context, "plugins remove watcher");
    assert!(result.is_err(), "it asks first");
    let (text, result) = said(&context, "plugins remove watcher --yes");
    result.unwrap();
    assert_eq!(text, "Removed Watcher.\n");
    assert!(MachinePlugins::read(&machine.folder(&context)).plugins.is_empty());
}

#[test]
fn a_yes_is_only_for_the_folder_whose_sentences_were_read() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let folder = scratch.path("download/watcher");
    said(&context, &format!("plugins install {}", folder.display())).1.unwrap();
    let Err(Problem::Failed(asked)) = said(&context, "plugins enable win watcher").1 else { panic!() };
    let seen = named_sha256(&asked.0).to_owned();
    let copy = context.paths.your_plugins().join("watcher/plugin.toml");
    let more = WATCHER.replace("[\"events\"]", "[\"events\", \"watch-screen\"]");
    std::fs::write(&copy, more).unwrap();
    let (_, result) = said(&context, &format!("plugins enable win watcher --yes --sha256 {seen}"));
    let Err(Problem::Failed(again)) = result else { panic!("it took a yes to what it was before") };
    assert!(again.0.starts_with("Its folder isn't the one --sha256 names any more"), "{again}");
    assert!(again.0.contains("screen"), "it says what it asks for now: {again}");
    assert!(MachinePlugins::read(&machine.folder(&context)).plugins.is_empty(), "nothing changed");
    let now = named_sha256(&again.0);
    assert_ne!(now, seen);
    said(&context, &format!("plugins enable win watcher --yes --sha256 {now}")).1.unwrap();
    let record = MachinePlugins::read(&machine.folder(&context));
    assert_eq!(record.plugins["watcher"].granted, ["events", "watch-screen"]);
}

#[test]
fn a_setting_is_set_for_the_machine_or_for_every_machine_as_its_row_says() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let rows = "[[setting]]\nkey = \"level\"\nlabel = \"Level\"\nkind = \"number\"\nmin = 1\nmax = 9\ndefault = 3\n\
                [[setting]]\nkey = \"look\"\nlabel = \"Look\"\nkind = \"choice\"\nchoices = [\"plain\", \"bold\"]\n\
                default = \"plain\"\nscope = \"app\"\n";
    scratch.write("download/watcher/plugin.toml", format!("{WATCHER}{rows}"));
    said(&context, &format!("plugins install {}", scratch.path("download/watcher").display())).1.unwrap();
    let (_, result) = said(&context, "plugins set win watcher level 5");
    let Err(Problem::Failed(failure)) = result else { panic!("a machine's value went nowhere") };
    assert_eq!(failure.0, "Watcher hasn't been added to Win 11, so it keeps nothing for it yet.");
    let Err(Problem::Failed(asked)) = said(&context, "plugins enable win watcher").1 else { panic!() };
    said(&context, &format!("plugins enable win watcher --yes --sha256 {}", named_sha256(&asked.0)))
        .1
        .unwrap();

    let (text, result) = said(&context, "plugins set win watcher level 5");
    result.unwrap();
    assert_eq!(text, "watcher's level is 5 on Win 11.\n");
    let record = MachinePlugins::read(&machine.folder(&context));
    assert_eq!(record.plugins["watcher"].settings["level"], SettingValue::Number(5));
    let (text, result) = said(&context, "plugins set win watcher look bold");
    result.unwrap();
    assert_eq!(text, "watcher's look is \"bold\" on every machine.\n");
    let app = guesthouse_plugins_core::AppPlugins::read(&context.paths.plugin_settings());
    assert_eq!(app.settings["watcher"]["look"], SettingValue::Text("bold".into()));
    for (asked, refused) in [
        ("level 12", "level is from 1 to 9."),
        ("level many", "level is a whole number."),
        ("look loud", "look is one of plain, bold."),
        ("colour red", "Watcher has no setting called colour."),
    ] {
        let (_, result) = said(&context, &format!("plugins set win watcher {asked}"));
        let Err(Problem::Failed(failure)) = result else { panic!("{asked} was taken") };
        assert_eq!(failure.0, refused);
    }

    let (text, _) = said(&context, "plugins list win --json");
    let listed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listed["plugins"][0]["settings"][0]["key"], "level");
    assert_eq!(listed["plugins"][0]["settings"][1]["scope"], "app");
    assert_eq!(listed["plugins"][0]["machine"]["settings"], serde_json::json!({"level": 5, "look": "bold"}));
}

#[test]
fn a_plugins_log_is_where_its_program_writes() {
    let scratch = Scratch::new();
    let (context, _) = with_plugin(&scratch);
    let (text, result) = said(&context, "plugins logs win watcher");
    result.unwrap();
    assert!(text.ends_with("Its program has written nothing on Win 11 yet.\n"), "{text}");
    let log = crate::plugins::log_file(&context, "win", "watcher");
    scratch.write(log.strip_prefix(scratch.root()).unwrap().to_str().unwrap(), "hello\n\u{1b}[2J\n");
    let (text, _) = said(&context, "plugins logs win watcher");
    assert!(text.ends_with("hello\n<1b>[2J\n"), "{text}");
}

#[test]
fn a_folder_that_is_not_a_plugin_is_listed_in_plain_text() {
    let scratch = Scratch::new();
    let (context, _) = with_plugin(&scratch);
    let manifest = context.paths.your_plugins().join("odd/plugin.toml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, format!("{WATCHER}\"\\u001b]0;x\\u0007\" = 1\n")).unwrap();
    let (text, result) = said(&context, "plugins list");
    result.unwrap();
    assert!(text.contains("it has <1b>]0;x<07>, which is not a key"), "{text:?}");
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn the_plugins_words_are_checked() {
    assert!(usage_of("plugins").contains("plugins needs list"));
    assert!(usage_of("plugins enable win").contains("plugins needs list"));
    assert!(usage_of("plugins install a --yes").contains("plugins needs list"));
    assert!(usage_of("plugins enable win a --sha256 0").contains("--yes with --sha256"));
    assert!(usage_of("plugins list --sha256 0").contains("only for enable"));
    assert!(usage_of("plugins set win a key").contains("plugins needs list"));
}

#[test]
fn memory_plan_uses_the_hardware_limit_only_for_an_agreed_plugin() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    scratch.write("download/watcher/plugin.toml", WATCHER.replace("events", "adjust-memory"));
    let folder = scratch.path("download/watcher");
    said(&context, &format!("plugins install {}", folder.display())).1.unwrap();
    let plan = || {
        let (text, result) = said(&context, "plugins list win --json");
        result.unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["memory_plan"].clone()
    };
    assert!(plan().is_null());
    let Err(Problem::Failed(failure)) = said(&context, "plugins enable win watcher").1 else {
        panic!("unexpected grant")
    };
    let hash = named_sha256(&failure.0);
    said(&context, &format!("plugins enable win watcher --yes --sha256 {hash}")).1.unwrap();
    assert_eq!(plan()["ceiling_gib"], crate::host::ram_limit_for(&context, &machine).unwrap());
    assert_eq!(plan()["configured_gib"], machine.ram_gib);
    said(&context, "plugins disable win watcher").1.unwrap();
    assert!(plan().is_null());
}

#[test]
fn nvidia_support_is_discoverable_before_a_plugin_is_installed() {
    let scratch = Scratch::new();
    let mut context = scratch_context(&scratch);
    context.pci_devices = scratch.path("pci");
    make(&context, "win", "Win", Kind::Windows);
    let (text, result) = said(&context, "plugins list win --json");
    result.unwrap();
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["host_controls"]["macos"], 1);
    assert_eq!(report["host_controls"]["nvidia_gpu_pv"], 2);
    assert_eq!(report["host_controls"]["virtual_media"], 1);
    assert_eq!(report["host_controls"]["virtual_media_bundle"], 1);
    assert_eq!(report["host_controls"]["virtual_media_paired"], false);
    assert_eq!(report["nvidia_adapters"], serde_json::json!([]));
}

#[test]
fn plugins_follow_the_system_and_never_reuse_a_foreign_approval() {
    use crate::plugins;
    let scratch = Scratch::new();
    let (context, win) = with_plugin(&scratch);
    let linux = make(&context, "linux", "Windows", Kind::Linux);
    for id in ["app-fit", "watcher", "linux-tool"] {
        let mut contents = WATCHER.replace("watcher", id);
        if id == "linux-tool" {
            contents.insert_str(0, "target = \"linux\"\n");
        }
        let file = scratch.write(&format!("download/{id}/plugin.toml"), contents);
        plugins::install(&context, file.parent().unwrap()).unwrap();
    }
    let list = |suffix: &str| {
        let (out, result) = said(&context, &format!("plugins list {suffix} --json"));
        result.unwrap();
        let data: serde_json::Value = serde_json::from_str(&out).unwrap();
        let mut pairs: Vec<_> = data["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| format!("{}-{}", p["id"].as_str().unwrap(), p["target"].as_str().unwrap()))
            .collect();
        pairs.sort();
        pairs
    };
    assert_eq!(list(""), ["app-fit-windows", "linux-tool-linux", "watcher-any"]);
    assert_eq!(list("win"), ["app-fit-windows", "watcher-any"]);
    assert_eq!(list("linux"), ["linux-tool-linux", "watcher-any"]);
    assert!(said(&context, "plugins enable linux app-fit").1.is_err());
    assert!(said(&context, "plugins enable win linux-tool").1.is_err());
    let shelf = plugins::listing(&context);
    let entry = shelf.find("app-fit").unwrap();
    let sha = guesthouse_plugins_core::folder_sha256(&entry.folder).unwrap();
    let mut record = MachinePlugins::default();
    record.agree(&entry.manifest, &sha);
    record.write(&win.folder(&context)).unwrap();
    record.write(&linux.folder(&context)).unwrap();
    assert_eq!(plugins::runnable(&context, &win).len(), 1);
    assert!(plugins::runnable(&context, &linux).is_empty());
}

#[test]
fn requirements_follow_consent_and_effective_settings_across_cli_and_direct_saves() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let rows = r#"
[[setting]]
key = "links"
kind = "toggle"
label = "Open links"
default = false
[[setting]]
key = "files"
kind = "toggle"
label = "Read files"
scope = "app"
default = true
"#;
    scratch.write("download/watcher/plugin.toml", format!("{WATCHER}{rows}"));
    scratch.write(
        "download/watcher/requirements.toml",
        r#"
[[requirement]]
key = "app-windows"
[[requirement]]
key = "writable-share"
when = "links"
[[requirement]]
key = "share"
when = "files"
"#,
    );
    let run = |cmd: &str| said(&context, cmd).1.unwrap();
    let blocked = |cmd: &str| {
        let Err(Problem::Failed(failure)) = said(&context, cmd).1 else { panic!("{cmd}") };
        assert!(failure.0.contains("Watcher"), "{failure}");
    };
    let active = || crate::plugins::requirements(&context, &machine);
    run(&format!("plugins install {}", scratch.path("download/watcher").display()));
    let Err(Problem::Failed(asked)) = said(&context, "plugins enable win watcher").1 else { panic!() };
    assert!(asked.0.contains("Open links"));
    assert_eq!(active(), Default::default());
    run(&format!("plugins enable win watcher --yes --sha256 {}", named_sha256(&asked.0)));
    assert!(!crate::app_windows::is_on(&context, &machine));
    run("set win app-windows on");
    blocked("set win app-windows off");
    assert!(crate::app_windows::is_on(&context, &machine));
    let folder = scratch.path("home/shared");
    fs::create_dir_all(&folder).unwrap();
    run(&format!("set win share {}", folder.display()));
    run("set win share-read-only on");
    blocked("set win share none");
    assert!(machine.save(&context).is_err(), "a stale dialog cannot remove the shared folder");
    run("plugins set win watcher links on");
    run("set win share-read-only off");
    blocked("set win share-read-only on");
    let mut saved = crate::machine::load(&context, "win").unwrap();
    saved.clipboard = !saved.clipboard;
    saved.save(&context).unwrap();
    assert_eq!(active().required_by("clipboard"), None);
    assert_eq!(active().required_by("share").as_deref(), Some("Watcher"));
    run("plugins set win watcher links off");
    run("plugins set win watcher files off");
    run("set win share none");
    run("plugins disable win watcher");
    assert_eq!(active(), Default::default());
    run("set win app-windows off");
    run("plugins enable win watcher");
    assert_eq!(active().required_by("share"), None);
    fs::write(context.paths.your_plugins().join("watcher/change"), b"changed").unwrap();
    assert_eq!(active(), Default::default(), "an unapproved update cannot impose locks");
}

#[test]
fn a_setting_stays_protected_until_the_last_dependent_plugin_is_off() {
    let scratch = Scratch::new();
    let (context, machine) = with_plugin(&scratch);
    let run = |cmd: &str| said(&context, cmd).1.unwrap();
    run("set win app-windows on");
    for (id, name) in [("watcher", "Watcher"), ("other", "Other")] {
        let manifest = WATCHER.replace("watcher", id).replace("Watcher", name);
        let source = scratch.write(&format!("download/{id}/plugin.toml"), manifest);
        scratch.write(&format!("download/{id}/requirements.toml"), "[[requirement]]\nkey='app-windows'");
        run(&format!("plugins install {}", source.parent().unwrap().display()));
        let ask = format!("plugins enable win {id}");
        let Err(Problem::Failed(asked)) = said(&context, &ask).1 else { panic!() };
        run(&format!("{ask} --yes --sha256 {}", named_sha256(&asked.0)));
    }
    let owners = || crate::plugins::requirements(&context, &machine).required_by("app-windows");
    assert_eq!(owners().as_deref(), Some("Other and Watcher"));
    run("plugins disable win other");
    assert_eq!(owners().as_deref(), Some("Watcher"));
    assert!(crate::app_windows::set_on(&context, &machine, false).is_err());
    run("plugins disable win watcher");
    assert_eq!(owners(), None);
    assert!(crate::app_windows::is_on(&context, &machine));
    run("set win app-windows off");
}

#[test]
fn old_windows_icons_and_theme_stay_off_the_mac_plugins_card() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    let mut mac = make(&context, "mac", "Mac", Kind::Plain);
    mac.opencore = "/OpenCore".into();
    mac.installing = false;
    mac.save(&context).unwrap();
    make(&context, "win", "Windows", Kind::Windows);
    for id in ["plasma-icons", "plasma-style", "mac-cores", "display-resolution", "watcher"] {
        let file = scratch.write(&format!("download/{id}/plugin.toml"), WATCHER.replace("watcher", id));
        crate::plugins::install(&context, file.parent().unwrap()).unwrap();
    }
    for (machine, ids) in [
        ("mac", ["display-resolution", "mac-cores", "watcher"]),
        ("win", ["plasma-icons", "plasma-style", "watcher"]),
    ] {
        let (out, result) = said(&context, &format!("plugins list {machine} --json"));
        result.unwrap();
        let data: serde_json::Value = serde_json::from_str(&out).unwrap();
        let mut found: Vec<_> =
            data["plugins"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        found.sort();
        assert_eq!(found, ids);
    }
    for request in ["enable mac plasma-icons", "enable mac plasma-style", "enable win mac-cores"] {
        assert!(said(&context, &format!("plugins {request}")).1.is_err());
    }
}
