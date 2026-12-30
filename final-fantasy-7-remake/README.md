# typewriter for Final Fantasy VII Remake Intergrade

Sends text from the game on PC to
[typewriter](https://github.com/adxria/typewriter):

| Text                               | When                 | Tab          |
| ---------------------------------- | -------------------- | ------------ |
| Subtitles                          | when each appears    | Subtitles    |
| Message windows and their answers  | when they appear     | Messages     |
| Tutorials, tips on loading screens | when they appear     | Tips         |
| The explanation in the menu        | when you press T     | Descriptions |
| Pages of the manual, the story and the enemy report | when you press T | Descriptions |

With each subtitle, typewriter also saves a picture and the sound of the game. You can
turn the pictures off in the settings of typewriter, and the sound on its page for
the mod.

The program only reads the memory of the game. It does not change the game, its files
or your saves.

## Use

You need typewriter 0.3 or later. Older versions refuse the subtitles.

Start `typewriter_ff7r.exe`, typewriter and the game, in any order. Keep the window of
the program open while you play, and close it to stop. The language of the text is the
one that you have chosen in the game.

## Settings

Start the program with these options to change them:

```
typewriter_ff7r --port 7373 --key T
```

`--port` is the port of typewriter. `--key` is a letter, a digit or F1 to F24. Choose
a key that you do not use in the game.

## Tested with

Only briefly with the game, in English and with the keyboard, where it seemed to work.
The battle tutorials were added after that and are tested only with a program that
stands in for the game. The mod was written for version 1.0.0.7 from what others have
found out about the game.

## If text is missing

Close the program, start `report.bat` instead and play the part where text is missing.
The program works as usual and also writes `typewriter_ff7r_report.txt` next to itself,
with the text that the game has loaded and the window that each text belongs to. That
shows what has to be changed in the mod.

The file has nothing about you or your computer, but it can have text from later in the
game. A new start of `report.bat` replaces it. The program needs more of the processor
while it writes the report.

## Limits

- The program looks for the game under the name `ff7remake_.exe`. It was written for
  version 1.0.0.7. It says so if it does not know a version.
- Messages during battles and the names of places are not saved.
- Text that appears while typewriter is closed is not sent later.

## Sources

The layout of the memory was found out by others. This mod has none of their code, only
the addresses, names and patterns that they have documented:

- [ff7-remake-vr](https://github.com/Gilleece/ff7-remake-vr) (MIT)
- [UE4SS](https://github.com/UE4SS-RE/RE-UE4SS) (MIT)
- [FF7RemakeLocalCo-op](https://github.com/selfAndrewKB/FF7RemakeLocalCo-op) (AGPL-3.0)
- [FF7RCoopMod](https://github.com/christianbudd17-ui/FF7RCoopMod)
- [EndGameProj](https://github.com/narknon/EndGameProj)
- [FF7R_text_mod_tools](https://github.com/matyalatte/FF7R_text_mod_tools), for the marks
  in the text
