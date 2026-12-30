# typewriter-mods

Mods that send the text of a game to
[typewriter](https://github.com/adxria/typewriter), a local app that collects
game text on a page in the browser. The text comes from the game itself, so there
are no reading mistakes, and nothing has to be pressed for subtitles and notes.

| Game                                                 | Folder                                           |
| ---------------------------------------------------- | ------------------------------------------------ |
| Final Fantasy VII Remake Intergrade (little tested)  | [final-fantasy-7-remake](final-fantasy-7-remake) |
| Pokémon Black 2 and White 2                          | [pokemon-black-white-2](pokemon-black-white-2)   |
| Resident Evil 3 Remake                               | [resident-evil-3](resident-evil-3)               |

The folder of each mod says how to install it. Downloads are on the
[releases page](https://github.com/adxria/typewriter-mods/releases).

`re-engine` is the shared part for games with Capcom's RE Engine, and `sender` the
part that sends text to typewriter.

## Build

You need [Rust](https://rustup.rs).

```
cargo build --release
```

Each mod is a DLL or a program in `target/release`.

## License

[MIT](LICENSE)
