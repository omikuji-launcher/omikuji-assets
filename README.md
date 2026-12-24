# omikuji-assets

What [Omikuji](https://github.com/omikuji-launcher/omikuji) downloads at runtime: the gacha games it can install and the code that knows how to install them and other runtime tools.

| folder | what's inside |
|---|---|
| [`gacha/`](gacha/README.md) | one folder per game with its manifest and arts + index |
| [`modules/`](modules/README.md) | the publishers' logic. Rust only and compiled to WASM |
| `runtime/` | runtime tools (e.g. Epic Games' dummy) |
| `scripts/` | various scripts (e.g. server-assets, squircle icons, etc.) |


## The dist branch

Every push to `main` builds the modules and force-pushes them to the `dist` branch together with `gacha/` and `runtime/`. Omikuji reads everything from `dist` except the EGL dummy which has its own url pointing at `main`.

Icons update by themselves: three times a week `scripts/update-icons.sh` checks the App Store and biligame for every icon listed in `scripts/icons.json`. To keep an icon picked by hand remove it from that list.

To use a fork and/or test, change `fetch_url` under `[assets]` in `settings.toml`:

```toml
[assets]
fetch_url = "https://raw.githubusercontent.com/<you>/omikuji-assets/dist"
```

## Credits

- The EGL dummy: [Heroic Games Launcher](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

Game art and icons belong to their publishers and are not covered by it.
