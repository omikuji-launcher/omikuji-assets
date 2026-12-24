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

The folder name has to match `game_slug` in the manifest.

## The manifest

```toml
schema_version = 2
id = "mypublisher.mygame"
game_slug = "mygame"
display_name = "My Game"
publisher = "My Publisher"
category = "My Publisher"
app_id_prefix = "mygame"
letter_fallback = "M"

module = "mypublisher"
exe_name = "MyGame.exe"
data_folder = "MyGame_Data"

[strategy_config]
api = "https://api.mypublisher.example"

[[editions]]
id = "global"
label = "Global"
strategy_config = { game_id = "abc123" }
```

`strategy_config` is whatever the module reads. The manifests of other games on the same module show which keys it takes

These are optional:

| field | what it does??? |
|---|---|
| `runner` | release link of the runner to recommend |
| `args` | launch arguments added when the game is installed or imported |
| `env` | same for environment variables |
| `uses_temp_dir` | `false` hides the temp folder in the install dialog |

### Editions

An edition can set its own `exe_name`, `data_folder`, `module`, `uses_temp_dir`, `args` and `env`. It can also set these:

| field | what it does |
|---|---|
| `icon` | an image in the game folder to use instead of `icon.png` |
| `background_edition` | id of the edition to take the showcase background from |
| `news_edition` | id of the edition to take the news from |

### Options

An option is a toggle in the install dialog. It can add `args`, `env` and a companion (an exe that runs with the game)

```toml
[[options]]
id = "dx12"
label = "DirectX 12"
args = ["-use-d3d12"]
```

`required = true` applies the option without asking. `at_install = false` leaves it out of the install dialog. An option applies to every edition of the game

A companion comes from the releases of a repo (`repo`) or from this repo (`file`):

```toml
[options.companion]
name = "shmwrap"
repo = "https://github.com/omikuji-launcher/omikuji-companions"
exe = "shmwrap.exe"
when = "wrap"
args = ["${game_args}"]
```

`when` = `before`, `after` (default) or `wrap` (runs the companion only)
