// Optimizar: the pieces of "make this PC faster" that aren't another tool's
// (startup programs, services, the cleaner and the disk have their own):
// the power plan and Windows' visual effects, with what they were kept so
// they go back with one click. Also what the technician mode needs: opening
// Healthy PC when Windows starts, the welcome for the next sign-in (RunOnce),
// this PC's name and parts for the report, and saving the report.
//
// The choices are pure (tested on Linux); asking Windows is behind cfg.

use serde::{Deserialize, Serialize};

/// Windows' own power plans (the same GUIDs on every PC).
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";

/// The GUIDs in powercfg's output, in order (its words change with the language; the GUIDs don't).
pub fn guids(out: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in out.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')) {
        let parts: Vec<&str> = word.split('-').collect();
        let shape = [8, 4, 4, 4, 12];
        if parts.len() == 5 && parts.iter().zip(shape).all(|(p, n)| p.len() == n) {
            found.push(word.to_ascii_lowercase());
        }
    }
    found
}

/// The plan Tokkip suggests: Balanced on a laptop (battery matters), High
/// performance on a desktop when Windows has it. None when it's already right.
pub fn suggest_plan(laptop: bool, available: &[String], current: &str) -> Option<&'static str> {
    let target = if !laptop && available.iter().any(|g| g == HIGH) { HIGH } else { BALANCED };
    (current != target).then_some(target)
}

pub fn plan_name(guid: &str) -> &'static str {
    match guid {
        BALANCED => "balanced",
        HIGH => "high",
        SAVER => "saver",
        _ => "custom",
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Visuals {
    /// Windows' animations (minimizing, the taskbar).
    pub animations: bool,
    /// See-through taskbar and Start.
    pub transparency: bool,
}

/// Lighter effects help only a modest PC: little memory or few cores.
pub fn suggest_visuals(ram_gb: f64, cores: usize, now: Visuals) -> Option<Visuals> {
    let modest = ram_gb < 7.5 || cores <= 4;
    let light = Visuals { animations: false, transparency: false };
    (modest && now != light).then_some(light)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Power {
    pub current: String,
    pub name: String,
    pub available: Vec<String>,
    pub laptop: bool,
    /// The plan Tokkip suggests, if it isn't the one in use.
    pub suggest: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PcInfo {
    pub name: String,
    pub os: String,
    pub cpu: String,
    pub cores: usize,
    pub ram: u64,
    pub laptop: bool,
}

pub fn pc_info() -> PcInfo {
    let mut sys = sysinfo::System::new_with_specifics(sysinfo::RefreshKind::everything());
    sys.refresh_all();
    PcInfo {
        name: sysinfo::System::host_name().unwrap_or_default(),
        os: sysinfo::System::long_os_version().unwrap_or_default(),
        cpu: sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
        cores: sys.cpus().len(),
        ram: sys.total_memory(),
        laptop: is_laptop(),
    }
}

#[cfg(windows)]
pub fn is_laptop() -> bool {
    crate::platform::powershell("[bool](Get-CimInstance Win32_Battery)").is_some_and(|o| o.trim().eq_ignore_ascii_case("true"))
}

#[cfg(not(windows))]
pub fn is_laptop() -> bool {
    false
}

pub fn power(laptop: bool) -> Power {
    let current = crate::platform::run_hidden("powercfg.exe", &["/getactivescheme"])
        .and_then(|(_, o)| guids(&o).into_iter().next())
        .unwrap_or_default();
    let available = crate::platform::run_hidden("powercfg.exe", &["/list"]).map(|(_, o)| guids(&o)).unwrap_or_default();
    let suggest = if current.is_empty() { None } else { suggest_plan(laptop, &available, &current).map(str::to_string) };
    Power { name: plan_name(&current).into(), current, available, laptop, suggest }
}

pub fn set_power(guid: &str) -> Result<(), String> {
    if guids(guid).first().map(String::as_str) != Some(guid) {
        return Err("guid".into());
    }
    match crate::platform::run_hidden("powercfg.exe", &["/setactive", guid]) {
        Some((true, _)) => Ok(()),
        _ => Err("powercfg".into()),
    }
}

// ── Windows' registry (the user's own keys: no administrator needed) ──────

#[cfg(windows)]
mod reg {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    pub const METRICS: &str = r"Control Panel\Desktop\WindowMetrics";
    pub const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    pub const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    pub const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";

    pub fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }
    pub fn dword(path: &str, name: &str) -> Option<u32> {
        hkcu().open_subkey_with_flags(path, KEY_READ).ok()?.get_value::<u32, _>(name).ok()
    }
    pub fn string(path: &str, name: &str) -> Option<String> {
        hkcu().open_subkey_with_flags(path, KEY_READ).ok()?.get_value::<String, _>(name).ok()
    }
    pub fn set_dword(path: &str, name: &str, v: u32) -> std::io::Result<()> {
        hkcu().create_subkey(path)?.0.set_value(name, &v)
    }
    pub fn set_string(path: &str, name: &str, v: &str) -> std::io::Result<()> {
        hkcu().create_subkey(path)?.0.set_value(name, &v)
    }
    pub fn delete(path: &str, name: &str) {
        if let Ok(k) = hkcu().open_subkey_with_flags(path, KEY_WRITE) {
            let _ = k.delete_value(name);
        }
    }
}

#[cfg(windows)]
pub fn visuals() -> Visuals {
    Visuals {
        animations: reg::string(reg::METRICS, "MinAnimate").map_or(true, |v| v.trim() != "0")
            && reg::dword(reg::ADVANCED, "TaskbarAnimations").map_or(true, |v| v != 0),
        transparency: reg::dword(reg::PERSONALIZE, "EnableTransparency").map_or(true, |v| v != 0),
    }
}

#[cfg(not(windows))]
pub fn visuals() -> Visuals {
    Visuals { animations: true, transparency: true }
}

/// Windows picks them up the next time you sign in.
#[cfg(windows)]
pub fn set_visuals(v: Visuals) -> Result<(), String> {
    let on = |b: bool| if b { 1u32 } else { 0 };
    reg::set_string(reg::METRICS, "MinAnimate", if v.animations { "1" } else { "0" })
        .and_then(|_| reg::set_dword(reg::ADVANCED, "TaskbarAnimations", on(v.animations)))
        .and_then(|_| reg::set_dword(reg::PERSONALIZE, "EnableTransparency", on(v.transparency)))
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn set_visuals(_v: Visuals) -> Result<(), String> {
    Err("windows".into())
}

#[cfg_attr(not(windows), allow(dead_code))]
const RUN_NAME: &str = "TokkipHealthyPC";
#[cfg_attr(not(windows), allow(dead_code))]
const WELCOME_NAME: &str = "TokkipHealthyPCBienvenida";

#[cfg_attr(not(windows), allow(dead_code))]
fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

/// Whether Healthy PC opens when you sign in to Windows.
#[cfg(windows)]
pub fn autostart() -> bool {
    reg::string(reg::RUN, RUN_NAME).is_some()
}

#[cfg(not(windows))]
pub fn autostart() -> bool {
    false
}

#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    if on {
        reg::set_string(reg::RUN, RUN_NAME, &format!("\"{}\" --inicio", exe())).map_err(|e| e.to_string())
    } else {
        reg::delete(reg::RUN, RUN_NAME);
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn set_autostart(_on: bool) -> Result<(), String> {
    Err("windows".into())
}

/// Opens Healthy PC once, the next time someone signs in: Tokkip's welcome.
#[cfg(windows)]
pub fn welcome_next_signin(on: bool) -> Result<(), String> {
    if on {
        reg::set_string(reg::RUN_ONCE, WELCOME_NAME, &format!("\"{}\" --bienvenida", exe())).map_err(|e| e.to_string())
    } else {
        reg::delete(reg::RUN_ONCE, WELCOME_NAME);
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn welcome_next_signin(_on: bool) -> Result<(), String> {
    Ok(())
}

/// Turns the PC off in a few seconds (after the technician hands it over).
pub fn shutdown() -> bool {
    crate::platform::run_hidden("shutdown.exe", &["/s", "/t", "5"]).is_some_and(|(ok, _)| ok)
}

/// What the page may keep between runs, by name (one small JSON file each).
pub fn memo_file(name: &str) -> Option<&'static str> {
    match name {
        "optimizacion" => Some("optimizacion.json"),
        "bienvenida" => Some("bienvenida.json"),
        "tecnico" => Some("tecnico.json"),
        _ => None,
    }
}

/// The report's file name for a day: Tokkip-reporte-2026-12-09-1530.html (no characters Windows refuses).
pub fn report_name(stamp: &str) -> String {
    let clean: String = stamp.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
    format!("Tokkip-reporte-{clean}.html")
}

/// Documents\Tokkip, where the reports go.
pub fn reports_dir() -> std::path::PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    std::path::PathBuf::from(home).join("Documents").join("Tokkip")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_guids_whatever_the_language() {
        let es = "GUID del plan de energía: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado)";
        assert_eq!(guids(es), vec![BALANCED.to_string()]);
        let list = "Planes de energía existentes (* Activo)\n-----\nGUID del plan de energía: 381B4222-F694-41F0-9685-FF5BB260DF2E  (Equilibrado) *\nGUID del plan de energía: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (Alto rendimiento)";
        assert_eq!(guids(list), vec![BALANCED.to_string(), HIGH.to_string()]);
        assert!(guids("nada que ver 1234-5678").is_empty());
    }

    #[test]
    fn suggests_the_right_plan() {
        let both = vec![BALANCED.to_string(), HIGH.to_string()];
        let only = vec![BALANCED.to_string()];
        assert_eq!(suggest_plan(false, &both, BALANCED), Some(HIGH));
        assert_eq!(suggest_plan(false, &both, HIGH), None);
        assert_eq!(suggest_plan(false, &only, SAVER), Some(BALANCED), "no high performance: balanced");
        assert_eq!(suggest_plan(true, &both, HIGH), Some(BALANCED), "a laptop keeps its battery");
        assert_eq!(suggest_plan(true, &both, BALANCED), None);
    }

    #[test]
    fn lighter_effects_only_for_a_modest_pc() {
        let full = Visuals { animations: true, transparency: true };
        assert_eq!(suggest_visuals(4.0, 4, full), Some(Visuals::default()));
        assert_eq!(suggest_visuals(16.0, 8, full), None);
        assert_eq!(suggest_visuals(6.0, 8, Visuals::default()), None, "already light");
    }

    #[test]
    fn memo_names_and_report_names_are_safe() {
        assert_eq!(memo_file("bienvenida"), Some("bienvenida.json"));
        assert_eq!(memo_file("../../etc"), None);
        assert_eq!(report_name("2026-12-09-1530"), "Tokkip-reporte-2026-12-09-1530.html");
        assert_eq!(report_name("a/b:c*"), "Tokkip-reporte-abc.html");
    }
}
