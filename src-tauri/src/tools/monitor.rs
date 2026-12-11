// Mantenimiento a distancia: with the client's consent, every 30 minutes the
// PC tells the technician's panel (LoperStack's own server) how it is: health,
// free space, antivirus, temperatures, which Windows and its pending updates.
// Never files, names of documents, browsing or anything the person does.
//
// The PC is enrolled once from the technician mode with the client's code; the
// server answers with a token for this PC, kept in Windows' Credential Manager
// (never on disk). Windows' Task Scheduler runs this exe with --reportar.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub const SERVER: &str = "https://tkhlty.loperstack.com";
pub const TASK: &str = r"Tokkip Healthy PC\Monitoreo";
pub const FILE: &str = "monitoreo.json";
#[cfg_attr(not(windows), allow(dead_code))]
const CREDENTIAL: &str = "TokkipHealthyPC/monitoreo";
/// Windows Update is asked once a day: its search is slow.
const UPDATES_EVERY_MS: u64 = 20 * 3600 * 1000;

/// What this PC remembers about its enrollment (the token lives in the Credential Manager).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Enrollment {
    pub on: bool,
    pub server: String,
    pub client: String,
    pub device: u64,
    /// ms since 1970.
    pub since: u64,
    pub last_sent: u64,
    /// The last time the server said yes.
    pub last_ok: u64,
    /// "green", "yellow", "red": what the panel thinks.
    pub colour: String,
    pub updates: Option<u32>,
    pub updates_checked: u64,
}

pub fn load(data: &Path) -> Enrollment {
    crate::store::load_json(data, FILE)
}

fn save(data: &Path, e: &Enrollment) {
    crate::store::save_json(data, FILE, e);
}

/// "abcd 2345" → "ABCD-2345". None if it can't be a code.
pub fn clean_code(code: &str) -> Option<String> {
    let c: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    (c.len() == 8).then(|| format!("{}-{}", &c[..4], &c[4..]))
}

/// Only https, or http to this same machine (tests).
pub fn clean_server(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/');
    let ok = s.starts_with("https://") || s.starts_with("http://127.0.0.1") || s.starts_with("http://localhost");
    (ok && !s.contains(['?', '#', ' '])).then(|| s.to_string())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(40)).user_agent(concat!("TokkipHealthyPC/", env!("CARGO_PKG_VERSION"))).build()
}

fn post(server: &str, action: &str, token: Option<&str>, body: &Value) -> Result<Value, String> {
    let mut req = agent().post(&format!("{server}/api.php?a={action}"));
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    match req.send_json(body) {
        Ok(r) => r.into_json::<Value>().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(code, r)) => {
            let why = r.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            Err(format!("{code}:{why}"))
        }
        Err(e) => Err(format!("net:{e}")),
    }
}

/// Enrolls this PC with the client's code; the server says whose it is.
pub fn enroll(data: &Path, server: &str, code: &str, name: &str) -> Result<Enrollment, String> {
    let server = clean_server(server).ok_or("server")?;
    let code = clean_code(code).ok_or("code")?;
    let v = post(&server, "enroll", None, &json!({ "code": code, "name": name }))?;
    let token = v["token"].as_str().filter(|t| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit())).ok_or("answer")?;
    secret::set(token)?;
    let e = Enrollment {
        on: true,
        server,
        client: v["client"].as_str().unwrap_or_default().to_string(),
        device: v["device"].as_u64().unwrap_or(0),
        since: crate::store::now_ms(),
        ..Default::default()
    };
    save(data, &e);
    Ok(e)
}

/// Leaves the monitoring: the panel forgets this PC, and so does the PC.
pub fn leave(data: &Path) {
    let e = load(data);
    if let Some(t) = secret::get() {
        let _ = post(&e.server, "leave", Some(&t), &json!({}));
    }
    secret::delete();
    save(data, &Enrollment::default());
}

/// What a report says. `windows_updates` is None when it wasn't asked this time.
pub fn report(data: &Path, refresh_updates: bool) -> Value {
    let mut e = load(data);
    let now = crate::store::now_ms();
    if refresh_updates || now.saturating_sub(e.updates_checked) > UPDATES_EVERY_MS {
        if let Some(out) = crate::platform::powershell(super::winupdate::SCAN) {
            e.updates = Some(super::winupdate::parse_scan(&out).len() as u32);
            e.updates_checked = now;
            save(data, &e);
        }
    }
    let info = super::optimize::pc_info();
    let (total, free) = crate::platform::system_disk();
    let m = crate::store::load(data);
    let (score, mood, _) = crate::health::assess(total, free, m.last_clean, now);
    let status = crate::platform::powershell("Get-MpComputerStatus | Select-Object AMServiceEnabled, AntivirusEnabled, RealTimeProtectionEnabled, AntivirusSignatureLastUpdated, QuickScanEndTime, FullScanEndTime | ConvertTo-Json -Compress").unwrap_or_default();
    let threats = crate::platform::powershell("Get-MpThreat | Select-Object ThreatName, IsActive, SeverityID, Resources | ConvertTo-Json -Compress").unwrap_or_default();
    let d = super::protect::parse_defender(&status, &threats);
    let temps = super::temps::read();
    let w = super::winupdate::version();
    build(Parts { app: env!("CARGO_PKG_VERSION"), at: now, info, score, mood, total, free, last_clean: m.last_clean, defender: d, temps: temps.list, windows: w, updates: e.updates, updates_checked: e.updates_checked })
}

pub struct Parts {
    pub app: &'static str,
    pub at: u64,
    pub info: super::optimize::PcInfo,
    pub score: u32,
    pub mood: &'static str,
    pub total: u64,
    pub free: u64,
    pub last_clean: u64,
    pub defender: super::protect::Defender,
    pub temps: Vec<super::temps::Temp>,
    pub windows: super::winupdate::WinVersion,
    pub updates: Option<u32>,
    pub updates_checked: u64,
}

/// The report, as the server reads it. Only these fields: nothing about files or use.
pub fn build(p: Parts) -> Value {
    let defender = if p.defender.available {
        json!({ "realtime": p.defender.realtime, "antivirus": p.defender.antivirus, "signatures": p.defender.signatures, "threats": p.defender.threats.iter().filter(|t| t.active).count() })
    } else {
        Value::Null
    };
    let updates = match p.updates {
        Some(n) => json!({ "windows": n, "checked": p.updates_checked }),
        None => Value::Null,
    };
    json!({
        "app": p.app,
        "at": p.at,
        "pc": { "name": p.info.name, "os": p.info.os, "cpu": p.info.cpu, "cores": p.info.cores, "ram": p.info.ram, "laptop": p.info.laptop },
        "health": { "score": p.score, "mood": p.mood, "diskFree": p.free, "diskTotal": p.total },
        "lastClean": p.last_clean,
        "defender": defender,
        "temps": p.temps,
        "windows": { "windows": p.windows.windows, "version": p.windows.version, "build": p.windows.build, "ubr": p.windows.ubr, "edition": p.windows.edition, "name": p.windows.name },
        "updates": updates,
    })
}

/// Sends a report now. Ok(colour) when the panel got it.
pub fn send(data: &Path, refresh_updates: bool) -> Result<String, String> {
    let e = load(data);
    if !e.on {
        return Err("off".into());
    }
    let token = secret::get().ok_or("token")?;
    let r = report(data, refresh_updates);
    let mut e = load(data);
    e.last_sent = crate::store::now_ms();
    let out = post(&e.server, "report", Some(&token), &json!({ "report": r }));
    match &out {
        Ok(v) => {
            e.last_ok = e.last_sent;
            e.colour = v["colour"].as_str().unwrap_or_default().to_string();
        }
        // The panel removed this PC: stop for good.
        Err(why) if why.starts_with("401") => {
            secret::delete();
            e = Enrollment::default();
        }
        Err(_) => {}
    }
    save(data, &e);
    out.map(|_| e.colour.clone())
}

/// Sends the technician's report (the HTML the app makes) to the panel.
pub fn send_doc(data: &Path, title: &str, html: &str) -> Result<(), String> {
    let e = load(data);
    let token = secret::get().filter(|_| e.on).ok_or("off")?;
    post(&e.server, "doc", Some(&token), &json!({ "title": title, "html": html })).map(|_| ())
}

/// schtasks /Create arguments: every 30 minutes, as this user, this exe with --reportar.
pub fn task_args(exe: &str) -> Vec<String> {
    ["/Create", "/SC", "MINUTE", "/MO", "30", "/TN", TASK, "/TR"].iter().map(|s| s.to_string()).chain([format!("\"{exe}\" --reportar"), "/F".into()]).collect()
}

// ── The token, in Windows' Credential Manager ─────────────────────────────

#[cfg(windows)]
mod secret {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    pub fn set(token: &str) -> Result<(), String> {
        let mut target: Vec<u16> = super::CREDENTIAL.encode_utf16().chain([0]).collect();
        let mut user: Vec<u16> = "Tokkip Healthy PC".encode_utf16().chain([0]).collect();
        let mut blob = token.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&cred, 0) }.map_err(|e| e.to_string())
    }

    pub fn get() -> Option<String> {
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            CredReadW(&HSTRING::from(super::CREDENTIAL), CRED_TYPE_GENERIC, None, &mut p).ok()?;
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p as *const _);
            String::from_utf8(bytes).ok()
        }
    }

    pub fn delete() {
        let _ = unsafe { CredDeleteW(&HSTRING::from(super::CREDENTIAL), CRED_TYPE_GENERIC, None) };
    }
}

/// Elsewhere (the tests on Linux): kept in memory only.
#[cfg(not(windows))]
mod secret {
    use std::sync::Mutex;
    static TOKEN: Mutex<Option<String>> = Mutex::new(None);

    pub fn set(token: &str) -> Result<(), String> {
        *TOKEN.lock().unwrap() = Some(token.to_string());
        Ok(())
    }
    pub fn get() -> Option<String> {
        TOKEN.lock().unwrap().clone()
    }
    pub fn delete() {
        *TOKEN.lock().unwrap() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_codes_as_people_type_them() {
        assert_eq!(clean_code("abcd 2345").as_deref(), Some("ABCD-2345"));
        assert_eq!(clean_code(" ABCD-2345 ").as_deref(), Some("ABCD-2345"));
        assert_eq!(clean_code("ABC-2345"), None);
    }

    #[test]
    fn only_https_servers() {
        assert_eq!(clean_server("https://tkhlty.loperstack.com/").as_deref(), Some("https://tkhlty.loperstack.com"));
        assert_eq!(clean_server("http://example.com"), None);
        assert_eq!(clean_server("https://x.com/?a=b"), None);
        assert!(clean_server("http://127.0.0.1:8099").is_some());
    }

    #[test]
    fn the_report_has_no_files_and_counts_threats() {
        let d = super::super::protect::Defender { available: true, realtime: false, antivirus: true, ..Default::default() };
        let r = build(Parts {
            app: "1.4.0",
            at: 1,
            info: Default::default(),
            score: 70,
            mood: "calm",
            total: 100,
            free: 5,
            last_clean: 0,
            defender: d,
            temps: vec![],
            windows: Default::default(),
            updates: None,
            updates_checked: 0,
        });
        assert_eq!(r["defender"]["realtime"], false);
        assert_eq!(r["defender"]["threats"], 0);
        assert!(r["updates"].is_null());
        let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 9, "{keys:?}");
    }

    /// Against a real panel: TKH_SERVER=http://127.0.0.1:8099 TKH_CODE=ABCD-2345 cargo test --lib monitor
    #[test]
    fn enrolls_reports_and_leaves() {
        let (Ok(server), Ok(code)) = (std::env::var("TKH_SERVER"), std::env::var("TKH_CODE")) else { return };
        let dir = crate::fsx::scratch();
        let e = enroll(dir.path(), &server, &code, "PC de prueba").unwrap();
        assert!(e.on && e.device > 0, "{e:?}");
        assert!(send(dir.path(), false).is_ok());
        send_doc(dir.path(), "Reporte de prueba", "<h1>Hola</h1>").unwrap();
        leave(dir.path());
        assert!(!load(dir.path()).on);
        assert!(secret::get().is_none());
    }

    #[test]
    fn builds_the_task() {
        let a = task_args(r"C:\App\h.exe");
        assert!(a.windows(2).any(|w| w[0] == "/MO" && w[1] == "30"));
        assert!(a.contains(&r#""C:\App\h.exe" --reportar"#.to_string()));
    }
}
