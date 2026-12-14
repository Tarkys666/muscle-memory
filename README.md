<p align="left">
  <img src="assets/logo.png" width="52" alt="Muscle Memory" />
</p>

# Muscle Memory

Keep your exact competitive setup across every PC. Back up and restore your **Windows, NVIDIA, Services, and Game CFG** settings in one click — synced automatically to your own GitHub repository or stored locally on a USB drive.

## Download

**Quick Run (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/Tarkys666/muscle-memory/main/install.ps1 | iex
```

**Or Portable EXE:**
1. Download **`muscle-memory.exe`** from [GitHub Releases](https://github.com/Tarkys666/muscle-memory/releases/latest) — single portable executable, no installer required.
2. Open the app and sign in with **GitHub** (auto-sync across PCs) or continue in **Guest Mode** (local / USB).
3. Capture your current setup as a profile, or pick any saved profile and click **Apply**.

## What It Backs Up

- **Mouse & Keyboard** — Pointer speed, acceleration (EPP), scroll wheel, button swap, repeat delay/speed, accessibility keys
- **Display & Power** — Resolution, refresh rate (Hz), DPI scaling, Power Plan, Game Mode, HAGS
- **Latency & Network** — GameDVR, Fullscreen Optimizations, MPO, input queues, network throttling, Nagle
- **Windows Services & Startup** — Safe esports service presets and startup apps
- **NVIDIA Settings** — 20 verified NVIDIA driver settings applied directly via NVAPI
- **Game Configs** — Automatic detection for **CS2, Rust, Valorant, Apex Legends, Escape from Tarkov**, plus custom games

## Highlights

- **Selective Apply & Live Diff** — See exactly what differs from your current PC and apply only the categories you choose.
- **Verified Apply & One-Click Rollback** — Every apply saves a rollback snapshot first and verifies the live system state afterward.
- **Multi-Steam Account Support** — Automatically detects your active Steam account, lets you pick a specific account, or apply configs to all accounts (main + smurf) at once.
- **26 Languages** — Auto-detects your Windows language with instant switching in Settings.
- **Private & Lightweight** — Never exports your PC name, Windows username, or SteamID. Runs with zero background processes once closed.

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
