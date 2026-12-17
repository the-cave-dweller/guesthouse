//! Versioned, host-owned NVIDIA controls. Only a consented, data-only manifest
//! can opt in. The ZIP supplies no command, environment, library or driver path.

use super::listing;
use crate::card_choice::{CardChoice, same_maker_choices};
use crate::context::Context;
use crate::failure::{Failure, Result};
use crate::gpu_maker::GpuMaker;
use crate::machine::Machine;
use crate::setup::cards::{Support, find_cards};
use guesthouse_plugins_core::{
    MachinePlugins, Manifest, NVIDIA_ADAPTER, Run, SAVED_ADAPTER, Scope, SettingKind, SettingValue,
    folder_sha256,
};

fn eligible(machine: &Machine) -> bool {
    machine.has_gpu() && machine.system_drive.is_none() && machine.windows_maker() == Some(GpuMaker::Nvidia)
}

/// Physical addresses are stable across changes to the default card or discovery order.
/// The normal hardware menu also shows placeholders for missing cards and Setup.
/// Neither placeholder is a valid target for a new selection.
pub fn nvidia_adapters(context: &Context, machine: &Machine) -> Vec<CardChoice> {
    if !eligible(machine) {
        return Vec::new();
    }
    let present = find_cards(context);
    same_maker_choices(context, machine)
        .into_iter()
        .filter(|choice| {
            choice.maker == GpuMaker::Nvidia
                && !choice.address.is_empty()
                && choice.device != 0
                && present.iter().any(|card| {
                    card.pci == choice.address
                        && card.device == choice.device
                        && card.support != Support::Unsupported
                })
        })
        .collect()
}

/// Accept exactly the address offered by the host. In particular an inherited
/// address or a manually edited settings file cannot name an arbitrary device.
pub(super) fn check_address(context: &Context, machine: &Machine, address: &str) -> Result<()> {
    if address == SAVED_ADAPTER
        || nvidia_adapters(context, machine).iter().any(|choice| choice.address == address)
    {
        return Ok(());
    }
    Err(Failure(format!(
        "The selected NVIDIA GPU is unavailable for this machine. Choose a listed GPU or {SAVED_ADAPTER} in Plugins."
    )))
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct NvidiaControls {
    pub native_nvapi: bool,
    report_board_ids: bool,
    pub display_model: Option<bool>,
    address: Option<String>,
}

impl NvidiaControls {
    /// Keep the pre-extension switches working for the original plugin only.
    /// No other legacy package acquires new behavior from an existing setting.
    fn declares(manifest: &Manifest, key: &str) -> bool {
        manifest.nvidia_gpu_pv.is_some()
            || (manifest.id == "nvidia-api"
                && matches!(key, "display_model" | "native_nvapi")
                && manifest.run() == Run::Nothing
                && manifest.capabilities.is_empty()
                && manifest.setting(key).is_some_and(|row| {
                    row.scope == Scope::Machine
                        && row.kind == SettingKind::Toggle
                        && row.default == SettingValue::Toggle(false)
                }))
    }

    /// Read once per start so an edit while Windows boots affects only its next start.
    /// Independent plugins may request the same GPU. Do not silently choose a winner.
    pub fn read(context: &Context, machine: &Machine) -> Result<Self> {
        if !eligible(machine) {
            return Ok(Self::default());
        }
        // On removal a previous display property can still need restoration.
        let mut controls = Self { display_model: Some(false), ..Self::default() };
        let record = MachinePlugins::read(&machine.folder(context));
        let mut shelf = None;
        for (id, agreed) in record.plugins.iter().filter(|(_, agreed)| agreed.enabled) {
            let enabled = |key: &str| agreed.settings.get(key) == Some(&SettingValue::Toggle(true));
            let selected = match agreed.settings.get(NVIDIA_ADAPTER) {
                Some(SettingValue::Text(address)) if address != SAVED_ADAPTER => Some(address),
                _ => None,
            };
            if !enabled("native_nvapi")
                && !enabled("display_model")
                && !enabled("report_board_ids")
                && selected.is_none()
            {
                continue;
            }
            let Some(entry) = shelf.get_or_insert_with(|| listing(context)).find(id) else { continue };
            let manifest = &entry.manifest;
            if manifest.nvidia_gpu_pv.is_none() && id != "nvidia-api" {
                continue;
            }
            if manifest.fits_guesthouse(env!("CARGO_PKG_VERSION")).is_err()
                || !folder_sha256(&entry.folder)
                    .is_ok_and(|hash| record.asks_again(manifest, &hash).is_none())
            {
                continue;
            }
            let declared = |key| manifest.setting(key).is_some() && Self::declares(manifest, key);
            controls.report_board_ids |= manifest.nvidia_gpu_pv == Some(2)
                && enabled("report_board_ids")
                && declared("report_board_ids");
            controls.native_nvapi |= enabled("native_nvapi") && declared("native_nvapi");
            if enabled("display_model") && declared("display_model") {
                controls.display_model = Some(true);
            }
            if let Some(address) = selected
                && declared(NVIDIA_ADAPTER)
            {
                if controls.address.as_ref().is_some_and(|prior| prior != address) {
                    return Err(Failure("Plugins selected different NVIDIA GPUs. Choose one GPU or reset the other selections to Machine setting.".into()));
                }
                check_address(context, machine, address)?;
                controls.address = Some(address.clone());
            }
        }
        Ok(controls)
    }

    pub fn overrides_card(&self) -> bool {
        self.address.is_some()
    }

    /// Build the boot plan and run all preflight checks against the very same card.
    /// Do not write this temporary machine back or alter Setup's card or VRAM cache.
    pub fn for_start(&self, saved: &Machine) -> Machine {
        let mut machine = saved.clone();
        machine.report_board_ids = self.report_board_ids;
        if let Some(address) = &self.address {
            machine.use_windows_card(GpuMaker::Nvidia, address);
        }
        machine
    }
}

/// A running VM keeps its actual card even when someone changes the next boot's
/// settings or removes the plugin. This note belongs to QEMU's lifetime and is
/// never consulted to decide what hardware to open on a future start.
const RUNNING_CARD: &str = "nvidia-gpu-pv.json";

pub(crate) fn note_nvidia_card(context: &Context, machine: &Machine, pid: u32) {
    if !eligible(machine) || machine.amd_gpu.is_empty() {
        return;
    }
    let Some(stat) = crate::process_stat::read(context, pid) else { return };
    let Some(tick) = guesthouse_jail::launch::start_time(&stat) else { return };
    let note = serde_json::json!([machine.id, pid, tick, machine.amd_gpu]);
    let file = context.notes_folder(None).join(RUNNING_CARD);
    if let Err(failure) = std::fs::write(file, note.to_string()) {
        let _ = crate::log::write_log(context, &format!("Could not record the running GPU: {failure}"));
    }
}

pub(crate) fn running_nvidia_card(context: &Context, machine: &Machine) -> Option<String> {
    if !eligible(machine) {
        return None;
    }
    crate::slots::all().find_map(|slot| {
        let path = context.notes_folder(Some(slot)).join(RUNNING_CARD);
        let note = std::fs::read(path).ok()?;
        let (id, pid, tick, address): (String, u32, u64, String) = serde_json::from_slice(&note).ok()?;
        if id != machine.id
            || address.len() != 12
            || !address.bytes().all(|ch| ch.is_ascii_hexdigit() || matches!(ch, b':' | b'.'))
        {
            return None;
        }
        let stat = crate::process_stat::read(context, pid)?;
        (!crate::process_stat::has_ended(Some(&stat))
            && guesthouse_jail::launch::start_time(&stat) == Some(tick))
        .then_some(address)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{Enabling, disable, enable, install, remove, set_setting};
    use crate::settings::{max_vram_gib_for, read_setup, write_setup};
    use crate::setup::cards::stand_in::{NAMES, fake_pci};
    use crate::testing::{Scratch, scratch_context};
    use guesthouse_plugins_core::NVIDIA_ADAPTER;

    const MANIFEST: &str = include_str!("../../../../plugins/Windows/nvidia-api/plugin.toml");
    const ID: &str = "nvidia-api";
    const FIRST: &str = "0000:01:00.0";
    const SECOND: &str = "0000:02:00.0";

    fn add(context: &Context, scratch: &Scratch, machine: &Machine, id: &str) {
        let file = scratch.write(&format!("{id}/plugin.toml"), MANIFEST.replace(ID, id));
        install(context, file.parent().unwrap()).unwrap();
        let Enabling::Asks { sha256, .. } = enable(context, machine, id, None).unwrap() else {
            panic!("expected explicit consent");
        };
        assert_eq!(enable(context, machine, id, Some(&sha256)).unwrap(), Enabling::Done);
    }

    fn host(scratch: &Scratch) -> (Context, Machine) {
        let mut context = scratch_context(scratch);
        context.pci_devices = scratch.path("pci");
        context.pci_names = scratch.write("pci.ids", NAMES);
        fake_pci(scratch, FIRST, 0x2684, "0x10de", "0x030000");
        fake_pci(scratch, SECOND, 0x2c02, "0x10de", "0x030000");
        fake_pci(scratch, "0000:03:00.0", 0x13c0, "0x1002", "0x030000");
        let fields = serde_json::json!({
            "card": {"pci": FIRST, "device": 0x2684},
            "card_memory_mib": 24576,
            "card_memories": {(FIRST): 24576, (SECOND): 16384}
        });
        write_setup(&context, fields.as_object().unwrap().clone()).unwrap();
        let machine = Machine::new("win", "Windows", "/disk", "/vars");
        machine.save(&context).unwrap();
        add(&context, scratch, &machine, ID);
        (context, machine)
    }

    #[test]
    fn other_plugins_can_request_board_ids_only_for_the_current_start() {
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        let id = "board-reader";
        add(&context, &scratch, &machine, id);
        let plan = || NvidiaControls::read(&context, &machine).unwrap().for_start(&machine);
        assert!(!plan().report_board_ids);
        set_setting(&context, &machine, id, "report_board_ids", "on").unwrap();
        let frozen = plan();
        assert!(frozen.report_board_ids);
        assert_eq!(serde_json::to_value(&frozen).unwrap(), serde_json::to_value(&machine).unwrap());
        set_setting(&context, &machine, id, "report_board_ids", "off").unwrap();
        assert!(!plan().report_board_ids);
        set_setting(&context, &machine, id, "report_board_ids", "on").unwrap();
        disable(&context, &machine, id).unwrap();
        assert!(!plan().report_board_ids);
        assert!(frozen.report_board_ids);
    }

    #[test]
    fn selection_is_validated_before_storage_and_again_at_start() {
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        let choices = nvidia_adapters(&context, &machine);
        assert_eq!(choices.iter().map(|item| item.address.as_str()).collect::<Vec<_>>(), [FIRST, SECOND]);
        let choose = |text| set_setting(&context, &machine, ID, NVIDIA_ADAPTER, text);
        for text in ["", "0000:03:00.0", "0000:09:00.0", "../bad", "0000:02:00.0 "] {
            assert!(choose(text).is_err());
        }
        assert!(!NvidiaControls::read(&context, &machine).unwrap().overrides_card());
        choose(SECOND).unwrap();
        std::fs::remove_dir_all(context.pci_devices.join(SECOND)).unwrap();
        assert!(NvidiaControls::read(&context, &machine).is_err());
        choose(SAVED_ADAPTER).unwrap();
        assert!(!NvidiaControls::read(&context, &machine).unwrap().overrides_card());
        let mut installing = machine.clone();
        installing.installing = true;
        assert!(nvidia_adapters(&context, &installing).is_empty());
        assert!(set_setting(&context, &installing, ID, NVIDIA_ADAPTER, FIRST).is_err());
    }

    #[test]
    fn the_boot_uses_a_single_card_without_writing_hardware_or_setup() {
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        let setup = read_setup(&context);
        let saved = std::fs::read(machine.folder(&context).join("machine.json")).unwrap();
        set_setting(&context, &machine, ID, NVIDIA_ADAPTER, SECOND).unwrap();
        set_setting(&context, &machine, ID, "display_model", "on").unwrap();
        let read = || NvidiaControls::read(&context, &machine).unwrap();
        let frozen = read();
        let active = frozen.for_start(&machine);
        assert_eq!(active.windows_card_address(), Some(SECOND));
        assert!(max_vram_gib_for(&context, &active) < max_vram_gib_for(&context, &machine));
        assert_eq!(active.windows_maker(), Some(GpuMaker::Nvidia));
        assert_eq!(frozen.display_model, Some(true));
        disable(&context, &machine, ID).unwrap();
        assert_eq!(read().for_start(&machine).windows_card_address(), None);
        assert_eq!(frozen.for_start(&machine).windows_card_address(), Some(SECOND));
        enable(&context, &machine, ID, None).unwrap();
        assert_eq!(read(), frozen);
        assert!(
            !NvidiaControls::read(&context, &Machine::new("other", "Other", "/d", "/v"))
                .unwrap()
                .overrides_card()
        );
        remove(&context, ID).unwrap();
        assert_eq!(read().for_start(&machine).windows_card_address(), None);
        assert_eq!(read_setup(&context), setup);
        assert_eq!(std::fs::read(machine.folder(&context).join("machine.json")).unwrap(), saved);
    }

    #[test]
    fn preflight_warns_about_the_experimental_card_selected_for_this_start() {
        use crate::setup::checks::machine_card_warning;
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        let other = "0000:04:00.0";
        fake_pci(&scratch, other, 0x2c05, "0x10de", "0x030000");
        assert!(machine_card_warning(&context, &machine).is_none());
        set_setting(&context, &machine, ID, NVIDIA_ADAPTER, other).unwrap();
        assert!(machine_card_warning(&context, &machine).is_some());
        disable(&context, &machine, ID).unwrap();
        assert!(machine_card_warning(&context, &machine).is_none());
    }

    #[test]
    fn a_running_guest_keeps_its_card_until_that_process_ends() {
        use crate::process_stat::stand_in::write_stat;
        use crate::screen_gpu::machine_card;
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        context.make_run_folder(None).unwrap();
        set_setting(&context, &machine, ID, NVIDIA_ADAPTER, SECOND).unwrap();
        let active = NvidiaControls::read(&context, &machine).unwrap().for_start(&machine);
        write_stat(&context, 123, 'R', 15);
        note_nvidia_card(&context, &active, 123);
        remove(&context, ID).unwrap();
        assert_eq!(machine_card(&context, &machine), SECOND);
        assert_eq!(
            crate::host_sensors::sensors_file(&context, &machine),
            guesthouse_sensors::snapshot_path_for(Some(SECOND))
        );
        write_stat(&context, 123, 'R', 16);
        assert_eq!(machine_card(&context, &machine), FIRST);
    }

    #[test]
    fn reusable_controls_never_pick_the_first_conflicting_plugin() {
        let scratch = Scratch::new();
        let (context, machine) = host(&scratch);
        let other = "another-card";
        add(&context, &scratch, &machine, other);
        set_setting(&context, &machine, other, NVIDIA_ADAPTER, SECOND).unwrap();
        set_setting(&context, &machine, ID, NVIDIA_ADAPTER, FIRST).unwrap();
        assert!(NvidiaControls::read(&context, &machine).is_err());
        disable(&context, &machine, ID).unwrap();
        assert_eq!(
            NvidiaControls::read(&context, &machine).unwrap().for_start(&machine).windows_card_address(),
            Some(SECOND)
        );
        std::fs::write(context.paths.your_plugins().join(other).join("changed"), "new").unwrap();
        assert!(!NvidiaControls::read(&context, &machine).unwrap().overrides_card());
    }
}
