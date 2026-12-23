use crate::config::WidgetPermissions;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// JavaScript initialization script injected into every widget WebView.
/// Exposes `window.kagami` and enables `Alt+Drag` or `[data-kagami-drag]` movement.
pub const WIDGET_BRIDGE_JS: &str = r#"
(() => {
  if (window.kagami) return;
  let nextId = 1;
  const pending = new Map();

  window.__kagamiResolve = (id, ok, payload) => {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    if (ok) entry.resolve(payload);
    else entry.reject(new Error(typeof payload === 'string' ? payload : JSON.stringify(payload)));
  };

  function call(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify({ id, method, params }));
    });
  }

  window.__kagamiVisible = true;
  window.kagami = {
    isVisible: () => window.__kagamiVisible !== false,
    getSystemStats: () => call('getSystemStats'),
    getGpuStats: () => call('getGpuStats'),
    getPowerDevices: () => call('getPowerDevices'),
    getActiveWindow: () => call('getActiveWindow'),
    triggerAction: (action) => call('triggerAction', { action }),
    getMedia: () => call('getMedia'),
    mediaControl: (action) => call('mediaControl', { action }),
    mediaSeek: (seconds) => call('mediaSeek', { seconds }),
    getAudioSpectrum: () => call('getAudioSpectrum'),
    getDepthMask: (sensitivity = 55, mode = 'ai') => call('getDepthMask', { sensitivity, mode }),
    getTheme: () => call('getTheme'),
    httpGet: (url) => call('httpGet', { url }),
    runCommand: (program, args = []) => call('runCommand', { program, args }),
    startDrag: () => call('startDrag'),
    moveTo: (x, y) => call('moveTo', { x, y }),
    resize: (width, height) => call('resize', { width, height }),
    close: () => call('close'),
    storage: {
      get: (key) => call('storageGet', { key }),
      set: (key, value) => call('storageSet', { key, value }),
      getAll: () => call('storageGetAll'),
    },
    edit: {
      getState: () => call('editGetState'),
      setScale: (scale, persist = true) => call('editSetScale', { scale, persist }),
      updateSettings: (settings) => call('editUpdateSettings', { settings }),
      setLocked: (locked) => call('editSetLocked', { locked }),
      moveMonitor: (monitor) => call('editMoveMonitor', { monitor }),
      reload: () => call('editReload'),
      openFolder: () => call('editOpenFolder'),
      hide: () => call('editHide'),
    },
  };
  window.deskforge = window.kagami;

  // Make every widget draggable via Alt+LeftClick anywhere or [data-kagami-drag] handle
  window.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    const isHandle = e.target && e.target.closest && e.target.closest('[data-kagami-drag], [data-deskforge-drag]');
    if (e.altKey || isHandle) {
      if (e.target.closest('button, input, textarea, select, a, [data-kg-no-drag], [data-df-no-drag]')) return;
      e.preventDefault();
      window.kagami.startDrag().catch(() => {});
    }
  });

  // Crisp font rendering on transparent WebView2 surfaces
  window.addEventListener('DOMContentLoaded', () => {
    document.documentElement.style.webkitFontSmoothing = 'antialiased';
    window.kagami.getTheme().then((t) => {
      if (!t || typeof t !== 'object') return;
      const r = document.documentElement.style;
      if (t.fg) r.setProperty('--kg-fg', t.fg);
      if (t.fg_muted) r.setProperty('--kg-fg-muted', t.fg_muted);
      if (t.accent) r.setProperty('--kg-accent', t.accent);
      if (t.accent_2) r.setProperty('--kg-accent-2', t.accent_2);
      if (t.accent_glow) r.setProperty('--kg-accent-glow', t.accent_glow);
      if (t.line) r.setProperty('--kg-line', t.line);
      if (t.shadow) r.setProperty('--kg-shadow', t.shadow);
      if (t.surface) r.setProperty('--kg-surface', t.surface);
      if (t.surface_2) r.setProperty('--kg-surface-2', t.surface_2);
      if (t.border) r.setProperty('--kg-border', t.border);
      window.dispatchEvent(new CustomEvent('kagami:theme', { detail: t }));
    }).catch(() => {});
  });
})();
"#;

#[derive(Debug, Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskSnapshot {
    pub name: String,
    pub mount: String,
    pub used_gb: f64,
    pub total_gb: f64,
}

#[derive(Debug, Serialize)]
pub struct SystemStatsSnapshot {
    pub cpu_percent: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub memory_percent: f32,
    pub uptime_secs: u64,
    pub hostname: String,
    pub os_name: String,
    pub net_rx_kbps: f64,
    pub net_tx_kbps: f64,
    pub disks: Vec<DiskSnapshot>,
}

pub struct SystemCollector {
    sys: System,
    networks: Networks,
    disks: Disks,
    hostname: String,
    os_name: String,
    last_refresh: Instant,
    last_disk_refresh: Instant,
    cached_disks: Vec<DiskSnapshot>,
    last_net_rx_kbps: f64,
    last_net_tx_kbps: f64,
}

impl SystemCollector {
    fn collect_disks(disks: &Disks) -> Vec<DiskSnapshot> {
        disks
            .list()
            .iter()
            .map(|d| {
                let total = d.total_space() as f64 / 1_073_741_824.0;
                let avail = d.available_space() as f64 / 1_073_741_824.0;
                DiskSnapshot {
                    name: d.name().to_string_lossy().to_string(),
                    mount: d.mount_point().to_string_lossy().to_string(),
                    used_gb: ((total - avail) * 10.0).round() / 10.0,
                    total_gb: (total * 10.0).round() / 10.0,
                }
            })
            .collect()
    }

    pub fn new() -> Self {
        // Only collect CPU and memory — skip the 300+ Windows process table (~15-20 MB RAM saved)
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());
        let mut sys = System::new_with_specifics(refresh);
        sys.refresh_specifics(refresh);
        let networks = Networks::new_with_refreshed_list();
        let disks = Disks::new_with_refreshed_list();
        let cached_disks = Self::collect_disks(&disks);
        let hostname = System::host_name().unwrap_or_else(|| "Windows".to_string());
        let os_name = System::long_os_version().unwrap_or_else(|| "Windows".to_string());
        let now = Instant::now();
        Self {
            sys,
            networks,
            disks,
            hostname,
            os_name,
            last_refresh: now,
            last_disk_refresh: now,
            cached_disks,
            last_net_rx_kbps: 0.0,
            last_net_tx_kbps: 0.0,
        }
    }

    pub fn snapshot(&mut self) -> SystemStatsSnapshot {
        let elapsed = self.last_refresh.elapsed().as_secs_f64();
        if elapsed >= 0.5 {
            self.sys.refresh_cpu_usage();
            self.sys.refresh_memory();
            self.networks.refresh(true);

            let rx_bytes: u64 = self.networks.values().map(|n| n.received()).sum();
            let tx_bytes: u64 = self.networks.values().map(|n| n.transmitted()).sum();
            self.last_net_rx_kbps = (rx_bytes as f64 / 1024.0) / elapsed.max(0.1);
            self.last_net_tx_kbps = (tx_bytes as f64 / 1024.0) / elapsed.max(0.1);
            self.last_refresh = Instant::now();
        }

        // Refresh disks only every 30 seconds instead of every 1.5s to avoid storage IOCTL churn
        if self.last_disk_refresh.elapsed() >= Duration::from_secs(30) {
            self.disks.refresh(true);
            self.cached_disks = Self::collect_disks(&self.disks);
            self.last_disk_refresh = Instant::now();
        }

        let mem_total = self.sys.total_memory() / (1024 * 1024);
        let mem_used = self.sys.used_memory() / (1024 * 1024);
        let mem_pct = if mem_total > 0 {
            (mem_used as f32 / mem_total as f32) * 100.0
        } else {
            0.0
        };

        SystemStatsSnapshot {
            cpu_percent: (self.sys.global_cpu_usage() * 10.0).round() / 10.0,
            memory_used_mb: mem_used,
            memory_total_mb: mem_total,
            memory_percent: (mem_pct * 10.0).round() / 10.0,
            uptime_secs: System::uptime(),
            hostname: self.hostname.clone(),
            os_name: self.os_name.clone(),
            net_rx_kbps: (self.last_net_rx_kbps * 10.0).round() / 10.0,
            net_tx_kbps: (self.last_net_tx_kbps * 10.0).round() / 10.0,
            disks: self.cached_disks.clone(),
        }
    }
}

pub type SharedSystemCollector = Arc<Mutex<SystemCollector>>;

pub fn read_storage_map(widget_dir: &Path) -> Map<String, Value> {
    let path = widget_dir.join("data.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn write_storage_map(widget_dir: &Path, map: &Map<String, Value>) -> Result<(), String> {
    let path = widget_dir.join("data.json");
    let raw = serde_json::to_string_pretty(&Value::Object(map.clone())).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

pub fn execute_http_get(url: &str, perms: &WidgetPermissions) -> Result<Value, String> {
    if !perms.http {
        return Err("HTTP permission is disabled in widget.toml (permissions.http = false)".into());
    }
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Only http:// and https:// URLs are allowed".into());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Kagami/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client.get(trimmed).send().map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    const MAX_BODY: usize = 256 * 1024;
    let slice = if bytes.len() > MAX_BODY {
        &bytes[..MAX_BODY]
    } else {
        &bytes
    };
    let body = String::from_utf8_lossy(slice).to_string();
    Ok(json!({ "status": status, "body": body }))
}

pub fn execute_shell_command(
    program: &str,
    args: &[String],
    perms: &WidgetPermissions,
) -> Result<Value, String> {
    let prog = program.trim();
    if prog.is_empty() || prog.contains(['/', '\\', ';', '|', '&', '`', '$', '\n', '\r']) {
        return Err("Invalid program name (only bare executable names are allowed)".into());
    }

    let normalized = prog.to_ascii_lowercase();
    let normalized_no_exe = normalized.strip_suffix(".exe").unwrap_or(&normalized);

    let allowed = perms.shell.iter().any(|entry| {
        let e = entry.trim().to_ascii_lowercase();
        let e_no_exe = e.strip_suffix(".exe").unwrap_or(&e);
        !e_no_exe.is_empty() && e_no_exe == normalized_no_exe
    });

    if !allowed {
        return Err(format!(
            "Command '{}' is not in permissions.shell allowlist in widget.toml",
            prog
        ));
    }

    let mut cmd = Command::new(prog);
    cmd.args(args);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to run '{}': {}", prog, e))?;

    const MAX_OUT: usize = 64 * 1024;
    let stdout_raw = String::from_utf8_lossy(&output.stdout);
    let stderr_raw = String::from_utf8_lossy(&output.stderr);
    let stdout: String = stdout_raw.chars().take(MAX_OUT).collect();
    let stderr: String = stderr_raw.chars().take(MAX_OUT).collect();

    Ok(json!({
        "code": output.status.code().unwrap_or(-1),
        "stdout": stdout,
        "stderr": stderr
    }))
}

#[cfg(windows)]
mod nvml {
    use serde_json::{Value, json};
    use std::ffi::{CStr, c_char, c_void};
    use std::sync::OnceLock;

    #[repr(C)]
    struct NvmlUtilization {
        gpu: u32,
        memory: u32,
    }

    #[repr(C)]
    struct NvmlMemory {
        total: u64,
        free: u64,
        used: u64,
    }

    type FnInit = unsafe extern "C" fn() -> u32;
    type FnGetHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> u32;
    type FnGetName = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> u32;
    type FnGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> u32;
    type FnGetMem = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> u32;
    type FnGetTemp = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> u32;
    type FnGetPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> u32;

    struct NvmlClient {
        device: *mut c_void,
        short_name: String,
        full_name: String,
        get_util: FnGetUtil,
        get_mem: FnGetMem,
        get_temp: FnGetTemp,
        get_power: Option<FnGetPower>,
    }

    // NVML device handles and function pointers are thread-safe per NVIDIA NVML specification.
    unsafe impl Send for NvmlClient {}
    unsafe impl Sync for NvmlClient {}

    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    fn load_client() -> Option<NvmlClient> {
        let candidates = [
            "nvml.dll\0",
            "C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll\0",
        ];
        let mut hmod: *mut c_void = std::ptr::null_mut();
        for c in candidates {
            let wide: Vec<u16> = c.encode_utf16().collect();
            hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
            if !hmod.is_null() {
                break;
            }
        }
        if hmod.is_null() {
            return None;
        }

        unsafe {
            let sym = |name: &[u8]| -> *const c_void { GetProcAddress(hmod, name.as_ptr()) };
            let p_init = sym(b"nvmlInit_v2\0");
            let p_handle = sym(b"nvmlDeviceGetHandleByIndex_v2\0");
            let p_name = sym(b"nvmlDeviceGetName\0");
            let p_util = sym(b"nvmlDeviceGetUtilizationRates\0");
            let p_mem = sym(b"nvmlDeviceGetMemoryInfo\0");
            let p_temp = sym(b"nvmlDeviceGetTemperature\0");
            let p_power = sym(b"nvmlDeviceGetPowerUsage\0");

            if p_init.is_null()
                || p_handle.is_null()
                || p_name.is_null()
                || p_util.is_null()
                || p_mem.is_null()
                || p_temp.is_null()
            {
                return None;
            }

            let f_init: FnInit = std::mem::transmute(p_init);
            let f_handle: FnGetHandle = std::mem::transmute(p_handle);
            let f_name: FnGetName = std::mem::transmute(p_name);
            let get_util: FnGetUtil = std::mem::transmute(p_util);
            let get_mem: FnGetMem = std::mem::transmute(p_mem);
            let get_temp: FnGetTemp = std::mem::transmute(p_temp);
            let get_power: Option<FnGetPower> = if p_power.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*const c_void, FnGetPower>(p_power))
            };

            if f_init() != 0 {
                return None;
            }
            let mut device: *mut c_void = std::ptr::null_mut();
            if f_handle(0, &mut device) != 0 || device.is_null() {
                return None;
            }

            let mut name_buf = [0i8; 96];
            let full_name = if f_name(device, name_buf.as_mut_ptr(), name_buf.len() as u32) == 0 {
                CStr::from_ptr(name_buf.as_ptr())
                    .to_string_lossy()
                    .trim()
                    .to_string()
            } else {
                "NVIDIA GPU".to_string()
            };
            let short_name = full_name
                .trim_start_matches("NVIDIA ")
                .trim_start_matches("GeForce ")
                .to_string();

            Some(NvmlClient {
                device,
                short_name,
                full_name,
                get_util,
                get_mem,
                get_temp,
                get_power,
            })
        }
    }

    pub fn query() -> Option<Value> {
        static CLIENT: OnceLock<Option<NvmlClient>> = OnceLock::new();
        let c = CLIENT.get_or_init(load_client).as_ref()?;

        unsafe {
            let mut util = NvmlUtilization { gpu: 0, memory: 0 };
            let mut mem = NvmlMemory {
                total: 0,
                free: 0,
                used: 0,
            };
            let mut temp_c: u32 = 0;
            let mut power_mw: u32 = 0;

            let _ = (c.get_util)(c.device, &mut util);
            let _ = (c.get_mem)(c.device, &mut mem);
            let _ = (c.get_temp)(c.device, 0, &mut temp_c);
            let power_w = if let Some(fp) = c.get_power {
                if fp(c.device, &mut power_mw) == 0 {
                    (power_mw as f32 / 100.0).round() / 10.0
                } else {
                    0.0
                }
            } else {
                0.0
            };

            let mem_used_mb = (mem.used as f64 / 1_048_576.0).round();
            let mem_total_mb = (mem.total as f64 / 1_048_576.0).round();
            let mem_pct = if mem_total_mb > 0.0 {
                ((mem_used_mb / mem_total_mb) * 100.0).round()
            } else {
                0.0
            };

            Some(json!({
                "name": c.short_name,
                "full_name": c.full_name,
                "util_percent": util.gpu,
                "mem_used_mb": mem_used_mb,
                "mem_total_mb": mem_total_mb,
                "mem_percent": mem_pct,
                "temp_c": temp_c,
                "power_w": power_w,
            }))
        }
    }
}

pub fn execute_gpu_stats() -> Result<Value, String> {
    #[cfg(windows)]
    if let Some(val) = nvml::query() {
        return Ok(val);
    }

    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|_| "Keine NVIDIA-GPU (nvidia-smi) gefunden".to_string())?;
    if !output.status.success() {
        return Err("nvidia-smi Fehler".into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| "Keine GPU-Daten".to_string())?;
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 6 {
        return Err("Unerwartetes nvidia-smi Format".into());
    }

    let raw_name = parts[0];
    let short_name = raw_name
        .trim_start_matches("NVIDIA ")
        .trim_start_matches("GeForce ")
        .to_string();
    let util: f32 = parts[1].parse().unwrap_or(0.0);
    let mem_used_mb: f32 = parts[2].parse().unwrap_or(0.0);
    let mem_total_mb: f32 = parts[3].parse().unwrap_or(0.0);
    let temp_c: f32 = parts[4].parse().unwrap_or(0.0);
    let power_w: f32 = parts[5].parse().unwrap_or(0.0);
    let mem_pct = if mem_total_mb > 0.0 {
        (mem_used_mb / mem_total_mb) * 100.0
    } else {
        0.0
    };

    Ok(json!({
        "name": short_name,
        "full_name": raw_name,
        "util_percent": util.round(),
        "mem_used_mb": mem_used_mb.round(),
        "mem_total_mb": mem_total_mb.round(),
        "mem_percent": mem_pct.round(),
        "temp_c": temp_c.round(),
        "power_w": (power_w * 10.0).round() / 10.0,
    }))
}

pub fn format_js_resolve(req_id: u64, ok: bool, payload: &Value) -> String {
    let encoded = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    format!(
        "window.__kagamiResolve && window.__kagamiResolve({}, {}, {});",
        req_id,
        if ok { "true" } else { "false" },
        encoded
    )
}

/// Queries system battery status (native Win32 `GetSystemPowerStatus`) plus connected Bluetooth
/// device battery levels (cached 45s via PnP property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2`).
pub fn execute_power_devices() -> Value {
    use std::sync::OnceLock;
    static BT_CACHE: OnceLock<Mutex<(Instant, Vec<Value>)>> = OnceLock::new();

    #[cfg(windows)]
    let system_power = {
        #[repr(C)]
        #[derive(Default)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemPowerStatus(lp_status: *mut SystemPowerStatus) -> i32;
        }
        let mut st = SystemPowerStatus::default();
        let ok = unsafe { GetSystemPowerStatus(&mut st) != 0 };
        if ok && st.battery_flag != 128 && st.battery_life_percent <= 100 {
            Some(json!({
                "present": true,
                "percent": st.battery_life_percent,
                "charging": st.ac_line_status == 1,
                "saver": st.system_status_flag == 1,
                "remaining_mins": if st.battery_life_time == u32::MAX { Value::Null } else { json!(st.battery_life_time / 60) }
            }))
        } else {
            Some(json!({
                "present": false,
                "ac_only": ok && st.ac_line_status == 1
            }))
        }
    };
    #[cfg(not(windows))]
    let system_power = Some(json!({ "present": false, "ac_only": true }));

    let cache = BT_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(120),
            Vec::new(),
        ))
    });
    let bt_devices = {
        let mut guard = cache.lock().unwrap();
        if guard.0.elapsed() >= Duration::from_secs(45) {
            guard.1 = query_bluetooth_batteries();
            guard.0 = Instant::now();
        }
        guard.1.clone()
    };

    json!({
        "system": system_power,
        "bluetooth": bt_devices,
    })
}

#[cfg(windows)]
fn query_bluetooth_batteries() -> Vec<Value> {
    let script = r#"
$devs = Get-PnpDevice -Class Bluetooth -Status OK -ErrorAction SilentlyContinue | ForEach-Object {
  $p = Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2' -ErrorAction SilentlyContinue
  if ($p -and $null -ne $p.Data) {
    [PSCustomObject]@{ name = $_.FriendlyName; percent = [int]$p.Data }
  }
}
if ($devs) { $devs | ConvertTo-Json -Compress } else { '[]' }
"#;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Array(arr)) => arr,
        Ok(obj @ Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    }
}

#[cfg(not(windows))]
fn query_bluetooth_batteries() -> Vec<Value> {
    Vec::new()
}
