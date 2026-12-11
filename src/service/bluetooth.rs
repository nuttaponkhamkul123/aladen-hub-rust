use crate::helper::cache::TtlCache;
use crate::model::types::{BluetoothDeviceInfo, BluetoothSnapshot};
use serde_json::Value;
use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn run_ps(script: &str) -> Result<String, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn classify(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if ["airpods", "buds", "headphone", "headset", "speaker", "audio", "sony", "jbl", "bose"]
        .iter()
        .any(|k| lower.contains(k))
    {
        "audio"
    } else if ["mouse", "keyboard", "trackpad", "controller", "gamepad", "mx master", "keychron"]
        .iter()
        .any(|k| lower.contains(k))
    {
        "input"
    } else if ["iphone", "android", "galaxy", "pixel", "ipad", "phone"]
        .iter()
        .any(|k| lower.contains(k))
    {
        "phone"
    } else {
        "other"
    }
}

pub struct BluetoothService {
    cache: Arc<TtlCache<BluetoothSnapshot>>,
    last_snapshot: Arc<Mutex<BluetoothSnapshot>>,
    last_fetch_at: Arc<Mutex<Option<Instant>>>,
    refreshing: Arc<Mutex<bool>>,
}

impl BluetoothService {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(TtlCache::new()),
            last_snapshot: Arc::new(Mutex::new(BluetoothSnapshot::default())),
            last_fetch_at: Arc::new(Mutex::new(None)),
            refreshing: Arc::new(Mutex::new(false)),
        }
    }

    pub fn get_state(&self, force_refresh: bool) -> BluetoothSnapshot {
        let should_refresh = force_refresh
            || self
                .last_fetch_at
                .lock()
                .ok()
                .and_then(|g| *g)
                .map(|t| t.elapsed() >= Duration::from_secs(5))
                .unwrap_or(true);

        if should_refresh {
            let mut started = false;
            if let Ok(mut ref_guard) = self.refreshing.lock() {
                if !*ref_guard {
                    *ref_guard = true;
                    started = true;
                }
            }
            if started {
                let cache = Arc::clone(&self.cache);
                let last_snap = Arc::clone(&self.last_snapshot);
                let last_at = Arc::clone(&self.last_fetch_at);
                let refreshing = Arc::clone(&self.refreshing);
                std::thread::spawn(move || {
                    let next = Self::fetch_state_sync(&cache, true);
                    if let Ok(mut g) = last_snap.lock() {
                        *g = next;
                    }
                    if let Ok(mut t) = last_at.lock() {
                        *t = Some(Instant::now());
                    }
                    if let Ok(mut r) = refreshing.lock() {
                        *r = false;
                    }
                });
            }
        }

        self.last_snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn fetch_state_sync(cache: &TtlCache<BluetoothSnapshot>, force_refresh: bool) -> BluetoothSnapshot {
        cache.get_or_load("bt", Duration::from_secs(5), force_refresh, || {
            let script = r#"
                $ErrorActionPreference = 'SilentlyContinue'
                $radioOn = $null
                try {
                  Add-Type -AssemblyName System.Runtime.WindowsRuntime
                  $null = [Windows.Devices.Radios.Radio, Windows.System.Devices, ContentType=WindowsRuntime]
                  $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.IsGenericMethod })[0]
                  $radios = $asTask.MakeGenericMethod([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]]).Invoke($null, @([Windows.Devices.Radios.Radio]::GetRadiosAsync())).GetAwaiter().GetResult()
                  $bt = $radios | Where-Object { $_.Kind -eq 'Bluetooth' } | Select-Object -First 1
                  if ($bt) { $radioOn = ($bt.State -eq 'On') }
                } catch {}
                $devs = Get-PnpDevice -Class Bluetooth | Where-Object { $_.InstanceId -match '^BTHENUM\\DEV_' -or $_.InstanceId -match '^BTHLE\\DEV_' }
                $list = foreach ($d in $devs) {
                  $c = Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName '{83DA6326-97A6-4088-9453-A1923F573B29} 15'
                  $b = Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2'
                  [PSCustomObject]@{
                    id = [string]$d.InstanceId
                    name = [string]$d.FriendlyName
                    connected = if ($c -and $null -ne $c.Data) { [bool]$c.Data } else { $d.Status -eq 'OK' -and $d.Present }
                    battery = if ($b -and $null -ne $b.Data) { [int]$b.Data } else { $null }
                  }
                }
                [PSCustomObject]@{ radioEnabled = $radioOn; devices = @($list) } | ConvertTo-Json -Depth 4 -Compress
            "#;

            let raw = match run_ps(script) {
                Ok(r) if !r.is_empty() => r,
                Ok(_) => return BluetoothSnapshot::default(),
                Err(e) => {
                    return BluetoothSnapshot {
                        error: Some(e),
                        ..Default::default()
                    };
                }
            };

            let Ok(json) = serde_json::from_str::<Value>(&raw) else {
                return BluetoothSnapshot::default();
            };
            let radio_enabled = json.get("radioEnabled").and_then(|v| v.as_bool());
            let mut by_name: HashMap<String, BluetoothDeviceInfo> = HashMap::new();

            if let Some(arr) = json.get("devices").and_then(|v| v.as_array()) {
                for item in arr {
                    let name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if name.is_empty() {
                        continue;
                    }
                    let info = BluetoothDeviceInfo {
                        id: item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&name)
                            .to_string(),
                        name: name.clone(),
                        connected: item.get("connected").and_then(|v| v.as_bool()).unwrap_or(false),
                        battery_percent: item.get("battery").and_then(|v| v.as_u64()).map(|n| n as u8),
                        category: classify(&name).to_string(),
                    };
                    by_name
                        .entry(name)
                        .and_modify(|existing| {
                            if !existing.connected && info.connected {
                                *existing = info.clone();
                            }
                        })
                        .or_insert(info);
                }
            }

            let mut devices: Vec<BluetoothDeviceInfo> = by_name.into_values().collect();
            devices.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
            BluetoothSnapshot {
                radio_enabled,
                devices,
                error: None,
            }
        })
    }

    pub fn set_radio(&self, enabled: bool) -> Result<(), String> {
        let state = if enabled { "On" } else { "Off" };
        let script = format!(
            r#"
            Add-Type -AssemblyName System.Runtime.WindowsRuntime
            $null = [Windows.Devices.Radios.Radio, Windows.System.Devices, ContentType=WindowsRuntime]
            $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.IsGenericMethod }})[0]
            $radios = $asTask.MakeGenericMethod([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]]).Invoke($null, @([Windows.Devices.Radios.Radio]::GetRadiosAsync())).GetAwaiter().GetResult()
            $bt = $radios | Where-Object {{ $_.Kind -eq 'Bluetooth' }} | Select-Object -First 1
            if (-not $bt) {{ throw 'No Bluetooth radio found' }}
            $res = $asTask.MakeGenericMethod([Windows.Devices.Radios.RadioAccessStatus]).Invoke($null, @($bt.SetStateAsync('{state}'))).GetAwaiter().GetResult()
            Write-Output $res
            "#
        );
        let out = run_ps(&script)?;
        self.cache.invalidate("bt");
        if let Ok(mut t) = self.last_fetch_at.lock() {
            *t = None;
        }
        if out.to_lowercase().contains("denied") {
            return Err("Windows denied radio access".to_string());
        }
        Ok(())
    }

    pub fn open_settings(&self) {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:bluetooth"])
            .spawn();
    }
}
