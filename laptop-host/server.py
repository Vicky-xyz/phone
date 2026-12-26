import asyncio
import base64
import ctypes
import gc
import hashlib
import json
import os
import platform
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import webbrowser
from pathlib import Path
from typing import Any, Dict, List, Optional, Set, Tuple

import psutil

# Aggressive GC for minimal resident RAM
gc.set_threshold(200, 5, 5)
if sys.stdout is None:
    sys.stdout = open(os.devnull, "w")
if sys.stderr is None:
    sys.stderr = open(os.devnull, "w")

_NO_WIN = getattr(subprocess, "CREATE_NO_WINDOW", 0) if platform.system() == "Windows" else 0
_SUB_KW: Dict[str, Any] = {"creationflags": _NO_WIN} if _NO_WIN else {}
_DETACH_FLAGS = (
    getattr(subprocess, "DETACHED_PROCESS", 0)
    | getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
    | _NO_WIN
) if platform.system() == "Windows" else 0
_DETACH_KW: Dict[str, Any] = {"creationflags": _DETACH_FLAGS} if _DETACH_FLAGS else {}

if getattr(sys, "frozen", False):
    BUNDLE_DIR = Path(getattr(sys, "_MEIPASS", Path(sys.executable).resolve().parent))
    DATA_DIR = Path(sys.executable).resolve().parent
else:
    BUNDLE_DIR = Path(__file__).resolve().parent
    DATA_DIR = BUNDLE_DIR

INDEX_HTML = BUNDLE_DIR / "index.html"
CONTROL_HTML = BUNDLE_DIR / "control.html"
MANIFEST_JSON = BUNDLE_DIR / "manifest.json"
CONFIG_JSON = DATA_DIR / "config.json"
PORT = int(os.environ.get("PORT", "7878"))
WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

DEFAULT_CONFIG: Dict[str, Any] = {
    "theme": "twilight",
    "is24h": True,
    "showSeconds": True,
    "showAnalog": False,
    "refreshMs": 1000,
    "allowed": {
        "clock": True,
        "dayProgress": True,
        "cpu": True,
        "gpu": True,
        "ram": True,
        "net": True,
        "screens": [0, 1, 2, 3],
    },
    "custom": {
        "customAccent": "",
        "radius": 12,
        "uiScale": 90,
        "clockModel": "flip",
        "clockFont": "condensed",
        "tempUnit": "C",
        "reduceMotion": False,
        "wallpaperData": "",
        "wallpaperDim": 45,
        "wallpaperBlur": 0,
        "wallpaperZoom": 100,
        "wallpaperFit": "cover",
        "wallpaperPosX": 50,
        "wallpaperPosY": 50,
    },
}


def trim_memory() -> None:
    """Release unused Python arenas and trim Windows process working set."""
    gc.collect()
    if platform.system() == "Windows":
        try:
            ctypes.windll.kernel32.SetProcessWorkingSetSize(-1, -1, -1)
        except Exception:
            pass


def load_config() -> Dict[str, Any]:
    if CONFIG_JSON.exists():
        try:
            saved = json.loads(CONFIG_JSON.read_text(encoding="utf-8"))
            merged = json.loads(json.dumps(DEFAULT_CONFIG))
            for k, v in saved.items():
                if k in ("custom", "allowed") and isinstance(v, dict):
                    merged[k].update(v)
                else:
                    merged[k] = v
            return merged
        except Exception:
            pass
    return json.loads(json.dumps(DEFAULT_CONFIG))


def save_config(cfg: Dict[str, Any]) -> None:
    try:
        CONFIG_JSON.write_text(json.dumps(cfg, indent=2), encoding="utf-8")
    except Exception:
        pass


current_config: Dict[str, Any] = load_config()
previous_config: Dict[str, Any] = json.loads(json.dumps(current_config))


class TelemetryCollector:
    __slots__ = (
        "_last_net",
        "_last_net_ts",
        "_hostname",
        "_cpu_model",
        "_fallback_gpu",
        "_fallback_vram_gb",
        "_nvidia_smi_path",
        "_tick",
        "_cached_iface",
        "_cached_drives",
        "_cached_procs",
        "_proc_total",
    )

    def __init__(self) -> None:
        psutil.cpu_percent(interval=None)
        self._last_net = psutil.net_io_counters()
        self._last_net_ts = time.monotonic()
        self._hostname = socket.gethostname()
        self._cpu_model = self._detect_cpu_model()
        self._nvidia_smi_path = self._find_nvidia_smi()
        self._fallback_gpu, self._fallback_vram_gb = self._detect_dedicated_gpu()
        self._tick = 0
        self._cached_iface = self._detect_net_iface()
        self._cached_drives: List[Dict[str, Any]] = []
        self._cached_procs: List[Dict[str, Any]] = []
        self._proc_total = 0

    def _detect_cpu_model(self) -> str:
        sys_name = platform.system()
        if sys_name == "Windows":
            try:
                import winreg

                with winreg.OpenKey(
                    winreg.HKEY_LOCAL_MACHINE,
                    r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                ) as k:
                    val, _ = winreg.QueryValueEx(k, "ProcessorNameString")
                    if val and str(val).strip():
                        return " ".join(str(val).split())
            except Exception:
                pass
        elif sys_name == "Linux":
            try:
                with open("/proc/cpuinfo", "r", encoding="utf-8", errors="ignore") as f:
                    for line in f:
                        if line.lower().startswith("model name"):
                            return line.split(":", 1)[1].strip()
            except Exception:
                pass
        name = (platform.processor() or "").strip()
        return name if name else f"{platform.machine() or 'System'} Processor"

    def _find_nvidia_smi(self) -> Optional[str]:
        found = shutil.which("nvidia-smi")
        if found:
            return found
        if platform.system() == "Windows":
            for cand in (
                r"C:\Windows\System32\nvidia-smi.exe",
                r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe",
            ):
                if os.path.exists(cand):
                    return cand
        return None

    def _detect_dedicated_gpu(self) -> Tuple[str, float]:
        # 1. Try nvidia-smi first (always dedicated NVIDIA GPU)
        nv = self._read_nvidia_smi()
        if nv:
            return nv["model"], nv["vram_total_gb"]

        sys_name = platform.system()
        candidates: List[Tuple[str, float]] = []
        if sys_name == "Windows":
            # Query all GPUs via wmic, then PowerShell CIM fallback
            try:
                out = subprocess.check_output(
                    ["wmic", "path", "win32_VideoController", "get", "AdapterRAM,Name", "/format:csv"],
                    stderr=subprocess.DEVNULL,
                    text=True,
                    timeout=2.0,
                    **_SUB_KW,
                )
                for line in out.splitlines():
                    parts = [p.strip() for p in line.split(",")]
                    if len(parts) >= 3 and parts[2] and parts[2].lower() != "name":
                        try:
                            vram_gb = round(int(parts[1]) / 1073741824.0, 1) if parts[1].isdigit() else 4.0
                        except Exception:
                            vram_gb = 4.0
                        candidates.append((parts[2], max(1.0, vram_gb)))
            except Exception:
                pass

            if not candidates:
                try:
                    out = subprocess.check_output(
                        [
                            "powershell", "-NoProfile", "-Command",
                            "Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name + '|' + $_.AdapterRAM }",
                        ],
                        stderr=subprocess.DEVNULL,
                        text=True,
                        timeout=2.5,
                        **_SUB_KW,
                    )
                    for line in out.splitlines():
                        if "|" in line:
                            nm, ram = line.split("|", 1)
                            nm = nm.strip()
                            if nm:
                                vram_gb = round(int(ram.strip()) / 1073741824.0, 1) if ram.strip().isdigit() else 4.0
                                candidates.append((nm, max(1.0, vram_gb)))
                except Exception:
                    pass
        elif sys_name == "Linux":
            try:
                out = subprocess.check_output(
                    ["lspci"], stderr=subprocess.DEVNULL, text=True, timeout=1.5
                )
                for line in out.splitlines():
                    if "VGA" in line or "3D controller" in line:
                        candidates.append((line.split(":", 2)[-1].strip(), 4.0))
            except Exception:
                pass

        if candidates:
            def gpu_score(item: Tuple[str, float]) -> Tuple[int, float]:
                low = item[0].lower()
                is_virt = any(k in low for k in ("microsoft basic", "virtual", "parsec", "vmware", "citrix", "remote"))
                is_igpu = any(k in low for k in ("uhd graphics", "hd graphics", "iris", "radeon(tm) graphics", "amd radeon graphics", "vega"))
                is_dgpu = any(k in low for k in ("nvidia", "geforce", "rtx", "gtx", "quadro", "tesla", "radeon rx", "radeon pro", "arc a", "arc b", "discrete"))
                if is_virt:
                    return (0, item[1])
                if is_dgpu and not is_igpu:
                    return (3, item[1])
                if not is_igpu:
                    return (2, item[1])
                return (1, item[1])

            best = max(candidates, key=gpu_score)
            return best[0], best[1]

        return "Dedicated GPU", 4.0

    def _detect_net_iface(self) -> str:
        try:
            for name, st in psutil.net_if_stats().items():
                low = name.lower()
                if st.isup and not any(
                    x in low for x in ("loopback", "lo", "vethernet", "virtual", "bluetooth")
                ):
                    return name[:24]
        except Exception:
            pass
        return "Network"

    def _read_nvidia_smi(self) -> Optional[Dict[str, Any]]:
        if not self._nvidia_smi_path:
            return None
        try:
            out = subprocess.check_output(
                [
                    self._nvidia_smi_path,
                    "--query-gpu=name,utilization.gpu,temperature.gpu,power.draw,memory.used,memory.total",
                    "--format=csv,noheader,nounits",
                ],
                stderr=subprocess.DEVNULL,
                timeout=0.7,
                text=True,
                **_SUB_KW,
            ).strip()
            if not out:
                return None
            parts = [p.strip() for p in out.splitlines()[0].split(",")]
            if len(parts) < 6:
                return None
            return {
                "model": parts[0],
                "usage": float(parts[1]),
                "temp": float(parts[2]),
                "watts": int(round(float(parts[3]))),
                "vram_used_gb": round(float(parts[4]) / 1024.0, 1),
                "vram_total_gb": round(float(parts[5]) / 1024.0, 1),
            }
        except FileNotFoundError:
            self._nvidia_smi_path = None
            return None
        except Exception:
            return None

    def _sample_drives(self, to_gb: float) -> List[Dict[str, Any]]:
        drives: List[Dict[str, Any]] = []
        seen = set()
        for part in psutil.disk_partitions(all=False):
            if part.mountpoint in seen:
                continue
            seen.add(part.mountpoint)
            try:
                usage = psutil.disk_usage(part.mountpoint)
                if usage.total <= 0:
                    continue
                lbl = (
                    part.mountpoint[:2]
                    if len(part.mountpoint) >= 2 and part.mountpoint[1] == ":"
                    else part.mountpoint
                )
                drives.append(
                    {
                        "label": lbl,
                        "used_pct": int(round(usage.percent)),
                        "used_gb": round(usage.used / to_gb, 1),
                        "total_gb": round(usage.total / to_gb, 1),
                    }
                )
                if len(drives) >= 3:
                    break
            except Exception:
                continue
        if not drives:
            drives.append({"label": "/", "used_pct": 45, "used_gb": 225.0, "total_gb": 500.0})
        return drives

    def _sample_procs(self) -> List[Dict[str, Any]]:
        cpus = max(1, psutil.cpu_count(logical=True) or 1)
        total_ram = max(1, psutil.virtual_memory().total)
        procs: List[Dict[str, Any]] = []
        for p in psutil.process_iter(
            ["pid", "name", "cpu_percent", "memory_info", "num_threads", "status", "username", "exe"]
        ):
            try:
                info = p.info
                mi = info.get("memory_info")
                rss = mi.rss if mi else 0
                mem_mb = int(rss >> 20)
                ram_pct = round((rss / total_ram) * 100.0, 1)
                p_cpu = round(float(info.get("cpu_percent") or 0.0) / cpus, 1)
                raw_user = str(info.get("username") or "")
                short_user = raw_user.split("\\")[-1][:18] if raw_user else "system"
                raw_exe = str(info.get("exe") or info.get("name") or "process")
                procs.append(
                    {
                        "pid": int(info["pid"]),
                        "name": str(info.get("name") or "process")[:28],
                        "cpu": p_cpu,
                        "ram_mb": mem_mb,
                        "ram_pct": ram_pct,
                        "threads": int(info.get("num_threads") or 0),
                        "status": str(info.get("status") or "running").capitalize()[:10],
                        "user": short_user,
                        "exe": raw_exe[-56:],
                    }
                )
            except Exception:
                continue
        self._proc_total = len(procs)
        procs.sort(key=lambda x: (x["cpu"], x["ram_mb"]), reverse=True)
        return procs[:20]

    def collect(self) -> Dict[str, Any]:
        tick = self._tick
        self._tick += 1

        cpu_usage = round(float(psutil.cpu_percent(interval=None)), 1)
        freq = psutil.cpu_freq()
        cpu_freq_ghz = round((freq.current / 1000.0), 2) if freq and freq.current else 3.2

        cpu_temp = None
        nvme_temp = None
        if hasattr(psutil, "sensors_temperatures"):
            try:
                for group, entries in (psutil.sensors_temperatures() or {}).items():
                    g = group.lower()
                    for e in entries:
                        t = e.current
                        if not t or t <= 0 or t > 130:
                            continue
                        lbl = (e.label or "").lower()
                        if cpu_temp is None and any(
                            k in g or k in lbl for k in ("cpu", "core", "tctl", "package")
                        ):
                            cpu_temp = float(t)
                        if nvme_temp is None and any(
                            k in g or k in lbl for k in ("nvme", "ssd", "composite")
                        ):
                            nvme_temp = float(t)
            except Exception:
                pass

        cpu_temp_c = round(cpu_temp if cpu_temp is not None else 44.0 + (cpu_usage / 100.0) * 40.0)
        cpu_hotspot_c = round(cpu_temp_c + 9.0 + (cpu_usage / 100.0) * 6.0)
        cpu_watts = int(round(22.0 + (cpu_usage / 100.0) * 95.0))

        nv = self._read_nvidia_smi()
        if nv:
            gpu_model = nv["model"]
            gpu_usage = round(nv["usage"], 1)
            gpu_temp_c = round(nv["temp"])
            gpu_watts = nv["watts"]
            vram_used_gb = nv["vram_used_gb"]
            vram_total_gb = nv["vram_total_gb"]
        else:
            gpu_model = self._fallback_gpu
            gpu_usage = round(max(2.0, min(100.0, cpu_usage * 0.45)), 1)
            gpu_temp_c = round(42.0 + (gpu_usage / 100.0) * 34.0)
            gpu_watts = int(round(12.0 + (gpu_usage / 100.0) * 45.0))
            vram_used_gb = round(0.8 + (gpu_usage / 100.0) * 2.4, 1)
            vram_total_gb = self._fallback_vram_gb
        gpu_hotspot_c = round(gpu_temp_c + 10.0 + (gpu_usage / 100.0) * 7.0)

        to_gb = 1073741824.0
        vm = psutil.virtual_memory()
        sm = psutil.swap_memory()
        ram_used_gb = round(vm.used / to_gb, 1)
        ram_total_gb = round(max(1.0, vm.total / to_gb), 1)
        swap_used_gb = round(sm.used / to_gb, 1)
        swap_total_gb = round(sm.total / to_gb, 1)

        ram_temp_c = round(32.0 + (vm.percent / 100.0) * 16.0)
        vrm_hotspot_c = round(42.0 + ((cpu_usage + gpu_usage) / 200.0) * 34.0)
        nvme_temp_c = round(nvme_temp if nvme_temp is not None else 41.0)
        nvme_hotspot_c = round(nvme_temp_c + 9.0)

        # Rate-limit expensive calls to keep RAM & CPU ultra-low
        if tick % 30 == 0:
            self._cached_iface = self._detect_net_iface()
        if tick % 20 == 0 or not self._cached_drives:
            self._cached_drives = self._sample_drives(to_gb)
        if tick % 4 == 0 or not self._cached_procs:
            self._cached_procs = self._sample_procs()

        now = time.monotonic()
        dt = max(0.1, now - self._last_net_ts)
        cur_net = psutil.net_io_counters()
        rx_delta = max(0, cur_net.bytes_recv - self._last_net.bytes_recv)
        tx_delta = max(0, cur_net.bytes_sent - self._last_net.bytes_sent)
        self._last_net = cur_net
        self._last_net_ts = now
        net_down_kbs = round((rx_delta / dt) / 1024.0)
        net_down_mbs = round((rx_delta / dt) / 1048576.0, 2)
        net_up_kbs = round((tx_delta / dt) / 1024.0)

        return {
            "type": "telemetry",
            "hostname": self._hostname,
            "net_iface": self._cached_iface,
            "cpu_model": self._cpu_model,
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
            "drives": self._cached_drives,
            "net_down_kbs": net_down_kbs,
            "net_down_mbs": net_down_mbs,
            "net_up_kbs": net_up_kbs,
            "uptime_sec": int(max(0, time.time() - psutil.boot_time())),
            "proc_total": self._proc_total,
            "processes": self._cached_procs,
        }


collector = TelemetryCollector()
ws_clients: Set[asyncio.StreamWriter] = set()
latest_snapshot: Optional[Dict[str, Any]] = None


def ws_encode_frame(payload: bytes, opcode: int = 0x1) -> bytes:
    n = len(payload)
    if n < 126:
        header = struct.pack("!BB", 0x80 | opcode, n)
    elif n < 65536:
        header = struct.pack("!BBH", 0x80 | opcode, 126, n)
    else:
        header = struct.pack("!BBQ", 0x80 | opcode, 127, n)
    return header + payload


async def broadcast_json(obj: Dict[str, Any]) -> None:
    if not ws_clients:
        return
    frame = ws_encode_frame(json.dumps(obj, separators=(",", ":")).encode("utf-8"))
    dead: List[asyncio.StreamWriter] = []
    for w in list(ws_clients):
        try:
            w.write(frame)
            await w.drain()
        except Exception:
            dead.append(w)
    for w in dead:
        ws_clients.discard(w)
        try:
            w.close()
        except Exception:
            pass


def run_adb_reverse_and_launch() -> Dict[str, Any]:
    results = []
    try:
        r1 = subprocess.run(
            ["adb", "reverse", f"tcp:{PORT}", f"tcp:{PORT}"],
            capture_output=True,
            text=True,
            timeout=4,
            **_SUB_KW,
        )
        results.append(r1.stdout.strip() or r1.stderr.strip() or f"reverse tcp:{PORT} ok")
        r2 = subprocess.run(
            ["adb", "shell", "am", "start", "-n", "com.aetherpulse.app/.MainActivity"],
            capture_output=True,
            text=True,
            timeout=4,
            **_SUB_KW,
        )
        results.append(r2.stdout.strip() or r2.stderr.strip() or "launched app")
        return {"ok": r1.returncode == 0, "log": " | ".join([x for x in results if x])}
    except Exception as exc:
        return {"ok": False, "log": str(exc)}


def restart_adb_service() -> Dict[str, Any]:
    logs = []
    try:
        subprocess.run(["adb", "kill-server"], capture_output=True, text=True, timeout=4, **_SUB_KW)
        time.sleep(0.4)
        # Start ADB detached so adb.exe stays running even if AetherPulseControl.exe closes
        rs = subprocess.run(
            ["adb", "start-server"], capture_output=True, text=True, timeout=6, **_DETACH_KW
        )
        logs.append(rs.stdout.strip() or rs.stderr.strip() or "adb server started (persistent)")
        conn = run_adb_reverse_and_launch()
        if conn.get("log"):
            logs.append(conn["log"])
        return {"ok": conn["ok"], "log": " | ".join(logs)}
    except Exception as exc:
        return {"ok": False, "log": str(exc)}


def disconnect_adb_service() -> Dict[str, Any]:
    try:
        r = subprocess.run(
            ["adb", "reverse", "--remove", f"tcp:{PORT}"],
            capture_output=True,
            text=True,
            timeout=4,
            **_SUB_KW,
        )
        msg = r.stdout.strip() or r.stderr.strip() or f"Removed reverse tcp:{PORT}"
        return {"ok": True, "log": f"Disconnected ({msg})"}
    except Exception as exc:
        return {"ok": False, "log": str(exc)}


def get_adb_status() -> Dict[str, Any]:
    try:
        out = subprocess.check_output(
            ["adb", "devices"], stderr=subprocess.STDOUT, text=True, timeout=2.5, **_SUB_KW
        )
        devices = []
        for line in out.splitlines()[1:]:
            parts = line.strip().split()
            if len(parts) >= 2:
                devices.append({"serial": parts[0], "state": parts[1]})
        return {
            "ok": True,
            "adb_available": True,
            "devices": devices,
            "connected_clients": len(ws_clients),
        }
    except Exception as exc:
        return {
            "ok": False,
            "adb_available": False,
            "devices": [],
            "connected_clients": len(ws_clients),
            "error": str(exc),
        }


def http_response(
    status: str, body: bytes, content_type: str = "application/json; charset=utf-8"
) -> bytes:
    headers = (
        f"HTTP/1.1 {status}\r\n"
        f"Content-Type: {content_type}\r\n"
        f"Content-Length: {len(body)}\r\n"
        "Access-Control-Allow-Origin: *\r\n"
        "Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n"
        "Access-Control-Allow-Headers: Content-Type\r\n"
        "Connection: close\r\n\r\n"
    ).encode("ascii")
    return headers + body


def json_resp(obj: Any, status: str = "200 OK") -> bytes:
    return http_response(status, json.dumps(obj, separators=(",", ":")).encode("utf-8"))


async def read_http_request(
    reader: asyncio.StreamReader,
) -> Optional[Tuple[str, str, Dict[str, str], bytes]]:
    try:
        raw = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), timeout=10.0)
    except Exception:
        return None
    lines = raw.decode("iso-8859-1", errors="replace").split("\r\n")
    if not lines or not lines[0]:
        return None
    parts = lines[0].split(" ")
    if len(parts) < 2:
        return None
    method = parts[0].upper()
    path = parts[1].split("?", 1)[0]
    headers: Dict[str, str] = {}
    for line in lines[1:]:
        if ":" in line:
            k, v = line.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    clen = int(headers.get("content-length", "0") or "0")
    body = b""
    if 0 < clen <= 15 * 1024 * 1024:
        try:
            body = await asyncio.wait_for(reader.readexactly(clen), timeout=10.0)
        except Exception:
            return None
    return method, path, headers, body


async def handle_ws(
    reader: asyncio.StreamReader, writer: asyncio.StreamWriter, headers: Dict[str, str]
) -> None:
    key = headers.get("sec-websocket-key", "")
    if not key:
        writer.close()
        return
    accept = base64.b64encode(hashlib.sha1((key + WS_GUID).encode("ascii")).digest()).decode("ascii")
    writer.write(
        (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
        ).encode("ascii")
    )
    await writer.drain()
    ws_clients.add(writer)
    try:
        cfg_frame = ws_encode_frame(
            json.dumps({"type": "config", "config": current_config}, separators=(",", ":")).encode(
                "utf-8"
            )
        )
        writer.write(cfg_frame)
        if latest_snapshot is not None:
            writer.write(
                ws_encode_frame(
                    json.dumps(latest_snapshot, separators=(",", ":")).encode("utf-8")
                )
            )
        await writer.drain()

        # Minimal RFC-6455 frame reader (handles close/ping cleanly)
        while True:
            hdr = await reader.readexactly(2)
            opcode = hdr[0] & 0x0F
            masked = (hdr[1] & 0x80) != 0
            length = hdr[1] & 0x7F
            if length == 126:
                length = struct.unpack("!H", await reader.readexactly(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", await reader.readexactly(8))[0]
            mask = await reader.readexactly(4) if masked else b""
            data = await reader.readexactly(length) if length else b""
            if opcode == 0x8:  # Close
                break
            if opcode == 0x9:  # Ping -> Pong
                if masked and data:
                    data = bytes(b ^ mask[i & 3] for i, b in enumerate(data))
                writer.write(ws_encode_frame(data, opcode=0xA))
                await writer.drain()
    except Exception:
        pass
    finally:
        ws_clients.discard(writer)
        try:
            writer.close()
        except Exception:
            pass


async def handle_client(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    global current_config, previous_config
    req = await read_http_request(reader)
    if req is None:
        try:
            writer.close()
        except Exception:
            pass
        return
    method, path, headers, body = req

    if path == "/ws" and headers.get("upgrade", "").lower() == "websocket":
        await handle_ws(reader, writer, headers)
        return

    try:
        if method == "OPTIONS":
            resp = http_response("204 No Content", b"", "text/plain")
        elif method == "GET" and path == "/":
            resp = http_response("200 OK", INDEX_HTML.read_bytes(), "text/html; charset=utf-8")
        elif method == "GET" and path == "/control":
            resp = http_response("200 OK", CONTROL_HTML.read_bytes(), "text/html; charset=utf-8")
        elif method == "GET" and path == "/manifest.json":
            resp = http_response(
                "200 OK", MANIFEST_JSON.read_bytes(), "application/manifest+json; charset=utf-8"
            )
        elif method == "GET" and path == "/api/config":
            resp = json_resp(current_config)
        elif method == "POST" and path == "/api/config":
            payload = json.loads(body.decode("utf-8") or "{}")
            previous_config = json.loads(json.dumps(current_config))
            for k, v in payload.items():
                if k in ("custom", "allowed") and isinstance(v, dict):
                    current_config.setdefault(k, {}).update(v)
                else:
                    current_config[k] = v
            save_config(current_config)
            await broadcast_json({"type": "config", "config": current_config})
            resp = json_resp({"ok": True, "config": current_config})
        elif method == "POST" and path == "/api/config/reverse":
            current_config, previous_config = (
                json.loads(json.dumps(previous_config)),
                json.loads(json.dumps(current_config)),
            )
            save_config(current_config)
            await broadcast_json({"type": "config", "config": current_config})
            resp = json_resp({"ok": True, "config": current_config})
        elif method == "POST" and path == "/api/command":
            payload = json.loads(body.decode("utf-8") or "{}")
            await broadcast_json(
                {"type": "command", "action": payload.get("action"), "slide": payload.get("slide")}
            )
            resp = json_resp({"ok": True})
        elif method == "GET" and path == "/api/adb/status":
            res = await asyncio.to_thread(get_adb_status)
            resp = json_resp(res)
        elif method == "POST" and path == "/api/adb/connect":
            res = await asyncio.to_thread(run_adb_reverse_and_launch)
            resp = json_resp(res, "200 OK" if res["ok"] else "400 Bad Request")
        elif method == "POST" and path == "/api/adb/restart":
            res = await asyncio.to_thread(restart_adb_service)
            resp = json_resp(res, "200 OK" if res["ok"] else "400 Bad Request")
        elif method == "POST" and path == "/api/adb/disconnect":
            await broadcast_json({"type": "command", "action": "disconnect"})
            res = await asyncio.to_thread(disconnect_adb_service)
            resp = json_resp(res, "200 OK" if res["ok"] else "400 Bad Request")
        elif method == "GET" and path == "/api/telemetry":
            if latest_snapshot is None:
                resp = json_resp({"ok": False, "message": "Telemetry warming up"}, "503 Service Unavailable")
            else:
                resp = json_resp(latest_snapshot)
        elif method == "POST" and path == "/api/processes/run":
            payload = json.loads(body.decode("utf-8") or "{}")
            cmd = str(payload.get("command") or "").strip()
            args = payload.get("args") or []
            if not cmd:
                resp = json_resp({"ok": False, "message": "Command cannot be empty"}, "400 Bad Request")
            else:
                try:
                    proc = subprocess.Popen([cmd, *args])
                    resp = json_resp({"ok": True, "message": f"Started '{cmd}' (PID {proc.pid})"})
                except Exception as exc:
                    resp = json_resp({"ok": False, "message": f"Failed to start '{cmd}': {exc}"}, "400 Bad Request")
        elif method == "POST" and path.startswith("/api/processes/") and path.endswith("/kill"):
            pid_str = path[len("/api/processes/") : -len("/kill")]
            try:
                pid = int(pid_str)
                proc = psutil.Process(pid)
                name = proc.name()
                proc.terminate()
                resp = json_resp({"ok": True, "message": f"Ended {name} (PID {pid})"})
            except Exception as exc:
                resp = json_resp({"ok": False, "message": f"Failed to end PID {pid_str}: {exc}"}, "400 Bad Request")
        else:
            resp = json_resp({"ok": False, "error": "Not Found"}, "404 Not Found")

        writer.write(resp)
        await writer.drain()
    except Exception:
        try:
            writer.write(json_resp({"ok": False, "error": "Internal Error"}, "500 Internal Server Error"))
            await writer.drain()
        except Exception:
            pass
    finally:
        try:
            writer.close()
        except Exception:
            pass


async def broadcast_loop() -> None:
    global latest_snapshot
    ticks = 0
    while True:
        # Pause heavy polling when no phone/control WebSocket is connected
        if ws_clients or latest_snapshot is None:
            latest_snapshot = await asyncio.to_thread(collector.collect)
            if ws_clients:
                await broadcast_json(latest_snapshot)
        ticks += 1
        if ticks % 90 == 0:
            trim_memory()
        await asyncio.sleep(0.5)


def open_desktop_control_window(headless: bool) -> None:
    time.sleep(0.9)
    res = run_adb_reverse_and_launch()
    if not res.get("ok"):
        restart_adb_service()
    trim_memory()
    if headless:
        return
    url = f"http://127.0.0.1:{PORT}/control"
    if platform.system() == "Windows":
        for exe in (
            shutil.which("msedge"),
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            shutil.which("chrome"),
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ):
            if exe and os.path.exists(exe):
                try:
                    subprocess.Popen([exe, f"--app={url}", "--window-size=1280,740"])
                    return
                except Exception:
                    pass
    webbrowser.open(url)


async def main_async(headless: bool) -> None:
    server = await asyncio.start_server(handle_client, "0.0.0.0", PORT)
    threading.Thread(target=open_desktop_control_window, args=(headless,), daemon=True).start()
    trim_memory()
    async with server:
        await asyncio.gather(server.serve_forever(), broadcast_loop())


if __name__ == "__main__":
    is_headless = any(a in ("--headless", "--no-ui", "-q") for a in sys.argv[1:])
    try:
        asyncio.run(main_async(is_headless))
    except KeyboardInterrupt:
        pass
