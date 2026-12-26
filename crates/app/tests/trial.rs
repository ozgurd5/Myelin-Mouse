//! The trial on the real mouse of whoever starts it. It changes the mouse and puts it back, so it is started only by
//! `tools\check.ps1 -Hardware`, never with the other tests, and does nothing without being told so by that script.
//!
//! `care.rs` rehearses the same on the recorded mouse, at every check.
#[cfg(feature = "recorded")]
compile_error!("the trial is for the real mouse: build it with `dev-faults` alone; care.rs is for the recorded one");

mod common;

#[cfg(not(feature = "recorded"))]
fn main() -> std::process::ExitCode {
    use std::io::Write as _;
    use std::process::ExitCode;

    let mut out = std::io::stderr();
    if std::env::var("MYELIN_TRIAL").as_deref() != Ok("on the real mouse") {
        let _ = writeln!(out, "This changes the mouse. Start it with: tools\\check.ps1 -Hardware");
        return ExitCode::FAILURE;
    }
    common::hidden();
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("backup-{}", std::process::id()));
    let patience = std::time::Duration::from_secs(60);
    let home = common::Home::new();
    let say = |words: &str| drop(writeln!(std::io::stderr(), "{words}"));
    let hand = |hand: common::trial::Hand| {
        say(hand.words());
        if hand == common::trial::Hand::MoveThenLetLie {
            std::thread::sleep(std::time::Duration::from_secs(8));
        }
    };
    let with_hands = std::env::var_os("MYELIN_TRIAL_HANDS").is_some();
    // `on` holds the part without hands to its own limit.
    let mut longest = common::trial::BY_ITSELF;
    if with_hands {
        longest += common::trial::WITH_HANDS;
    }
    let trial = || {
        let app = common::App::on_the_real_mouse(&home, longest);
        common::trial::on(&app, &|step| say(&format!("  {step}")), with_hands.then_some(&hand));
    };
    // Why it failed is told below, without what the page says about the mouse.
    std::panic::set_hook(Box::new(|failed| {
        if let Some(at) = failed.location() {
            let _ = writeln!(std::io::stderr(), "failed at {}:{}", at.file(), at.line());
        }
    }));
    match common::care::with_care(&mut *myelin_host::connect::attached(), &folder, patience, say, trial) {
        Ok(()) => {
            let _ = writeln!(out, "The mouse is as it was.");
            ExitCode::SUCCESS
        }
        Err(faults) => {
            for fault in faults {
                let _ = writeln!(out, "{}", common::trial::without_serial(&fault));
            }
            ExitCode::FAILURE
        }
    }
}
