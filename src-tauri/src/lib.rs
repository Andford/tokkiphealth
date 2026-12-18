// Tokkip Healthy PC: the commands the page calls. Each tool lives in tools/,
// what the system answers in platform.rs, what the app remembers in store.rs.
// Scans keep what they found here, by id: the page chooses ids, never paths,
// and every delete checks the file is still what was found.

mod fsx;
mod health;
mod legacy;
mod notice;
mod platform;
mod profile;
mod rules;
mod store;
mod tools;
mod updater;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tools::{duplicates, Progress};

struct Dirs {
    data: PathBuf,
}

/// What the last scan of each tool found, by id.
#[derive(Default)]
struct Found {
    big: HashMap<u64, (PathBuf, fsx::Identity)>,
    dups: HashMap<u64, duplicates::Kept>,
    empty: HashMap<u64, PathBuf>,
    downloads: HashMap<u64, (PathBuf, fsx::Identity)>,
    startup: HashMap<u64, tools::software::StartupKey>,
    programs: HashMap<u64, tools::software::Uninstall>,
    leftovers: HashMap<u64, PathBuf>,
    orphans: HashMap<u64, tools::care::OrphanKey>,
    menu: HashMap<u64, tools::menu::MenuKey>,
    guard: HashMap<u64, (PathBuf, fsx::Identity, Vec<String>)>,
}

struct App {
    monitor: Mutex<Option<tools::perf::Monitor>>,
    found: Mutex<Found>,
    next: AtomicU64,
    cancel: Arc<AtomicBool>,
}

impl App {
    fn id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }
    fn found(&self) -> std::sync::MutexGuard<'_, Found> {
        self.found.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn progress(app: &tauri::AppHandle, tool: &'static str) -> Progress {
    let state = app.state::<App>();
    let handle = app.clone();
    Progress::new(tool, state.cancel.clone(), move |r| {
        let _ = handle.emit("progress", r);
    })
}

/// Runs a slow job off the main thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Removed {
    freed: u64,
    files: u64,
    /// Ids left alone: changed since the scan, protected, or Windows said no.
    kept: Vec<u64>,
}

/// Sends files to the Recycle Bin if they are still exactly what was found.
fn trash_checked(list: Vec<(u64, PathBuf, fsx::Identity)>) -> Removed {
    let home = fsx::home();
    let mut r = Removed { freed: 0, files: 0, kept: Vec::new() };
    for (id, path, identity) in list {
        let ok = fsx::identity(&path) == Some(identity)
            && !path.parent().is_some_and(|p| fsx::in_protected_tree(p, &home))
            && fsx::to_trash(&path).is_ok();
        if ok {
            r.freed += identity.len;
            r.files += 1;
        } else {
            r.kept.push(id);
        }
    }
    r
}

// ── Inicio ────────────────────────────────────────────────────────────────

#[tauri::command]
fn health(dirs: tauri::State<Dirs>) -> health::Health {
    let m = store::load(&dirs.data);
    let (total, free) = platform::system_disk();
    store::record_space(&dirs.data, store::now_ms(), free, total);
    let (score, mood, reasons) = health::assess(total, free, m.last_clean, store::now_ms());
    health::Health {
        score,
        mood,
        disk_total: total,
        disk_free: free,
        last_clean: m.last_clean,
        last_freed: m.last_freed,
        total_freed: m.total_freed,
        elevated: platform::is_elevated(),
        reasons,
    }
}

/// Writes one line of the activity.
fn act(data: &std::path::Path, kind: &str, detail: &str, bytes: u64, count: u64) {
    tools::care::log(data, store::now_ms(), kind, detail, bytes, count);
}

/// Adds what a tool freed to what Tokkip has freed with you, and to the activity.
fn freed(data: &std::path::Path, bytes: u64) {
    if bytes == 0 {
        return;
    }
    let mut m = store::load(data);
    m.total_freed += bytes;
    store::save(data, &m);
}

// ── Limpiar ───────────────────────────────────────────────────────────────

#[tauri::command]
async fn cleaner_scan() -> Vec<tools::cleaner::RuleScan> {
    blocking(tools::cleaner::scan_all).await.unwrap_or_default()
}

#[tauri::command]
async fn cleaner_clean(dirs: tauri::State<'_, Dirs>, ids: Vec<String>) -> Result<tools::cleaner::CleanReport, String> {
    let report = blocking(move || tools::cleaner::clean(&ids)).await?;
    if report.files > 0 {
        let mut m = store::load(&dirs.data);
        m.last_clean = store::now_ms();
        m.last_freed = report.freed;
        m.total_freed += report.freed;
        m.cleans += 1;
        store::save(&dirs.data, &m);
        act(&dirs.data, "clean", "", report.freed, report.files);
    }
    Ok(report)
}

// ── Almacenamiento ────────────────────────────────────────────────────────

#[tauri::command]
fn drives() -> Vec<platform::Drive> {
    platform::drives()
}

#[tauri::command]
fn space_history(dirs: tauri::State<Dirs>) -> Vec<store::SpaceDay> {
    store::space_history(&dirs.data)
}

#[tauri::command]
fn cancel(state: tauri::State<App>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// A folder or drive the page asks about must be a real local folder.
fn real_dir(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    if !p.is_absolute() || path.starts_with("\\\\") {
        return Err("local".into());
    }
    let m = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
    if !m.is_dir() || m.file_type().is_symlink() {
        return Err("folder".into());
    }
    Ok(p)
}

#[tauri::command]
async fn storage_analyze(app: tauri::AppHandle, root: String) -> Result<tools::storage::Analysis, String> {
    let root = real_dir(&root)?;
    let p = progress(&app, "storage");
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = Vec::new();
        let a = tools::storage::analyze(&root, &p, &mut |path, identity| {
            let id = state.id();
            kept.push((id, (path, identity)));
            id
        });
        state.found().big = kept.into_iter().collect();
        a
    })
    .await
}

#[tauri::command]
async fn big_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Removed, String> {
    let list: Vec<_> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.big.get(id).map(|(p, i)| (*id, p.clone(), *i))).collect()
    };
    let r = blocking(move || trash_checked(list)).await?;
    app.state::<App>().found().big.retain(|id, _| !ids.contains(id) || r.kept.contains(id));
    freed(&dirs.data, r.freed);
    if r.files > 0 {
        act(&dirs.data, "trash", "", r.freed, r.files);
    }
    Ok(r)
}

#[tauri::command]
async fn duplicates_find(app: tauri::AppHandle, root: String, min: Option<u64>) -> Result<duplicates::Found, String> {
    let root = real_dir(&root)?;
    let p = progress(&app, "duplicates");
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let found = duplicates::find(&root, &fsx::home(), min.unwrap_or(duplicates::MIN_SIZE), &p, &mut |k| {
            let id = state.id();
            kept.insert(id, k);
            id
        });
        for g in &found.groups {
            let ids: Vec<u64> = g.copies.iter().map(|c| c.id).collect();
            for id in &ids {
                if let Some(k) = kept.get_mut(id) {
                    k.group = ids.clone();
                }
            }
        }
        state.found().dups = kept;
        found
    })
    .await
}

#[tauri::command]
async fn duplicates_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<duplicates::Removed, String> {
    let found: HashMap<u64, duplicates::Kept> = app.state::<App>().found().dups.clone();
    let p = progress(&app, "duplicates");
    let r = blocking(move || duplicates::remove(&ids, &found, &p, &|path| fsx::to_trash(path))).await?;
    freed(&dirs.data, r.freed);
    if r.files > 0 {
        act(&dirs.data, "trash", "", r.freed, r.files);
    }
    Ok(r)
}

#[tauri::command]
async fn empty_find(app: tauri::AppHandle, root: String) -> Result<tools::empty::Found, String> {
    let root = real_dir(&root)?;
    let p = progress(&app, "empty");
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let found = tools::empty::find(&root, &fsx::home(), &p, &mut |path| {
            let id = state.id();
            kept.insert(id, path);
            id
        });
        state.found().empty = kept;
        found
    })
    .await
}

#[tauri::command]
async fn empty_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<(u64, Vec<u64>), String> {
    let chosen: Vec<(u64, PathBuf)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.empty.get(id).map(|p| (*id, p.clone()))).collect()
    };
    let r = blocking(move || tools::empty::remove(&chosen, &fsx::home())).await?;
    if r.0 > 0 {
        act(&dirs.data, "empty", "", 0, r.0);
    }
    Ok(r)
}

#[tauri::command]
async fn downloads_find(app: tauri::AppHandle) -> Result<tools::downloads::Found, String> {
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let found = tools::downloads::find(&tools::downloads::folder(), &mut |path, identity| {
            let id = state.id();
            kept.insert(id, (path, identity));
            id
        });
        state.found().downloads = kept;
        found
    })
    .await
}

#[tauri::command]
async fn downloads_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Removed, String> {
    let list: Vec<_> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.downloads.get(id).map(|(p, i)| (*id, p.clone(), *i))).collect()
    };
    let r = blocking(move || trash_checked(list)).await?;
    freed(&dirs.data, r.freed);
    if r.files > 0 {
        act(&dirs.data, "trash", "", r.freed, r.files);
    }
    Ok(r)
}

/// Opens a found file's folder with it selected.
#[tauri::command]
fn reveal(state: tauri::State<App>, id: u64) {
    let found = state.found();
    let path = found
        .big
        .get(&id)
        .map(|f| f.0.clone())
        .or_else(|| found.downloads.get(&id).map(|f| f.0.clone()))
        .or_else(|| found.dups.get(&id).map(|k| k.path.clone()))
        .or_else(|| found.empty.get(&id).cloned());
    if let Some(p) = path {
        fsx::reveal(&p);
    }
}

#[tauri::command]
async fn shred_describe(paths: Vec<String>) -> Result<Vec<tools::shredder::Chosen>, String> {
    blocking(move || {
        let home = fsx::home();
        paths.iter().map(|p| tools::shredder::describe(&PathBuf::from(p), &home)).collect()
    })
    .await
}

#[tauri::command]
async fn shred(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, paths: Vec<String>) -> Result<tools::shredder::Shredded, String> {
    let p = progress(&app, "shredder");
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).filter(|p| p.is_absolute()).collect();
    let r = blocking(move || tools::shredder::shred(&paths, &fsx::home(), &p)).await?;
    if r.files > 0 {
        act(&dirs.data, "shred", "", r.bytes, r.files);
    }
    Ok(r)
}

// ── Software ──────────────────────────────────────────────────────────────

#[tauri::command]
fn startup_list(state: tauri::State<App>) -> Vec<tools::software::StartupItem> {
    let mut kept = HashMap::new();
    let list = tools::software::startup(&mut |k| {
        let id = state.id();
        kept.insert(id, k);
        id
    });
    state.found().startup = kept;
    list
}

/// Turns a startup program on or off. Err("admin") when it needs administrator rights.
#[tauri::command]
fn startup_set(state: tauri::State<App>, id: u64, on: bool) -> Result<(), String> {
    let key = state.found().startup.get(&id).cloned().ok_or("gone")?;
    if key.source != "user" && key.source != "userFolder" && !platform::is_elevated() {
        return Err("admin".into());
    }
    tools::software::set_startup(&key, on)
}

#[tauri::command]
async fn programs_list(app: tauri::AppHandle) -> Result<Vec<tools::software::Program>, String> {
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let list = tools::software::programs(&mut |u| {
            let id = state.id();
            kept.insert(id, u);
            id
        });
        state.found().programs = kept;
        list
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Uninstalled {
    gone: bool,
    /// Folders it left behind, to send to the Recycle Bin if you choose.
    leftovers: Vec<tools::apps::Leftover>,
}

/// Where programs leave folders behind.
fn leftover_bases() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["APPDATA", "LOCALAPPDATA", "ProgramData", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|n| std::env::var_os(n).map(PathBuf::from))
        .collect();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(local).join("Programs"));
    }
    v
}

/// Opens the program's own uninstaller and waits; if it's gone, looks for what it left.
#[tauri::command]
async fn program_uninstall(app: tauri::AppHandle, id: u64) -> Result<Uninstalled, String> {
    let u = app.state::<App>().found().programs.get(&id).cloned().ok_or("gone")?;
    let handle = app.clone();
    let data = app.state::<Dirs>().data.clone();
    blocking(move || {
        tools::software::run_uninstaller(&u)?;
        if tools::software::still_installed(&u) {
            return Ok(Uninstalled { gone: false, leftovers: Vec::new() });
        }
        let mut present = Vec::new();
        tools::software::programs(&mut |p| {
            present.push(tools::apps::Present { name: p.name, location: p.location });
            0
        });
        let gone = tools::apps::Gone { name: u.name.clone(), publisher: u.publisher.clone(), location: u.location.clone() };
        let state = handle.state::<App>();
        let mut kept = HashMap::new();
        let leftovers = tools::apps::find_leftovers(&gone, &leftover_bases(), &present, &fsx::home())
            .into_iter()
            .map(|(path, bytes)| {
                let id = state.id();
                let l = tools::apps::Leftover { id, path: path.display().to_string(), bytes };
                kept.insert(id, path);
                l
            })
            .collect();
        state.found().leftovers = kept;
        act(&data, "uninstall", &u.name, 0, 1);
        Ok(Uninstalled { gone: true, leftovers })
    })
    .await?
}

/// Sends chosen leftover folders to the Recycle Bin.
#[tauri::command]
async fn leftovers_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Removed, String> {
    let chosen: Vec<(u64, PathBuf)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.leftovers.get(id).map(|p| (*id, p.clone()))).collect()
    };
    blocking(move || {
        let home = fsx::home();
        let mut r = Removed { freed: 0, files: 0, kept: Vec::new() };
        for (id, p) in chosen {
            let real = std::fs::symlink_metadata(&p).map(|m| m.is_dir() && !m.file_type().is_symlink()).unwrap_or(false);
            let size = tools::apps::folder_size(&p);
            if real && tools::apps::safe_leftover(&p, &home) && fsx::to_trash(&p).is_ok() {
                r.freed += size;
                r.files += 1;
            } else {
                r.kept.push(id);
            }
        }
        r
    })
    .await
    .inspect(|r| {
        if r.files > 0 {
            act(&dirs.data, "trash", "", r.freed, r.files);
        }
    })
}

#[tauri::command]
async fn preinstalled_list() -> Result<Vec<tools::apps::Preinstalled>, String> {
    blocking(|| {
        let out = platform::powershell("Get-AppxPackage | Select-Object Name, InstallLocation | ConvertTo-Json -Compress").unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap_or(serde_json::Value::Null);
        let items = match v {
            serde_json::Value::Array(a) => a,
            serde_json::Value::Null => Vec::new(),
            one => vec![one],
        };
        let installed: Vec<(String, String)> = items
            .iter()
            .map(|i| (i["Name"].as_str().unwrap_or_default().to_string(), i["InstallLocation"].as_str().unwrap_or_default().to_string()))
            .collect();
        tools::apps::pick_preinstalled(&installed, &tools::apps::known_apps())
    })
    .await
}

/// Removes these apps for you. Returns the ones removed.
#[tauri::command]
async fn preinstalled_remove(dirs: tauri::State<'_, Dirs>, packages: Vec<String>) -> Result<Vec<String>, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let known = tools::apps::known_apps();
        packages
            .into_iter()
            .filter(|p| tools::apps::safe_package(p) && known.iter().any(|k| tools::apps::matches_known(p, &k.package)))
            .filter(|p| platform::powershell(&format!("Get-AppxPackage -Name '{p}' | Remove-AppxPackage -ErrorAction Stop")).is_some())
            .inspect(|p| act(&data, "apps", p, 0, 1))
            .collect()
    })
    .await
}

/// What winget can update. None when winget isn't on this PC.
#[tauri::command]
async fn updates_list() -> Result<Option<Vec<tools::apps::Update>>, String> {
    blocking(|| {
        let (_, out) = platform::run_hidden("winget", &["upgrade", "--accept-source-agreements", "--disable-interactivity"])?;
        Some(tools::apps::parse_upgrades(&out))
    })
    .await
}

/// Updates one program with winget. True if it worked.
#[tauri::command]
async fn update_run(id: String) -> Result<bool, String> {
    if !tools::apps::safe_id(&id) {
        return Err("id".into());
    }
    blocking(move || {
        platform::run_hidden(
            "winget",
            &["upgrade", "--id", &id, "--exact", "--silent", "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"],
        )
        .map(|(ok, _)| ok)
        .unwrap_or(false)
    })
    .await
}

// ── Rendimiento ───────────────────────────────────────────────────────────

#[tauri::command]
async fn perf_sample(app: tauri::AppHandle) -> Result<tools::perf::Sample, String> {
    blocking(move || {
        let state = app.state::<App>();
        let mut m = state.monitor.lock().unwrap_or_else(|e| e.into_inner());
        m.get_or_insert_with(tools::perf::Monitor::new).sample()
    })
    .await
}

/// Closes every process with this name (never one Windows needs).
#[tauri::command]
fn perf_end(state: tauri::State<App>, name: String) -> Result<u32, String> {
    let mut m = state.monitor.lock().unwrap_or_else(|e| e.into_inner());
    m.get_or_insert_with(tools::perf::Monitor::new).end(&name)
}

const SERVICES_FILE: &str = "servicios.json";

#[tauri::command]
async fn services_list(dirs: tauri::State<'_, Dirs>) -> Result<Vec<tools::perf::Service>, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let json = platform::powershell("Get-CimInstance Win32_Service | Select-Object Name, DisplayName, State, StartMode | ConvertTo-Json -Compress").unwrap_or_default();
        let changed: HashMap<String, String> = store::load_json(&data, SERVICES_FILE);
        let profile = profile::get();
        tools::perf::join_services(&json, &tools::perf::known_services(), &changed, profile.as_ref())
    })
    .await
}

fn sc(args: &[&str]) -> bool {
    platform::run_hidden("sc.exe", args).map(|(ok, _)| ok).unwrap_or(false)
}

/// Sets a known service's start type (stopping it when switched off), remembering
/// the first start type it had so it can be put back. Err("admin") without rights.
#[tauri::command]
async fn service_set(dirs: tauri::State<'_, Dirs>, name: String, start: String, was: String) -> Result<(), String> {
    let known = tools::perf::known_services();
    let k = known.get(&tools::perf::service_key(&name)).ok_or("unknown")?;
    if !tools::perf::safe_service_name(&name) || (start == "disabled" && k.safety == "unsafe") {
        return Err("refused".into());
    }
    let value = tools::perf::sc_start(&start).ok_or("start")?;
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        if !sc(&["config", &name, "start=", value]) {
            return Err("sc".to_string());
        }
        if start == "disabled" {
            sc(&["stop", &name]);
        } else if start == "auto" {
            sc(&["start", &name]);
        }
        let mut changed: HashMap<String, String> = store::load_json(&data, SERVICES_FILE);
        let key = name.to_lowercase();
        match changed.get(&key) {
            // Back to where it was: nothing left to put back.
            Some(orig) if *orig == start => {
                changed.remove(&key);
            }
            Some(_) => {}
            None => {
                changed.insert(key, was);
            }
        }
        store::save_json(&data, SERVICES_FILE, &changed);
        act(&data, "service", &format!("{name}:{start}"), 0, 1);
        Ok(())
    })
    .await?
}

const GAME_FILE: &str = "modojuego.json";
const GAME_CONFIG: &str = "modojuego-ajustes.json";

#[tauri::command]
fn game_status(dirs: tauri::State<Dirs>) -> tools::game::GameSnapshot {
    store::load_json(&dirs.data, GAME_FILE)
}

#[tauri::command]
fn game_config(dirs: tauri::State<Dirs>) -> tools::game::GameConfig {
    store::load_json(&dirs.data, GAME_CONFIG)
}

#[tauri::command]
fn game_config_set(dirs: tauri::State<Dirs>, config: tools::game::GameConfig) {
    let mut c = config;
    c.options.retain(|o| tools::game::OPTIONS.contains(&o.as_str()));
    c.games.retain(|g| !g.trim().is_empty() && g.len() < 80);
    store::save_json(&dirs.data, GAME_CONFIG, &c);
}

/// Closes every running program with one of these names; returns the names closed.
fn close_programs(names: &[&str]) -> Vec<String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
    let mut sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut closed = Vec::new();
    for p in sys.processes().values() {
        let n = p.name().to_string_lossy().to_string();
        if names.iter().any(|x| x.eq_ignore_ascii_case(&n)) && p.kill() && !closed.contains(&n) {
            closed.push(n);
        }
    }
    closed
}

/// Turns game mode on with the options chosen. `game` is set when a game started it.
fn game_on_in(data: &std::path::Path, game: &str) -> tools::game::GameSnapshot {
    use tools::game;
    use tools::protect::reg;
    let mut snap: game::GameSnapshot = store::load_json(data, GAME_FILE);
    if snap.on {
        return snap;
    }
    let config: game::GameConfig = store::load_json(data, GAME_CONFIG);
    snap = game::GameSnapshot { on: true, since: store::now_ms(), game: game.to_string(), ..Default::default() };
    let elevated = platform::is_elevated();
    for o in &config.options {
        let o = o.as_str();
        if game::needs_admin(o) && !elevated {
            snap.skipped.push(o.into());
            continue;
        }
        match o {
            "power" => {
                let before = platform::run_hidden("powercfg.exe", &["/getactivescheme"]).and_then(|(_, out)| game::scheme_guid(&out));
                match before {
                    Some(g) if platform::run_hidden("powercfg.exe", &["/setactive", "SCHEME_MIN"]).is_some_and(|(ok, _)| ok) => snap.scheme = g,
                    _ => snap.skipped.push(o.into()),
                }
            }
            "awake" => platform::keep_awake(true),
            "notifications" => {
                snap.toasts = reg::get(false, game::TOASTS_KEY, game::TOASTS_VALUE);
                if reg::set(false, game::TOASTS_KEY, game::TOASTS_VALUE, Some(0)).is_ok() {
                    snap.silenced = true;
                } else {
                    snap.skipped.push(o.into());
                }
            }
            "gamebar" => {
                for (key, value) in game::GAMEBAR {
                    let had = reg::get(false, key, value);
                    if reg::set(false, key, value, Some(0)).is_ok() {
                        snap.gamebar.push((key.to_string(), value.to_string(), had));
                    }
                }
            }
            _ => {
                if let Some(svc) = game::service_of(o) {
                    let running = platform::run_hidden("sc.exe", &["query", svc]).is_some_and(|(_, out)| out.contains("RUNNING"));
                    if running && sc(&["stop", svc]) {
                        snap.stopped.push(svc.to_string());
                    }
                } else {
                    let names = game::closes(o);
                    snap.closed.extend(close_programs(names));
                }
            }
        }
    }
    store::save_json(data, GAME_FILE, &snap);
    act(data, "game", game, 0, 1);
    snap
}

fn game_off_in(data: &std::path::Path) {
    use tools::protect::reg;
    let snap: tools::game::GameSnapshot = store::load_json(data, GAME_FILE);
    platform::keep_awake(false);
    if !snap.on {
        return;
    }
    if !snap.scheme.is_empty() {
        platform::run_hidden("powercfg.exe", &["/setactive", &snap.scheme]);
    }
    for svc in &snap.stopped {
        sc(&["start", svc]);
    }
    if snap.silenced {
        let _ = reg::set(false, tools::game::TOASTS_KEY, tools::game::TOASTS_VALUE, snap.toasts);
    }
    for (key, value, had) in &snap.gamebar {
        let _ = reg::set(false, key, value, *had);
    }
    store::save_json(data, GAME_FILE, &tools::game::GameSnapshot::default());
}

#[tauri::command]
async fn game_on(dirs: tauri::State<'_, Dirs>) -> Result<tools::game::GameSnapshot, String> {
    let data = dirs.data.clone();
    blocking(move || game_on_in(&data, "")).await
}

#[tauri::command]
async fn game_off(dirs: tauri::State<'_, Dirs>) -> Result<(), String> {
    let data = dirs.data.clone();
    blocking(move || game_off_in(&data)).await
}

/// Watches for games while the app is open: turns game mode on when one starts
/// (if you asked for that) and off when the game that started it closes.
fn watch_games(app: tauri::AppHandle, data: PathBuf) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
    std::thread::spawn(move || {
        let mut sys = System::new_with_specifics(RefreshKind::nothing());
        loop {
            std::thread::sleep(std::time::Duration::from_secs(8));
            let config: tools::game::GameConfig = store::load_json(&data, GAME_CONFIG);
            if !config.auto {
                continue;
            }
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
            let playing = sys.processes().values().find_map(|p| {
                let name = p.name().to_string_lossy().to_string();
                let exe = p.exe().map(|e| e.display().to_string()).unwrap_or_default();
                tools::game::is_game(&name, &exe, &config.games).then_some(name)
            });
            let snap: tools::game::GameSnapshot = store::load_json(&data, GAME_FILE);
            match (playing, snap.on) {
                (Some(game), false) => {
                    let s = game_on_in(&data, &game);
                    let _ = app.emit("game", s);
                }
                (None, true) if !snap.game.is_empty() => {
                    game_off_in(&data);
                    let _ = app.emit("game", tools::game::GameSnapshot::default());
                }
                _ => {}
            }
        }
    });
}

/// Network fixes: "dns" (no rights needed), "arp" and "reset" (administrator; reset asks for a restart).
#[tauri::command]
async fn network_fix(what: String) -> Result<bool, String> {
    if what != "dns" && !platform::is_elevated() {
        return Err("admin".into());
    }
    blocking(move || match what.as_str() {
        "dns" => platform::run_hidden("ipconfig.exe", &["/flushdns"]).is_some_and(|(ok, _)| ok),
        "arp" => platform::run_hidden("netsh.exe", &["interface", "ip", "delete", "arpcache"]).is_some_and(|(ok, _)| ok),
        "reset" => {
            let a = platform::run_hidden("netsh.exe", &["winsock", "reset"]).is_some_and(|(ok, _)| ok);
            let b = platform::run_hidden("netsh.exe", &["int", "ip", "reset"]).is_some_and(|(ok, _)| ok);
            a && b
        }
        _ => false,
    })
    .await
}

// ── Protección ────────────────────────────────────────────────────────────

const PRIVACY_FILE: &str = "privacidad.json";

#[tauri::command]
async fn privacy_list(dirs: tauri::State<'_, Dirs>) -> Result<Vec<tools::protect::SwitchState>, String> {
    let data = dirs.data.clone();
    blocking(move || tools::protect::switch_states(&store::load_json(&data, PRIVACY_FILE), profile::get().as_ref())).await
}

/// Turns a privacy or safety switch on, or back to what it had. Err("admin") without rights.
#[tauri::command]
fn privacy_set(dirs: tauri::State<Dirs>, id: String, on: bool) -> Result<(), String> {
    let s = tools::protect::switches().into_iter().find(|s| s.id == id).ok_or("unknown")?;
    if s.admin && !platform::is_elevated() {
        return Err("admin".into());
    }
    let mut before: tools::protect::Before = store::load_json(&dirs.data, PRIVACY_FILE);
    tools::protect::set_switch(&id, on, &mut before)?;
    store::save_json(&dirs.data, PRIVACY_FILE, &before);
    act(&dirs.data, "privacy", &format!("{id}:{on}"), 0, 1);
    Ok(())
}

#[tauri::command]
async fn traces_list() -> Result<Vec<tools::protect::Trace>, String> {
    blocking(tools::protect::traces).await
}

#[tauri::command]
async fn traces_clear(dirs: tauri::State<'_, Dirs>, ids: Vec<String>) -> Result<u64, String> {
    let n = blocking(move || tools::protect::clear_traces(&ids)).await?;
    if n > 0 {
        act(&dirs.data, "traces", "", 0, n);
    }
    Ok(n)
}

#[tauri::command]
async fn defender_status() -> Result<tools::protect::Defender, String> {
    blocking(|| {
        let status = platform::powershell("Get-MpComputerStatus | Select-Object AMServiceEnabled, AntivirusEnabled, RealTimeProtectionEnabled, AntivirusSignatureLastUpdated, QuickScanEndTime, FullScanEndTime | ConvertTo-Json -Compress").unwrap_or_default();
        let threats = platform::powershell("Get-MpThreat | Select-Object ThreatName, IsActive, SeverityID, Resources | ConvertTo-Json -Compress").unwrap_or_default();
        tools::protect::parse_defender(&status, &threats)
    })
    .await
}

/// "scan" (quick scan) or "update" (new definitions). True if Defender did it.
#[tauri::command]
async fn defender_run(dirs: tauri::State<'_, Dirs>, what: String) -> Result<bool, String> {
    let script = match what.as_str() {
        "scan" => "Start-MpScan -ScanType QuickScan -ErrorAction Stop",
        "update" => "Update-MpSignature -ErrorAction Stop",
        _ => return Err("what".into()),
    };
    let ok = blocking(move || platform::powershell(script).is_some()).await?;
    if ok && what == "scan" {
        act(&dirs.data, "scan", "", 0, 1);
    }
    Ok(ok)
}

// ── Tokkip's own look (YARA rules and checks) ─────────────────────────────

const QUARANTINE_FILE: &str = "cuarentena.json";
const IGNORED_FILE: &str = "ignorados.json";

#[tauri::command]
async fn guard_scan(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>) -> Result<tools::scan::Found, String> {
    let ignored: Vec<String> = store::load_json(&dirs.data, IGNORED_FILE);
    let data = dirs.data.clone();
    blocking(move || {
        let state = app.state::<App>();
        let p = progress(&app, "guard");
        let mut kept = HashMap::new();
        let mut found = tools::scan::scan(&tools::scan::places(), &ignored, &p, &mut |path, identity| {
            let id = state.id();
            kept.insert(id, (path, identity, Vec::new()));
            id
        });
        for f in &found.findings {
            if let Some(k) = kept.get_mut(&f.id) {
                k.2 = f.why.clone();
            }
        }
        state.found().guard = kept;
        if !found.cancelled {
            act(&data, "guard", "", 0, found.findings.len() as u64);
        }
        found.findings.truncate(500);
        found
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Moved {
    moved: Vec<u64>,
    /// Changed since the scan, or in use: left where they are.
    kept: Vec<u64>,
}

/// Moves the chosen findings into quarantine (the app's folder, under a name Windows won't run).
#[tauri::command]
async fn guard_quarantine(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Moved, String> {
    let chosen: Vec<(u64, PathBuf, fsx::Identity, Vec<String>)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.guard.get(id).map(|(p, i, w)| (*id, p.clone(), *i, w.clone()))).collect()
    };
    let data = dirs.data.clone();
    blocking(move || {
        let folder = data.join("cuarentena");
        let _ = std::fs::create_dir_all(&folder);
        let now = store::now_ms();
        let mut r = Moved { moved: Vec::new(), kept: Vec::new() };
        let mut list: Vec<tools::scan::Quarantined> = store::load_json(&data, QUARANTINE_FILE);
        let mut bytes = 0;
        for (i, (id, path, identity, why)) in chosen.into_iter().enumerate() {
            let to = folder.join(format!("{now}-{i}.cuarentena"));
            if fsx::identity(&path) != Some(identity) || tools::scan::move_file(&path, &to).is_err() {
                r.kept.push(id);
                continue;
            }
            bytes += identity.len;
            list.push(tools::scan::Quarantined {
                file: to.display().to_string(),
                original: path.display().to_string(),
                name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                size: identity.len,
                at: now,
                why,
            });
            r.moved.push(id);
        }
        store::save_json(&data, QUARANTINE_FILE, &list);
        if !r.moved.is_empty() {
            act(&data, "quarantine", "", bytes, r.moved.len() as u64);
        }
        r
    })
    .await
}

/// Leaves these files out of the next looks (by their content: a changed file is looked at again).
#[tauri::command]
async fn guard_ignore(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Vec<u64>, String> {
    let chosen: Vec<(u64, PathBuf)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.guard.get(id).map(|(p, _, _)| (*id, p.clone()))).collect()
    };
    let data = dirs.data.clone();
    blocking(move || {
        let mut list: Vec<String> = store::load_json(&data, IGNORED_FILE);
        let mut done = Vec::new();
        for (id, path) in chosen {
            if let Ok(bytes) = std::fs::read(&path) {
                let hash = blake3::hash(&bytes).to_hex().to_string();
                if !list.contains(&hash) {
                    list.push(hash);
                }
                done.push(id);
            }
        }
        store::save_json(&data, IGNORED_FILE, &list);
        done
    })
    .await
}

#[tauri::command]
fn quarantine_list(dirs: tauri::State<Dirs>) -> Vec<tools::scan::Quarantined> {
    let mut list: Vec<tools::scan::Quarantined> = store::load_json(&dirs.data, QUARANTINE_FILE);
    list.retain(|q| std::path::Path::new(&q.file).exists());
    list.reverse();
    list
}

/// Puts a quarantined file back where it was ("taken" if something else is there now).
#[tauri::command]
async fn quarantine_restore(dirs: tauri::State<'_, Dirs>, file: String) -> Result<(), String> {
    let data = dirs.data.clone();
    blocking(move || {
        let mut list: Vec<tools::scan::Quarantined> = store::load_json(&data, QUARANTINE_FILE);
        let q = list.iter().find(|q| q.file == file).cloned().ok_or("unknown")?;
        tools::scan::restore(&q)?;
        list.retain(|x| x.file != file);
        store::save_json(&data, QUARANTINE_FILE, &list);
        Ok(())
    })
    .await?
}

/// Deletes a quarantined file for good (the page says so first).
#[tauri::command]
async fn quarantine_delete(dirs: tauri::State<'_, Dirs>, file: String) -> Result<bool, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let mut list: Vec<tools::scan::Quarantined> = store::load_json(&data, QUARANTINE_FILE);
        if !list.iter().any(|q| q.file == file) {
            return false;
        }
        let ok = std::fs::remove_file(&file).is_ok() || !std::path::Path::new(&file).exists();
        if ok {
            list.retain(|x| x.file != file);
            store::save_json(&data, QUARANTINE_FILE, &list);
        }
        ok
    })
    .await
}

/// Takes the redirecting lines out of the hosts file, after a copy in the app's folder.
#[tauri::command]
async fn hosts_fix(dirs: tauri::State<'_, Dirs>) -> Result<u64, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let path = tools::scan::hosts_path();
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let bad = tools::scan::hosts_tampering(&text);
        if bad.is_empty() {
            return Ok(0);
        }
        std::fs::write(data.join(format!("hosts-{}.bak", store::now_ms())), &text).map_err(|e| e.to_string())?;
        std::fs::write(&path, tools::scan::hosts_without(&text, &bad)).map_err(|e| e.to_string())?;
        act(&data, "hosts", "", 0, bad.len() as u64);
        Ok(bad.len() as u64)
    })
    .await?
}

#[tauri::command]
async fn firewall_review() -> Result<tools::protect::Firewall, String> {
    blocking(|| {
        let profiles = platform::powershell("Get-NetFirewallProfile | Select-Object Name, Enabled | ConvertTo-Json -Compress").unwrap_or_default();
        let rules = platform::powershell(
            "Get-NetFirewallRule -Direction Inbound -Action Allow -Enabled True | ForEach-Object { $p = ($_ | Get-NetFirewallApplicationFilter).Program; if ($p) { [pscustomobject]@{ Name = $_.Name; DisplayName = $_.DisplayName; Program = [Environment]::ExpandEnvironmentVariables($p) } } } | ConvertTo-Json -Compress",
        )
        .unwrap_or_default();
        tools::protect::parse_firewall(&profiles, &rules, &|p| std::path::Path::new(p).exists())
    })
    .await
}

/// "on" turns every profile on; otherwise disables the rules named (as administrator).
#[tauri::command]
async fn firewall_fix(dirs: tauri::State<'_, Dirs>, what: String, rules: Vec<String>) -> Result<bool, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let ok = if what == "on" {
            platform::powershell("Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True -ErrorAction Stop").is_some()
        } else {
            rules.iter().all(|r| platform::powershell(&format!("Disable-NetFirewallRule -Name {} -ErrorAction Stop", tools::protect::ps_quote(r))).is_some())
        };
        if ok {
            act(&data, "firewall", &what, 0, rules.len().max(1) as u64);
        }
        ok
    })
    .await
}

// ── Mantenimiento ─────────────────────────────────────────────────────────

const BACKUPS_FILE: &str = "registro.json";

#[tauri::command]
async fn registry_scan(app: tauri::AppHandle) -> Result<Vec<tools::care::Orphan>, String> {
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let list = tools::care::find_orphans(&mut |k| {
            let id = state.id();
            kept.insert(id, k);
            id
        });
        state.found().orphans = kept;
        list
    })
    .await
}

/// Backs up each chosen entry to a .reg file, then removes it. Returns the ids removed.
#[tauri::command]
async fn registry_fix(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Vec<u64>, String> {
    let chosen: Vec<(u64, tools::care::OrphanKey)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.orphans.get(id).map(|k| (*id, k.clone()))).collect()
    };
    if chosen.iter().any(|(_, k)| k.machine) && !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let folder = data.join("registro");
        let _ = std::fs::create_dir_all(&folder);
        let now = store::now_ms();
        let mut done = Vec::new();
        for (i, (id, k)) in chosen.iter().enumerate() {
            let file = folder.join(format!("{now}-{i}.reg"));
            if tools::care::remove_orphan(k, &file).is_ok() {
                done.push(*id);
                let mut list: Vec<tools::care::Backup> = store::load_json(&data, BACKUPS_FILE);
                list.push(tools::care::Backup { at: now, file: file.display().to_string(), entries: 1 });
                store::save_json(&data, BACKUPS_FILE, &list);
            }
        }
        if !done.is_empty() {
            act(&data, "registry", "", 0, done.len() as u64);
        }
        done
    })
    .await
}

// ── Menú contextual ───────────────────────────────────────────────────────

#[tauri::command]
async fn menu_scan(app: tauri::AppHandle) -> Result<Vec<tools::menu::MenuEntry>, String> {
    blocking(move || {
        let state = app.state::<App>();
        let mut kept = HashMap::new();
        let list = tools::menu::scan(&mut |k| {
            let id = state.id();
            kept.insert(id, k);
            id
        });
        state.found().menu = kept;
        list
    })
    .await
}

/// Switches a right-click entry off or on. Windows' own entries are never changed.
#[tauri::command]
async fn menu_set(app: tauri::AppHandle, id: u64, on: bool) -> Result<(), String> {
    let key = app.state::<App>().found().menu.get(&id).cloned().ok_or("unknown")?;
    if key.machine && !platform::is_elevated() {
        return Err("admin".into());
    }
    if key.verb && tools::menu::is_protected_verb(&key.name)
        || !key.verb && tools::menu::clsid_in(&key.name).is_some_and(|c| tools::menu::is_protected_clsid(&c))
    {
        return Err("protected".into());
    }
    let handle = app.clone();
    blocking(move || {
        tools::menu::set(&key, on)?;
        // A handler is renamed when switched: keep the new name for the next change.
        let mut next = key.clone();
        next.enabled = on;
        if !key.verb {
            next.name = key.handler_name(on);
        }
        handle.state::<App>().found().menu.insert(id, next);
        Ok(())
    })
    .await?
}

/// Backs up each chosen entry to a .reg file (restorable from Maintenance → Registry), then removes it.
#[tauri::command]
async fn menu_remove(app: tauri::AppHandle, dirs: tauri::State<'_, Dirs>, ids: Vec<u64>) -> Result<Vec<u64>, String> {
    let chosen: Vec<(u64, tools::menu::MenuKey)> = {
        let state = app.state::<App>();
        let found = state.found();
        ids.iter().filter_map(|id| found.menu.get(id).map(|k| (*id, k.clone()))).collect()
    };
    if chosen.iter().any(|(_, k)| k.machine) && !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let folder = data.join("registro");
        let _ = std::fs::create_dir_all(&folder);
        let now = store::now_ms();
        let mut done = Vec::new();
        for (i, (id, k)) in chosen.iter().enumerate() {
            if k.verb && tools::menu::is_protected_verb(&k.name) {
                continue;
            }
            let file = folder.join(format!("{now}-menu-{i}.reg"));
            if tools::menu::remove(k, &file).is_ok() {
                done.push(*id);
                let mut list: Vec<tools::care::Backup> = store::load_json(&data, BACKUPS_FILE);
                list.push(tools::care::Backup { at: now, file: file.display().to_string(), entries: 1 });
                store::save_json(&data, BACKUPS_FILE, &list);
            }
        }
        if !done.is_empty() {
            act(&data, "menu", "", 0, done.len() as u64);
        }
        done
    })
    .await
}

#[tauri::command]
fn registry_backups(dirs: tauri::State<Dirs>) -> Vec<tools::care::Backup> {
    let mut list: Vec<tools::care::Backup> = store::load_json(&dirs.data, BACKUPS_FILE);
    list.retain(|b| std::path::Path::new(&b.file).exists());
    list.reverse();
    list
}

/// Puts back a backed-up entry (reg import). Machine entries need administrator rights.
#[tauri::command]
async fn registry_restore(dirs: tauri::State<'_, Dirs>, file: String) -> Result<bool, String> {
    let list: Vec<tools::care::Backup> = store::load_json(&dirs.data, BACKUPS_FILE);
    if !list.iter().any(|b| b.file == file) {
        return Err("unknown".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let ok = platform::run_hidden("reg.exe", &["import", &file]).is_some_and(|(ok, _)| ok);
        if ok {
            let mut list: Vec<tools::care::Backup> = store::load_json(&data, BACKUPS_FILE);
            list.retain(|b| b.file != file);
            store::save_json(&data, BACKUPS_FILE, &list);
            let _ = std::fs::remove_file(&file);
        }
        ok
    })
    .await
}

/// Windows' own repairs: "sfc", "dism", "chkdsk" (scan only) or "optimize" (TRIM or defragment the system drive).
#[tauri::command]
async fn repair_run(dirs: tauri::State<'_, Dirs>, what: String) -> Result<bool, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let data = dirs.data.clone();
    blocking(move || {
        let ok = match what.as_str() {
            "sfc" => platform::run_hidden("sfc.exe", &["/scannow"]).is_some_and(|(ok, _)| ok),
            "dism" => platform::run_hidden("DISM.exe", &["/Online", "/Cleanup-Image", "/RestoreHealth"]).is_some_and(|(ok, _)| ok),
            "chkdsk" => platform::run_hidden("chkdsk.exe", &[&drive, "/scan"]).is_some_and(|(ok, _)| ok),
            "optimize" => platform::run_hidden("defrag.exe", &[&drive, "/O"]).is_some_and(|(ok, _)| ok),
            _ => false,
        };
        if ok {
            act(&data, "repair", &what, 0, 1);
        }
        ok
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RestorePoint {
    number: u64,
    description: String,
    at: u64,
}

#[tauri::command]
async fn restore_points() -> Result<Vec<RestorePoint>, String> {
    blocking(|| {
        let out = platform::powershell("Get-ComputerRestorePoint | Select-Object SequenceNumber, Description, @{n='At';e={[DateTimeOffset]::new($_.ConvertToDateTime($_.CreationTime)).ToUnixTimeMilliseconds()}} | ConvertTo-Json -Compress").unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap_or(serde_json::Value::Null);
        let items = match v {
            serde_json::Value::Array(a) => a,
            serde_json::Value::Null => Vec::new(),
            one => vec![one],
        };
        let mut list: Vec<RestorePoint> = items
            .iter()
            .map(|i| RestorePoint {
                number: i["SequenceNumber"].as_u64().unwrap_or(0),
                description: i["Description"].as_str().unwrap_or_default().to_string(),
                at: i["At"].as_u64().unwrap_or(0),
            })
            .collect();
        list.sort_by(|a, b| b.at.cmp(&a.at));
        list
    })
    .await
}

/// Makes a restore point now (administrator; Windows allows one a day unless told otherwise).
#[tauri::command]
async fn restore_point_create(dirs: tauri::State<'_, Dirs>) -> Result<bool, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let data = dirs.data.clone();
    blocking(move || {
        let ok = platform::powershell("Checkpoint-Computer -Description 'Tokkip Healthy PC' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop").is_some();
        if ok {
            act(&data, "restorePoint", "", 0, 1);
        }
        ok
    })
    .await
}

/// What Windows Update offers for this PC's devices, with Tokkip's word on each.
#[tauri::command]
async fn drivers_scan() -> Result<Vec<tools::drivers::DriverUpdate>, String> {
    blocking(|| platform::powershell(tools::drivers::SCAN).map(|out| tools::drivers::parse_scan(&out)).ok_or_else(|| "scan".to_string()))
        .await?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DriversDone {
    #[serde(flatten)]
    result: tools::drivers::Installed,
    /// Whether the restore point asked for was made first.
    restore_point: bool,
}

/// Installs the chosen driver updates (administrator), after a restore point if asked.
#[tauri::command]
async fn drivers_install(dirs: tauri::State<'_, Dirs>, ids: Vec<String>, restore_point: bool) -> Result<DriversDone, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let script = tools::drivers::install_script(&ids).ok_or("ids")?;
    let data = dirs.data.clone();
    blocking(move || {
        let made = restore_point
            && platform::powershell("Checkpoint-Computer -Description 'Tokkip Healthy PC: before drivers' -RestorePointType DEVICE_DRIVER_INSTALL -ErrorAction Stop").is_some();
        if made {
            act(&data, "restorePoint", "", 0, 1);
        }
        let result = platform::powershell(&script).and_then(|out| tools::drivers::parse_install(&out)).ok_or("install")?;
        act(&data, "drivers", "", 0, u64::from(result.installed));
        Ok(DriversDone { result, restore_point: made })
    })
    .await?
}

/// Opens Windows' System Restore, where a point is chosen and applied.
#[tauri::command]
fn restore_open() {
    let _ = std::process::Command::new("rstrui.exe").spawn();
}

#[tauri::command]
fn activity_list(dirs: tauri::State<Dirs>) -> Vec<tools::care::Done> {
    let mut list: Vec<tools::care::Done> = store::load_json(&dirs.data, tools::care::ACTIVITY_FILE);
    list.reverse();
    list
}

const ROUTINE_FILE: &str = "rutina.json";

#[tauri::command]
fn routine_get(dirs: tauri::State<Dirs>) -> tools::care::Routine {
    let mut r: tools::care::Routine = store::load_json(&dirs.data, ROUTINE_FILE);
    // Windows is the truth: a task deleted by hand means it's off.
    if r.on && !platform::run_hidden("schtasks.exe", &["/Query", "/TN", tools::care::TASK]).is_some_and(|(ok, _)| ok) {
        r.on = false;
    }
    r
}

/// Turns the weekly clean on (at that day and hour) or off.
#[tauri::command]
fn routine_set(dirs: tauri::State<Dirs>, routine: tools::care::Routine) -> Result<(), String> {
    set_routine(&dirs.data, routine)
}

fn set_routine(data: &std::path::Path, routine: tools::care::Routine) -> Result<(), String> {
    let ok = if routine.on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
        let args = tools::care::task_args(&routine, &exe);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        platform::run_hidden("schtasks.exe", &args).is_some_and(|(ok, _)| ok)
    } else {
        platform::run_hidden("schtasks.exe", &["/Delete", "/TN", tools::care::TASK, "/F"]);
        true
    };
    if !ok {
        return Err("schtasks".into());
    }
    store::save_json(data, ROUTINE_FILE, &routine);
    act(data, "routine", if routine.on { "on" } else { "off" }, 0, 1);
    Ok(())
}

// ── Optimizar, el modo técnico y la bienvenida ────────────────────────────

#[tauri::command]
async fn pc_info() -> tools::optimize::PcInfo {
    tauri::async_runtime::spawn_blocking(tools::optimize::pc_info).await.unwrap_or_default()
}

#[tauri::command]
async fn power_get() -> tools::optimize::Power {
    tauri::async_runtime::spawn_blocking(|| tools::optimize::power(tools::optimize::is_laptop())).await.unwrap_or_default()
}

#[tauri::command]
fn power_set(dirs: tauri::State<Dirs>, guid: String) -> Result<(), String> {
    tools::optimize::set_power(&guid)?;
    act(&dirs.data, "power", tools::optimize::plan_name(&guid), 0, 1);
    Ok(())
}

#[tauri::command]
fn visuals_get() -> tools::optimize::Visuals {
    tools::optimize::visuals()
}

#[tauri::command]
fn visuals_set(dirs: tauri::State<Dirs>, visuals: tools::optimize::Visuals) -> Result<(), String> {
    tools::optimize::set_visuals(visuals)?;
    act(&dirs.data, "visuals", if visuals.animations { "on" } else { "off" }, 0, 1);
    Ok(())
}

/// Windows' accent colour, for "Windows' colour" in Settings.
#[tauri::command]
fn accent_color() -> Option<String> {
    tools::optimize::accent()
}

#[tauri::command]
fn autostart_get() -> bool {
    tools::optimize::autostart()
}

#[tauri::command]
fn autostart_set(on: bool) -> Result<(), String> {
    tools::optimize::set_autostart(on)
}

/// What the page keeps between runs (the optimization's undo, the welcome, the technician's session).
#[tauri::command]
fn memo_get(dirs: tauri::State<Dirs>, name: String) -> serde_json::Value {
    match tools::optimize::memo_file(&name) {
        Some(f) => store::load_json::<Option<serde_json::Value>>(&dirs.data, f).unwrap_or(serde_json::Value::Null),
        None => serde_json::Value::Null,
    }
}

#[tauri::command]
fn memo_set(dirs: tauri::State<Dirs>, name: String, value: serde_json::Value) -> Result<(), String> {
    let f = tools::optimize::memo_file(&name).ok_or("name")?;
    store::save_json(&dirs.data, f, &value);
    Ok(())
}

/// Hands the PC over: the welcome waits for the next sign-in (or the next time the app opens).
#[tauri::command]
fn handover(dirs: tauri::State<Dirs>, on: bool) -> Result<(), String> {
    tools::optimize::welcome_next_signin(on)?;
    if on {
        act(&dirs.data, "handover", "", 0, 1);
    }
    Ok(())
}

#[tauri::command]
fn pc_shutdown() -> bool {
    tools::optimize::shutdown()
}

/// Saves the maintenance report in Documents\Tokkip and opens it.
#[tauri::command]
fn report_save(dirs: tauri::State<Dirs>, html: String, stamp: String) -> Result<String, String> {
    let dir = tools::optimize::reports_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(tools::optimize::report_name(&stamp));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    act(&dirs.data, "report", &path.display().to_string(), 0, 1);
    report_open(path.display().to_string());
    Ok(path.display().to_string())
}

#[tauri::command]
fn report_open(path: String) {
    let p = std::path::PathBuf::from(&path);
    if p.starts_with(tools::optimize::reports_dir()) && p.extension().is_some_and(|e| e == "html") {
        #[cfg(windows)]
        let _ = platform::run_hidden("explorer.exe", &[&path]);
    }
}

/// The temperatures Windows gives (disks, graphics cards, thermal zones).
#[tauri::command]
async fn temps() -> tools::temps::Temps {
    blocking(tools::temps::read).await.unwrap_or_default()
}

// ── Windows: su versión y sus propias actualizaciones ─────────────────────

#[tauri::command]
fn windows_version() -> tools::winupdate::WinVersion {
    tools::winupdate::version()
}

#[tauri::command]
async fn windows_updates() -> Result<Vec<tools::winupdate::WinUpdate>, String> {
    blocking(|| platform::powershell(tools::winupdate::SCAN).map(|out| tools::winupdate::parse_scan(&out)).ok_or_else(|| "scan".to_string()))
        .await?
}

/// Installs Windows' own pending updates (administrator).
#[tauri::command]
async fn windows_updates_install(dirs: tauri::State<'_, Dirs>, ids: Vec<String>) -> Result<tools::drivers::Installed, String> {
    if !platform::is_elevated() {
        return Err("admin".into());
    }
    let script = tools::winupdate::install_script(&ids).ok_or("ids")?;
    let data = dirs.data.clone();
    blocking(move || {
        let result = platform::powershell(&script).and_then(|out| tools::drivers::parse_install(&out)).ok_or("install")?;
        act(&data, "windowsUpdate", "", 0, u64::from(result.installed));
        Ok(result)
    })
    .await?
}

/// Opens Settings › Windows Update.
#[tauri::command]
fn windows_update_open() {
    #[cfg(windows)]
    let _ = platform::run_hidden("explorer.exe", &["ms-settings:windowsupdate"]);
}

// ── La versión anterior ───────────────────────────────────────────────────

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OldVersion {
    /// Its settings are here and haven't been brought over.
    data: bool,
    /// It's still installed.
    installed: bool,
    plan: Option<legacy::Plan>,
}

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[tauri::command]
async fn old_version(dirs: tauri::State<'_, Dirs>) -> Result<OldVersion, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let dir = appdata().and_then(|a| legacy::pending(&a, &data));
        OldVersion { data: dir.is_some(), installed: legacy::installed().is_some(), plan: dir.map(|d| legacy::read_plan(&d)) }
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Replaced {
    /// What was brought over (the page applies the theme and language).
    plan: Option<legacy::Plan>,
    /// Its uninstaller ran (you may have said no to Windows' question).
    uninstalled: bool,
}

/// Brings the old app's settings over (once), then uninstalls it: its startup task and
/// Run entry go too. Its data stays where it was.
#[tauri::command]
async fn old_version_replace(dirs: tauri::State<'_, Dirs>) -> Result<Replaced, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let mut plan = None;
        if let Some(dir) = appdata().and_then(|a| legacy::pending(&a, &data)) {
            let p = legacy::read_plan(&dir);
            if let Some(r) = p.routine.clone() {
                let _ = set_routine(&data, r);
            }
            if let Some(g) = p.game.clone() {
                if !data.join(GAME_CONFIG).exists() {
                    store::save_json(&data, GAME_CONFIG, &g);
                }
            }
            if p.freed > 0 {
                let mut m = store::load(&data);
                m.total_freed += p.freed;
                m.cleans += p.cleans;
                if p.last_clean > m.last_clean {
                    m.last_clean = p.last_clean;
                }
                store::save(&data, &m);
            }
            store::save_json(&data, legacy::DONE_FILE, &serde_json::json!({ "at": store::now_ms(), "from": dir.display().to_string(), "plan": &p }));
            act(&data, "imported", "", p.freed, 1);
            plan = Some(p);
        }
        // What it left running: its startup task and its Run entry.
        for task in ["TokkipHealthyPCStartup", "KuduStartup"] {
            let _ = platform::run_hidden("schtasks.exe", &["/Delete", "/TN", task, "/F"]);
        }
        legacy_run_entries();
        let mut uninstalled = false;
        if let Some((program, args)) = legacy::installed() {
            let list = args.iter().map(|a| tools::protect::ps_quote(a)).collect::<Vec<_>>().join(",");
            let script = format!(
                "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
                tools::protect::ps_quote(&program),
                if list.is_empty() { "@()".to_string() } else { list }
            );
            uninstalled = platform::powershell(&script).is_some() && legacy::installed().is_none();
            if uninstalled {
                act(&data, "replaced", "", 0, 1);
            }
        }
        Ok(Replaced { plan, uninstalled })
    })
    .await?
}

/// Takes out the old app's "open with Windows" entries (they point into its folder).
#[cfg(windows)]
fn legacy_run_entries() {
    use winreg::enums::*;
    let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let Ok(k) = winreg::RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(run, KEY_ALL_ACCESS) else { return };
    let names: Vec<String> = k
        .enum_values()
        .flatten()
        .filter(|(_, v)| v.to_string().to_lowercase().contains(r"\program files\tokkip healthy pc\"))
        .map(|(n, _)| n)
        .collect();
    for n in names {
        let _ = k.delete_value(n);
    }
}

#[cfg(not(windows))]
fn legacy_run_entries() {}

/// The weekly clean, run by Windows' Task Scheduler with --limpiar: no window.
/// Cleans what's safe and needs no permission (not the Recycle Bin, not what's
/// open), remembers it, and tells Tokkip PC.
pub fn scheduled_clean() {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let data = PathBuf::from(appdata).join("mx.loperstack.tokkiphealthypc");
    let scans = tools::cleaner::scan_all();
    let ids: Vec<String> = scans.iter().filter(|r| !r.admin && !r.running && r.id != "recycle-bin" && r.bytes > 0).map(|r| r.id.clone()).collect();
    let report = tools::cleaner::clean(&ids);
    let mut m = store::load(&data);
    if report.files > 0 {
        m.last_clean = store::now_ms();
        m.last_freed = report.freed;
        m.total_freed += report.freed;
        m.cleans += 1;
        store::save(&data, &m);
    }
    act(&data, "clean", "routine", report.freed, report.files);
    let (total, free) = platform::system_disk();
    let (score, _, _) = health::assess(total, free, m.last_clean, store::now_ms());
    if report.freed > 0 {
        let gb = report.freed as f64 / 1024f64.powi(3);
        let size = if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", report.freed as f64 / 1024f64.powi(2)) };
        notice::write(score, "party", "clean", &format!("Hice la limpieza de la semana: liberé {size}."), Some(report.freed));
    }
}

// ── Mantenimiento a distancia ──────────────────────────────────────────────

fn data_dir_outside_app() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("mx.loperstack.tokkiphealthypc"))
}

/// Run by Windows' Task Scheduler every 30 minutes (--reportar): no window.
pub fn scheduled_report() {
    let Some(data) = data_dir_outside_app() else { return };
    if tools::monitor::load(&data).on {
        let _ = tools::monitor::send(&data, false);
    } else {
        // Left the monitoring (or the panel removed it): the task goes too.
        let _ = platform::run_hidden("schtasks.exe", &["/Delete", "/TN", tools::monitor::TASK, "/F"]);
    }
}

#[tauri::command]
fn monitor_get(dirs: tauri::State<Dirs>) -> tools::monitor::Enrollment {
    tools::monitor::load(&dirs.data)
}

/// Enrolls this PC with the client's code, starts the 30-minute task and sends the first report.
#[tauri::command]
async fn monitor_enroll(dirs: tauri::State<'_, Dirs>, code: String, name: String, server: Option<String>) -> Result<tools::monitor::Enrollment, String> {
    let data = dirs.data.clone();
    blocking(move || {
        let server = server.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| tools::monitor::SERVER.to_string());
        let mut e = tools::monitor::enroll(&data, &server, &code, &name)?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
        let args = tools::monitor::task_args(&exe);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if !platform::run_hidden("schtasks.exe", &args).is_some_and(|(ok, _)| ok) && cfg!(windows) {
            tools::monitor::leave(&data);
            return Err("schtasks".into());
        }
        act(&data, "monitor", "on", 0, 1);
        if let Ok(colour) = tools::monitor::send(&data, true) {
            e = tools::monitor::load(&data);
            e.colour = colour;
        }
        Ok(e)
    })
    .await?
}

#[tauri::command]
async fn monitor_leave(dirs: tauri::State<'_, Dirs>) -> Result<(), String> {
    let data = dirs.data.clone();
    blocking(move || {
        tools::monitor::leave(&data);
        let _ = platform::run_hidden("schtasks.exe", &["/Delete", "/TN", tools::monitor::TASK, "/F"]);
        act(&data, "monitor", "off", 0, 1);
    })
    .await
}

/// Sends a report now (after a maintenance, or from the button).
#[tauri::command]
async fn monitor_send(dirs: tauri::State<'_, Dirs>) -> Result<String, String> {
    let data = dirs.data.clone();
    blocking(move || tools::monitor::send(&data, true)).await?
}

/// Sends the technician's report to the panel.
#[tauri::command]
async fn monitor_doc(dirs: tauri::State<'_, Dirs>, title: String, html: String) -> Result<(), String> {
    let data = dirs.data.clone();
    blocking(move || tools::monitor::send_doc(&data, &title, &html)).await?
}

// ── Its own updates ─────────────────────────────────────────────────────────

/// Is there a newer Healthy PC? None when this is the newest.
#[tauri::command]
async fn app_update_check() -> Result<Option<updater::Update>, String> {
    blocking(updater::check).await?
}

/// Downloads the new version (progress as "update-progress" 0..1), checks it,
/// starts its installer silently and quits; the installer opens the app again.
#[tauri::command]
async fn app_update_install(app: tauri::AppHandle, update: updater::Update) -> Result<(), String> {
    let handle = app.clone();
    let dir = std::env::temp_dir().join("TokkipHealthyPC-actualizacion");
    let path = blocking(move || updater::download(&update, &dir, |p| {
        let _ = handle.emit("update-progress", p);
    }))
    .await??;
    updater::install(&path)?;
    app.exit(0);
    Ok(())
}

// ── General ───────────────────────────────────────────────────────────────

/// Opens the app again as administrator and closes this one. False if Windows said no.
#[tauri::command]
fn relaunch_admin(app: tauri::AppHandle) -> bool {
    if platform::relaunch_elevated() {
        app.exit(0);
        true
    } else {
        false
    }
}

/// Tells Tokkip PC (the island) how the PC is, in the user's own words.
#[tauri::command]
fn tokkip_notice(score: u32, mood: String, kind: String, message: String, bytes: Option<u64>) {
    notice::write(score, &mood, &kind, &message, bytes);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(App { monitor: Mutex::new(None), found: Mutex::new(Found::default()), next: AtomicU64::new(0), cancel: Arc::new(AtomicBool::new(false)) })
        .setup(|app| {
            let data = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("tokkip-healthy"));
            // Game mode left on by a closed app: put things back.
            game_off_in(&data);
            watch_games(app.handle().clone(), data.clone());
            app.manage(Dirs { data });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pc_info,
            windows_version,
            temps,
            windows_updates,
            windows_updates_install,
            windows_update_open,
            power_get,
            power_set,
            visuals_get,
            visuals_set,
            autostart_get,
            accent_color,
            autostart_set,
            memo_get,
            memo_set,
            handover,
            pc_shutdown,
            report_save,
            report_open,
            health,
            cleaner_scan,
            cleaner_clean,
            drives,
            space_history,
            cancel,
            storage_analyze,
            big_remove,
            duplicates_find,
            duplicates_remove,
            empty_find,
            empty_remove,
            downloads_find,
            downloads_remove,
            reveal,
            shred_describe,
            shred,
            startup_list,
            startup_set,
            programs_list,
            program_uninstall,
            leftovers_remove,
            preinstalled_list,
            preinstalled_remove,
            updates_list,
            update_run,
            perf_sample,
            perf_end,
            services_list,
            service_set,
            game_status,
            game_config,
            game_config_set,
            game_on,
            game_off,
            network_fix,
            privacy_list,
            privacy_set,
            traces_list,
            traces_clear,
            defender_status,
            defender_run,
            app_update_check,
            app_update_install,
            monitor_get,
            monitor_enroll,
            monitor_leave,
            monitor_send,
            monitor_doc,
            guard_scan,
            guard_quarantine,
            guard_ignore,
            quarantine_list,
            quarantine_restore,
            quarantine_delete,
            hosts_fix,
            firewall_review,
            firewall_fix,
            registry_scan,
            registry_fix,
            registry_backups,
            registry_restore,
            menu_scan,
            menu_set,
            menu_remove,
            repair_run,
            restore_points,
            restore_point_create,
            restore_open,
            drivers_scan,
            drivers_install,
            activity_list,
            routine_get,
            routine_set,
            old_version,
            old_version_replace,
            relaunch_admin,
            tokkip_notice
        ])
        .build(tauri::generate_context!())
        .expect("Tokkip Healthy PC no pudo arrancar")
        .run(|app, event| {
            // Game mode lasts while the app is open: closing it puts things back.
            if let tauri::RunEvent::Exit = event {
                game_off_in(&app.state::<Dirs>().data);
            }
        });
}
