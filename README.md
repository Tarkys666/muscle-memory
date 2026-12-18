<p align="left">
  <img src="assets/logo.png" width="52" alt="Muscle Memory — Windows & Esports Settings Backup Tool" />
</p>

# Muscle Memory

**Back up, diff, and sync your Windows 11/10 gaming settings, NVIDIA Control Panel (NVAPI), Windows Services, Steam Launch Options, and Game CFGs in one click.**

Built for **Counter-Strike 2 (CS2), Valorant, Rust, Apex Legends, and Escape from Tarkov** players — restore your exact setup after a fresh Windows install, on a new PC, or at a LAN / internet cafe via your own GitHub repository or a USB drive.

<p align="center">
  <img src="assets/screenshot-detail.png" width="49%" alt="Muscle Memory Selective Apply and Live Diff for Windows, NVIDIA, and CS2 Configs" />
  <img src="assets/screenshot-hub.png" width="49%" alt="Muscle Memory Multi-Profile Hub with GitHub Sync and Rollback" />
</p>

## Built For

- **Fresh Windows Install / Format:** Restore mouse acceleration (EPP), power plan, HAGS, GameDVR, NVIDIA Control Panel settings, services, and game configs in seconds instead of re-configuring everything by hand.
- **LAN, Bootcamps & Second PCs:** Sign in with GitHub or plug in a USB drive to sync your exact muscle-memory setup — then roll back cleanly when you're done.
- **Shareable Public Setup Page:** Make your `muscle-memory-vault` repository Public to automatically publish a clean GitHub profile with collapsible **Sensitivity, Crosshair, Graphics, Keybinds, Launch Options, and NVIDIA** tables.

## How It Works

1. **Back Up (`+ New Profile`)** — Captures your current Windows, NVIDIA Control Panel, Services, Startup, Game CFGs, and Steam Launch Options into a privacy-stripped profile and automatically syncs it to your personal GitHub vault (`muscle-memory-vault`) or saves it locally/on USB.
2. **Inspect & Pick Modules (`Diffs` · `All` · `Games`)** — Open any profile to compare it live against the current PC. Toggle any of the 12 module chips to choose what gets applied, use `↻` to re-scan live system settings anytime, open game config folders, or copy backed-up Steam Launch Options in one click from the `Games` tab.
3. **Apply, Verify & Multi-Step Rollback (`Apply` / `Rollback`)** — Before changing anything, Muscle Memory atomically saves a fail-safe rollback snapshot (aborting the apply if the backup cannot be written). It requests UAC only if an admin setting actually differs, applies your selected modules, and re-reads the live system afterward to verify every change. Pick from your last **10 rollback points** anytime to restore a previous state.

## Download

**Quick Run (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/muscle-memory-app/muscle-memory/main/install.ps1 | iex
```

**Or Portable EXE:**
1. Download **`muscle-memory.exe`** from [GitHub Releases](https://github.com/muscle-memory-app/muscle-memory/releases/latest) — single portable executable, no installer required.
2. Open the app and sign in with **GitHub** (auto-sync across PCs) or continue in **Guest Mode** (local / USB).
3. Capture your current setup as a profile, or pick any saved profile and click **Apply**.

## What It Backs Up

- **Mouse & Keyboard** — Pointer speed, acceleration (EPP), scroll wheel, button swap, repeat delay/speed, accessibility keys
- **Display & Power** — Resolution, refresh rate (Hz), DPI scaling, Power Plan, Game Mode, HAGS
- **Latency & Network** — GameDVR, Fullscreen Optimizations (FSO), MPO, input queues, network throttling, Nagle (TCPNoDelay)
- **Windows Services & Startup** — Safe allowlisted esports service presets and startup apps
- **NVIDIA Control Panel Settings** — 20 verified NVIDIA driver settings exported and applied directly via NVAPI DRS
- **Game Configs & Steam Launch Options** — Automatic detection for **Counter-Strike 2 (CS2), Rust, Valorant, Apex Legends, Escape from Tarkov**, plus custom games — including read-only Steam Launch Options backup with one-click copy

## Highlights

- **Selective Apply & Live Diff** — See exactly what differs from your current PC and apply only the categories you choose.
- **Fail-Safe Apply & 10-Step Atomic Rollback** — Every apply atomically saves a timestamped rollback snapshot first (keeping the last 10) and verifies the live system state afterward.
- **Auto-Generated Vault README** — Your personal `muscle-memory-vault` repo stays automatically updated with collapsible module sections and categorized game tables (Sensitivity, Crosshair, Graphics, Keybinds, Launch Options).
- **Multi-Steam Account Support** — Automatically detects your active Steam account, lets you pick a specific account, or apply configs to all accounts (main + smurf) at once.
- **26 Languages** — Auto-detects your Windows language with instant switching in Settings.
- **Verified Auto-Updates** — Checks GitHub Releases on launch and verifies `SHA256SUMS.txt` before applying any update.
- **Private & Lightweight** — Never exports your PC name, Windows username, or SteamID. Runs with zero background processes once closed.

## Footprint (Measured on Windows 11 x64)

| Metric | Measured Value |
|---|---|
| Portable Binary (`muscle-memory.exe`) | **5.93 MB** |
| Core Process (`muscle-memory.exe`, idle) | **8.4 MB** private RAM · **0.0% CPU** |
| While Gaming (window closed) | **0 processes · 0 MB RAM · 0.0% CPU** |
| Local Log Storage Limit | **≤ 512 KB** (rotating) |

---

<details>
<summary>Build from source</summary>

```powershell
cargo build --release
cargo test
```

</details>

## License

[GNU General Public License v3.0](LICENSE)
