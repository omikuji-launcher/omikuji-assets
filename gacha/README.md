# Gachas

One folder per game. `index.toml` lists the folders Omikuji fetches and their order is the order of the store page

A game whose publisher already has a [module](../modules/README.md) only needs a folder here

## A game folder

| file | what it is???? |
|---|---|
| `manifest.toml` | describes the game, its editions and its module |
| `grid.png` | store card and library cover, 600x900 |
| `hero.png` | banner, 1920x620 or bigger with the same ratio |
| `icon.png` | square icon, 256x256 or bigger |

The folder name has to match `id` in the manifest.

## The manifest

```toml
schema_version = 3
id = "mygame"
display_name = "My Game"

publisher = "My Publisher"
module = "mypublisher"
exe = "MyGame.exe"
data_folder = "MyGame_Data"

[config]
api = "https://api.mypublisher.example"

[editions.global]
label = "Global"
config.game_id = "abc123"

[editions.china]
label = "China"
config.game_id = "xyz789"

[editions.bilibili]
extends = "china"
label = "Bilibili"
config.channel = 2
art.icon = "icon-bilibili.png"
```

`config` is whatever the module reads. The manifests of other games on the same module show which keys it takes

A field at the top is the default for every edition and an edition can set its own. `extends` starts from an edition above it instead

These are optional:

| field | what it does??? |
|---|---|
| `runner` | release link of the runner to recommend |
| `args` | launch arguments added when the game is installed or imported |
| `env` | same for environment variables |
| `uses_temp_dir` | `true` shows the temp folder in the install dialog |
| `art` | images in the game folder to use instead of `grid.png`, `hero.png` or `icon.png` in the library |
| `background_edition` | id of the edition to take the showcase background from |
| `news_edition` | id of the edition to take the news from |

### Options

An option is a toggle in the install dialog. It can add `args`, `env` and a companion (an exe that runs with the game)

```toml
[options.dx12]
label = "DirectX 12"
args = ["-use-d3d12"]
```

`required = true` applies the option without asking. `at_install = false` leaves it out of the install dialog

A companion comes from the releases of a repo (`repo`) or from this repo (`file`):

```toml
[options.shmwrap.companion]
name = "shmwrap"
repo = "https://github.com/omikuji-launcher/omikuji-companions"
exe = "shmwrap.exe"
when = "wrap"
args = ["${game_args}"]
```

`when` = `before`, `after` (default) or `wrap` (runs the companion only)

### Actions

An action is a button in the game's `Manage` menu that runs a companion, like the sign out of NIKKE

```toml
[actions.sign_out]
label = { en = "Sign out", it = "Esci" }
color = "error"
```

It needs an `[actions.sign_out.companion]` too, same fields as above

Everything else about the format is in the [docs](https://github.com/omikuji-launcher/omikuji/blob/master/docs/site/src/dev/gacha.md)
