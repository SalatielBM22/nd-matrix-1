### D1124. The desktop app updates itself from GitHub releases; the plugin never goes online

- **Status:** accepted
- **Decided by:** the owner (asked for an auto updater); design choices below by the session task, reviewed in PR 1124
- **Context:** releases ship unsigned installers on GitHub and users had to watch for new versions by hand.
- **Decision:** `nd-matrix-1` asks GitHub for the latest release at most once a day (on by default, can be turned off), installs only on a click, and only a file whose SHA-256 is in the release's `SHA256SUMS.txt`. HTTPS goes through the system `curl`. The CLAP / VST3 plugin does not check or install ([app-updater](../specs/app-updater.md)).
- **Why:** the installers already exist and handle each OS; `curl` uses the system proxy and certificate store and adds no TLS crate. A plugin runs inside the DAW and cannot replace its own loaded binary or restart the host.
- **Alternatives:** a self-replacing binary (needs admin rights and per-OS swap code); an HTTP crate with rustls (more code and licenses in the binary); a notice without download.
- **Impact:** `crates/nord-gui/src/update/`, new dependency `sha2`. Asset names are now part of the update contract. The checksum does not detect a tampered release; signing is open ([TECH_DEBT](../TECH_DEBT.md) TD-36).
