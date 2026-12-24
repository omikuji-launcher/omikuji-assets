# Modules

A module holds the logic of one publisher: its api, its file formats and how its games install and update. Each one is a Rust crate compiled to WASM that Omikuji runs in a sandbox

| module | games |
|---|---|
| `elementa` | Silver Palace |
| `gryphline` | Arknights: Endfield, Arknights (China, Bilibili) |
| `hoyo` | Genshin Impact, Honkai: Star Rail, Zenless Zone Zero, Honkai Impact 3rd, Petit Planet |
| `kuro` | Wuthering Waves, Punishing: Gray Raven |
| `levelinfinite` | GODDESS OF VICTORY: NIKKE |
| `manjuu` | Azur Promilia (China, TW/HK/MO, Bilibili) |
| `stove` | Chaos Zero Nightmare, Epic Seven |
| `sunborn` | Girls' Frontline 2: Exilium |
| `yostar` | Arknights (Global, Japan, Korea), Stella Sora, Azur Promilia (Japan) |

`kit` it's the crate for helpers that more than one module needs

## Writing one

- [Gacha integrations](https://omikuji-launcher.github.io/omikuji/dev/gacha.html) explains how a module works and has a minimal one to start from
- [Module reference](https://omikuji-launcher.github.io/omikuji/api/omikuji_module/index.html) for the full API

Ids, keys and urls go in the game's [manifest](../gacha/README.md) under `strategy_config`

## Building

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

To try the modules in Omikuji run `scripts/serve-assets.sh`. It builds them and serves this repo locally so any installed Omikuji can use it.

To build against a local contract pass the path of the [omikuji](https://github.com/omikuji-launcher/omikuji) repo: `scripts/serve-assets.sh ../omikuji`

To try unreleased companions pass the path of the [omikuji-companions](https://github.com/omikuji-launcher/omikuji-companions) repo. It builds them and Omikuji uses them until the script stops. Both paths can go together: `scripts/serve-assets.sh ../omikuji ../omikuji-companions`

CI checks these:

```sh
cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings
cargo fmt --all -- --check
```

The contract comes from `omikuji-module` in the omikuji repo and is pinned to a commit in `Cargo.toml`. A module that needs something newer than the pin has to wait for the Omikuji release that ships it of course
