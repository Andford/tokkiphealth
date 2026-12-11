// Temperatures, as far as Windows gives them without a driver of ours:
// - disks: what each disk reports itself (SMART, through Windows' storage
//   reliability counters; needs administrator),
// - graphics cards: what the driver tells Windows (the same as Task
//   Manager's GPU temperature; usually only dedicated cards),
// - the processor: only the ACPI thermal zones some PCs expose, which are
//   an approximation (a real CPU temperature needs a kernel driver, which we
//   don't install on anybody's PC).
// What can't be read is left out, never made up.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Temp {
    /// "cpu", "disk" or "gpu".
    pub kind: String,
    pub name: String,
    /// Degrees Celsius.
    pub celsius: f32,
    /// What the part itself says is too hot, when it says (disks).
    pub max: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Temps {
    pub list: Vec<Temp>,
    /// Disks only report as administrator.
    pub needs_admin: bool,
}

/// Disks (with their reliability counters) and the thermal zones, one JSON line each.
pub const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-PhysicalDisk | ForEach-Object {
  $r = $_ | Get-StorageReliabilityCounter
  [pscustomobject]@{ kind = 'disk'; name = "$($_.FriendlyName)"; t = $r.Temperature; max = $r.TemperatureMax } | ConvertTo-Json -Compress
}
Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation | ForEach-Object {
  [pscustomobject]@{ kind = 'zone'; name = "$($_.Name)"; t = $_.HighPrecisionTemperature } | ConvertTo-Json -Compress
}
"#;

/// Plausible readings only: sensors that aren't there report 0, or nonsense.
fn plausible(c: f32) -> bool {
    (5.0..=125.0).contains(&c)
}

/// Thermal zones give tenths of a kelvin. Many PCs expose a fixed 27.85 °C
/// (a placeholder, not a sensor): that one is dropped.
pub fn zone_celsius(tenths_kelvin: f64) -> Option<f32> {
    let c = (tenths_kelvin / 10.0 - 273.15) as f32;
    (plausible(c) && (c - 27.85).abs() > 0.05).then_some((c * 10.0).round() / 10.0)
}

pub fn parse(out: &str) -> Vec<Temp> {
    let mut list = Vec::new();
    let mut zone = 0;
    for v in out.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok()) {
        let name = v["name"].as_str().unwrap_or("").trim().to_string();
        match v["kind"].as_str() {
            Some("disk") => {
                let Some(t) = v["t"].as_f64().map(|t| t as f32).filter(|t| plausible(*t)) else { continue };
                let max = v["max"].as_f64().map(|m| m as f32).filter(|m| plausible(*m) && *m > t);
                list.push(Temp { kind: "disk".into(), name, celsius: t, max });
            }
            Some("zone") => {
                if let Some(c) = v["t"].as_f64().and_then(zone_celsius) {
                    zone += 1;
                    list.push(Temp { kind: "cpu".into(), name: format!("zone{zone}"), celsius: c, max: None });
                }
            }
            _ => {}
        }
    }
    // One processor reading is enough: the hottest zone.
    let hottest = list.iter().filter(|t| t.kind == "cpu").map(|t| t.celsius).fold(f32::MIN, f32::max);
    let mut kept_cpu = false;
    list.retain(|t| {
        if t.kind != "cpu" {
            return true;
        }
        let keep = !kept_cpu && t.celsius == hottest;
        kept_cpu |= keep;
        keep
    });
    list
}

/// Graphics cards' temperatures, from what their drivers tell Windows (deci-kelvin).
#[cfg(windows)]
pub fn gpus() -> Vec<Temp> {
    use windows::Wdk::Graphics::Direct3D::*;
    let mut out = Vec::new();
    unsafe {
        let mut e = D3DKMT_ENUMADAPTERS2::default();
        if D3DKMTEnumAdapters2(&mut e).is_err() || e.NumAdapters == 0 {
            return out;
        }
        let mut adapters = vec![D3DKMT_ADAPTERINFO::default(); e.NumAdapters as usize];
        e.pAdapters = adapters.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut e).is_err() {
            return out;
        }
        for a in adapters.iter().take(e.NumAdapters as usize) {
            let mut perf = D3DKMT_ADAPTER_PERFDATA::default();
            let mut q = D3DKMT_QUERYADAPTERINFO {
                hAdapter: a.hAdapter,
                Type: KMTQAITYPE_ADAPTERPERFDATA,
                pPrivateDriverData: &mut perf as *mut _ as *mut core::ffi::c_void,
                PrivateDriverDataSize: core::mem::size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
            };
            let temp = if D3DKMTQueryAdapterInfo(&mut q).is_ok() { perf.Temperature } else { 0 };
            let mut reg = D3DKMT_ADAPTERREGISTRYINFO::default();
            let mut q = D3DKMT_QUERYADAPTERINFO {
                hAdapter: a.hAdapter,
                Type: KMTQAITYPE_ADAPTERREGISTRYINFO,
                pPrivateDriverData: &mut reg as *mut _ as *mut core::ffi::c_void,
                PrivateDriverDataSize: core::mem::size_of::<D3DKMT_ADAPTERREGISTRYINFO>() as u32,
            };
            let name = if D3DKMTQueryAdapterInfo(&mut q).is_ok() {
                let s = &reg.AdapterString;
                String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]).trim().to_string()
            } else {
                String::new()
            };
            let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter });
            let c = temp as f32 / 10.0 - 273.15;
            if temp > 0 && plausible(c) && !out.iter().any(|t: &Temp| t.name == name) {
                out.push(Temp { kind: "gpu".into(), name, celsius: (c * 10.0).round() / 10.0, max: None });
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn gpus() -> Vec<Temp> {
    Vec::new()
}

pub fn read() -> Temps {
    let mut list = crate::platform::powershell(SCRIPT).map(|o| parse(&o)).unwrap_or_default();
    list.extend(gpus());
    let has_disk = list.iter().any(|t| t.kind == "disk");
    Temps { needs_admin: !has_disk && !crate::platform::is_elevated(), list }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_disks_and_the_hottest_real_zone() {
        let out = r#"{"kind":"disk","name":"Samsung SSD 980 1TB","t":41,"max":82}
{"kind":"disk","name":"WDC WD10EZEX","t":null,"max":null}
{"kind":"zone","name":"\\_TZ.THM0","t":3010}
{"kind":"zone","name":"\\_TZ.TZ01","t":3332}
{"kind":"zone","name":"\\_TZ.TZ02","t":0}"#;
        let l = parse(out);
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!(l[0], Temp { kind: "disk".into(), name: "Samsung SSD 980 1TB".into(), celsius: 41.0, max: Some(82.0) });
        assert_eq!(l[1].kind, "cpu");
        assert!((l[1].celsius - 60.1).abs() < 0.01);
    }

    #[test]
    fn drops_placeholders() {
        assert_eq!(zone_celsius(3010.0), None, "27.85 °C is the usual fake zone");
        assert_eq!(zone_celsius(0.0), None);
        assert!((zone_celsius(3232.0).unwrap() - 50.05).abs() < 0.1);
    }
}
