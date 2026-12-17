//! NVAPI's wrapper at a start: where it goes in the guest, when it is sent, and what goes back when
//! it is turned off.

use super::desktop::in_program;
use super::guest_files::place_nvapi_wrapper;
use super::guest_upload::stand_in::FilesGuest;
use super::tests::{placing_task, plain_task_context, sent_list, with_driver_files};
use super::*;
use crate::agent::stand_in::ScriptedAgent;
use crate::testing::Scratch;
use crate::vm_host::stand_in::RecordingHost;
use std::fs;
use std::sync::Arc;

#[test]
fn with_the_wrapper_nvidias_nvapi_is_left_out_of_the_list() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    with_driver_files(&scratch, &context);
    let inf = crate::setup::guest_files::stand_in::FILES_INF.replace("one.dll", "nvapi64.dll");
    fs::write(crate::settings::driver_folder(&context).join("nv_dispi.inf"), inf).unwrap();
    let agent = Arc::new(ScriptedAgent::answering(&["", "to place 0\r\n", "", "to place 0\r\n"]));
    context.agent = agent.clone();
    let host = RecordingHost::default();
    place_driver_files(&mut placing_task(&context, &host)).unwrap();
    let nvidias = "System32\tnvapi64.dll\tnvapi64.dll\n";
    assert!(sent_list(&agent.requests.lock().unwrap()[0].2).contains(nvidias), "no wrapper here yet");
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    place_driver_files(&mut placing_task(&context, &host)).unwrap();
    let list = sent_list(&agent.requests.lock().unwrap()[2].2);
    assert!(!list.contains(nvidias) && list.contains("two.dll"));
}

#[test]
fn the_wrapper_goes_to_system32_when_the_guest_lacks_this_copy() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let guest = Arc::new(FilesGuest::default());
    *guest.other_answer.lock().unwrap() = "nvapi needed\r\nnvapi placed\r\n".into();
    context.agent = guest.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    place_nvapi_wrapper(&mut task).unwrap();
    assert_eq!(task.error, "");
    assert_eq!(guest.files.lock().unwrap().get(&in_program("nvapi64.dll")).unwrap(), b"wrapper");
    let requests = guest.requests.lock().unwrap();
    assert!(requests[0].contains("Get-FileHash"), "it asks first");
    assert!(requests.last().unwrap().contains("Copy-Item"));
}

#[test]
fn a_guest_with_this_copy_of_the_wrapper_gets_nothing_sent() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let guest = Arc::new(FilesGuest::default());
    *guest.other_answer.lock().unwrap() = "nvapi kept\r\n".into();
    context.agent = guest.clone();
    let host = RecordingHost::default();
    place_nvapi_wrapper(&mut placing_task(&context, &host)).unwrap();
    assert_eq!(guest.requests.lock().unwrap().len(), 1);
}

#[test]
fn the_wrapper_the_tools_setup_installed_goes_to_system32_with_nothing_sent() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let guest = Arc::new(FilesGuest::default());
    *guest.other_answer.lock().unwrap() = "nvapi staged\r\nnvapi placed\r\n".into();
    context.agent = guest.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    place_nvapi_wrapper(&mut task).unwrap();
    assert_eq!(task.error, "");
    assert!(guest.files.lock().unwrap().is_empty(), "the wrapper isn't sent");
    let requests = guest.requests.lock().unwrap();
    assert!(requests[0].contains(r"'C:\Program Files\Guesthouse\nvapi64.dll'"), "{}", requests[0]);
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].contains(r"$s = 'C:\Program Files\Guesthouse\nvapi64.dll'")
            && requests[1].contains("Copy-Item -LiteralPath $s -Destination $t"),
        "{}",
        requests[1]
    );
}

#[test]
fn an_empty_wrapper_never_replaces_the_native_library() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "");
    let agent = Arc::new(ScriptedAgent::answering(&[]));
    context.agent = agent.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    place_nvapi_wrapper(&mut task).unwrap();
    assert!(task.error.contains("empty"));
    assert!(agent.requests.lock().unwrap().is_empty());
}

#[test]
fn the_return_to_the_wrapper_rechecks_the_staged_file_and_accepts_a_concurrent_success() {
    use sha2::{Digest, Sha256};
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let agent = Arc::new(ScriptedAgent::answering(&[
        "nvapi staged",
        "nvapi kept",
        "nvapi staged",
        "FAILED nvapi: NVAPI source differs from the selected package",
    ]));
    context.agent = agent.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    place_nvapi_wrapper(&mut task).unwrap();
    assert!(task.error.is_empty(), "another task already placed the wrapper");
    place_nvapi_wrapper(&mut task).unwrap();
    assert!(task.error.contains("did not reach System32"));
    let expected: String = Sha256::digest(b"wrapper").iter().map(|byte| format!("{byte:02X}")).collect();
    let requests = agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (_, _, script) in requests.iter() {
        assert!(script.contains(&expected), "both the probe and placement require the same hash");
    }
}

#[test]
fn with_the_wrapper_turned_off_nvidias_nvapi_stays_in_the_list() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    with_driver_files(&scratch, &context);
    let inf = crate::setup::guest_files::stand_in::FILES_INF.replace("one.dll", "nvapi64.dll");
    fs::write(crate::settings::driver_folder(&context).join("nv_dispi.inf"), inf).unwrap();
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let agent = Arc::new(ScriptedAgent::answering(&["", "to place 0\r\n"]));
    context.agent = agent.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    task.machine.nvapi_wrapper_off = true;
    place_driver_files(&mut task).unwrap();
    assert!(sent_list(&agent.requests.lock().unwrap()[0].2).contains("System32\tnvapi64.dll\tnvapi64.dll\n"));
}

#[test]
fn with_the_wrapper_turned_off_nvidias_goes_back_and_nothing_is_sent() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    scratch.write("program/guest/nvapi64.dll", "wrapper");
    let guest = Arc::new(FilesGuest::default());
    *guest.other_answer.lock().unwrap() = "nvapi restored\r\n".into();
    context.agent = guest.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    task.machine.nvapi_wrapper_off = true;
    place_nvapi_wrapper(&mut task).unwrap();
    assert_eq!(task.error, "");
    assert!(guest.files.lock().unwrap().is_empty(), "the wrapper isn't sent");
    let requests = guest.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("HostDriverStore") && requests[0].contains("Copy-Item"));
}

#[test]
fn nvidias_nvapi_that_does_not_go_back_is_said() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    let guest = Arc::new(FilesGuest::default());
    *guest.other_answer.lock().unwrap() = "FAILED nvapi: in use\r\n".into();
    context.agent = guest.clone();
    let host = RecordingHost::default();
    let mut task = placing_task(&context, &host);
    task.machine.nvapi_wrapper_off = true;
    place_nvapi_wrapper(&mut task).unwrap();
    assert!(task.error.contains("NVAPI wrapper may still be there"));
}

#[test]
fn with_no_wrapper_in_the_program_the_guest_is_not_asked_about_it() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    let guest = Arc::new(FilesGuest::default());
    context.agent = guest.clone();
    let host = RecordingHost::default();
    place_nvapi_wrapper(&mut placing_task(&context, &host)).unwrap();
    assert!(guest.requests.lock().unwrap().is_empty());
}

#[test]
fn with_no_card_known_the_guest_is_not_asked() {
    let scratch = Scratch::new();
    let mut context = plain_task_context(&scratch);
    let agent = Arc::new(ScriptedAgent::answering(&[]));
    context.agent = agent.clone();
    let host = RecordingHost::default();
    place_driver_files(&mut placing_task(&context, &host)).unwrap();
    assert!(agent.requests.lock().unwrap().is_empty());
}

mod native {
    use super::*;
    use crate::machine::{Drive, Kind};
    use crate::plugins::{Enabling, NvidiaControls, disable, enable, install, remove, set_setting};
    use crate::settings::driver_folder;
    use sha2::{Digest, Sha256};

    const MANIFEST: &str = include_str!("../../../../plugins/Windows/nvidia-api/plugin.toml");
    const ID: &str = "nvidia-api";
    const KEY: &str = "native_nvapi";

    fn native_nvapi(context: &Context, machine: &crate::machine::Machine) -> bool {
        NvidiaControls::read(context, machine).unwrap().native_nvapi
    }

    fn agree(task: &Task, scratch: &Scratch, manifest: &str) {
        let download = scratch.write("download/plugin.toml", manifest);
        let entry = install(task.context, download.parent().unwrap()).unwrap();
        assert_eq!(entry.manifest.id, ID);
        let Enabling::Asks { sha256, .. } = enable(task.context, &task.machine, ID, None).unwrap() else {
            panic!("the user must see the package first")
        };
        assert!(matches!(enable(task.context, &task.machine, ID, Some(&sha256)).unwrap(), Enabling::Done));
    }

    fn displays(scratch: &Scratch, answers: &[&str]) -> (Context, Arc<ScriptedAgent>) {
        use crate::setup::cards::stand_in::{NAMES, fake_pci};
        let mut context = plain_task_context(scratch);
        context.pci_devices = scratch.path("pci");
        context.pci_names = scratch.write("pci.ids", NAMES);
        fake_pci(scratch, "0000:01:00.0", 0x2B85, "0x10de", "0x030000");
        fake_pci(scratch, "0000:03:00.0", 0x2704, "0x10de", "0x030000");
        scratch.write(
            "program/guest/display-name.ps1",
            include_str!("../../../../guest/windows/display-name.ps1"),
        );
        let agent = Arc::new(ScriptedAgent::answering(answers));
        context.agent = agent.clone();
        (context, agent)
    }

    #[test]
    fn a_cold_start_checks_and_launches_the_override_and_recovers_after_a_failed_boot() {
        let scratch = Scratch::new();
        let (context, _) = displays(&scratch, &[]);
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        let card = serde_json::json!({"card": {"device": 0x2B85, "pci": "0000:01:00.0"}});
        fs::create_dir_all(driver_folder(&context)).unwrap();
        crate::settings::write_setup(&context, card.as_object().unwrap().clone()).unwrap();
        set_setting(&context, &task.machine, ID, "nvidia_adapter", "0000:03:00.0").unwrap();
        // The saved card disappears. Preflight must check the override, not the missing default.
        fs::remove_dir_all(context.pci_devices.join("0000:01:00.0")).unwrap();
        *host.start_failure.lock().unwrap() = Some(Failure::new("simulated launch failure"));
        let failure = start(&mut task).unwrap_err();
        assert_eq!(failure.0, "simulated launch failure");
        assert_eq!(task.machine.windows_card_address(), Some("0000:03:00.0"));
        assert!(host.plans.lock().unwrap()[0].temporary_nvidia_card);
        let saved = crate::machine::load(&context, &task.machine.id).unwrap();
        assert_eq!(saved.windows_card_address(), None);
        disable(&context, &saved, ID).unwrap();
        let retry = NvidiaControls::read(&context, &saved).unwrap().for_start(&saved);
        assert_eq!(retry.windows_card_address(), None);
    }

    const LABEL: &str = "display_model";
    const NAMED: &str = "kept Guesthouse Display";
    const RECORD: &str = "kept: GPU-PV label record\r\nkept Guesthouse Display";

    #[test]
    fn an_optional_host_model_is_separate_from_the_virtual_render_device_and_driver_name() {
        use crate::gpu_identity::{IdentityState, NVIDIA_RENDER, Shown, shown_identity, write_state};
        let scratch = Scratch::new();
        let (context, agent) =
            displays(&scratch, &[NAMED, NAMED, NAMED, "updated", RECORD, "updated", RECORD, "updated"]);
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        name_display(&mut task).unwrap(); // Off by default.
        set_setting(&context, &task.machine, ID, LABEL, "on").unwrap();
        assert!(!native_nvapi(&context, &task.machine));
        name_display(&mut task).unwrap(); // Waiting for the signed render package.
        let maker = IdentityState { shown: Shown::Maker, ..Default::default() };
        write_state(&context, &task.machine, &maker).unwrap();
        name_display(&mut task).unwrap();
        task.machine.use_windows_card(GpuMaker::Nvidia, "0000:03:00.0");
        name_display(&mut task).unwrap();
        remove(&context, ID).unwrap();
        name_display(&mut task).unwrap(); // A guest record survives even removal of the ZIP.
        let requests = agent.requests.lock().unwrap();
        assert_eq!(requests.len(), 8);
        assert!(requests[1].2.starts_with("$name = 'RDPUDD Chained DD'"));
        assert!(requests[2].2.starts_with("$name = 'Guesthouse Display'"));
        let label = &requests[3].2;
        assert!(label.starts_with("$label = 'NVIDIA GeForce RTX 5090 (GPU-PV display, host PCI 10DE:2B85)'"));
        assert!(label.contains("Root\\GuesthouseDisplay") && !label.contains("DriverDesc"));
        assert!(
            requests[5]
                .2
                .starts_with("$label = 'NVIDIA GeForce RTX 4080 (GPU-PV display, host PCI 10DE:2704)'")
        );
        assert!(requests[7].2.starts_with("$label = ''\n"));
        assert_eq!(shown_identity(&context, &task.machine), NVIDIA_RENDER);
        assert_eq!(NVIDIA_RENDER.windows_pattern(), r"PCI\VEN_10DE&DEV_2BFE*");
        assert_eq!(task.error, "");
    }

    #[test]
    fn display_recovery_respects_physical_drives_and_rejects_untrusted_model_text() {
        use crate::gpu_identity::{IdentityState, NVIDIA_RENDER, Shown, shown_identity, write_state};
        let scratch = Scratch::new();
        let (context, agent) =
            displays(&scratch, &[RECORD, RECORD, RECORD, NAMED, "FAILED display label: denied"]);
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        set_setting(&context, &task.machine, ID, LABEL, "on").unwrap();
        let maker = IdentityState { shown: Shown::Maker, ..Default::default() };
        write_state(&context, &task.machine, &maker).unwrap();
        task.machine.system_drive = Some(Drive::new("disk"));
        name_display(&mut task).unwrap();
        task.machine.system_drive = None;
        task.machine.installing = true;
        name_display(&mut task).unwrap();
        task.machine.installing = false;
        task.machine.use_windows_card(GpuMaker::Nvidia, "0000:09:00.0"); // No substitution.
        name_display(&mut task).unwrap();
        task.machine.use_windows_card(GpuMaker::Nvidia, "0000:03:00.0");
        fs::write(&context.pci_names, "\n10de  NVIDIA Corporation\n\t2704  bad [$unsafe] resort\n").unwrap();
        name_display(&mut task).unwrap();
        let requests = agent.requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        assert!(requests[4].2.starts_with("$label = 'NVIDIA (GPU-PV display, host PCI 10DE:2704)'"));
        assert!(!requests[4].2.contains("$unsafe"));
        assert_eq!(task.error, "", "a label failure is not a driver failure");
        assert_eq!(shown_identity(&context, &task.machine), NVIDIA_RENDER);
    }

    #[test]
    fn a_machine_must_opt_in_and_removing_the_package_leaves_the_saved_choice() {
        let scratch = Scratch::new();
        let context = plain_task_context(&scratch);
        let host = RecordingHost::default();
        let task = placing_task(&context, &host);
        let machine = &task.machine;
        agree(&task, &scratch, MANIFEST);
        assert!(!native_nvapi(&context, machine));
        set_setting(&context, machine, ID, KEY, "on").unwrap();
        assert!(native_nvapi(&context, machine));
        assert!(machine.nvapi_wrapper());
        let mut other = machine.clone();
        other.id = "other".into();
        assert!(!native_nvapi(&context, &other));
        let folder = context.paths.your_plugins().join(ID);
        fs::write(folder.join("changed"), "changed").unwrap();
        assert!(!native_nvapi(&context, machine));
        fs::remove_file(folder.join("changed")).unwrap();
        assert!(native_nvapi(&context, machine));
        disable(&context, machine, ID).unwrap();
        assert!(!native_nvapi(&context, machine));
        enable(&context, machine, ID, None).unwrap();
        assert!(native_nvapi(&context, machine));
        remove(&context, ID).unwrap();
        assert!(!native_nvapi(&context, machine));
        assert!(crate::machine::load(&context, &machine.id).unwrap().nvapi_wrapper());
    }

    #[test]
    fn the_plugin_applies_only_to_an_installed_windows_image_with_nvidia() {
        let scratch = Scratch::new();
        let context = plain_task_context(&scratch);
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        set_setting(&context, &task.machine, ID, KEY, "on").unwrap();
        let machine = &mut task.machine;
        machine.installing = true;
        assert!(!native_nvapi(&context, machine));
        machine.installing = false;
        machine.system_drive = Some(Drive::new("disk"));
        assert!(!native_nvapi(&context, machine));
        machine.system_drive = None;
        machine.kind = Kind::Plain;
        assert!(!native_nvapi(&context, machine));
        machine.kind = Kind::Windows;
        for maker in [GpuMaker::Intel, GpuMaker::Amd] {
            machine.use_windows_card(maker, "0000:05:00.0");
            assert!(!native_nvapi(&context, machine));
        }
        machine.use_windows_card(GpuMaker::Nvidia, "0000:06:00.0");
        assert!(native_nvapi(&context, machine));
    }

    #[test]
    fn a_changed_default_cannot_request_native_nvapi() {
        let scratch = Scratch::new();
        let context = plain_task_context(&scratch);
        let host = RecordingHost::default();
        let task = placing_task(&context, &host);
        agree(
            &task,
            &scratch,
            &MANIFEST.replace("nvidia_gpu_pv = 2", "").replace("default = false", "default = true"),
        );
        set_setting(&context, &task.machine, ID, KEY, "on").unwrap();
        assert!(!native_nvapi(&context, &task.machine));
    }

    #[test]
    fn a_missing_or_ambiguous_package_never_sends_a_replacement() {
        let scratch = Scratch::new();
        let mut context = plain_task_context(&scratch);
        with_driver_files(&scratch, &context);
        let folder = driver_folder(&context);
        let agent = Arc::new(ScriptedAgent::answering(&["", "to place 0", "", "to place 0"]));
        context.agent = agent.clone();
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        set_setting(&context, &task.machine, ID, KEY, "on").unwrap();
        place_files_for_maker(&mut task).unwrap();
        assert!(task.error.contains("Native NVAPI"));
        fs::write(folder.join("nvapi64.dll"), "one").unwrap();
        fs::write(folder.join("NVAPI64.dll"), "two").unwrap();
        task.error.clear();
        place_files_for_maker(&mut task).unwrap();
        assert!(task.error.contains("Native NVAPI"));
        let requests = agent.requests.lock().unwrap();
        assert_eq!(requests.len(), 4, "only the usual driver lists and checks");
        assert!(!requests.iter().any(|(_, _, script)| script.contains("Copy-Item")));
    }

    #[test]
    fn every_start_checks_the_current_package_and_turning_off_restores_the_wrapper() {
        let scratch = Scratch::new();
        let mut context = plain_task_context(&scratch);
        with_driver_files(&scratch, &context);
        let folder = driver_folder(&context);
        let inf = crate::setup::guest_files::stand_in::FILES_INF.replace("one.dll", "nvapi64.dll");
        fs::write(folder.join("nv_dispi.inf"), inf).unwrap();
        scratch.write("program/guest/nvapi64.dll", "wrapper");
        let agent = Arc::new(ScriptedAgent::answering(&[
            "",
            "to place 0",
            "nvapi restored",
            "",
            "to place 0",
            "FAILED nvapi: NVAPI source differs from the selected package",
            "",
            "to place 0",
            "nvapi kept",
        ]));
        context.agent = agent.clone();
        let host = RecordingHost::default();
        let mut task = placing_task(&context, &host);
        agree(&task, &scratch, MANIFEST);
        set_setting(&context, &task.machine, ID, KEY, "on").unwrap();
        for (i, payload) in ["first release", "new release"].into_iter().enumerate() {
            fs::write(folder.join("NvAPI64.DLL"), payload).unwrap();
            place_files_for_maker(&mut task).unwrap();
            let requests = agent.requests.lock().unwrap();
            assert!(!sent_list(&requests[i * 3].2).contains("nvapi64.dll"));
            let script = &requests[i * 3 + 2].2;
            let hash: String = Sha256::digest(payload).iter().map(|byte| format!("{byte:02X}")).collect();
            assert!(script.contains(&hash));
            assert!(script.find("$hash -ne $expected").unwrap() < script.find("Move-Item").unwrap());
            assert!(script.contains("Move-Item -LiteralPath $aside -Destination $t"));
            assert_eq!(task.error.is_empty(), i == 0);
            assert!(task.machine.nvapi_wrapper());
        }
        set_setting(&context, &task.machine, ID, KEY, "off").unwrap();
        place_files_for_maker(&mut task).unwrap();
        let requests = agent.requests.lock().unwrap();
        assert!(requests[8].2.contains(r"Program Files\Guesthouse\nvapi64.dll"));
    }
}
