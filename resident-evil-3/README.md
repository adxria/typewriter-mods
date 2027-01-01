# typewriter for Resident Evil 3 Remake

Sends text from the game to
[typewriter](https://github.com/adxria/typewriter):

| Text                   | When                                              | Tab       |
| ---------------------- | ------------------------------------------------- | --------- |
| Subtitles              | when each line appears                            | Subtitles |
| Notes and files        | when one is opened, with all of its pages         | Notes     |
| Menus and inventory    | when you press X: the selected item and its text  | Items     |

With each subtitle, typewriter also saves a picture and the sound of the game. You can
turn the pictures off in the settings of typewriter, and the sound on its page for
the mod.

The mod only reads. It does not change the game, its files or your saves.

## Install

You need typewriter 0.3 or later. Older versions refuse the subtitles.

1. Download `REFramework.zip` from the
   [nightly builds of REFramework](https://github.com/praydog/REFramework-nightly/releases)
   and put only its `dinput8.dll` into the game folder, next to `re3.exe`.
2. Download `typewriter-re3.zip` from the
   [releases](https://github.com/adxria/typewriter-mods/releases) and extract it
   into the game folder. It puts `typewriter_re3.dll` and `typewriter_re3.toml`
   into `reframework\plugins`.
3. Start typewriter and the game, in any order.

To find the game folder in Steam, right-click the game and choose Manage >
Browse local files.

### On Linux

The game runs with Proton, and the same files work there. You need typewriter 0.4 or
later, which is the first version for Linux. One more step makes Proton use REFramework:
right-click the game in Steam, choose Properties and enter this under Launch Options:

```
WINEDLLOVERRIDES="dinput8=n,b" %command%
```

## Settings

`reframework\plugins\typewriter_re3.toml` contains the key and the port of
typewriter. Restart the game after changing it.

## Remove

Delete `typewriter_re3.dll` and `typewriter_re3.toml` from
`reframework\plugins`. If you do not use REFramework for anything else, also
delete these from the game folder, and on Linux the launch option:

- `dinput8.dll`
- `reframework` (folder)
- `re2_fw_config.txt`, `ref_ui.ini` and the files that start with
  `re2_framework_log`
- `reframework_accessed_files.txt` and `reframework_loose_files.txt`

## Tested with

- Resident Evil 3 Remake on Steam, build 24468913, with ray tracing support, in
  Japanese
- REFramework nightly 01481 (186a343)
- On Linux: Proton Experimental 11.0 (20261221) with Hyprland. Subtitles with their
  pictures and sound, notes and menus work in the first scenes of the game.

The mod needs REFramework with plugin API 1.17 or later. An update of the game
can break a part of the mod. That part then switches itself off and writes one
line with `[typewriter]` to `re2_framework_log.txt`; the game keeps running.

## Limits

- The key follows the selected item, not the mouse pointer.
- The item box and playing with a controller have not been tested.
- In the list of saves, the game mode can be wrong, and an empty slot sends the
  headings of the list.
- The version of the game without ray tracing (`dx11_non-rt` in Steam) is not
  supported by REFramework's nightly builds.
- Text that appears while typewriter is closed is not sent later.
