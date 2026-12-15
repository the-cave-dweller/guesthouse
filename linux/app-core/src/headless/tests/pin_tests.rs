use super::*;
use crate::monitor::stand_in::RecordingMonitor;
use std::sync::Arc;

fn refused(context: &Context, words: &str) -> String {
    match said(context, words).1 {
        Err(Problem::Failed(failure)) => failure.0,
        other => panic!("{words:?} gave {other:?}"),
    }
}

/// A PC whose CPUs are made up, with none of its own, so that nothing here can reach them.
fn made_up_cpus(scratch: &Scratch) -> Context {
    let mut context = scratch_context(scratch);
    context.cpus = scratch.path("cpu");
    context.monitor = Arc::new(RecordingMonitor::answering(None));
    context
}

#[test]
fn the_words_after_pin_are_checked() {
    assert!(usage_of("pin").contains("pin needs a machine and where its vCPUs go."));
    assert!(usage_of("pin a").contains("pin needs a machine and where its vCPUs go."));
    assert!(usage_of("pin a b c").contains("pin takes only a machine and where its vCPUs go."));
    assert!(usage_of("pin a --now vcache").contains("pin has no option --now."));
    assert!(
        usage_of("pin a fast")
            .contains("pin moves vCPUs to vcache, other, all or CPUs such as 0-7,16-23, not fast.")
    );
    assert!(USAGE.contains("pin MACHINE vcache|other|all|CPUS"));
}

#[test]
fn a_machine_that_is_off_has_no_vcpus_to_move() {
    let scratch = Scratch::new();
    let context = made_up_cpus(&scratch);
    make(&context, "work", "Office PC", Kind::Windows);
    assert_eq!(refused(&context, "pin work vcache"), "Office PC is off, so it has no vCPUs to move.");
}

#[test]
fn a_running_machine_whose_qemu_does_not_say_is_left_as_it_is() {
    let scratch = Scratch::new();
    let context = made_up_cpus(&scratch);
    let work = make(&context, "work", "Office PC", Kind::Windows);
    running(&context, &work, 40);
    let said = refused(&context, "pin work all");
    assert_eq!(said, format!("The vCPUs of Office PC were not moved: {}.", crate::vcpu_pin::NO_THREADS));
}
