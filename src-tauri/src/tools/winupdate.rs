// Windows itself: which Windows this is (version, build, edition: the page
// knows until when each one gets security updates, src/core/winver.ts), and
// Windows Update's own updates (the monthly ones, where Microsoft ships its
// speed and security fixes), found and installed through the same Windows
// Update Agent as the drivers (drivers.rs). Installing needs administrator.

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WinVersion {
    /// 10 or 11 (Windows 11 still says "Windows 10" in its product name: the build tells).
    pub windows: u8,
    /// "24H2", "26H2"… (Windows 10: "22H2").
    pub version: String,
    pub build: u32,
    pub ubr: u32,
    /// EditionID: "Core" (Home), "Professional", "Enterprise", "EnterpriseS" (LTSC)…
    pub edition: String,
    pub name: String,
}

/// Windows 11 starts at build 22000.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_of(build: u32) -> u8 {
    if build >= 22000 {
        11
    } else {
        10
    }
}

/// "Windows 10 Pro" → "Windows 11 Pro" when the build says it's 11.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn fix_name(name: &str, windows: u8) -> String {
    if windows == 11 {
        name.replacen("Windows 10", "Windows 11", 1)
    } else {
        name.to_string()
    }
}

#[cfg(windows)]
pub fn version() -> WinVersion {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    let Ok(k) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", KEY_READ) else {
        return WinVersion::default();
    };
    let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    let build: u32 = s("CurrentBuild").trim().parse().unwrap_or(0);
    let windows = windows_of(build);
    WinVersion {
        windows,
        version: s("DisplayVersion"),
        build,
        ubr: k.get_value::<u32, _>("UBR").unwrap_or(0),
        edition: s("EditionID"),
        name: fix_name(&s("ProductName"), windows),
    }
}

#[cfg(not(windows))]
pub fn version() -> WinVersion {
    WinVersion::default()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WinUpdate {
    pub id: String,
    pub title: String,
    pub kb: String,
    pub size: u64,
}

/// Lists Windows' own pending updates (not drivers), one JSON line each.
pub const SCAN: &str = r#"
$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$result = $session.CreateUpdateSearcher().Search("IsInstalled=0 AND Type='Software' AND IsHidden=0")
foreach ($u in $result.Updates) {
  $kb = ''
  if ($u.KBArticleIDs.Count -gt 0) { $kb = "KB$($u.KBArticleIDs.Item(0))" }
  [pscustomobject]@{ id = $u.Identity.UpdateID; title = "$($u.Title)"; kb = $kb; size = [int64]$u.MaxDownloadSize } | ConvertTo-Json -Compress
}
"#;

pub fn parse_scan(out: &str) -> Vec<WinUpdate> {
    out.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok())
        .filter_map(|v| {
            let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
            let id = s("id");
            super::drivers::valid_id(&id).then(|| WinUpdate { id, title: s("title"), kb: s("kb"), size: v["size"].as_u64().unwrap_or(0) })
        })
        .collect()
}

pub fn install_script(ids: &[String]) -> Option<String> {
    super::drivers::install_script_for(ids, "Type='Software'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_is_told_by_its_build() {
        assert_eq!(windows_of(26200), 11);
        assert_eq!(windows_of(19045), 10);
        assert_eq!(fix_name("Windows 10 Home", 11), "Windows 11 Home");
        assert_eq!(fix_name("Windows 10 Pro", 10), "Windows 10 Pro");
    }

    #[test]
    fn reads_pending_updates_and_only_real_ids() {
        let out = "{\"id\":\"0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0\",\"title\":\"2026-12 Cumulative Update\",\"kb\":\"KB5130000\",\"size\":734003200}\r\n{\"id\":\"x; rm\",\"title\":\"bad\"}\r\n";
        let l = parse_scan(out);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kb, "KB5130000");
        let script = install_script(&[l[0].id.clone()]).unwrap();
        assert!(script.contains("Type='Software'") && script.contains(&l[0].id));
        assert!(install_script(&["nope".into()]).is_none());
    }
}
