<p align="center">
  <img src="docs/images/aspa.png" alt="Aspa — Just a fan controller." width="100%">
</p>

<p align="center">
  <img alt="Version 0.4.2" src="https://img.shields.io/badge/version-0.4.2-0969da">
  <img alt="Windows x64 build" src="https://img.shields.io/badge/build-Windows%20x64-0969da">
  <img alt="Rust 1.98.1" src="https://img.shields.io/badge/Rust-1.98.1-454d57">
  <img alt="Pre-release" src="https://img.shields.io/badge/channel-pre--release-b45309">
  <a href="LICENSE"><img alt="GNU GPL version 3 only" src="https://img.shields.io/badge/license-GPLv3-287C56"></a>
</p>
<p align="center">
  <a href="https://github.com/Dist6/aspa/releases/download/v0.4.2/Aspa-0.4.2-windows-x64.zip"><strong>Download for Windows x64</strong></a> ·
  <a href="https://github.com/Dist6/aspa/releases/tag/v0.4.2">Release notes</a> ·
  <a href="#hardware-support">Hardware support</a> ·
  <a href="#resource-use">Resource use</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

I tried a bunch of fan control apps. Some were great, but most did way more than I needed.

I just wanted to open one window, check my temperatures, see how fast my fans were spinning and make a quick adjustment. So I built Aspa.

If you want to fine-tune your setup, you can draw a fan curve or save a cooling profile for the whole PC.

<p align="center">
  <img src="docs/images/overview.png" width="32%" alt="Three adjustable fans and two read-only GPU fans in Azure">
  <img src="docs/images/case-curve.png" width="32%" alt="A smooth case fan curve with the live reading and proposed speed">
  <img src="docs/images/history.png" width="32%" alt="Iris theme with CPU temperature history, minimum and peak">
</p>
<p align="center"><sub>Actual Aspa windows with simulated readings. Azure and Iris themes.</sub></p>

## Try it

Extract the [0.4.2 pre-release ZIP](https://github.com/Dist6/aspa/releases/tag/v0.4.2) and double-click **Start demo.cmd**. The demo simulates five fans without accessing the motherboard. You can also [build from source](#build-from-source).

**Before trying fan control**, [check your motherboard](HARDWARE.md). The current build can change fan speeds on one board. The ZIP includes Aspa and its sensor helper. You'll need to supply the [matching hardware libraries](#optional-hardware-helper) separately.

- **Adjust one fan.** Drag its bar to preview a speed. Choose **Apply** to confirm or **Esc** to cancel.
- **Draw a curve.** Choose a temperature source and drag the four points. Turn on **Smooth** for rounded transitions. **Now** shows the current speed setting. **Target** shows what the curve requests at this temperature.
- **Compare temperature and RPM.** Click the chart icon in the curve editor. Move the cursor to compare both readings at the same moment.
- **Choose a profile.** Start with Quiet, Balanced, Performance or Gaming. Gaming lets case fans follow GPU temperature while the CPU fan follows CPU temperature. The GPU driver still controls its own fans.
- **Review before applying.** Open a profile from **Profiles** or the tray. Choose **Apply all** to use it. If you edit a fan, you can **Save only** or **Save and apply all**. When you reopen Aspa, you can review your last applied settings before restoring control.

## Hardware support

Aspa is still in development. I'm adding support one board at a time. Reading a fan's speed is the first step. Before enabling control, I also need to check that the motherboard can take over again.

| Stage | Compatibility roadmap |
| --- | --- |
| **Available · 0.4.2** | Experimental control on [one MSI board](HARDWARE.md), read-only NVIDIA monitoring and shared RPM readings on other boards through LibreHardwareMonitor. |
| **Next · 0.5.0 goal** | Detect more sensors and show which fans Aspa can monitor or control on your PC. |
| **After that** | Enable control on additional boards as their fan headers, speed limits and recovery behavior are verified. |
| **Exploring** | Temperature and fan monitoring for AMD and Intel GPUs. |

**Want to help?** [Tell me what Aspa sees on your PC](https://github.com/Dist6/aspa/issues/new?template=hardware.md). Even “I have three fans and only two show up” helps. You can leave every fan on **System**.

> [!WARNING]
> Hardware control is experimental. Use one fan controller at a time and supervise physical tests. A running fan can stall at low speeds. Calibration does not establish the speed required to start from rest.

See [hardware support and safeguards](HARDWARE.md) for CPU limits and recovery behavior.

Closing the window can leave Aspa running in the tray. Choose **System → Apply** to release one channel, **Reset all fans** to release all controlled channels, or **Quit** from the tray to exit. Check **Settings → View alerts** if readings stop.

## Resource use

These are short observations on one Windows PC. **The demo runs without the sensor helper.** The live figures below come from an earlier version.

| Build and workload | Private RAM | Working set | Private commit |
| --- | ---: | ---: | ---: |
| 0.4.2 demo · Aspa | 3.91 MB | 23.31 MB | 4.64 MB |
| 0.4.0 live · Aspa | 0.93 MB | 16.99 MB | 8.18 MB |
| 0.4.0 live · Aspa.Sensors | 18.52 MB | 34.14 MB | 42.98 MB |

**Live total for 0.4.0** was 19.46 MB of private resident RAM at the highest sample. The two processes averaged about 0.07% of total CPU capacity over 15.7 seconds. This short sample does not measure startup, peak CPU load or long-term stability. A live measurement of the 0.4.2 pre-release is still pending.

<details>
<summary>How these numbers were measured</summary>

Windows process counters, in decimal MB. The demo figures are a single snapshot about three seconds after launch. For the earlier live session, the table shows each counter's highest value across six samples 2.5 seconds apart. CPU use is the change in process CPU time divided by elapsed time and logical processor count. Private RAM counts resident pages unique to a process. The working set includes shared pages, so adding working sets can count the same memory twice.

</details>

## Build from source

Use Windows x64, the MSVC C++ build tools, the Windows SDK and Rust 1.98.1. Run these commands in PowerShell from the repository root.

```powershell
cargo +1.98.1 build --locked --release
.\target\release\aspa.exe --demo
```

### Optional hardware helper

Physical control requires .NET Framework 4.8, a working PawnIO installation, and the exact library builds listed in [hardware.sha256](bridge/hardware.sha256). The repository excludes drivers and third-party DLLs. Supply the matching files from a trusted source you are authorized to use. Keep the integrity checks enabled.

<details>
<summary>Hardware library versions</summary>

Place the following files in a local `hardware` directory at the repository root. The build checks the SHA-256 digest of each file. A matching version number alone is insufficient.

| File | Windows file version |
| --- | --- |
| LibreHardwareMonitorLib.dll | 0.9.4.0 |
| HidSharp.dll | 2.6.3.0 |
| RAMSPDToolkit-NDD.dll | 1.3.2 |
| System.Buffers.dll | 4.600.125.16908 |
| System.Memory.dll | 4.600.325.20307 |
| System.Numerics.Vectors.dll | 4.600.125.16908 |
| System.Runtime.CompilerServices.Unsafe.dll | 6.100.225.20307 |

If the matching files are unavailable, the demo and simulated hardware tests still work.

</details>

```powershell
.\bridge\build.ps1 -OutputPath target\release\Aspa.Sensors.exe -LibraryDir .\hardware
.\target\release\Aspa.Sensors.exe --verify
```

Keep `Aspa.Sensors.exe` and the generated `hardware` folder beside `aspa.exe`. Verification checks the files without opening the board. To start a live session, run `aspa.exe` without arguments. Only the hardware helper requests elevation. Physical profiles are never applied at startup.

### Tests

```powershell
cargo +1.98.1 fmt --check
cargo +1.98.1 test --locked --release --features preview
.\bridge\test.ps1
cargo +1.98.1 run --locked --release --features preview -- --preview
```

The preview uses simulated data and writes screenshots to `previews/`. Build without the preview feature for distribution.

## Privacy and updates

Settings, profiles, diagnostic logs and the release cache stay under `%LOCALAPPDATA%\Aspa`. In normal mode, Aspa checks [GitHub Releases](https://github.com/Dist6/aspa/releases) daily while running. Turn this off in **Settings → General → Updates**. Checks use GitHub CLI when available or the public GitHub API through Windows curl. Sensor readings are never sent to GitHub.

Aspa notifies you when a newer stable version is available. You decide whether to download and install it. Quit Aspa before switching builds.

## Reporting an issue

Include the Aspa version, Windows version, motherboard model and whether you used demo or live mode. Describe the expected behavior and what happened. Redact identifying information from screenshots and use only the relevant lines from the log. Never attach your settings folder or a full hardware dump.

## License and contributions

Copyright © 2026 Dist6. Aspa is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Aspa comes without warranty. Third-party components retain their own licenses.

You can use, study, modify and redistribute Aspa, including commercially. If you distribute a modified version, mark your changes and their dates, preserve the required notices and license the covered work under GPLv3. When distributing binaries, provide the corresponding source as described in section 6 of the license.

Pull requests are welcome under the same license. Describe the problem, your changes and how you tested them. For fan control changes, include simulated tests for failure and recovery.

See the [name and logo policy](TRADEMARKS.md) for guidance on identifying unofficial builds.

---

Created by dist6.
