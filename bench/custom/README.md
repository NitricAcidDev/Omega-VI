# Custom benchmark scenes

Each folder here is a scene on the launcher's Benchmark page, shown as "<name> (Custom)". The launcher
carries them, so adding a folder is all it takes: there is no list to edit.

A folder is named with lowercase letters, digits and `-` (up to 48) and holds:

- `<name>.toml`: a VIrage track (`bench/New-AbTrack.ps1` writes one);
- `<name>.json`: its A/B test, with `"track": "<name>.toml"`;
- `spot.txt`: `name`, `camera = x, y, z`, `yaw`, `pitch`, `hour`, `weather` (`am_clear`,
  `am_cloudy` or `am_fog`) and `player = x, y, z`.

Spots saved in the game are the same three files under `%LOCALAPPDATA%\Omega\benchmarks\spots`. The page
shows both, and a local spot wins over one here with the same name. Copy its folder here to share it.
