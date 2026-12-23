# 8. Sample browser

[Contents](README.md)

Listen to WAV and AIFF files on the SD card and load them onto any pad, without a computer. The file stays on the card.

## Preparing the card

1. Put `BROWSER.BIN` in the folder `/404NEXT` on the card.
2. Make folders inside `/LIBRARY` and put your sounds in them, for example `/LIBRARY/DRUMS/KICK 01.WAV`.

- Only one level of folders is shown. Files directly in `LIBRARY`, folders inside folders and hidden files are not.
- A card with no `LIBRARY` folder gets an empty one the first time you open the browser.

## Browsing

1. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `Lib` and press [REC].

   ![Choose Lib and press REC](images/browser-menu.png)

   > In version 3.00 there is no menu: [SHIFT] + [SUB PAD] opens the browser at once.

2. The pads show the folders, 12 to a page. The display shows the page, `F 1`.

   ![The folders](images/browser-folders.png)

3. Press a folder's pad. It blinks and its name scrolls on the display.

   ![A folder selected](images/browser-folder-selected.png)

4. Press it again to open it. The pads show the files and the display shows `P 1`.

   ![The files of a folder](images/browser-files.png)

**Pages.** The bank buttons choose the page. Press a bank button again for its second page (6 to 10), and its light
blinks. For more than 120 items, turn [CTRL 1] to choose the group (`G 1`, `G 2`...).

**MEMO:** `ENP` means the library or the folder is empty.

## Listening to a file

1. Press a file's pad. The name scrolls and the file plays once, without effects. [REC] blinks.

   ![A file selected](images/browser-file-selected.png)

2. Press the same pad again to stop. Press another pad to play another file. [CANCEL] also stops it.

## Loading a file onto a pad

1. Press the file's pad. [REC] blinks.
2. Press **[REC]**. The display shows the bank, such as `A--`, and the free pads blink. Use the bank buttons to choose
   another bank.

   ![Choose the destination](images/browser-destination.png)

3. Press the destination pad. The display shows it, such as `A 1`.

   ![The pad is chosen](images/browser-pad-chosen.png)

4. Press **[REC]**. The file is loaded and you are back on the files.

If the pad already has a sample, the display shows `rEP`. Press [REC] again to replace it, or [CANCEL] to go back.

![The pad already has a sample](images/browser-replace.png)

**NOTE:** Never turn the power off while a file is loading. It takes about half as long as the sound plays.

The pad gets the same settings as after an import. A replaced pad goes back to normal speed, no mute group and center
pan.

## Messages

| Display | Meaning |
|---|---|
| `Prt` | The bank is protected. Choose another bank or turn protection off. |
| `UnS` | The file cannot be played or loaded. |
| `FUL` | The card is full. |
| `EJC` | The card was removed. |

While the browser is open, the pads choose items and do not play your samples. MIDI still plays them.
