# Changelog

All notable changes to **Booty Bang Buzz Mod** will be documented in this file.

## [0.1.0] - 2026-12-26

### Added
- Initial public release of **Booty Bang Buzz Mod** (`booty-bang-buzz-mod`), a standalone native Linux PengVIn (`abi = "1.6"`, `network = true`) mod.
- **Event-driven Buttplug.io haptics** via Intiface Central WebSockets (`ws://127.0.0.1:12345`) for gunfire, verified melee hits, vehicle damage, player damage, and player death, with per-device enable/disable toggles, intensity multiplier/floor/cap, auto-connect/auto-scan, and device connect/disconnect toast notifications.
- **OpenShock integration** (`Shock`, `Vibrate`, `Sound`) via the OpenShock REST API (`https://api.openshock.app`) on player damage (fixed or damage-scaled) and player death, with shocker discovery, manual shocker UUID support, hub/permission status display, and per-shocker toggles.
- **Safety-first defaults:** `general.master_enabled` always resets to `false` on startup while preserving configured service preferences behind the Master gate (`[` to toggle with toast confirmation, `]` to open the in-game menu).
- **Timestamped logging:** UTC timestamps (`[YYYY-MM-DD HH:MM:SS.mmmZ]`) with clean `INFO`/`WARN` severity separation.
- **Configuration & live reload:** Settings stored in PengVIn's persistent mod data directory (`booty-bang-buzz-mod.toml`) with automatic save and live reload.
