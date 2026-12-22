# App updater

The desktop app `nd-matrix-1` finds new releases and installs them. Code: `crates/nord-gui/src/update/`. The CLAP / VST3 plugin, `ns4` and `nd-matrix-1-standalone` never go online.

## Check

| Item | Rule |
|---|---|
| Source | `GET https://api.github.com/repos/ymatrix1/nd-matrix-1/releases/latest` (no drafts, no pre-releases) |
| When | At start, if the last successful check is 24 h old; "Check now" in Settings, System |
| Off | Settings checkbox, or `NS4_NO_UPDATE_CHECK` set (stops the automatic check only) |
| Never | `--screenshot` runs |
| Sent | The request, with `User-Agent: nd-matrix-1-updater`. No identifier, no version, no settings |
| State | `ns4/update.json`: `auto_check`, `last_check`, `latest`, `dismissed` |

If a check fails, a newer version already found stays on offer. The request runs on a worker thread through the system `curl` (`--disable`, so no `.curlrc`; `--proto =https`; on Windows `%SystemRoot%\System32\curl.exe`). Without `curl` the check reports an error and the app is otherwise unaffected.

## Install

Nothing downloads before the user presses "Download and install".

| Installation | Detected by | Asset | Applied by |
|---|---|---|---|
| Windows setup | `unins000.exe` next to the app | `-windows-x86_64-setup.exe` | Start the installer, close the app |
| macOS | App under `/Applications/` | `-macos-arm64.pkg` | `open` the package, close the app |
| AppImage | `APPIMAGE` names a file and the app runs from inside `APPDIR` | `-x86_64.AppImage` | Copy beside it, rename over it; restart to use |
| Anything else | | | Link to the release page |

Downloads go to `ns4/updates/` (never the shared temp folder); older ones are removed before a new one. A failed download or install stays on screen with "Try again". The installers show their own steps (no silent install).

Plugins: the Windows and macOS installers update the plugins the user selects there. The AppImage update replaces the app only; `--install-plugins` copies the plugins.

## Trust

The file is used only if its SHA-256 equals the line in the release's `SHA256SUMS.txt`; otherwise it is deleted. Asset URLs outside `github.com/ymatrix1/nd-matrix-1/releases/download/` are ignored.

This detects corruption, not a compromised release: builds and checksums are unsigned ([RELEASING](../RELEASING.md)). Signing the releases and checking the signature is the follow-up ([TECH_DEBT](../TECH_DEBT.md) TD-36).

## Limits

- An AppImage keeps its file name, which names the old version.
- A failed replace (read-only folder) leaves the old AppImage and shows the error.
- Not exercised by tests: a real installer run on each OS.
