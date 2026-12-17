//! Optional desktop operations for an existing interactive App Windows session.
//! Only fixed scripts are embedded. All dynamic data is a JSON value.
use guesthouse_app_core::app_windows::{Request, connect_side, is_on, modes};
use guesthouse_app_core::context::Context;
use guesthouse_app_core::machine::load;
use guesthouse_app_core::slots;
use guesthouse_app_core::tasks::status;
use guesthouse_app_core::text::base64_encode;
use serde_json::json;
use std::io::Read;
use std::sync::Arc;

fn script_text(script: &str, data: serde_json::Value) -> String {
    // Encode the data separately from the script. A path can contain a
    // quote or a dollar sign and must survive PowerShell parsing literally.
    let input = base64_encode(data.to_string().as_bytes());
    format!(
        "$ErrorActionPreference = 'Stop'\n$data = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{input}')) | ConvertFrom-Json\n{script}"
    )
}

// The session helper creates PowerShell with CREATE_NO_WINDOW. Launching it as an
// app and hiding it afterwards briefly exposes a console to the desktop viewer.
// Carry only base64 JSON on stdin to keep file names out of the command and
// leave space for the association helper even on large, multilingual desktops.
fn session_request(
    script: &str,
    data: &serde_json::Value,
    seconds: u64,
    expected: &str,
) -> Result<String, String> {
    let command = format!(
        "$ErrorActionPreference = 'Stop'\n$data = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::ReadLine())) | ConvertFrom-Json\n{script}"
    );
    if command.encode_utf16().count() > 11000 {
        return Err("Session command too large".into());
    }
    let user = base64_encode(command.as_bytes());
    let input = base64_encode(data.to_string().as_bytes());
    Ok(format!(
        r#"
$ErrorActionPreference = 'Stop'
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$script = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{user}'))
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($script))
$run = Send-SessionWork 'run' 'console' '{seconds}000' "-NoProfile -NonInteractive -EncodedCommand $encoded" '{input}' ({seconds}000 + $SessionWaitMs)
if ($run.Ran -and $run.Code -eq 0 -and (!'{expected}' -or $run.Output.Trim() -eq '{expected}')) {{ 'session complete' }}
"#
    ))
}

fn read_request(op: &str) -> Result<serde_json::Value, String> {
    let mut payload = String::new();
    std::io::stdin().take(16385).read_to_string(&mut payload).map_err(|e| e.to_string())?;
    if payload.len() > 16384 {
        return Err("request too large".into());
    }
    if op == "default-settings" && payload.is_empty() {
        payload.push_str("{}");
    }
    serde_json::from_str(&payload).map_err(|e| e.to_string())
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
    if matches!(op.as_str(), "tray" | "tray-click") {
        // The session agent authenticates this request independently. Don't
        // start a viewer helper or wait for a layout when a modal menu is
        // holding focus. Keep the same App Windows and screen-mode guards.
        if modes::screen_open(&context, slot.unwrap_or(context.slot)).unwrap_or(true) {
            return Err(modes::screen_open_text(&machine));
        }
        let mut data = read_request(&op)?;
        let refresh = op == "tray" && data["background"] == true;
        if refresh {
            // Polls are expendable. Let the normal agent own locking and
            // authentication, but don't enqueue a poll behind another user.
            let path = context.run_folder(slot).join("agent.lock");
            if let Ok(lock) = std::fs::File::open(path)
                && matches!(lock.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
            {
                println!("tray-busy");
                return Ok(());
            }
        }
        if op == "tray" {
            data = json!({});
        } else if !data["activate"].is_string() || !data["name"].is_string() {
            return Err("Missing tray target".into());
        }
        // Only the compiled-in program is interpreted. Untrusted JSON
        // travels as a separate line on stdin. Never log menu contents.
        let source = base64_encode(if op == "tray" {
            include_bytes!("tray-list.ps1.gz").as_slice()
        } else {
            include_bytes!("tray.ps1.gz").as_slice()
        });
        let args = base64_encode(data.to_string().as_bytes());
        // Keep a background inventory bounded even when the broker is busy.
        let (run_ms, within_ms, timeout) = if refresh { (1500, 1900, 4) } else { (6500, 8000, 11) };
        let probe = format!(r#"
$ErrorActionPreference = 'Stop'
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$cmd = @'
$ErrorActionPreference="Stop"
try {{
    $compressed=[IO.MemoryStream]::new([Convert]::FromBase64String([Console]::ReadLine()))
    $gzip=[IO.Compression.GZipStream]::new($compressed,[IO.Compression.CompressionMode]::Decompress)
    $reader=[IO.StreamReader]::new($gzip,[Text.Encoding]::UTF8)
    try {{ $source=$reader.ReadToEnd() }} finally {{ $reader.Dispose() }}
    $data=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::ReadLine())) | ConvertFrom-Json
    $reply=& ([ScriptBlock]::Create($source))
    $reply
}} catch {{ "tray-error:script" }}
'@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
$content = '{source}' + "`n" + '{args}'
$watch = [Diagnostics.Stopwatch]::StartNew()
$r = Send-SessionWork 'run' 'console' '{run_ms}' "-NoProfile -NonInteractive -EncodedCommand $encoded" $content {within_ms}
"tray-ms:$($watch.ElapsedMilliseconds)"
if (!$r.Ran) {{
    if ($r.MayHaveRun) {{ 'tray-error:session' }} else {{ 'tray-error:broker' }}
}} elseif ($r.Code -ne 0 -or !$r.Output) {{ 'tray-error:script' }}
else {{ $r.Output }}
"#);
        let started = std::time::Instant::now();
        let result = context.ask_guest(&machine, &probe, timeout, slot);
        let elapsed = started.elapsed().as_millis();
        let Some((header, body)) = result.trim().split_once('\n') else {
            return Err(format!("{op} transport unavailable after {elapsed} ms"));
        };
        let ms = header.trim().strip_prefix("tray-ms:").and_then(|n| n.parse::<u64>().ok())
            .ok_or("Invalid tray agent response")?;
        let response = body.trim();
        if response.is_empty() || response.len() > 65536 {
            return Err("Invalid tray reply size".into());
        }
        if std::env::var_os("GUESTHOUSE_TRAY_TIMING").is_some() {
            eprintln!("{op} total={elapsed}ms session={ms}ms");
        }
        println!("{response}");
        return Ok(());
    }
    let mut link = connect_side(&context, &machine, slot).map_err(|e| e.0)?;
    let result = (|| -> Result<(), String> {
        link.wait_ready().map_err(|e| e.0)?;
        let timing = &context.app_windows.timing;
        if op == "notices" || op == "notices-all" {
            // A single authenticated side connection. Never keep a PowerShell
            // process running or ask Windows for interactive permission.
            use std::io::Write;
            let mut seen = std::collections::VecDeque::new();
            let mut after = 0;
            loop {
                let reply = link
                    .client
                    .ask(
                        Request::Notices { after, other: op == "notices-all" },
                        std::time::Duration::from_secs(4),
                    )
                    .map_err(|e| e.to_string())?;
                let feed = reply.notices.filter(|_| reply.ok).ok_or("Notifications unavailable")?;
                let now = feed[0].as_i64().filter(|t| *t > 0).ok_or("Missing clock")?;
                let messages =
                    feed[1].as_array().filter(|list| list.len() <= 16).ok_or("Invalid notifications")?;
                for record in messages {
                    let Some(id) = record["id"].as_u64().and_then(|x| u32::try_from(x).ok()) else {
                        continue;
                    };
                    let Some(created) = record["created"].as_i64().filter(|x| *x > 0) else { continue };
                    if seen.contains(&(id, created)) {
                        continue;
                    }
                    if seen.len() >= 128 {
                        seen.pop_front();
                    }
                    seen.push_back((id, created));
                    println!("{record}");
                    std::io::stdout().flush().map_err(|e| e.to_string())?;
                    let mut confirmation = String::new();
                    if std::io::stdin().read_line(&mut confirmation).map_err(|e| e.to_string())? == 0 {
                        return Ok(());
                    }
                    if record["kind"] == "pin" && confirmation.trim() == format!("{id} {created}") {
                        let _ = link
                            .client
                            .ask(Request::DismissPin { id, created }, std::time::Duration::from_secs(3))
                            .map_err(|e| e.to_string())?;
                    }
                }
                // A short overlap covers delivery latency in the notification broker.
                after = now.saturating_sub(2 * 10_000_000);
                std::thread::sleep(std::time::Duration::from_millis(350));
            }
        }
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
            let mut rows: Vec<_> = answer
                .apps
                .ok_or("missing apps")?
                .into_iter()
                .filter(|a| !a.minor)
                .map(|a| json!({"id":a.id,"name":a.name,"target":a.target}))
                .collect();
            // Packaged apps often have no Start Menu shortcut. Check the
            // signed-in user's file handler, independently of the UI language.
            let probe = r#"
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$r = Invoke-SessionCommand -Seconds 4 -Command 'Get-AppxPackage -PackageTypeFilter Main | ForEach-Object { $_.PackageFamilyName }'
if ($r.Ran -and $r.Code -eq 0) { $r.Output }
"#;
            let packages = context.ask_guest(&machine, probe, 6, slot);
            for (family, app) in [
                ("Microsoft.ZuneMusic_8wekyb3d8bbwe", "mediaplayer.exe"),
                ("Microsoft.Windows.Photos_8wekyb3d8bbwe", "photos.exe"),
                ("Microsoft.ScreenSketch_8wekyb3d8bbwe", "snippingtool.exe"),
            ] {
                if packages.lines().any(|line| line.trim() == family) {
                    rows.push(json!({"target":app}));
                }
            }
            println!("{}", serde_json::Value::Array(rows));
            return Ok(());
        }
        let mut data = read_request(&op)?;
        let mut upload = None;
        let script = match op.as_str() {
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
                include_str!("end.ps1").to_owned()
            }
            "gpu" => {
                let enable=data["enable"].as_bool().ok_or("missing GPU choice")?;
                let catalogue=enable && data["catalogue"]==true;
                let mut programs=Vec::new();
                let mut remaining:usize=16384;
                if catalogue {
                    let res=link.client.ask(Request::Apps { icons: false },timing.apps_request).map_err(|e| e.to_string())?;
                    for app in res.apps.unwrap_or_default().into_iter().filter(|a| !a.minor) {
                        let n=app.target.len();
                        if n>0 && n<=remaining && programs.len()<256 {
                            remaining-=n;
                            programs.push(app.target);
                        }
                    }
                }
                let latest:serde_json::Value=serde_json::from_str(link.client.last_layout_line().unwrap_or("{}")).map_err(|e| e.to_string())?;
                let windows:Vec<_>=latest["cells"].as_array().into_iter().flatten()
                    .filter(|c| c["popup"]==false && c["pid"].as_u64().is_some_and(|id| id>0)
                        && c["exe"].as_str().is_some_and(|s| !s.is_empty() && s.len()<=260))
                    .take(64).map(|c|json!({"exe":c["exe"],"pid":c["pid"]})).collect();
                data=json!({"enable":enable,"catalogue":catalogue,"programs":programs,"windows":windows});
                include_str!("gpu.ps1").to_owned()
            }
            "default-settings" => "Start-Process 'ms-settings:defaultapps'".to_owned(),
            "theme" => include_str!("theme.ps1").to_owned(),
            "links" => concat!(include_str!("volume.ps1"), "\n", include_str!("links.ps1")).to_owned(),
            "personal" => concat!(include_str!("volume.ps1"), "\n", include_str!("personal.ps1")).to_owned(),
            "large" => {
                // A mount outlives its launcher. Start it without any capture
                // pipes and wait for the nonce reply on the verified share.
                let script = concat!(
                    "$token = $data.token\n",
                    include_str!("drive.ps1"),
                    "\n",
                    include_str!("large.ps1")
                );
                let remove = data["remove"].as_bool() == Some(true);
                let command = script_text(&format!("{}\n{script}", include_str!("volume.ps1")), data);
                let raw: Vec<_> = command.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let encoded = base64_encode(&raw);
                if encoded.len() > 30000 {
                    return Err("Drive request too large".into());
                }
                let run = if remove {
                    format!(
                        "$s = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('{encoded}'))\n$r = Invoke-SessionCommand -Command $s -Seconds 5\nif ($r.Ran -and $r.Code -eq 0) {{ 'done' }}"
                    )
                } else {
                    format!(
                        "$r = Send-SessionWork 'start' 'console' 'plasma-drive' '-NoProfile -NonInteractive -EncodedCommand {encoded}' '' 5000\nif ($r.Ran) {{ 'done' }}"
                    )
                };
                let request = format!(
                    "$ErrorActionPreference = 'Stop'\n. (Join-Path $env:ProgramFiles 'Guesthouse\\session.ps1')\n{run}"
                );
                if context.ask_guest(&machine, &request, 7, slot).trim() != "done" {
                    return Err("Windows drive helper unavailable".into());
                }
                return Ok(());
            }
            "drag" => concat!(include_str!("volume.ps1"), "\n", include_str!("drag.ps1")).to_owned(),
            "defaults" => {
                data["source"] = json!(include_str!("OpenInPlasma.cs"));
                include_str!("defaults.ps1").trim_start_matches('\u{feff}').to_owned()
            }
            "prefer" => include_str!("prefer.ps1").to_owned(),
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
                concat!(include_str!("volume.ps1"), "\n", include_str!("open.ps1"))
                    .replace(
                        "# include-drive",
                        if data["large"].is_string() { include_str!("drive.ps1") } else { "" },
                    )
                    .replace(
                        "# include-player",
                        if matches!(
                            data["app"].as_str(),
                            Some("mediaplayer.exe" | "photos.exe" | "snippingtool.exe")
                        ) {
                            include_str!("player.ps1")
                        } else {
                            ""
                        },
                    )
            }
            _ => return Err("unknown operation".into()),
        };
        let (seconds, expected) = match op.as_str() {
            "gpu" => (8,"gpu ready"),
            "defaults" => (10, "defaults ready"),
            "drag" => (3, ""),
            "open" => (12, ""),
            _ => (6, ""),
        };
        let request = session_request(&script, &data, seconds, expected);
        if !request
            .is_ok_and(|r| context.ask_guest(&machine, &r, seconds + 2, slot).trim() == "session complete")
        {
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
