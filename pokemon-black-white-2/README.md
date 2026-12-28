# typewriter for Pokémon Black 2 and White 2

Sends text from the games in [melonDS](https://melonds.kuribo64.net) to
[typewriter](https://github.com/adxria/typewriter):

| Text                                 | When                         | Tab          |
| ------------------------------------ | ---------------------------- | ------------ |
| Dialogue, signs and messages         | when it appears              | Dialogue     |
| Answers to choose from               | when they appear             | Dialogue     |
| Battles                              | when each message appears    | Battles      |
| Items, moves and abilities           | when you press T             | Descriptions |

It works with the Japanese games, with kana or kanji, and with the English ones
(USA, Europe). With the dialogue, typewriter also saves a picture of the game. You
can turn the pictures off in the settings of typewriter.

Text in the Dialogue tab is saved once, even if somebody says the same again, until
you close the game or the program. Battles are saved in full.

The program only reads the memory of melonDS. It does not change the game, its files
or your saves.

## Use

Start `typewriter_pokemon.exe`, typewriter and the game, in any order. Keep the
window of the program open while you play, and close it to stop.

Press T in melonDS to save the description of what is selected:

- an item in the bag, in a shop or in the bag of a battle
- a move on the page of a Pokémon, or its ability if no move is selected

## Settings

Start the program with these options to change them:

```
typewriter_pokemon --port 7373 --key T
```

`--port` is the port of typewriter. `--key` is a letter, a digit or F1 to F24. Choose
a key that you do not use in melonDS.

## Tested with

- melonDS 1.1 on Windows, in DS mode
- Black 2 and White 2, Japanese (Rev 1) and English (USA, Europe)

Battles, answers in the story and descriptions were tested in the Japanese Black 2 and
the English White 2.

## Limits

- DSi mode is not supported.
- Menus and the Pokédex are not saved.
- Text that appears while typewriter is closed is not sent later.
