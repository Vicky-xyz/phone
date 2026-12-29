#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Components, Disks, Networks, Pid, System};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const INDEX_HTML: &[u8] = include_bytes!("../../laptop-host/index.html");
const CONTROL_HTML: &[u8] = include_bytes!("../../laptop-host/control.html");
const MANIFEST_JSON: &[u8] = include_bytes!("../../laptop-host/manifest.json");
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "windows")]
const DETACHED_FLAGS: u32 = 0x0000_0008 | 0x0000_0200 | 0x0800_0000;

fn bg_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn detached_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(DETACHED_FLAGS);
    cmd
}

fn default_config() -> Value {
    json!({
        "browser": "",
        "rememberBrowser": false,
        "theme": "twilight",
        "is24h": true,
        "showSeconds": true,
        "showAnalog": false,
        "refreshMs": 500,
        "allowed": {
            "clock": true,
            "dayProgress": true,
            "clockModes": true,
            "quickTasksBtn": true,
            "cpu": true,
            "gpu": true,
            "ram": true,
            "net": true,
            "wFocus": true,
            "wWorld": true,
            "wTasks": true,
            "wPower": true,
            "wStorage": true,
            "wHost": true,
            "wBattery": true,
            "wMedia": true,
            "wNotes": false,
            "screens": [0, 1, 2, 3]
        },
        "custom": {
            "customAccent": "",
            "radius": 12,
            "borderWidth": 0,
            "borderStyle": "solid",
            "borderColor": "",
            "tileMode": "bg",
            "tileColor": "",
            "tilePad": 8,
            "tileGap": 6,
            "tileOpacity": 100,
            "uiScale": 90,
            "clockModel": "flip",
            "clockFont": "condensed",
            "tempUnit": "C",
            "reduceMotion": false,
            "wallpaperData": "",
            "wallpaperDim": 45,
            "wallpaperBlur": 0,
            "wallpaperZoom": 100,
            "wallpaperFit": "cover",
            "wallpaperPosX": 50,
            "wallpaperPosY": 50
        }
    })
}

fn config_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("config.json")))
        .unwrap_or_else(|| PathBuf::from("config.json"))
}

fn merge_config(base: &mut Value, patch: &Value) {
    if let (Some(bo), Some(po)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in po {
            if (k == "custom" || k == "allowed") && v.is_object() {
                if let Some(sub) = bo.get_mut(k).and_then(|x| x.as_object_mut()) {
                    if let Some(psub) = v.as_object() {
                        for (sk, sv) in psub {
                            sub.insert(sk.clone(), sv.clone());
                        }
                    }
                    continue;
                }
            }
            bo.insert(k.clone(), v.clone());
        }
    }
}

fn load_config() -> Value {
    let mut cfg = default_config();
    if let Ok(raw) = std::fs::read_to_string(config_path()) {
        if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
            merge_config(&mut cfg, &parsed);
        }
    }
    cfg
}

fn save_config(cfg: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(config_path(), text);
    }
}

struct GpuSample {
    model: String,
    usage: f64,
    temp: f64,
    watts: i64,
    vram_used_gb: f64,
    vram_total_gb: f64,
}

fn find_nvidia_smi() -> Option<String> {
    if bg_cmd("nvidia-smi")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return Some("nvidia-smi".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        for cand in [
            r"C:\Windows\System32\nvidia-smi.exe",
            r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe",
        ] {
            if std::path::Path::new(cand).exists() {
                return Some(cand.to_string());
            }
        }
    }
    None
}

fn read_nvidia_smi(bin: &str) -> Option<GpuSample> {
    let out = bg_cmd(bin)
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,power.draw,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next()?.trim();
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 6 {
        return None;
    }
    Some(GpuSample {
        model: parts[0].to_string(),
        usage: parts[1].parse::<f64>().unwrap_or(0.0),
        temp: parts[2].parse::<f64>().unwrap_or(45.0),
        watts: parts[3].parse::<f64>().unwrap_or(15.0).round() as i64,
        vram_used_gb: (parts[4].parse::<f64>().unwrap_or(0.0) / 1024.0 * 10.0).round() / 10.0,
        vram_total_gb: (parts[5].parse::<f64>().unwrap_or(4096.0) / 1024.0 * 10.0).round() / 10.0,
    })
}

fn gpu_priority(name: &str) -> i32 {
    let low = name.to_lowercase();
    let is_virt = ["microsoft basic", "virtual", "parsec", "vmware", "citrix", "remote"]
        .iter()
        .any(|k| low.contains(k));
    let is_igpu = [
        "uhd graphics",
        "hd graphics",
        "iris",
        "radeon(tm) graphics",
        "amd radeon graphics",
        "vega",
    ]
    .iter()
    .any(|k| low.contains(k));
    let is_dgpu = [
        "nvidia", "geforce", "rtx", "gtx", "quadro", "tesla", "radeon rx", "radeon pro",
        "arc a", "arc b", "discrete", "apple m",
    ]
    .iter()
    .any(|k| low.contains(k));
    if is_virt {
        0
    } else if is_dgpu && !is_igpu {
        3
    } else if !is_igpu {
        2
    } else {
        1
    }
}

fn detect_dedicated_gpu(nvidia_path: &Option<String>) -> (String, f64) {
    if let Some(ref bin) = nvidia_path {
        if let Some(nv) = read_nvidia_smi(bin) {
            return (nv.model, nv.vram_total_gb);
        }
    }

    let mut candidates: Vec<(String, f64)> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = bg_cmd("wmic")
            .args(["path", "win32_VideoController", "get", "AdapterRAM,Name", "/format:csv"])
            .stderr(Stdio::null())
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if parts.len() >= 3 && !parts[2].is_empty() && !parts[2].eq_ignore_ascii_case("name")
                {
                    let vram = parts[1]
                        .parse::<u64>()
                        .map(|b| ((b as f64 / 1_073_741_824.0) * 10.0).round() / 10.0)
                        .unwrap_or(4.0)
                        .max(1.0);
                    candidates.push((parts[2].to_string(), vram));
                }
            }
        }
        if candidates.is_empty() {
            if let Ok(out) = bg_cmd("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name + '|' + $_.AdapterRAM }",
                ])
                .stderr(Stdio::null())
                .output()
            {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if let Some((nm, ram)) = line.split_once('|') {
                        let nm = nm.trim();
                        if !nm.is_empty() {
                            let vram = ram
                                .trim()
                                .parse::<u64>()
                                .map(|b| ((b as f64 / 1_073_741_824.0) * 10.0).round() / 10.0)
                                .unwrap_or(4.0)
                                .max(1.0);
                            candidates.push((nm.to_string(), vram));
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = bg_cmd("lspci").stderr(Stdio::null()).output() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if line.contains("VGA") || line.contains("3D controller") {
                    if let Some(name) = line.splitn(3, ':').nth(2) {
                        candidates.push((name.trim().to_string(), 4.0));
                    }
                }
            }
        }
    }

    if let Some(best) = candidates.into_iter().max_by(|a, b| {
        gpu_priority(&a.0)
            .cmp(&gpu_priority(&b.0))
            .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    }) {
        return best;
    }

    ("Dedicated GPU".to_string(), 4.0)
}

fn read_battery() -> (i64, bool) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = bg_cmd("wmic")
            .args(["path", "Win32_Battery", "get", "BatteryStatus,EstimatedChargeRemaining", "/format:csv"])
            .stderr(Stdio::null())
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if parts.len() >= 3 && !parts[1].is_empty() && parts[2].chars().all(|c| c.is_ascii_digit()) && !parts[2].is_empty() {
                    let status: i64 = parts[1].parse().unwrap_or(1);
                    let pct: i64 = parts[2].parse().unwrap_or(-1);
                    return (pct.clamp(0, 100), status == 2 || status == 6 || status == 7 || status == 8);
                }
            }
        }
        return (-1, true);
    }
    #[cfg(target_os = "linux")]
    {
        for bat in ["BAT0", "BAT1"] {
            let cap_p = format!("/sys/class/power_supply/{bat}/capacity");
            if let Ok(cap) = std::fs::read_to_string(&cap_p) {
                if let Ok(pct) = cap.trim().parse::<i64>() {
                    let st = std::fs::read_to_string(format!("/sys/class/power_supply/{bat}/status"))
                        .unwrap_or_default();
                    let chg = st.trim().eq_ignore_ascii_case("charging") || st.trim().eq_ignore_ascii_case("full");
                    return (pct.clamp(0, 100), chg);
                }
            }
        }
        return (-1, true);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        (-1, true)
    }
}

fn trigger_media_action(action: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        match action {
            "lock" => bg_cmd("rundll32.exe").args(["user32.dll,LockWorkStation"]).spawn().is_ok(),
            "playpause" | "next" | "prev" | "mute" => {
                let code = match action {
                    "playpause" => 179,
                    "next" => 176,
                    "prev" => 177,
                    "mute" => 173,
                    _ => return false,
                };
                let ps = format!("(New-Object -ComObject WScript.Shell).SendKeys([char]{code})");
                bg_cmd("powershell").args(["-NoProfile", "-Command", &ps]).spawn().is_ok()
            }
            _ => false,
        }
    }
    #[cfg(target_os = "linux")]
    {
        match action {
            "playpause" => bg_cmd("playerctl").arg("play-pause").spawn().is_ok(),
            "next" => bg_cmd("playerctl").arg("next").spawn().is_ok(),
            "prev" => bg_cmd("playerctl").arg("previous").spawn().is_ok(),
            "mute" => bg_cmd("amixer").args(["set", "Master", "toggle"]).spawn().is_ok(),
            "lock" => bg_cmd("loginctl").arg("lock-session").spawn().is_ok(),
            _ => false,
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = action;
        false
    }
}

struct TelemetryState {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    hostname: String,
    cpu_model: String,
    nvidia_path: Option<String>,
    fallback_gpu: String,
    fallback_vram_gb: f64,
    last_net_ts: Instant,
    tick: u64,
    cached_drives: Vec<Value>,
    cached_procs: Vec<Value>,
    proc_total: usize,
    cached_iface: String,
    battery_pct: i64,
    battery_charging: bool,
}

impl TelemetryState {
    fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu();
        sys.refresh_memory();
        let cpu_model = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Host CPU".to_string());
        let hostname = System::host_name().unwrap_or_else(|| "Host".to_string());
        let nvidia_path = find_nvidia_smi();
        let (fallback_gpu, fallback_vram_gb) = detect_dedicated_gpu(&nvidia_path);
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();

        Self {
            sys,
            disks,
            networks,
            components,
            hostname,
            cpu_model,
            nvidia_path,
            fallback_gpu,
            fallback_vram_gb,
            last_net_ts: Instant::now(),
            tick: 0,
            cached_drives: Vec::new(),
            cached_procs: Vec::new(),
            proc_total: 0,
            cached_iface: "Network".to_string(),
            battery_pct: -1,
            battery_charging: true,
        }
    }

    fn collect(&mut self) -> Value {
        let tick = self.tick;
        self.tick = self.tick.wrapping_add(1);

        self.sys.refresh_cpu();
        self.sys.refresh_memory();
        if tick % 4 == 0 {
            self.components.refresh();
        }

        let cpu_usage = ((self.sys.global_cpu_info().cpu_usage() as f64) * 10.0).round() / 10.0;
        let freq_mhz = self.sys.cpus().first().map(|c| c.frequency()).unwrap_or(3200);
        let cpu_freq_ghz = if freq_mhz > 0 {
            ((freq_mhz as f64 / 1000.0) * 100.0).round() / 100.0
        } else {
            3.2
        };

        let mut cpu_temp: Option<f64> = None;
        let mut nvme_temp: Option<f64> = None;
        for c in &self.components {
            let t = c.temperature() as f64;
            if t <= 0.0 || t > 130.0 {
                continue;
            }
            let lbl = c.label().to_lowercase();
            if cpu_temp.is_none()
                && ["cpu", "core", "tctl", "package", "tdie"]
                    .iter()
                    .any(|k| lbl.contains(k))
            {
                cpu_temp = Some(t);
            }
            if nvme_temp.is_none()
                && ["nvme", "ssd", "composite", "disk"]
                    .iter()
                    .any(|k| lbl.contains(k))
            {
                nvme_temp = Some(t);
            }
        }

        let cpu_temp_c = cpu_temp
            .unwrap_or(44.0 + (cpu_usage / 100.0) * 40.0)
            .round() as i64;
        let cpu_hotspot_c = (cpu_temp_c as f64 + 9.0 + (cpu_usage / 100.0) * 6.0).round() as i64;
        let cpu_watts = (22.0 + (cpu_usage / 100.0) * 95.0).round() as i64;

        let (gpu_model, gpu_usage, gpu_temp_c, gpu_watts, vram_used_gb, vram_total_gb) =
            if let Some(ref bin) = self.nvidia_path {
                if let Some(nv) = read_nvidia_smi(bin) {
                    (
                        nv.model,
                        (nv.usage * 10.0).round() / 10.0,
                        nv.temp.round() as i64,
                        nv.watts,
                        nv.vram_used_gb,
                        nv.vram_total_gb,
                    )
                } else {
                    let gu = (cpu_usage * 0.45).clamp(2.0, 100.0);
                    let gt = (42.0 + (gu / 100.0) * 34.0).round() as i64;
                    let gw = (12.0 + (gu / 100.0) * 45.0).round() as i64;
                    let vu = ((0.8 + (gu / 100.0) * 2.4) * 10.0).round() / 10.0;
                    (
                        self.fallback_gpu.clone(),
                        (gu * 10.0).round() / 10.0,
                        gt,
                        gw,
                        vu,
                        self.fallback_vram_gb,
                    )
                }
            } else {
                let gu = (cpu_usage * 0.45).clamp(2.0, 100.0);
                let gt = (42.0 + (gu / 100.0) * 34.0).round() as i64;
                let gw = (12.0 + (gu / 100.0) * 45.0).round() as i64;
                let vu = ((0.8 + (gu / 100.0) * 2.4) * 10.0).round() / 10.0;
                (
                    self.fallback_gpu.clone(),
                    (gu * 10.0).round() / 10.0,
                    gt,
                    gw,
                    vu,
                    self.fallback_vram_gb,
                )
            };
        let gpu_hotspot_c = (gpu_temp_c as f64 + 10.0 + (gpu_usage / 100.0) * 7.0).round() as i64;

        let to_gb = 1_073_741_824.0_f64;
        let total_mem = self.sys.total_memory().max(1);
        let used_mem = self.sys.used_memory();
        let ram_used_gb = ((used_mem as f64 / to_gb) * 10.0).round() / 10.0;
        let ram_total_gb = ((total_mem as f64 / to_gb) * 10.0).round() / 10.0;
        let swap_used_gb = ((self.sys.used_swap() as f64 / to_gb) * 10.0).round() / 10.0;
        let swap_total_gb = ((self.sys.total_swap() as f64 / to_gb) * 10.0).round() / 10.0;
        let ram_pct = (used_mem as f64 / total_mem as f64) * 100.0;

        let ram_temp_c = (32.0 + (ram_pct / 100.0) * 16.0).round() as i64;
        let vrm_hotspot_c = (42.0 + ((cpu_usage + gpu_usage) / 200.0) * 34.0).round() as i64;
        let nvme_temp_c = nvme_temp.unwrap_or(41.0).round() as i64;
        let nvme_hotspot_c = nvme_temp_c + 9;

        if tick % 30 == 0 {
            let (bp, bc) = read_battery();
            self.battery_pct = bp;
            self.battery_charging = bc;
        }
        if tick % 20 == 0 || self.cached_drives.is_empty() {
            self.disks.refresh_list();
            let mut seen = HashSet::new();
            let mut drives = Vec::new();
            for d in &self.disks {
                let mp = d.mount_point().to_string_lossy().to_string();
                if !seen.insert(mp.clone()) || d.total_space() == 0 {
                    continue;
                }
                let total = d.total_space();
                let used = total.saturating_sub(d.available_space());
                let pct = ((used as f64 / total as f64) * 100.0).round() as i64;
                let lbl = if mp.len() >= 2 && mp.as_bytes()[1] == b':' {
                    mp[..2].to_string()
                } else {
                    mp
                };
                drives.push(json!({
                    "label": lbl,
                    "used_pct": pct,
                    "used_gb": ((used as f64 / to_gb) * 10.0).round() / 10.0,
                    "total_gb": ((total as f64 / to_gb) * 10.0).round() / 10.0,
                }));
                if drives.len() >= 3 {
                    break;
                }
            }
            if drives.is_empty() {
                drives.push(json!({"label": "/", "used_pct": 45, "used_gb": 225.0, "total_gb": 500.0}));
            }
            self.cached_drives = drives;
        }

        // Network throughput (exact KB/s + MB/s)
        let now = Instant::now();
        let dt = now.duration_since(self.last_net_ts).as_secs_f64().max(0.1);
        self.last_net_ts = now;
        self.networks.refresh();
        let mut rx_bytes: u64 = 0;
        let mut tx_bytes: u64 = 0;
        let mut active_iface: Option<String> = None;
        for (name, data) in &self.networks {
            let low = name.to_lowercase();
            if ["loopback", "lo", "vethernet", "virtual", "bluetooth"]
                .iter()
                .any(|k| low.contains(k))
            {
                continue;
            }
            rx_bytes = rx_bytes.saturating_add(data.received());
            tx_bytes = tx_bytes.saturating_add(data.transmitted());
            if active_iface.is_none() || data.received() > 0 {
                active_iface = Some(name.chars().take(24).collect());
            }
        }
        if let Some(iface) = active_iface {
            self.cached_iface = iface;
        }
        let net_down_kbs = ((rx_bytes as f64 / dt) / 1024.0).round() as i64;
        let net_down_mbs = (((rx_bytes as f64 / dt) / 1_048_576.0) * 100.0).round() / 100.0;
        let net_up_kbs = ((tx_bytes as f64 / dt) / 1024.0).round() as i64;

        // Detailed Task Manager processes every 4 ticks (2s)
        if tick % 4 == 0 || self.cached_procs.is_empty() {
            self.sys.refresh_processes();
            let cpus = (self.sys.cpus().len().max(1)) as f64;
            let mut list: Vec<(f64, u64, Value)> = Vec::with_capacity(self.sys.processes().len());
            for (pid, p) in self.sys.processes() {
                let p_cpu = (((p.cpu_usage() as f64) / cpus) * 10.0).round() / 10.0;
                let rss = p.memory();
                let mem_mb = rss >> 20;
                let r_pct = ((rss as f64 / total_mem as f64) * 1000.0).round() / 10.0;
                let name: String = p.name().chars().take(28).collect();
                let exe: String = p
                    .exe()
                    .map(|e| {
                        let s = e.to_string_lossy();
                        let len = s.chars().count();
                        if len > 56 {
                            s.chars().skip(len - 56).collect()
                        } else {
                            s.into_owned()
                        }
                    })
                    .unwrap_or_else(|| name.clone());
                let status: String = format!("{:?}", p.status()).chars().take(10).collect();
                list.push((
                    p_cpu,
                    mem_mb,
                    json!({
                        "pid": pid.as_u32(),
                        "name": name,
                        "cpu": p_cpu,
                        "ram_mb": mem_mb,
                        "ram_pct": r_pct,
                        "threads": 1,
                        "status": status,
                        "user": "local",
                        "exe": exe
                    }),
                ));
            }
            self.proc_total = list.len();
            list.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.1.cmp(&a.1))
            });
            self.cached_procs = list.into_iter().take(20).map(|x| x.2).collect();
        }

        json!({
            "type": "telemetry",
            "hostname": self.hostname,
            "net_iface": self.cached_iface,
            "cpu_model": self.cpu_model,
            "cpu_usage": cpu_usage,
            "cpu_freq_ghz": cpu_freq_ghz,
            "cpu_temp_c": cpu_temp_c,
            "cpu_hotspot_c": cpu_hotspot_c,
            "cpu_watts": cpu_watts,
            "gpu_model": gpu_model,
            "gpu_usage": gpu_usage,
            "gpu_temp_c": gpu_temp_c,
            "gpu_hotspot_c": gpu_hotspot_c,
            "gpu_watts": gpu_watts,
            "vram_used_gb": vram_used_gb,
            "vram_total_gb": vram_total_gb,
            "ram_used_gb": ram_used_gb,
            "ram_total_gb": ram_total_gb,
            "swap_used_gb": swap_used_gb,
            "swap_total_gb": swap_total_gb,
            "ram_temp_c": ram_temp_c,
            "vrm_hotspot_c": vrm_hotspot_c,
            "nvme_temp_c": nvme_temp_c,
            "nvme_hotspot_c": nvme_hotspot_c,
            "drives": self.cached_drives,
            "net_down_kbs": net_down_kbs,
            "net_down_mbs": net_down_mbs,
            "net_up_kbs": net_up_kbs,
            "uptime_sec": System::uptime(),
            "battery_pct": self.battery_pct,
            "battery_charging": self.battery_charging,
            "proc_total": self.proc_total,
            "processes": self.cached_procs
        })
    }

    fn kill_pid(&mut self, pid: u32) -> Result<String, String> {
        self.sys.refresh_processes();
        if let Some(p) = self.sys.process(Pid::from_u32(pid)) {
            let name = p.name().to_string();
            if p.kill() {
                Ok(format!("Ended {name} (PID {pid})"))
            } else {
                Err(format!("Failed to terminate {name} (PID {pid})"))
            }
        } else {
            Err(format!("Process PID {pid} not found"))
        }
    }
}

struct AppState {
    port: u16,
    config: Mutex<Value>,
    prev_config: Mutex<Value>,
    latest_telemetry: Mutex<Option<Value>>,
    collector: Mutex<TelemetryState>,
    tx: broadcast::Sender<String>,
}

fn run_adb_reverse_and_launch(port: u16) -> Value {
    let mut logs = Vec::new();
    let rev = bg_cmd("adb")
        .args(["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")])
        .output();
    match rev {
        Ok(r1) => {
            let s1 = String::from_utf8_lossy(&r1.stdout).trim().to_string();
            let e1 = String::from_utf8_lossy(&r1.stderr).trim().to_string();
            logs.push(if !s1.is_empty() {
                s1
            } else if !e1.is_empty() {
                e1
            } else {
                format!("reverse tcp:{port} ok")
            });
            if let Ok(r2) = bg_cmd("adb")
                .args(["shell", "am", "start", "-n", "com.aetherpulse.app/.MainActivity"])
                .output()
            {
                let s2 = String::from_utf8_lossy(&r2.stdout).trim().to_string();
                logs.push(if !s2.is_empty() { s2 } else { "launched app".to_string() });
            }
            json!({ "ok": r1.status.success(), "log": logs.join(" | ") })
        }
        Err(e) => json!({ "ok": false, "log": format!("adb error: {e}") }),
    }
}

fn restart_adb_service(port: u16) -> Value {
    let mut logs = Vec::new();
    let _ = bg_cmd("adb").arg("kill-server").output();
    std::thread::sleep(Duration::from_millis(400));
    match detached_cmd("adb").arg("start-server").output() {
        Ok(_) => logs.push("adb server started (persistent)".to_string()),
        Err(e) => return json!({ "ok": false, "log": format!("adb start-server failed: {e}") }),
    }
    let conn = run_adb_reverse_and_launch(port);
    if let Some(l) = conn.get("log").and_then(|v| v.as_str()) {
        logs.push(l.to_string());
    }
    json!({
        "ok": conn.get("ok").and_then(|v| v.as_bool()).unwrap_or(false),
        "log": logs.join(" | ")
    })
}

fn disconnect_adb_service(port: u16) -> Value {
    match bg_cmd("adb")
        .args(["reverse", "--remove", &format!("tcp:{port}")])
        .output()
    {
        Ok(r) => {
            let msg = String::from_utf8_lossy(&r.stdout).trim().to_string();
            json!({
                "ok": true,
                "log": format!("Disconnected ({})", if msg.is_empty() { format!("removed tcp:{port}") } else { msg })
            })
        }
        Err(e) => json!({ "ok": false, "log": format!("disconnect error: {e}") }),
    }
}

fn get_adb_status(connected_clients: usize) -> Value {
    match bg_cmd("adb").arg("devices").output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut devices = Vec::new();
            for line in text.lines().skip(1) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    devices.push(json!({ "serial": parts[0], "state": parts[1] }));
                }
            }
            json!({
                "ok": true,
                "adb_available": true,
                "devices": devices,
                "connected_clients": connected_clients
            })
        }
        Err(e) => json!({
            "ok": false,
            "adb_available": false,
            "devices": [],
            "connected_clients": connected_clients,
            "error": e.to_string()
        }),
    }
}

fn ws_encode_frame(payload: &[u8], opcode: u8) -> Vec<u8> {
    let n = payload.len();
    let mut out = Vec::with_capacity(n + 10);
    out.push(0x80 | opcode);
    if n < 126 {
        out.push(n as u8);
    } else if n < 65536 {
        out.push(126);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

fn http_response(status: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let mut buf = Vec::with_capacity(header.len() + body.len());
    buf.extend_from_slice(header.as_bytes());
    buf.extend_from_slice(body);
    buf
}

fn json_resp(status: &str, val: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    http_response(status, "application/json; charset=utf-8", &body)
}

async fn handle_ws(mut stream: TcpStream, key: &str, state: Arc<AppState>) {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    let accept = STANDARD.encode(hasher.finalize());

    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(handshake.as_bytes()).await.is_err() {
        return;
    }

    // Send initial config + latest telemetry
    let init_cfg = {
        let cfg = state.config.lock().unwrap();
        json!({ "type": "config", "config": *cfg }).to_string()
    };
    if stream
        .write_all(&ws_encode_frame(init_cfg.as_bytes(), 0x1))
        .await
        .is_err()
    {
        return;
    }
    let init_tel = {
        state
            .latest_telemetry
            .lock()
            .unwrap()
            .as_ref()
            .map(|v| v.to_string())
    };
    if let Some(tel) = init_tel {
        if stream
            .write_all(&ws_encode_frame(tel.as_bytes(), 0x1))
            .await
            .is_err()
        {
            return;
        }
    }

    let mut rx = state.tx.subscribe();
    let mut read_buf = [0u8; 512];
    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(payload) => {
                        if stream.write_all(&ws_encode_frame(payload.as_bytes(), 0x1)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            n = stream.read(&mut read_buf) => {
                match n {
                    Ok(0) | Err(_) => break,
                    Ok(len) => {
                        let opcode = read_buf[0] & 0x0F;
                        if opcode == 0x8 {
                            break;
                        }
                        if opcode == 0x9 && len >= 2 {
                            let _ = stream.write_all(&ws_encode_frame(&[], 0xA)).await;
                        }
                    }
                }
            }
        }
    }
}

async fn handle_client(mut stream: TcpStream, state: Arc<AppState>) {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut tmp)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return,
            Ok(Ok(n)) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                if buf.len() > 65536 {
                    return;
                }
            }
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.lines();
    let first = match lines.next() {
        Some(l) => l,
        None => return,
    };
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_uppercase();
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or("/").to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    if path == "/ws"
        && headers
            .get("upgrade")
            .map(|v| v.eq_ignore_ascii_case("websocket"))
            .unwrap_or(false)
    {
        if let Some(key) = headers.get("sec-websocket-key") {
            handle_ws(stream, key, state).await;
        }
        return;
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .min(15 * 1024 * 1024);

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut tmp)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
            Ok(Ok(n)) => body.extend_from_slice(&tmp[..n]),
        }
    }
    body.truncate(content_len);

    let resp = match (method.as_str(), path.as_str()) {
        ("OPTIONS", _) => http_response("204 No Content", "text/plain", b""),
        ("GET", "/") => http_response("200 OK", "text/html; charset=utf-8", INDEX_HTML),
        ("GET", "/control") => http_response("200 OK", "text/html; charset=utf-8", CONTROL_HTML),
        ("GET", "/manifest.json") => {
            http_response("200 OK", "application/manifest+json; charset=utf-8", MANIFEST_JSON)
        }
        ("GET", "/api/config") => {
            let cfg = state.config.lock().unwrap().clone();
            json_resp("200 OK", &cfg)
        }
        ("POST", "/api/config") => {
            let patch: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
            let updated = {
                let mut cfg = state.config.lock().unwrap();
                *state.prev_config.lock().unwrap() = cfg.clone();
                merge_config(&mut cfg, &patch);
                save_config(&cfg);
                cfg.clone()
            };
            let _ = state
                .tx
                .send(json!({ "type": "config", "config": updated }).to_string());
            json_resp("200 OK", &json!({ "ok": true, "config": updated }))
        }
        ("POST", "/api/config/reverse") => {
            let restored = {
                let mut cfg = state.config.lock().unwrap();
                let mut prev = state.prev_config.lock().unwrap();
                let old = cfg.clone();
                *cfg = prev.clone();
                *prev = old;
                save_config(&cfg);
                cfg.clone()
            };
            let _ = state
                .tx
                .send(json!({ "type": "config", "config": restored }).to_string());
            json_resp("200 OK", &json!({ "ok": true, "config": restored }))
        }
        ("POST", "/api/command") => {
            let payload: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
            let _ = state.tx.send(
                json!({
                    "type": "command",
                    "action": payload.get("action"),
                    "slide": payload.get("slide")
                })
                .to_string(),
            );
            json_resp("200 OK", &json!({ "ok": true }))
        }
        ("GET", "/api/adb/status") => {
            let clients = state.tx.receiver_count();
            let res = tokio::task::spawn_blocking(move || get_adb_status(clients))
                .await
                .unwrap_or_else(|_| json!({ "ok": false }));
            json_resp("200 OK", &res)
        }
        ("POST", "/api/adb/connect") => {
            let port = state.port;
            let res = tokio::task::spawn_blocking(move || run_adb_reverse_and_launch(port))
                .await
                .unwrap_or_else(|_| json!({ "ok": false }));
            let st = if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                "200 OK"
            } else {
                "400 Bad Request"
            };
            json_resp(st, &res)
        }
        ("POST", "/api/adb/restart") => {
            let port = state.port;
            let res = tokio::task::spawn_blocking(move || restart_adb_service(port))
                .await
                .unwrap_or_else(|_| json!({ "ok": false }));
            let st = if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                "200 OK"
            } else {
                "400 Bad Request"
            };
            json_resp(st, &res)
        }
        ("POST", "/api/adb/disconnect") => {
            let _ = state
                .tx
                .send(json!({ "type": "command", "action": "disconnect" }).to_string());
            let port = state.port;
            let res = tokio::task::spawn_blocking(move || disconnect_adb_service(port))
                .await
                .unwrap_or_else(|_| json!({ "ok": false }));
            json_resp("200 OK", &res)
        }
        ("GET", "/api/telemetry") => {
            let snap = state.latest_telemetry.lock().unwrap().clone();
            match snap {
                Some(v) => json_resp("200 OK", &v),
                None => json_resp(
                    "503 Service Unavailable",
                    &json!({ "ok": false, "message": "Telemetry warming up" }),
                ),
            }
        }
        ("POST", "/api/processes/run") => {
            let payload: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
            let cmd = payload
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if cmd.is_empty() {
                json_resp("400 Bad Request", &json!({ "ok": false, "message": "Empty command" }))
            } else {
                let args: Vec<String> = payload
                    .get("args")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                match Command::new(&cmd).args(&args).spawn() {
                    Ok(child) => json_resp(
                        "200 OK",
                        &json!({ "ok": true, "message": format!("Started '{cmd}' (PID {})", child.id()) }),
                    ),
                    Err(e) => json_resp(
                        "400 Bad Request",
                        &json!({ "ok": false, "message": format!("Failed to start '{cmd}': {e}") }),
                    ),
                }
            }
        }
        ("POST", p) if p.starts_with("/api/media/") => {
            let act = p["/api/media/".len()..].to_string();
            let ok = tokio::task::spawn_blocking(move || trigger_media_action(&act))
                .await
                .unwrap_or(false);
            json_resp("200 OK", &json!({ "ok": ok }))
        }
        ("POST", p) if p.starts_with("/api/processes/") && p.ends_with("/kill") => {
            let pid_str = &p["/api/processes/".len()..p.len() - "/kill".len()];
            match pid_str.parse::<u32>() {
                Ok(pid) => {
                    let res = state.collector.lock().unwrap().kill_pid(pid);
                    match res {
                        Ok(msg) => json_resp("200 OK", &json!({ "ok": true, "message": msg })),
                        Err(msg) => {
                            json_resp("400 Bad Request", &json!({ "ok": false, "message": msg }))
                        }
                    }
                }
                Err(_) => {
                    json_resp("400 Bad Request", &json!({ "ok": false, "message": "Invalid PID" }))
                }
            }
        }
        _ => json_resp("404 Not Found", &json!({ "ok": false, "error": "Not Found" })),
    };

    let _ = stream.write_all(&resp).await;
}

fn normalize_browser(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "edge" | "msedge" | "microsoft-edge" => Some("edge".to_string()),
        "chrome" | "google-chrome" => Some("chrome".to_string()),
        "brave" | "brave-browser" => Some("brave".to_string()),
        "chromium" | "chromium-browser" => Some("chromium".to_string()),
        "firefox" => Some("firefox".to_string()),
        "default" | "system" => Some("default".to_string()),
        "headless" | "none" => Some("headless".to_string()),
        "ask" | "choose" => Some("ask".to_string()),
        _ => None,
    }
}

fn parse_browser_arg(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(val) = a.strip_prefix("--browser=") {
            return normalize_browser(val);
        }
        if a == "--browser" || a == "-b" {
            if let Some(val) = args.get(i + 1) {
                return normalize_browser(val);
            }
        }
        i += 1;
    }
    std::env::var("BROWSER")
        .ok()
        .and_then(|v| normalize_browser(&v))
}

/// Entry-point browser picker shown before starting server/app.
/// Returns `Some((browser, remember))` on Launch, or `None` if user cancelled.
fn prompt_browser_choice(default_browser: &str) -> Option<(String, bool)> {
    let def = normalize_browser(default_browser).unwrap_or_else(|| "edge".to_string());

    #[cfg(target_os = "windows")]
    {
        let ps_script = format!(
            r#"Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object System.Windows.Forms.Form
$f.Text = 'Aether Pulse - Choose Browser'
$f.Size = New-Object System.Drawing.Size(370, 215)
$f.FormBorderStyle = 'FixedDialog'
$f.MaximizeBox = $false
$f.MinimizeBox = $false
$f.StartPosition = 'CenterScreen'
$f.TopMost = $true
$f.BackColor = [System.Drawing.Color]::FromArgb(28, 27, 25)
$f.ForeColor = [System.Drawing.Color]::FromArgb(214, 210, 203)
$lbl = New-Object System.Windows.Forms.Label
$lbl.Text = 'Select browser to open Aether Pulse Control:'
$lbl.Location = New-Object System.Drawing.Point(16, 16)
$lbl.AutoSize = $true
$f.Controls.Add($lbl)
$cb = New-Object System.Windows.Forms.ComboBox
$cb.Location = New-Object System.Drawing.Point(16, 42)
$cb.Size = New-Object System.Drawing.Size(322, 26)
$cb.DropDownStyle = 'DropDownList'
$items = @(
  @('edge', 'Microsoft Edge (Default)'),
  @('chrome', 'Google Chrome'),
  @('brave', 'Brave Browser'),
  @('firefox', 'Mozilla Firefox'),
  @('default', 'System Default Browser'),
  @('headless', 'Headless (No Browser Window)')
)
$selIdx = 0
for ($i = 0; $i -lt $items.Count; $i++) {{
  [void]$cb.Items.Add($items[$i][1])
  if ($items[$i][0] -eq '{def}') {{ $selIdx = $i }}
}}
$cb.SelectedIndex = $selIdx
$f.Controls.Add($cb)
$chk = New-Object System.Windows.Forms.CheckBox
$chk.Text = 'Remember choice (use --choose-browser to ask again)'
$chk.Location = New-Object System.Drawing.Point(16, 80)
$chk.Size = New-Object System.Drawing.Size(330, 22)
$f.Controls.Add($chk)
$btnOk = New-Object System.Windows.Forms.Button
$btnOk.Text = 'Launch'
$btnOk.Location = New-Object System.Drawing.Point(168, 122)
$btnOk.Size = New-Object System.Drawing.Size(80, 30)
$btnOk.BackColor = [System.Drawing.Color]::FromArgb(62, 60, 56)
$btnOk.ForeColor = [System.Drawing.Color]::White
$btnOk.FlatStyle = 'Flat'
$btnOk.DialogResult = [System.Windows.Forms.DialogResult]::OK
$f.Controls.Add($btnOk)
$btnCancel = New-Object System.Windows.Forms.Button
$btnCancel.Text = 'Cancel'
$btnCancel.Location = New-Object System.Drawing.Point(258, 122)
$btnCancel.Size = New-Object System.Drawing.Size(80, 30)
$btnCancel.BackColor = [System.Drawing.Color]::FromArgb(44, 42, 39)
$btnCancel.ForeColor = [System.Drawing.Color]::FromArgb(214, 210, 203)
$btnCancel.FlatStyle = 'Flat'
$btnCancel.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
$f.Controls.Add($btnCancel)
$f.AcceptButton = $btnOk
$f.CancelButton = $btnCancel
$res = $f.ShowDialog()
if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{
  $k = $items[$cb.SelectedIndex][0]
  $r = if ($chk.Checked) {{ '1' }} else {{ '0' }}
  Write-Output "$k|$r"
}} else {{
  Write-Output 'cancel|0'
}}"#,
        );

        if let Ok(out) = bg_cmd("powershell")
            .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &ps_script])
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if let Some((choice, rem)) = text.split_once('|') {
                    if choice == "cancel" || choice.is_empty() {
                        return None;
                    }
                    let b = normalize_browser(choice).unwrap_or_else(|| "edge".to_string());
                    return Some((b, rem == "1"));
                }
                return None;
            }
        }
        return Some((def, false));
    }

    #[cfg(target_os = "linux")]
    {
        let opts = [
            ("edge", "Microsoft Edge (Default)"),
            ("chrome", "Google Chrome"),
            ("chromium", "Chromium"),
            ("brave", "Brave Browser"),
            ("firefox", "Mozilla Firefox"),
            ("default", "System Default Browser"),
            ("headless", "Headless (No Browser Window)"),
        ];
        let mut z_args: Vec<String> = vec![
            "--list".into(),
            "--radiolist".into(),
            "--title=Aether Pulse - Choose Browser".into(),
            "--text=Select browser to open Aether Pulse Control:".into(),
            "--width=380".into(),
            "--height=310".into(),
            "--column=Pick".into(),
            "--column=ID".into(),
            "--column=Browser".into(),
            "--hide-column=2".into(),
            "--print-column=2".into(),
        ];
        for (id, label) in opts {
            z_args.push(if id == def { "TRUE" } else { "FALSE" }.into());
            z_args.push(id.into());
            z_args.push(label.into());
        }
        if let Ok(out) = Command::new("zenity")
            .args(&z_args)
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if let Some(b) = normalize_browser(&picked) {
                    return Some((b, false));
                }
            } else {
                return None;
            }
        }
        return Some((def, false));
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Some((def, false))
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_browser(browser: &str, url: &str) -> bool {
    let app_arg = format!("--app={url}");
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();

    let candidates: Vec<(String, bool)> = match browser {
        "chrome" => vec![
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe".into(), true),
            (r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".into(), true),
            (format!(r"{local_app}\Google\Chrome\Application\chrome.exe"), true),
        ],
        "brave" => vec![
            (r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".into(), true),
            (r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe".into(), true),
            (format!(r"{local_app}\BraveSoftware\Brave-Browser\Application\brave.exe"), true),
        ],
        "firefox" => vec![
            (r"C:\Program Files\Mozilla Firefox\firefox.exe".into(), false),
            (r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe".into(), false),
        ],
        "default" => {
            return bg_cmd("cmd").args(["/C", "start", "", url]).spawn().is_ok();
        }
        _ => vec![
            (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(), true),
            (r"C:\Program Files\Microsoft\Edge\Application\msedge.exe".into(), true),
        ],
    };

    for (exe, supports_app_mode) in candidates {
        if !exe.is_empty() && std::path::Path::new(&exe).exists() {
            let ok = if supports_app_mode {
                Command::new(&exe)
                    .args([&app_arg, "--window-size=1280,740"])
                    .spawn()
                    .is_ok()
            } else {
                Command::new(&exe)
                    .args(["--new-window", url])
                    .spawn()
                    .is_ok()
            };
            if ok {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn spawn_linux_browser(browser: &str, url: &str) -> bool {
    let app_arg = format!("--app={url}");
    let bins: &[(&str, bool)] = match browser {
        "chrome" => &[("google-chrome", true), ("google-chrome-stable", true)],
        "chromium" => &[("chromium", true), ("chromium-browser", true)],
        "brave" => &[("brave-browser", true), ("brave", true)],
        "firefox" => &[("firefox", false)],
        "default" => return Command::new("xdg-open").arg(url).spawn().is_ok(),
        _ => &[("microsoft-edge", true), ("microsoft-edge-stable", true)],
    };

    for (bin, supports_app_mode) in bins {
        let ok = if *supports_app_mode {
            Command::new(bin)
                .args([&app_arg, "--window-size=1280,740"])
                .spawn()
                .is_ok()
        } else {
            Command::new(bin).args(["--new-window", url]).spawn().is_ok()
        };
        if ok {
            return true;
        }
    }
    false
}

fn open_control_window(port: u16, headless: bool, browser: String) {
    std::thread::sleep(Duration::from_millis(700));
    let conn = run_adb_reverse_and_launch(port);
    if !conn.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let _ = restart_adb_service(port);
    }
    if headless || browser == "headless" {
        return;
    }
    let url = format!("http://127.0.0.1:{port}/control");

    #[cfg(target_os = "windows")]
    {
        if spawn_windows_browser(&browser, &url) {
            return;
        }
        if browser != "edge" && spawn_windows_browser("edge", &url) {
            return;
        }
        let _ = bg_cmd("cmd").args(["/C", "start", "", &url]).spawn();
    }

    #[cfg(target_os = "linux")]
    {
        if spawn_linux_browser(&browser, &url) {
            return;
        }
        for fallback in ["edge", "chrome", "chromium", "default"] {
            if fallback != browser && spawn_linux_browser(fallback, &url) {
                return;
            }
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut headless = args
        .iter()
        .any(|a| a == "--headless" || a == "--no-ui" || a == "-q");
    let force_choose = args
        .iter()
        .any(|a| a == "--choose-browser" || a == "--ask-browser");
    let cli_browser = parse_browser_arg(&args);
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(7878);

    let mut init_cfg = load_config();

    let chosen_browser = if headless {
        "headless".to_string()
    } else if let Some(b) = cli_browser {
        if b == "ask" {
            let def = init_cfg
                .get("browser")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("edge");
            match prompt_browser_choice(def) {
                Some((picked, remember)) => {
                    if remember {
                        if let Some(obj) = init_cfg.as_object_mut() {
                            obj.insert("browser".into(), Value::String(picked.clone()));
                            obj.insert("rememberBrowser".into(), Value::Bool(true));
                        }
                        save_config(&init_cfg);
                    }
                    picked
                }
                None => return,
            }
        } else {
            b
        }
    } else {
        let saved_browser = init_cfg
            .get("browser")
            .and_then(|v| v.as_str())
            .and_then(normalize_browser);
        let remember = init_cfg
            .get("rememberBrowser")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if !force_choose && remember {
            saved_browser.unwrap_or_else(|| "edge".to_string())
        } else {
            let def = saved_browser.as_deref().unwrap_or("edge");
            match prompt_browser_choice(def) {
                Some((picked, save_choice)) => {
                    if save_choice {
                        if let Some(obj) = init_cfg.as_object_mut() {
                            obj.insert("browser".into(), Value::String(picked.clone()));
                            obj.insert("rememberBrowser".into(), Value::Bool(true));
                        }
                        save_config(&init_cfg);
                    }
                    picked
                }
                None => return,
            }
        }
    };

    if chosen_browser == "headless" {
        headless = true;
    }

    let (tx, _) = broadcast::channel::<String>(32);
    let state = Arc::new(AppState {
        port,
        config: Mutex::new(init_cfg.clone()),
        prev_config: Mutex::new(init_cfg),
        latest_telemetry: Mutex::new(None),
        collector: Mutex::new(TelemetryState::new()),
        tx,
    });

    // Background ADB attach + optional control window launch
    let launch_browser = chosen_browser.clone();
    std::thread::spawn(move || open_control_window(port, headless, launch_browser));

    // 2 Hz real-time telemetry loop (pauses when 0 WS clients connected)
    let tel_state = Arc::clone(&state);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            let has_clients = tel_state.tx.receiver_count() > 0;
            let need_initial = tel_state.latest_telemetry.lock().unwrap().is_none();
            if has_clients || need_initial {
                let st = Arc::clone(&tel_state);
                if let Ok(snap) =
                    tokio::task::spawn_blocking(move || st.collector.lock().unwrap().collect())
                        .await
                {
                    let payload = snap.to_string();
                    *tel_state.latest_telemetry.lock().unwrap() = Some(snap);
                    if has_clients {
                        let _ = tel_state.tx.send(payload);
                    }
                }
            }
        }
    });

    let listener = match TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(_) => return,
    };

    loop {
        if let Ok((stream, _)) = listener.accept().await {
            let st = Arc::clone(&state);
            tokio::spawn(handle_client(stream, st));
        }
    }
}
