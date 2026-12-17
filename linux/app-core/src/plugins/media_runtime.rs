//! Optional paired QEMU for an approved media provider. Only the installed
//! release chooses executable bytes. A ZIP supplies data, never a command.
use super::machine::agreed_matching;
use crate::{
    context::Context,
    machine::{Kind, Machine},
};
use guesthouse_plugins_core::Capability;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const BASE: &str = "qemu/build/qemu-system-x86_64";
const TRUST: &str = "qemu/build/virtual-media.sha256";
const IMAGE: &str = "runtime/virtual-media.bin";
const LIMIT: u64 = 128 << 20;

pub(crate) fn media_path(context: &Context) -> PathBuf {
    context.paths.helper("qemu/build/qemu-system-x86_64-media")
}

fn regular(path: &Path, limit: u64) -> Option<File> {
    let file =
        OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()?;
    let info = file.metadata().ok()?;
    (info.is_file() && info.len() > 0 && info.len() <= limit).then_some(file)
}

fn digest(file: &File) -> Option<String> {
    let mut hash = Sha256::new();
    let mut input = file.take(LIMIT + 1);
    let mut block = [0; 32768];
    loop {
        let n = input.read(&mut block).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    (input.limit() > 0).then(|| hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn pair(context: &Context) -> Option<(String, String)> {
    if context.paths.qemu != context.paths.helper(BASE) {
        return None;
    }
    let mut text = String::new();
    regular(&context.paths.helper(TRUST), 160)?.take(161).read_to_string(&mut text).ok()?;
    let (base, image) = text.trim().split_once(' ')?;
    if [base, image].iter().any(|s| s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()))
        || base == image
    {
        return None;
    }
    Some((base.into(), image.into()))
}

pub(crate) fn paired_media(context: &Context) -> bool {
    pair(context).is_some()
}

// Keep the sibling in the same directory as $ORIGIN/lib and the render
// server. The existing jail, firmware and library paths then apply unchanged.
fn materialize(target: &Path, source: File, expected: &str) -> Option<()> {
    if let Some(file) = regular(target, LIMIT)
        && file.metadata().ok()?.permissions().mode() & 0o7777 == 0o700
        && digest(&file)? == expected
    {
        return (digest(&source)? == expected).then_some(());
    }
    let mut temp = tempfile::NamedTempFile::new_in(target.parent()?).ok()?;
    if io::copy(&mut source.take(LIMIT + 1), &mut temp).ok()? > LIMIT {
        return None;
    }
    // Verify the exact private copy, including when the ZIP was updated
    // between the approval check and the copy. Publish only a complete file.
    if digest(&temp.reopen().ok()?)? != expected {
        return None;
    }
    temp.as_file().set_permissions(Permissions::from_mode(0o700)).ok()?;
    temp.persist(target).ok()?;
    Some(())
}

pub(crate) fn media_runtime(context: &Context, machine: &Machine) -> Option<PathBuf> {
    if machine.kind != Kind::Windows {
        return None;
    }
    let (base, expected) = pair(context)?;
    let media = Capability::VirtualMedia;
    let providers = agreed_matching(context, machine, |manifest| manifest.capabilities().contains(&media));
    let target = media_path(context);
    for provider in providers {
        if !provider.granted.contains(&media) {
            continue;
        }
        let image = provider.entry.folder.join(IMAGE);
        let Some(file) = regular(&image, LIMIT) else { continue };
        if digest(&regular(&context.paths.qemu, LIMIT)?)? != base {
            return None;
        }
        if materialize(&target, file, &expected).is_some() {
            return Some(target);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        processes::{qemu_pid, stand_in::fake_process},
        testing::{Scratch, scratch_context},
    };
    use guesthouse_plugins_core::{MachinePlugins, folder_sha256};
    use std::fs;

    const MANIFEST: &str = "api = 1\nid = \"provider\"\nname = \"Provider\"\nversion = \"1.0.0\"\ntarget = \"windows\"\nrun = \"external\"\ncapabilities = [\"virtual-media\"]\n";

    fn setup(scratch: &Scratch) -> (Context, Machine) {
        let mut context = scratch_context(scratch);
        context.paths.qemu = scratch.program(&format!("program/{BASE}"), "base");
        let machine = Machine::new("win", "Windows", "/d/win.qcow2", "/v");
        fs::create_dir_all(machine.folder(&context)).unwrap();
        let data = scratch.write(&format!("download/{IMAGE}"), "extension");
        scratch.write("download/plugin.toml", MANIFEST);
        let base = digest(&File::open(&context.paths.qemu).unwrap()).unwrap();
        let other = digest(&File::open(data).unwrap()).unwrap();
        scratch.write(&format!("program/{TRUST}"), format!("{base} {other}\n"));
        (context, machine)
    }

    fn install(context: &Context, machine: &Machine, scratch: &Scratch) {
        let entry = crate::plugins::install(context, &scratch.path("download")).unwrap();
        let mut record = MachinePlugins::read(&machine.folder(context));
        record.agree(&entry.manifest, &folder_sha256(&entry.folder).unwrap());
        record.write(&machine.folder(context)).unwrap();
    }

    #[test]
    fn selects_only_for_the_approved_machine_and_tracks_the_live_process_after_disable() {
        let scratch = Scratch::new();
        let (context, machine) = setup(&scratch);
        assert!(paired_media(&context));
        assert!(media_runtime(&context, &machine).is_none());
        install(&context, &machine, &scratch);
        let target = media_runtime(&context, &machine).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"extension");
        assert_eq!(fs::read(&context.paths.qemu).unwrap(), b"base");
        let other = Machine::new("other", "Other", "/d/other.qcow2", "/v");
        assert!(media_runtime(&context, &other).is_none());
        let monitor = format!("unix:{}/qmp.sock,server=on", context.run_folder(None).display());
        fake_process(&context, 4100, &[target.to_str().unwrap(), "-qmp", &monitor], &[], "");
        let mut record = MachinePlugins::read(&machine.folder(&context));
        record.plugins.get_mut("provider").unwrap().enabled = false;
        record.write(&machine.folder(&context)).unwrap();
        assert!(media_runtime(&context, &machine).is_none());
        assert_eq!(qemu_pid(&context, None), Some(4100));
    }

    #[test]
    fn rejects_foreign_images_even_with_user_approval_and_leaves_custom_qemu_alone() {
        let scratch = Scratch::new();
        let (mut context, machine) = setup(&scratch);
        scratch.write(&format!("download/{IMAGE}"), "mismatched");
        install(&context, &machine, &scratch);
        assert!(media_runtime(&context, &machine).is_none());
        assert!(!media_path(&context).exists());
        scratch.write(&format!("download/{IMAGE}"), "extension");
        install(&context, &machine, &scratch);
        let original = context.paths.qemu.clone();
        context.paths.qemu = scratch.program("custom", "base");
        assert!(media_runtime(&context, &machine).is_none());
        context.paths.qemu = original;
        fs::write(&context.paths.qemu, "updated").unwrap();
        assert!(media_runtime(&context, &machine).is_none());
        assert!(!media_path(&context).exists());
    }

    #[test]
    fn never_follows_cached_links_or_reuses_an_unapproved_package() {
        let scratch = Scratch::new();
        let (context, machine) = setup(&scratch);
        install(&context, &machine, &scratch);
        let target = media_path(&context);
        std::os::unix::fs::symlink(&context.paths.qemu, &target).unwrap();
        assert_eq!(media_runtime(&context, &machine), Some(target.clone()));
        assert!(!target.is_symlink());
        assert_eq!(fs::read(&context.paths.qemu).unwrap(), b"base");
        fs::write(&target, "changed").unwrap();
        assert!(media_runtime(&context, &machine).is_some());
        assert_eq!(fs::read(target).unwrap(), b"extension");
        fs::write(context.paths.your_plugins().join("provider").join(IMAGE), "changed").unwrap();
        assert!(media_runtime(&context, &machine).is_none());
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a paired Linux release and ZIP, no VM or physical devices"]
fn virtual_media_release_install() {
    use crate::testing::{Scratch, scratch_context};
    use guesthouse_plugins_core::{MachinePlugins, folder_sha256};
    use std::fs;
    use std::process::Command;

    let scratch = Scratch::new();
    let mut context = scratch_context(&scratch);
    let release = PathBuf::from(std::env::var_os("GUESTHOUSE_TEST_PROGRAM").unwrap());
    let zip = PathBuf::from(std::env::var_os("GUESTHOUSE_TEST_USB_ZIP").unwrap());
    let machine = Machine::new("win", "Windows", "/d/win.qcow2", "/v");
    fs::create_dir_all(machine.folder(&context)).unwrap();
    context.paths.qemu = context.paths.helper(BASE);
    let parent = context.paths.qemu.parent().unwrap();
    fs::create_dir_all(parent).unwrap();
    for file in [BASE, TRUST] {
        fs::copy(release.join(file), context.paths.helper(file)).unwrap();
    }
    std::os::unix::fs::symlink(release.join("qemu/build/lib"), parent.join("lib")).unwrap();
    let installed = crate::plugins::install(&context, &zip).unwrap();
    let plan = || crate::actions::plan_for(&context, &machine, crate::vm_args::Boot::Gpu);
    assert_eq!(plan().qemu, context.paths.qemu);
    let mut record = MachinePlugins::read(&machine.folder(&context));
    record.agree(&installed.manifest, &folder_sha256(&installed.folder).unwrap());
    record.write(&machine.folder(&context)).unwrap();
    let enabled = plan();
    assert_eq!(enabled.qemu, media_path(&context));
    assert!(!enabled.qemu_arguments().iter().any(|s| s.contains("guesthouse-usb-")));
    let models = |path: &Path| {
        let result =
            Command::new(path).args(["-no-user-config", "-nodefaults", "-device", "help"]).output().unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    let extended = models(&enabled.qemu);
    record.take_off(&installed.manifest);
    record.write(&machine.folder(&context)).unwrap();
    assert_eq!(plan().qemu, context.paths.qemu);
    let original = models(&context.paths.qemu);
    for model in ["guesthouse-usb-mic", "guesthouse-usb-camera"] {
        assert!(extended.contains(model));
        assert!(!original.contains(model));
    }
    assert_eq!(fs::read(release.join(BASE)).unwrap(), fs::read(&context.paths.qemu).unwrap());
}
