# VIrage benchmarks for Jaxe

Use [VIrage](https://github.com/VIrage-bench/VIrage) for gameplay comparisons. The short track measures downtown in daylight and at night. Use the full reference track for releases, high-speed streaming and cross-project comparisons. It includes separate 150 and 220 km/h camera passes. Keep a targeted Jaxe drive for a specific reproduction, an explicit request or comparison with archived drive results.

## Start a series

Use Windows, Python 3.11 or newer and GitHub CLI with access to public releases. Work outside the source checkout and the player's install. Run these commands from the trusted Jaxe repository. The example uses PowerShell and a new private directory.

```powershell
$series = Join-Path $env:LOCALAPPDATA ("JaxeBench\" + [guid]::NewGuid())
python -B tools/virage.py prepare $series
if ($LASTEXITCODE) { throw 'VIrage preparation failed' }
```

Add `--track full` to the preparation command for the seven-pass reference. Each new series checks the [latest stable release](https://github.com/VIrage-bench/VIrage/releases/latest), verifies the headless archive and checksum list against GitHub's digests, checks the published archive checksum and verifies the ASI against the release notes. The tool records the release, track and individual file hashes in `series.json`. Every arm checks the pinned release again. Do not mix versions within a series. A missing checksum, changed package, unsupported layout or network failure stops the run. Resolve it before benchmarking. Keep third-party binaries, private configurations, caches and results out of Git.

## Run one arm

Use a fresh direct child of the series directory for every measured run. Prepare the following private copies using the [performance protocol](../.agents/skills/jaxe-performance/references/protocol.md).

| Location under each arm | Contents |
| --- | --- |
| `bin/` | The trusted release bench executable `jaxe.exe`, matching runtime files, shaders and libraries |
| `cache/` | A separate prepared cache copy with a recorded seed |
| `data/` | A fresh copy of the active Play data with matched, uncapped settings |
| `settings.json` | A trusted JSON object of Jaxe environment strings, such as `{"JAXE_PIECES_DIRECT":"0"}`. Use `{}` when relying on the staged settings. |

Leave `local`, both mod directories and `results` absent. Remove all `JAXE_DRIVE_*` entries. No other mod may control the camera. The runner sets the private data and cache paths, 24 startup workers, uncapped presentation, performance logging and a private local app data path. It loads the verified headless ASI from the arm, enables a single automatic measured run with the custom preset, disables the overlay and skips an extra practice run. Shader prewarming and VIrage's preparation still run. Headless direct boot may bypass save loading. Record the observed startup path.

```powershell
$arm = Join-Path $series 'A1'
python -B tools/virage.py run $series $arm --game $gameExecutable
if ($LASTEXITCODE) { throw 'Inspect the private run logs before continuing' }
python -B tools/virage.py inspect $series $arm
```

Use the absolute path to the local game executable in `$gameExecutable`. VIrage writes its report and frames to `mods/VIrage/results/` inside the arm. The plugin owns normal exit after measurement. If a launch stalls, inspect the logs and use Windows Close on the verified test window. Keep failures. Do not overwrite or reuse an arm.

## Read results

The offline inspection checks completion, cap, worker count, renderer errors and measured native-frame documents. Keep the report, JSON, CSV, launch manifest and logs together. Check settings, route identity, coverage, cold-cache warnings and visual quality before comparing matched passes. Verify two unchanged arms on the target setup before relying on a new integration. A successful inspection alone establishes neither performance nor visual parity. A custom run does not qualify as a sealed leaderboard result.

[VIrage's measured engine frames](https://github.com/VIrage-bench/VIrage/blob/v1.1.2/docs/results.md) exclude generated frames. For every pass keep FPS, p95, p99, p99.9, maximum, 50 and 100 ms hitch counts, streaming pauses and VRAM. Keep native frame data separate from presentation intervals and camera gaps. Never pool short and full tracks. For a strict presentation target use independent Jaxe presentation evidence aligned to the measured window. The built-in drive checker expects a different format. Keep the usual matched repetitions and regression limits for performance claims.
