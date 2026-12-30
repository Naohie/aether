# Aether vs Official Discord — Windows Benchmarks (v0.1.4)

All measurements were run locally on the same PC and same real Discord account on **2026-12-30**, with **3 repeats per client**. Nothing is rounded in Aether's favor; raw runs, medians, and min–max ranges are all reported below.

## Hardware, OS & Versions

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 5 7500F (6-Core) |
| GPU | NVIDIA GeForce GTX 1660 SUPER (Direct3D 11.1) |
| RAM | 31.6 GB |
| OS | Windows 11 Pro 10.0.26300 (Build 26300) |
| Aether | `v0.1.4` *(same optimization build as Pass 4)* (`aether-0.1.4-windows-x86_64.exe`, 72.2 MiB) |
| Aether (previous baseline) | `v0.1.3` (`90de6b84`, `aether-0.1.3-windows-x86_64.exe`, 72.2 MiB) |
| Official Discord | `app-1.0.9275` (Electron, 521.4 MiB folder) |

**Aether visual settings active during measurement:** `theme_preset = aether_sky`, `glass_panels = true`, `panel_opacity = 0.40`, `live_wallpaper = fireflies`, custom static background image enabled (`wallpaper_opacity = 1.0`), `game_mode_ts3 = true`, `anti_telemetry = true`, `zoom = 100%`. (Aether was **not** stripped down to a bare blank mode for this test.)

## Summary (Medians of 3 Repeats)

| Metric | Official Discord (`app-1.0.9275`) | Aether (`v0.1.3`) | Aether (`v0.1.4`) | Notes |
| --- | --- | --- | --- | --- |
| **Processes summed** | **6** (`Discord.exe`) *(+2 `DiscordSystemHelper` separate)* | **1** | **1** | Exact process counts |
| **OS Threads** | — | — | **73–75** *(normal launch)* | `100` with `PHX_TIMINGS=1` instrumentation |
| **Idle RAM — Private Working Set** *(30 s after launch)* | **573.0 MiB** *(554.6–651.8)*<br>*(+7.0 MiB SystemHelper)* | 301.7 MiB *(269.6–352.9)* | **154.3 MiB** *(138.3–156.5)* | Normal launch, Task Manager *Memory* (`Working Set - Private`). **−73.1% vs Discord (3.71× lower)**, **−48.9% vs `v0.1.3`** |
| **Idle RAM — Total Working Set (RSS)** *(30 s after launch)* | **1072.1 MiB** *(1055.4–1151.0)*<br>*(+32.5 MiB SystemHelper)* | 381.9 MiB *(340.1–417.8)* | **221.2 MiB** *(205.0–223.2)* | Sum of `WorkingSet64`. **−79.4% vs Discord (4.85× lower)**, **−42.1% vs `v0.1.3`** |
| **Idle RAM — Private Bytes (Commit)** *(30 s after launch)* | **811.7 MiB** *(714.0–819.4)* | 756.1 MiB *(738.4–829.4)* | **328.7 MiB** *(304.5–331.8)* | Sum of `PrivateMemorySize64`. **−59.5% vs Discord (2.47× lower)**, **−56.5% vs `v0.1.3`** |
| **Idle RAM — Instrumented (`PHX_TIMINGS=1`)** | — | 301.7 MiB PWS / 756.1 MiB Commit | **175.4 MiB** PWS *(169.1–190.4)* / **241.9 MiB** WS / **373.3 MiB** Commit | Measured separately with timing instrumentation & `PHX_MEM_DIAG=1` enabled |
| **Idle RAM — Long-running baseline** *(~6 h idle before restarts)* | **359.4 MiB** PrivateWS *(357.9–359.6)*<br>**874.4 MiB** WorkingSet *(872.9–874.7)*<br>**818.6 MiB** PrivateBytes *(817.4–819.0)* | not measured at 6 h | not measured at 6 h | Measured 3× (10 s apart) prior to restarting Discord; Windows trims idle Electron pages over hours |
| **Startup — first painted frame** | not instrumented *(updater/splash shown)* | 3.06 s *(2.48–3.60 s)* | **0.51 s** *(0.49–0.52 s)* | `PHX_TIMING first_frame` |
| **Startup — usable server list / UI** | **4.28 s** *(3.22–8.87 s)* | 5.05 s *(4.59–5.16 s)* | **0.75 s** *(0.50–0.76 s)* | Discord: title changed to `<channel/DM> - Discord`. Aether: `first_channel_frame` (**5.7× faster than Discord**; boot screen gone at **0.97 s** median). Discord's 1st launch took **8.87 s**; runs 2–3 benefited from warm disk cache. |
| **Voice channel RAM** | *Not yet measured* | *Not yet measured* | *Not yet measured* | Not joined autonomously on real account (see snippet below) |
| **Screen share RAM** | *Not yet measured* | *Not yet measured* | *Not yet measured* | Not started autonomously on real account (see snippet below) |
| **Install / binary size** | **521.4 MiB** (`app-1.0.9275` directory) | 72.2 MiB (`.exe`) / 29.8 MiB (`.zip`) | **72.2 MiB** (`.exe`) / **29.8 MiB** (`.zip`) | Single executable vs full Electron bundle |

### Honest Takeaways

1. **RAM (`v0.1.4` normal launch):** On a matched fresh-start + 30 s idle measurement, Aether uses **3.71× less Private Working Set** (`154.3` vs `573.0 MiB`), **4.85× less Total Working Set** (`221.2` vs `1072.1 MiB`), and **2.47× less Private Bytes (Commit)** (`328.7` vs `811.7 MiB`) in **1 process** instead of **6** — even with a custom wallpaper, live GPU `fireflies`, and translucent glass panels turned on.
2. **Offline demo mode:** With `PHOENIX_MOCK=1`, custom wallpaper, live `starfall`, and glass panels enabled, Aether uses **59.1–77.7 MiB** Private Working Set (`119.7–134.4 MiB` Working Set, `193.9–221.1 MiB` Private Bytes).
3. **Startup:** On this Ryzen 5 7500F NVMe PC, Aether `v0.1.4` paints its first frame in **0.51 s** median, reaches `first_channel_frame` in **0.75 s** median (**5.7× faster** than Official Discord's **4.28 s** warm median), and hides its boot screen in **0.97 s**. (Previous `v0.1.3` was blocked by a stale `instance.port` timeout and a 41 MB stale `journal.log` replay.)
4. **Instrumented vs normal runs:** Turning on `PHX_TIMINGS=1` adds extra thread/logging overhead (`100` threads vs `73–75`, `175.4 MiB` PWS vs `154.3 MiB` PWS). Both sets of raw numbers are published below.
5. **What changed from `v0.1.3` to `v0.1.4`:**
   - Configured `mimalloc` v3 on Windows (previously `malloc_trim` was a no-op) with `page_full_retain=0`, `generic_collect=1000`, `purge_decommits=1`, `purge_delay=50`, `minimal_purge_size=64`.
   - Deterministic release of the `39.1 MiB` boot spinner image asset once the boot screen fades.
   - Bounded `journal.log` replay (`6 MiB` cap, skip stale/ephemeral events), Windows `instance.port` connect timeout reduced to `80 ms` (removes 2 s startup freeze).
   - Tightened LRU image/message caches (`LruImageCache` `20/6/4 MiB`, GPUI fallback `16 MiB`, `msg_cache` `MEM_CAP=10` with dirty-flag writer thread eliminating idle 2 s trim spam, `warm_recent` `2/2`, dropped double-stored `cold` entries on restore and cleared idle `cold` blobs on sweep).
   - Discarded huge `guild_experiments` payload during `/experiments` parse, released `read_state` immediately after `pins::init`, lazy-decoded emoji sprite sheets and Lottie icon trees, and trimmed Tokio/background worker heaps after `READY`.
6. **Long-running idle:** After ~6 hours running idle in the background, Windows trimmed Official Discord's Private Working Set down to **359.4 MiB** (Working Set still **874.4 MiB**, Private Bytes **818.6 MiB**). We have not yet run a matched 6-hour idle sample for Aether.

## Raw Data

### Aether `v0.1.4` — Normal launch (1 process, no `PHX_TIMINGS`, `PHX_MEM_DIAG=1`)

| Run | `t=12s` PrivateWS | `t=12s` WS | `t=12s` Commit | `t=30s` PrivateWS | `t=30s` WS | `t=30s` Commit | Threads (`t=30s`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 159.1 MiB | 225.9 MiB | 335.1 MiB | 154.3 MiB | 221.2 MiB | 328.7 MiB | 75 |
| 2 | 189.1 MiB | 255.6 MiB | 358.5 MiB | 138.3 MiB | 205.0 MiB | 304.5 MiB | 73 |
| 3 | 152.8 MiB | 219.6 MiB | 329.2 MiB | 156.5 MiB | 223.2 MiB | 331.8 MiB | 74 |
| **Median** | **159.1 MiB** | **225.9 MiB** | **335.1 MiB** | **154.3 MiB** | **221.2 MiB** | **328.7 MiB** | **74** |

### Aether `v0.1.4` — Instrumented (`PHX_TIMINGS=1 PHX_MEM_DIAG=1`)

| Run | `first_frame` | `first_channel_frame` | `boot_screen_gone` | `t=30s` PrivateWS | `t=30s` WS | `t=30s` Commit | Threads | `malloc_trim >= 12s` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 523.1 ms | 759.1 ms | 985.9 ms | 169.1 MiB | 234.1 MiB | 362.7 MiB | 100 | 1 |
| 2 | 509.0 ms | 745.8 ms | 972.5 ms | 190.4 MiB | 256.9 MiB | 388.4 MiB | 100 | 0 |
| 3 | 494.0 ms | 496.2 ms | 709.1 ms | 175.4 MiB | 241.9 MiB | 373.3 MiB | 100 | 0 |
| **Median** | **509.0 ms** | **745.8 ms** | **972.5 ms** | **175.4 MiB** | **241.9 MiB** | **373.3 MiB** | **100** | **0** |

### Aether `v0.1.3` — Previous baseline (1 process, `PHX_TIMINGS=1 PHOENIX_BENCH=1`)

| Run | `first_frame` | `snapshot_applied` | `first_channel_frame` | `boot_screen_gone` | Wall to `boot_screen_gone` | PrivateWS | WorkingSet | PrivateBytes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 3062.9 ms | 4812.0 ms | 5158.5 ms | 5401.1 ms | *(not recorded — regex fix applied for runs 2–3)* | 301.7 MiB | 381.9 MiB | 738.4 MiB |
| 2 | 2479.5 ms | 4302.7 ms | 4591.3 ms | 4810.1 ms | 5285 ms | 269.6 MiB | 340.1 MiB | 756.1 MiB |
| 3 | 3604.1 ms | 4814.0 ms | 5053.6 ms | 5595.3 ms | 6119 ms | 352.9 MiB | 417.8 MiB | 829.4 MiB |
| **Median** | **3062.9 ms** | **4812.0 ms** | **5053.6 ms** | **5401.1 ms** | — | **301.7 MiB** | **381.9 MiB** | **756.1 MiB** |

*(In Run 1, wall time to `MainWindowHandle != 0` with title `Aether` was `3767 ms`; Run 2 `2779 ms`; Run 3 `3814 ms`.)*

### Optimization Progression (3-repeat medians)

| Pass | PrivateWS (30 s) | WorkingSet (30 s) | PrivateBytes (30 s) | `first_frame` | `first_channel_frame` | `boot_screen_gone` |
| --- | --- | --- | --- | --- | --- | --- |
| `v0.1.3` (baseline) | 301.7 MiB | 381.9 MiB | 756.1 MiB | 3.06 s | 5.05 s | 5.40 s |
| Pass 1 | 250.0 MiB | 320.5 MiB | 454.4 MiB | 2.51 s | 2.77 s | 3.02 s |
| Pass 2 (`PHX_TIMINGS=1`) | 193.1 MiB | 259.6 MiB | 402.7 MiB | 0.65 s | 0.94 s | 1.19 s |
| Pass 3 (`PHX_TIMINGS=1`) | 191.2 MiB | 258.1 MiB | 393.6 MiB | 0.60 s | 0.85 s | 1.07 s |
| Pass 4 (`PHX_TIMINGS=1`) | 175.4 MiB | 241.9 MiB | 373.3 MiB | **0.51 s** | **0.75 s** | **0.97 s** |
| **Pass 4 / `v0.1.4` (normal launch)** | **154.3 MiB** | **221.2 MiB** | **328.7 MiB** | — | — | — |

### Official Discord `app-1.0.9275` (6 `Discord.exe` processes + 2 `DiscordSystemHelper`)

| Run | `Discord Updater` | `Discord` splash | Loaded (`<channel/DM> - Discord`) | PrivateWS (`Discord`) | WorkingSet (`Discord`) | PrivateBytes (`Discord`) | SystemHelper (2 procs) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 4145 ms | 8750 ms | 8870 ms | 554.6 MiB | 1055.4 MiB | 714.0 MiB | 7.1 MiB PWS / 32.6 MiB WS |
| 2 | 1125 ms | *(skipped between 100 ms polls)* | 4275 ms | 573.0 MiB | 1072.1 MiB | 819.4 MiB | 7.0 MiB PWS / 32.5 MiB WS |
| 3 | 1095 ms | 3094 ms | 3221 ms | 651.8 MiB | 1151.0 MiB | 811.7 MiB | 7.0 MiB PWS / 32.5 MiB WS |
| **Median** | **1125 ms** | — | **4275 ms** | **573.0 MiB** | **1072.1 MiB** | **811.7 MiB** | **7.0 MiB PWS / 32.5 MiB WS** |

### Official Discord long-running baseline (3 samples, 10 s apart, before restarts)

| Sample | Procs | PrivateWS (`Discord`) | WorkingSet (`Discord`) | PrivateBytes (`Discord`) | SystemHelper (2 procs) |
| --- | --- | --- | --- | --- | --- |
| 1 (`19:30:28`) | 6 | 357.9 MiB | 872.9 MiB | 817.4 MiB | 1.5 MiB PWS / 26.5 MiB WS |
| 2 (`19:30:39`) | 6 | 359.4 MiB | 874.4 MiB | 818.6 MiB | 1.5 MiB PWS / 26.5 MiB WS |
| 3 (`19:30:50`) | 6 | 359.6 MiB | 874.7 MiB | 819.0 MiB | 1.5 MiB PWS / 26.5 MiB WS |

## Methodology

- **Tools:** Windows PDH counters `Get-Counter '\Process(*)\Working Set - Private'`, `'\Process(*)\Working Set'`, and `'\Process(*)\Private Bytes'` (plus `Get-Process` for `WorkingSet64`, `PrivateMemorySize64`, and thread counts). `Working Set - Private` matches Task Manager's *Memory* column.
- **Processes summed:**
  - **Aether:** single `aether` / `aether-0.1.4-windows-x86_64` process (`procs = 1`).
  - **Official Discord:** all `Discord` processes (`main`, `renderer`, `gpu-process`, `crashpad-handler`, `network.mojom.NetworkService`, `audio.mojom.AudioService` — `procs = 6`). The 2 `DiscordSystemHelper` background helper processes are reported separately and **not** added to inflate Discord's total.
- **Cold-start timer:**
  - **Aether:** launched with `PHX_TIMINGS=1` (and `PHOENIX_BENCH=1` for `v0.1.3`), redirecting stderr to a log file. Records internal monotonic timestamps from `main()` start: `first_frame`, `first_channel_frame`, and `boot_screen_gone`.
  - **Official Discord:** launched via `%LOCALAPPDATA%\Discord\Update.exe --processStart Discord.exe`, polled every 100 ms from `[DateTime]::UtcNow` before `Start-Process` until the main window title transitions to `<channel/DM> - Discord`.
- **Repeats:** 3 consecutive runs per client; RAM sampled 30 s after launch (`t=12s` and `t=30s` recorded for `v0.1.4`).

## How to Measure the Remaining Two Scenarios (Voice Channel & Screen Share)

Automated benchmarking intentionally did **not** join a real voice channel or broadcast the screen on your Discord account. Once you are sitting in a safe private voice channel (and then while sharing a window/screen), run this PowerShell snippet for each client to capture 3 samples (10 s apart):

```powershell
# Replace "aether-0.1.4-windows-x86_64" with "Discord" to measure Official Discord
$target = "aether-0.1.4-windows-x86_64"
for ($i = 1; $i -le 3; $i++) {
    $procs = Get-Process -Name $target -ErrorAction SilentlyContinue
    $wsMB = [math]::Round(($procs | Measure-Object WorkingSet64 -Sum).Sum / 1MB, 1)
    $pmMB = [math]::Round(($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 1)
    $counter = "\Process(${target}*)\Working Set - Private"
    $pws = (Get-Counter $counter -ErrorAction SilentlyContinue).CounterSamples
    $pwsMB = [math]::Round((($pws | Where-Object { $_.InstanceName -match "^$([regex]::Escape($target))(#\d+)?$" } | Measure-Object CookedValue -Sum).Sum) / 1MB, 1)
    Write-Output "Sample ${i}: procs=$($procs.Count), PrivateWS=${pwsMB} MiB, WorkingSet=${wsMB} MiB, PrivateBytes=${pmMB} MiB"
    if ($i -lt 3) { Start-Sleep -Seconds 10 }
}
```
