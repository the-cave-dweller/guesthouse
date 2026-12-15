//! Optional desktop operations for an existing interactive App Windows session.
//! Only fixed scripts are embedded. All dynamic data is a JSON value.
use guesthouse_app_core::app_windows::{Launch, Request, connect_side, is_on};
use guesthouse_app_core::context::Context;
use guesthouse_app_core::machine::load;
use guesthouse_app_core::slots;
use guesthouse_app_core::tasks::status;
use guesthouse_app_core::text::base64_encode;
use serde_json::json;
use std::io::Read;
use std::sync::Arc;

fn action(script: &str, data: serde_json::Value) -> Result<Request, String> {
    // Encode the data separately from the script. A path can contain a
    // quote or a dollar sign and must survive PowerShell parsing literally.
    let input = base64_encode(data.to_string().as_bytes());
    let code = format!(
        "$ErrorActionPreference = 'Stop'\n$data = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{input}')) | ConvertFrom-Json\n{script}"
    );
    let raw: Vec<u8> = code.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let args =
        format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", base64_encode(&raw));
    if args.len() > 30000 {
        return Err("Windows command too large".into());
    }
    Ok(Request::Launch(Launch::Path {
        path: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
        args,
    }))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let id = args.next().ok_or("missing machine")?;
    if id.is_empty()
        || id.len() > 96
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err("invalid machine".into());
    }
    let op = args.next().ok_or("missing operation")?;
    let context = Arc::new(Context::from_process().map_err(|e| e.0)?);
    let machine = load(&context, &id).map_err(|e| e.0)?;
    if !is_on(&context, &machine) {
        return Err("App Windows is disabled".into());
    }
    let slot = Some(slots::number(status(&context, &machine).slot.ok_or("machine is off")?));
    let files = || {
        guesthouse_app_core::agent::files_helper(&context, &machine, slot)
            .filter(|f| f.answers())
            .ok_or("Guesthouse file transfer is unavailable")
    };
    if op == "check" {
        files()?;
        return Ok(());
    }
    let mut link = connect_side(&context, &machine, slot).map_err(|e| e.0)?;
    let result = (|| -> Result<(), String> {
        link.wait_ready().map_err(|e| e.0)?;
        let timing = &context.app_windows.timing;
        if op == "targets" {
            let latest: serde_json::Value =
                serde_json::from_str(link.client.last_layout_line().ok_or("no Windows layout")?)
                    .map_err(|e| e.to_string())?;
            let mut cells = latest["cells"].as_array().ok_or("missing windows")?.clone();
            for cell in &mut cells {
                let key = cell["app"]
                    .as_str()
                    .filter(|a| !a.is_empty())
                    .or_else(|| cell["exe"].as_str())
                    .ok_or("missing program")?;
                let app_id = guesthouse_app_core::app_windows::launcher::app_id(&machine, key);
                cell["desktop"] = json!(app_id);
            }
            println!("{}", serde_json::Value::Array(cells));
            return Ok(());
        }
        if op == "apps" {
            let answer = link
                .client
                .ask(Request::Apps { icons: false }, timing.apps_request)
                .map_err(|e| e.to_string())?;
            if !answer.ok {
                return Err("app catalogue unavailable".into());
            }
            let rows: Vec<_> = answer
                .apps
                .ok_or("missing apps")?
                .into_iter()
                .filter(|a| !a.minor)
                .map(|a| json!({"id":a.id,"name":a.name,"target":a.target}))
                .collect();
            println!("{}", serde_json::Value::Array(rows));
            return Ok(());
        }
        let mut payload = String::new();
        std::io::stdin().take(16385).read_to_string(&mut payload).map_err(|e| e.to_string())?;
        if payload.len() > 16384 {
            return Err("request too large".into());
        }
        let mut data: serde_json::Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
        let mut upload = None;
        let request = match op.as_str() {
            "close" | "end" => {
                let latest: serde_json::Value =
                    serde_json::from_str(link.client.last_layout_line().ok_or("no Windows layout")?)
                        .map_err(|e| e.to_string())?;
                let cells = latest["cells"].as_array().ok_or("missing windows")?;
                let ids = data["windows"].as_array().ok_or("missing selection")?;
                let pid = data["pid"].as_u64().filter(|p| *p > 0).ok_or("bad PID")?;
                let exe = data["exe"].as_str().filter(|e| !e.is_empty()).ok_or("bad name")?;
                if ids.is_empty()
                    || !ids.iter().all(|id| {
                        cells.iter().any(|cell| {
                            cell["popup"] == false
                                && cell["pid"] == pid
                                && cell["exe"] == exe
                                && cell["id"] == *id
                                && id.as_str().is_some_and(|s| s.parse::<u64>().is_ok())
                        })
                    })
                {
                    return Err("Windows selection changed".into());
                }
                data["force"] = json!(op == "end");
                action(include_str!("end.ps1"), data)?
            }
            "theme" => action(include_str!("theme.ps1"), data)?,
            "links" => action(include_str!("links.ps1"), data)?,
            "open" => {
                if let Some(path) = data["local"].as_str() {
                    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                    let meta = file.metadata().map_err(|e| e.to_string())?;
                    if !meta.is_file() {
                        return Err("expected a regular file".into());
                    }
                    let mut salt = [0u8; 16];
                    std::fs::File::open("/dev/urandom")
                        .and_then(|mut f| f.read_exact(&mut salt))
                        .map_err(|e| e.to_string())?;
                    let drop_id = format!("plasma{:032x}", u128::from_le_bytes(salt));
                    let name = data["name"].as_str().ok_or("missing name")?;
                    if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
                        return Err("bad filename".into());
                    }
                    let helper = files()?;
                    if let Err(e) = helper.put(&drop_id, name, &mut file, meta.len()) {
                        let _ = helper.cancel(&drop_id);
                        return Err(e.to_string());
                    }
                    data["drop"] = json!(drop_id);
                    data.as_object_mut().unwrap().remove("local");
                    upload = Some((helper, drop_id));
                }
                action(include_str!("open.ps1"), data)?
            }
            _ => return Err("unknown operation".into()),
        };
        let answer = link.client.ask(request, timing.request).map_err(|e| e.to_string())?;
        if !answer.ok {
            if let Some((helper, id)) = upload {
                let _ = helper.cancel(&id);
            }
            return Err("Windows could not start the desktop operation".into());
        }
        Ok(())
    })();
    link.end_if_started();
    result
}
