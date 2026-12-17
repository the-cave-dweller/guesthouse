//! Read the signed-in user's notification feed off the layout and input threads.
//! No prompt for access. Only a Windows pin-consent toast can be dismissed.
use super::{
    link::{answer, js},
    state::Link,
};
use std::{
    sync::{Arc, OnceLock, mpsc},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    UI::Notifications::{
        Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result,
};

const PIN: &str = "Windows.SystemToast.PinConsent";
const TICKS: i64 = 10_000_000;
fn clock() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    11644473600 * TICKS + (elapsed.as_nanos() / 100) as i64
}

fn default_prompt(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "default app",
        "default browser",
        "default program",
        "aplicación predeterminada",
        "navegador predeterminado",
        "programa predeterminado",
        "como predeterminad",
    ]
    .iter()
    .any(|word| t.contains(word))
}

fn same_pin(origin: &str, stamp: i64, requested: i64) -> bool {
    origin == PIN && stamp == requested && stamp > 0
}

fn encode(notice: &UserNotification, after: i64, other: bool, now: i64) -> Result<Option<String>> {
    let created = notice.CreationTime()?.UniversalTime;
    if created <= 0 || (after > 0 && created <= after) || created < now - 86400 * TICKS {
        return Ok(None);
    }
    let app = notice.AppInfo()?;
    let pin = app.AppUserModelId()?.to_string() == PIN;
    // Never dump notification history on sign-in. A pending pin request can
    // predate the viewer and Windows retains it until it has been handled.
    if !pin && (after == 0 || created < now - 60 * TICKS) {
        return Ok(None);
    }
    let bindings = notice.Notification()?.Visual()?.Bindings()?;
    if bindings.Size()? == 0 {
        return Ok(None);
    }
    let text = bindings.GetAt(0)?.GetTextElements()?;
    let mut lines = Vec::new();
    for i in 0..text.Size()?.min(3) {
        let line: String = text.GetAt(i)?.Text()?.to_string().chars().take(320).collect();
        if !line.trim().is_empty() {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let kind = if pin {
        "pin"
    } else if lines.iter().any(|line| default_prompt(line)) {
        "defaults"
    } else if other {
        "message"
    } else {
        return Ok(None);
    };
    let id = notice.Id()?;
    let mut out = format!(r#"{{"id":{id},"created":{created},"kind":"{kind}","app":"#);
    js(&mut out, &app.DisplayInfo()?.DisplayName()?.to_string().chars().take(100).collect::<String>());
    out.push_str(",\"lines\":[");
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        js(&mut out, line);
    }
    out.push_str("]}");
    Ok(Some(out))
}

pub(super) enum Operation {
    Read { after: i64, other: bool },
    Dismiss { id: u32, created: i64 },
}
fn run(link: &Link, n: i64, op: Operation) -> Result<()> {
    let listener = Listener::Current()?;
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        answer(link, n, false, "Notification access unavailable");
        return Ok(());
    }
    match op {
        Operation::Read { after, other } => {
            let now = clock();
            let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
            let mut records = Vec::new();
            for i in 0..list.Size()?.min(256) {
                if let Ok(Some(entry)) = list.GetAt(i).and_then(|v| encode(&v, after, other, now)) {
                    records.push(entry);
                    if records.len() == 16 {
                        break;
                    }
                }
            }
            link.send(format!(
                r#"{{"t":"answer","re":{n},"ok":true,"notices":[{now},[{}]]}}"#,
                records.join(",")
            ));
        }
        Operation::Dismiss { id, created } => {
            let item = listener.GetNotification(id)?;
            let valid = item.Id()? == id
                && same_pin(
                    &item.AppInfo()?.AppUserModelId()?.to_string(),
                    item.CreationTime()?.UniversalTime,
                    created,
                );
            if valid && !link.is_closed() {
                listener.RemoveNotification(id)?;
                answer(link, n, true, "");
            } else {
                answer(link, n, false, "Pin request changed");
            }
        }
    }
    Ok(())
}

pub(super) fn request(link: &Arc<Link>, n: i64, op: Operation) {
    type Task = (Arc<Link>, i64, Operation);
    static WORKER: OnceLock<mpsc::SyncSender<Task>> = OnceLock::new();
    let sender = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Task>(1);
        std::thread::spawn(move || {
            // SAFETY: a fresh worker owns all its WinRT objects until uninitialization.
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            for (link, n, op) in rx {
                if !link.is_closed() && run(&link, n, op).is_err() {
                    answer(&link, n, false, "Notification service unavailable");
                }
            }
            // SAFETY: balances the successful initialization on this thread.
            unsafe { RoUninitialize() };
        });
        tx
    });
    if sender.try_send((link.clone(), n, op)).is_err() {
        answer(link, n, false, "Notification service busy");
    }
}

#[test]
fn pin_consent_requires_exact_windows_origin_and_creation_time() {
    assert!(same_pin(PIN, 321, 321));
    assert!(!same_pin(PIN, 320, 321));
    assert!(!same_pin("Windows.SystemToast.Explorer", 321, 321));
    assert!(!same_pin("Windows.SystemToast.PinConsent.fake", 321, 321));
    assert!(default_prompt("¿Establecer como navegador predeterminado?"));
    assert!(default_prompt("Set as default browser"));
    assert!(!default_prompt("Default audio endpoint"));
}
