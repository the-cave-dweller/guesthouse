//! Display preferences are read at cold start, before a companion could run.
//! The setting is declarative. A ZIP cannot supply a command or a device argument.

use super::machine::agreed_matching;
use crate::context::Context;
use crate::machine::Machine;
use crate::screen::monitors::probe_monitors;
use guesthouse_plugins_core::{MACOS_RESOLUTION as KEY, Manifest, SettingValue};
use std::process::{Command, Stdio};

/// The display device accepts a size, including sizes outside the VGA presets.
/// Only hand QEMU a pair of decimal integers within the tested framebuffer budget.
fn size(width: u64, height: u64) -> Option<String> {
    ((1024..=3840).contains(&width) && (720..=2160).contains(&height)).then(|| format!("{width}x{height}"))
}

/// Preserve supported monitor modes exactly, including 1366 x 768. Larger
/// panels and rotated displays still use the primary screen's aspect ratio.
fn monitor_mode(width: u64, height: u64) -> Option<String> {
    if !(1..=65535).contains(&width) || !(1..=65535).contains(&height) {
        return None;
    }
    size(width, height).or_else(|| {
        // Keep the aspect ratio where possible. Align fitted BGRA rows to 64 bytes.
        let (w, h) = (width as f64, height as f64);
        let factor = 1_f64.max(1024. / w).max(720. / h).min(3840. / w).min(2160. / h);
        let fitted = ((w * factor / 16.).round() as u64).clamp(64, 240) * 16;
        let height = ((h / w * fitted as f64 / 2.).round() as u64).clamp(360, 1080) * 2;
        size(fitted, height)
    })
}

/// Plasma can place the primary monitor to either side of the desktop origin.
/// The active mode gives physical pixels even at fractional desktop scales.
fn plasma_size(bytes: &[u8], logical: bool) -> Option<String> {
    let data: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let output = data["outputs"]
        .as_array()?
        .iter()
        .filter(|o| o["enabled"] == true && o["connected"] != false)
        .min_by_key(|o| o["priority"].as_u64().filter(|p| *p > 0).unwrap_or(u64::MAX))?;
    let mode = output["modes"]
        .as_array()?
        .iter()
        .find(|m| !m["id"].is_null() && m["id"] == output["currentModeId"])?;
    let mut width = mode["size"]["width"].as_u64()?;
    let mut height = mode["size"]["height"].as_u64()?;
    if matches!(output["rotation"].as_u64(), Some(2 | 8)) {
        std::mem::swap(&mut width, &mut height);
    }
    if logical {
        let scale = output["scale"].as_f64().filter(|s| *s > 0.0)?;
        width = (width as f64 / scale).round() as u64;
        height = (height as f64 / scale).round() as u64;
    }
    monitor_mode(width, height)
}

fn host_size(context: &Context, logical: bool) -> Option<String> {
    // A missing desktop service must not hold up a VM indefinitely.
    if let Ok(output) = Command::new("timeout")
        .args(["-k", "1", "2", "kscreen-doctor", "-j"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        && output.status.success()
        && let Some(mode) = plasma_size(&output.stdout, logical)
    {
        return Some(mode);
    }
    // Other desktops can report only the Wayland or X11 desktop geometry.
    let monitors = probe_monitors(context);
    let output = monitors.iter().find(|m| (m.x, m.y) == (0, 0)).or_else(|| monitors.first())?;
    monitor_mode(output.width.try_into().ok()?, output.height.try_into().ok()?)
}

pub(crate) fn macos_resolution(context: &Context, machine: &Machine) -> Option<String> {
    if !machine.macos() || machine.installing {
        return None;
    }
    let mut modes =
        agreed_matching(context, machine, Manifest::controls_macos_display).into_iter().filter_map(|run| {
            let row = run.entry.manifest.setting(KEY)?;
            let SettingValue::Text(value) = run.settings.get(KEY)? else { return None };
            (value != "Guesthouse setting" && row.choices.contains(value)).then(|| value.clone())
        });
    let mode = modes.next()?;
    // Conflicting requests must not depend on plugin installation order.
    if modes.any(|other| other != mode) {
        return None;
    }
    match mode.as_str() {
        "Match monitor" => host_size(context, false),
        "Match desktop" => host_size(context, true),
        _ => {
            let (w, h) = mode.split_once('x')?;
            size(w.parse().ok()?, h.parse().ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_and_rotated_panels_keep_their_shape_inside_the_console_budget() {
        assert_eq!(monitor_mode(5120, 1440).as_deref(), Some("3840x1080"));
        assert_eq!(monitor_mode(5120, 2880).as_deref(), Some("3840x2160"));
        assert_eq!(monitor_mode(2160, 3840).as_deref(), Some("1216x2160"));
        assert_eq!(monitor_mode(1366, 768).as_deref(), Some("1366x768"));
        assert_eq!(monitor_mode(0, 1440), None);
        assert_eq!(monitor_mode(u64::MAX, 1440), None);
        // Manual selections still go through the strict parser.
        assert_eq!(size(5120, 1440), None);
    }

    #[test]
    fn physical_and_logical_sizes_follow_the_active_primary_mode() {
        let json = br#"{"outputs":[
            {"enabled":false,"priority":1},
            {"enabled":true,"priority":2,"modes":[]},
            {"enabled":true,"priority":1,"currentModeId":"b","scale":1.5,"modes":[
                {"id":"a","size":{"width":800,"height":600}},
                {"id":"b","size":{"width":3840,"height":2160}}]}
        ]}"#;
        assert_eq!(plasma_size(json, false).as_deref(), Some("3840x2160"));
        assert_eq!(plasma_size(json, true).as_deref(), Some("2560x1440"));
        assert_eq!(plasma_size(b"{}", false), None);
        assert_eq!(plasma_size(b"bad data", true), None);
        assert_eq!(size(8000, 4000), None);
        assert_eq!(size(0, 0), None);
    }
}
