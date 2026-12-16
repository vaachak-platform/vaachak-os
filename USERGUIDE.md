# Vaachak User Guide

## Screenshots

See [`SCREENSHOTS.md`](SCREENSHOTS.md) for screen-by-screen references.

## Install a release

Download the files for your device from the [latest release](https://github.com/vaachak-platform/vaachak-os/releases/latest) and install [espflash](https://github.com/esp-rs/espflash) (`cargo install espflash --locked`). Connect the device by USB-C; wake it first if no port appears.

Xteink X4:

```bash
sha256sum -c SHA256SUMS.txt
espflash write-bin --chip esp32c3 0x0 rustfirmware.bin
```

Seeed reTerminal Sticky:

```bash
sha256sum -c SHA256SUMS-sticky.txt
espflash write-bin --chip esp32s3 0x0 vaachak-sticky.bin
```

On macOS, check the files with `shasum -a 256 -c` instead of `sha256sum -c`. The `.bin` files are full flash images: bootloader, the standard X4 / CrossPoint partition table and Vaachak. Your SD card is not touched, so books, settings and reading positions stay. Settings > About shows the installed version.

Coming from Vaachak 1.0.0, the partition table is the same, and first boot adds only the SD-card files that are missing. One change to know: a short press of Power now opens the quick menu when you let go, which makes room for the Power + Down screenshot chord.

## Build from source

```bash
sudo apt update
sudo apt install -y unzip build-essential pkg-config libudev-dev python3 python3-pip
rustup target add riscv32imc-unknown-none-elf
cargo install espflash --locked
cargo fmt --all
cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
scripts/create_rustfirmware_bin.sh
```

The firmware file is:

```text
dist/vaachak-x4/rustfirmware.bin
```

## Flash over USB

On Ubuntu the X4 usually appears as `/dev/ttyACM0`.

```bash
ls /dev/ttyACM* 2>/dev/null || true
scripts/flash_x4_release_bin.sh dist/vaachak-x4/rustfirmware.bin /dev/ttyACM0
```

For later app-only updates:

```bash
scripts/flash_x4_vaachak_app0.sh /dev/ttyACM0
```

## First boot

Vaachak creates this SD-card layout automatically:

```text
/VAACHAK
/VAACHAK/APPS
/VAACHAK/FONTS
/VAACHAK/SLEEP
/VAACHAK/CACHE
/VAACHAK/STATE
/VAACHAK/SETTINGS.TXT
/VAACHAK/TIME.TXT
```

Provisioning seeds missing default files only. Existing user files are preserved.

## Touch on the reTerminal Sticky

The Sticky is used by touch, the way CrossPoint works on its touch boards, so it shows no button labels along the bottom.

| Gesture | Does |
| --- | --- |
| Tap a row, card or tab | Opens it (a setting steps to its next value) |
| Swipe in from the left edge | Back |
| Swipe up from the bottom edge | Home |
| Swipe down from the top edge | Menu (on a page: the reading menu, with Bookmark this page, Bookmarks and Chapters) |
| Swipe up / down | Next / previous row |
| Swipe left / right | Next / previous tab or value |
| Long tap | Long OK (delete a character, rescan Wi-Fi) |
| On a page: tap the left / right half, or swipe | Previous / next page |
| On a page: long tap | Add or remove a bookmark |
| Chapters or Bookmarks list: tap a row | Go there |

The three side buttons still work: Up and Down move, OK selects, Up + Down is Back, and OK + Up or Down opens the menu (hold it to sleep). Settings > Controls lists the same.

## Reader loading and cache progress

When opening EPUB books, Vaachak shows loading and cache progress such as `Cache 1/33` while the current chapter is prepared. The reader yields between bounded work units so Back can leave the reader during a long open or resume.

## Read books in Indian languages

Indic shaping is prepared on a computer so the X4 can render Indian-language books without running a large shaping engine on-device. Supported languages, by script:

| Script | Languages | Noto font file | Cache prefix | Command-line option |
| --- | --- | --- | --- | --- |
| Latin | English | `NotoSans-Regular.ttf` | `L` | `--latin-font` (always needed) |
| Devanagari | Hindi, Marathi, Sanskrit, Nepali, Konkani, Maithili, Bodo, Dogri, Vedic marks | `NotoSansDevanagari-Regular.ttf` | `D` | `--devanagari-font` |
| Gujarati | Gujarati | `NotoSansGujarati-Regular.ttf` | `G` | `--gujarati-font` |
| Bengali | Bengali, Assamese, Manipuri (Bengali script) | `NotoSansBengali-Regular.ttf` | `B` | `--bengali-font` |
| Gurmukhi | Punjabi | `NotoSansGurmukhi-Regular.ttf` | `U` | `--gurmukhi-font` |
| Odia | Odia | `NotoSansOriya-Regular.ttf` | `O` | `--odia-font` |
| Tamil | Tamil | `NotoSansTamil-Regular.ttf` | `T` | `--tamil-font` |
| Telugu | Telugu | `NotoSansTelugu-Regular.ttf` | `E` | `--telugu-font` |
| Kannada | Kannada | `NotoSansKannada-Regular.ttf` | `K` | `--kannada-font` |
| Malayalam | Malayalam | `NotoSansMalayalam-Regular.ttf` | `M` | `--malayalam-font` |
| Ol Chiki | Santali | `NotoSansOlChiki-Regular.ttf` | `S` | `--olchiki-font` |
| Meetei Mayek | Manipuri (Meitei) | `NotoSansMeeteiMayek-Regular.ttf` | `N` | `--meeteimayek-font` |

English can be mixed with any of them. Urdu, Kashmiri and Sindhi in Perso-Arabic script are not supported yet.

The simplest way is the converter at [vaachak.org/convert](https://vaachak.org/convert/). Drop in the EPUB or TXT book, check the X4 file name it suggests, and download the ZIP. Unzip it at the SD card root: it holds `/FCACHE/<BOOKID>/` and the book under that file name. The page runs in the browser, includes the Noto fonts, and checks the cache against the X4's limits before you download it. Nothing is uploaded. To get a book, you can also open **Or find a book on Wikisource**, pick a language, search by title and choose **Use this book**: the page fetches a proofread public-domain EPUB from Wikisource through WS-Export. Only your search words and the chosen title go to Wikimedia.

For a UTF-8 TXT book, the same generator also runs on the command line (Rust). Pass static Noto TTF files, one `--<script>-font` option from the table for each script the book uses, and the exact filename shown by the X4 file browser as `--device-path`:

```bash
cargo run --release --manifest-path tools/prepared_txt_real_vfnt/Cargo.toml -- \
  --book /path/to/BOOK.TXT \
  --device-path BOOK.TXT \
  --latin-font /path/to/NotoSans-Regular.ttf \
  --devanagari-font /path/to/NotoSansDevanagari-Regular.ttf \
  --out /tmp/FCACHE
```

Copy the generated book directory to `/FCACHE/<BOOKID>/` and keep the book at the exact `--device-path`. For EPUB books, use the converter page, which extracts the text first. New caches use page-local 8.3-safe assets (`P00000.VRN`, plus one `.VFN` font file per script the page uses, named by the prefix in the table, such as `L00000.VFN`, `D00000.VFN` or `T00000.VFN`). A page holds at most three scripts. Host pagination also starts a new page before a shaped cluster would exceed a firmware-safe page budget, so dense Sanskrit, Tamil or Malayalam pages do not overflow the device loader.

## Get books from catalogs

Home > Get books lists free catalogs. Wi-Fi turns on when you open one and off when you leave it, so join a network in Settings > Wi-Fi networks first.

- **Project Gutenberg:** Most popular, Newest, and Search (title or author, typed on the on-screen keyboard).
- **Standard Ebooks:** their newest releases. Patrons Circle members can enter their patron email on the Catalogs tab of Wi-Fi Transfer to browse the full catalog instead.
- **My catalogs:** any OPDS 1 or OPDS 2 catalog, such as Calibre's content server on your home network. Add, edit or remove catalogs on the **Catalogs** tab of Wi-Fi Transfer, with a user name and password for catalogs that need a sign-in (HTTP Basic, as Calibre uses). Saved passwords are never shown on that page.

The list lives in `/VAACHAK/CATALOGS.TXT` and can also be edited by hand: one catalog per line as `Name | address`, or `Name | address | user | password` for a sign-in, for example `Calibre | http://192.168.1.20:8080/opds`. Lines starting with `#` are ignored. A password is sent only to the catalog's own host.

Up and Down move, Left and Right jump a screen, OK opens a section or gets a book, and Back goes to the previous page. Books are saved to the root of the card as EPUB (or text when a catalog has no EPUB). When a book is saved, the X4 closes the catalog, turns Wi-Fi off and opens Library with the new book at the top, under its real title. A book that is already on the card shows "On card" instead of downloading again; downloads are recorded in `/VAACHAK/CATALOG.TSV`.

Connections to HTTPS catalogs are encrypted with TLS 1.3, but the reader does not check the catalog's certificate yet (there is no room for a certificate store on the X4). Catalogs that only support older TLS versions will show "A secure connection could not be made."

## Library order

Library lists the newest books first. Books the X4 adds itself, from Get books or Wi-Fi Transfer into the card root, are recorded in `/VAACHAK/ADDED.TXT` and come first, the latest on top. Books downloaded with Get books before this list existed are added to it from `CATALOG.TSV`. Other files follow, newest file date first, then by name. The Recent tab lists the last 12 books you opened, last opened first, followed by other books you have a reading position for.

## Wi-Fi Transfer

Use Wi-Fi Transfer to copy files into `/VAACHAK` without removing the SD card. Keep folder and file names uppercase and 8.3-safe when possible.

## Take screenshots

Hold **Power** and press **Down**. The X4 redraws the screen into a black and white BMP (480 x 800 in portrait, about 47 KB), saves it as `/VAACHAK/SHOTS/SHOT0001.BMP`, `SHOT0002.BMP` and so on, and shows "Screenshot saved" for a moment. The note is not part of the picture. A short press of Power still opens the quick menu (it now opens when you let go), and holding Power alone still puts the X4 to sleep.

To get the screenshots off the card, open **Wi-Fi Transfer** and use the **Screenshots** tab, which shows each one with Download and Delete buttons.

### Screenshots over USB, for documentation

With the X4 plugged into a computer by USB, `tools/x4_screenshot.py` can press buttons and pull screenshots straight to the computer as PNG files, without touching the card:

```bash
pip install pyserial pillow
tools/x4_screenshot.py shot home.png          # what is on screen now
tools/x4_screenshot.py key down               # right, left, ok, back, up, down, power
tools/x4_screenshot.py long back              # long press
tools/x4_screenshot.py run screens.txt --out screenshots/raw
```

A `run` script has one command per line (`key ok`, `long back`, `wait 1.5`, `shot reader-library`, `shot-sd`), so a whole tour of the screens can be captured again after each UI change. [`docs/screens.txt`](docs/screens.txt) is the tour for release notes (38 screens, about 3 minutes): `tools/x4_screenshot.py run docs/screens.txt --out screenshots/release`. Close any serial monitor first, since only one program can hold the port. Any serial terminal works too: send `key down`, `shot`, `shot usb` or `help` followed by Enter.

## Add Lua apps

Create a folder under `/VAACHAK/APPS`:

```text
/VAACHAK/APPS/MYAPP
/VAACHAK/APPS/MYAPP/APP.TOM
/VAACHAK/APPS/MYAPP/MAIN.LUA
```

Example `APP.TOM`:

```toml
id = "myapp"
name = "My App"
category = "Tools"
type = "activity"
version = "0.1.0"
entry = "MAIN.LUA"
capabilities = ["display", "input", "storage"]
```

Example `MAIN.LUA`:

```lua
display_title = "My App"
display_line1 = "Hello from Vaachak Lua."
display_line2 = "Edit MAIN.LUA to customize this app."
display_footer = "Back: Home"
```

Reboot or reopen the app catalog after copying a new app.

## Add custom fonts

Copy VFN files into:

```text
/VAACHAK/FONTS
```

Update:

```text
/VAACHAK/FONTS/MANIFEST.TXT
```

Example manifest rows:

```text
INTER14|Inter UI 14|ui|INTER14.VFN
LEXEND18|Lexend 18|book|LEXEND18.VFN
```

Use Settings to select SD font source where supported. Keep VFN file names 8.3-safe.

## Add dictionary data

The Dictionary app reads two kinds of dictionary. A StarDict dictionary, the format CrossPoint and many other readers use, is the easiest: copy it to the card as it is. When none is on the card, the app uses the Vaachak dictionary pack described further down.

### StarDict dictionaries

Put each dictionary in its own folder under `/dictionaries` (or `/.dictionaries`) at the card root:

```text
/dictionaries/wordnet/wordnet.ifo
/dictionaries/wordnet/wordnet.idx
/dictionaries/wordnet/wordnet.dict.dz      # or wordnet.dict
/dictionaries/hindi-english/...
```

Long file names are fine. The `.idx` and either `.dict` or `.dict.dz` are needed; the `.ifo` gives the dictionary its name. Up to eight dictionaries are found. The first time a dictionary is used, the X4 reads its whole `.idx` once (a few seconds for a large one) and saves a small `VAACHAK.QIX` file in its folder, so later lookups are quick. Replacing the dictionary makes the X4 build that file again.

In the app, type a word on the on-screen keyboard. It shows the word, or the nearest word after what you typed, with its definition. **GO** shows more of a long definition, then the next word. **\*** switches to the next dictionary. HTML and XDXF definitions are shown as plain text. A compressed `.idx.gz`, `.syn` synonym files and dictionaries over 4 GB (64-bit offsets) are not read.

### Vaachak dictionary pack

Build the dictionary pack at [vaachak.org/dictionary](https://vaachak.org/dictionary/). Drop in a `dictionary.json` (one JSON object of words and definitions, such as `{"APPLE": [{"def": "A fruit.", "pos": "n"}]}`) and download the ZIP. On the SD card, delete the old `/VAACHAK/APPS/DICT/INDEX.TXT` and `DATA` folder (keep `APP.TOM` and `MAIN.LUA`), then unzip the download at the card root.

The page splits the words into shards under the X4's 16 KB limit. It can also check a `DICT` folder or ZIP you already have, rebuild a damaged `INDEX.TXT` from the shards present, and look up a word.

Required layout:

```text
/VAACHAK/APPS/DICT/INDEX.TXT
/VAACHAK/APPS/DICT/DICT.JSN        # optional single-file fallback
/VAACHAK/APPS/DICT/DATA/A.JSN
/VAACHAK/APPS/DICT/DATA/B.JSN
...
```

If dictionary lookup reports an empty shard, check that the matching `DATA/*.JSN` file is present and non-empty.

## Add flashcard topics

Flashcards are topic-based. The topic list is stored at:

```text
/VAACHAK/APPS/FLASHCRD/TOPICS/INDEX.TXT
```

Rows use:

```text
FOLDER|Display Name|TEXT
FOLDER|Display Name|IMAGE
```

Text topic example:

```text
/VAACHAK/APPS/FLASHCRD/TOPICS/BASICS/CARDS.TXT
```

`CARDS.TXT` has one card per line, `question|answer|hint` (the hint is optional). A `#` starts a comment, so do not use `#` inside a card:

```text
# question|answer|hint
Vaachak target?|Xteink X4|Device
SD app root?|/VAACHAK/APPS
```

Instead of `CARDS.TXT`, a text topic can hold `CARDS.TSV`: a tab-separated file with front, back and an optional hint column. An Anki export works as it is: in Anki choose File > Export, "Notes in Plain Text", save it as `CARDS.TSV` in the topic folder, and add the topic to `INDEX.TXT`. The X4 skips Anki's header lines and its guid, note type, deck and tags columns, removes HTML formatting, and shows cloze cards (`{{c1::answer}}`) with the deletions hidden on the question side. When a topic has both files, `CARDS.TXT` is used.

### Study with spaced repetition

Opening a topic starts a study session with the SM-2 spaced-repetition schedule (the method Anki is based on): cards due today come first, then up to 20 new cards a day.

1. Read the question and press OK (any button works) to show the answer.
2. Grade how well you knew it: **Left** = Again (see it again this session), **Up** = Hard, **OK** or **Down** = Good, **Right** = Easy.
3. When nothing is left, the screen shows when the next review is due. Press OK there to browse every card in order, or Back to return to the topics.

Progress is saved after every card in the topic's `PROGRESS.TXT`, keyed by each card's text, so editing or reordering the cards keeps the progress of cards you did not change. Delete `PROGRESS.TXT` to start a topic over. Days come from the clock set by Date & Time. Without a synced clock, each time you open a topic counts as a new day.

The X4 reads the first 8 KB of `CARDS.TXT` or `CARDS.TSV`, the first 16 KB of `PROGRESS.TXT` and the first 2 KB of `INDEX.TXT`. Text cards use the X4's own font, which has Latin letters but no Indian scripts: use image cards for those.

The easiest way to make topics is the flashcards page at [vaachak.org/flashcards](https://vaachak.org/flashcards/). It imports Anki decks, TSV, CSV and JSON, and downloads a ZIP to unzip at the SD card root. It draws cards in any of the Indian languages above as image cards and splits large decks into several topics.

Image topic example:

```text
/VAACHAK/APPS/FLASHCRD/TOPICS/IMGDEMO/CARDS.TXT
/VAACHAK/APPS/FLASHCRD/TOPICS/IMGDEMO/IMG/IMG01F.X4B
/VAACHAK/APPS/FLASHCRD/TOPICS/IMGDEMO/IMG/IMG01B.X4B
```

The flashcards page writes these image topics for you: it draws each card as a 480 × 800 one-bit `.X4B` picture and puts them in the topic's `IMG` folder. To use your own pictures instead, make a topic at [vaachak.org/images](https://vaachak.org/images/): it pairs the pictures as card fronts and backs and writes `CARDS.TXT` and the `IMG` folder.

Controls:

```text
Topic list: Up/Down or Left/Right moves; OK opens; Back exits.
Inside topic: Up/Down or Left/Right changes card; OK flips; Back returns to topics.
```

## Add sleep images

Copy images to:

```text
/VAACHAK/SLEEP
```

Valid file names:

```text
SLEEP.BMP
SLEEP00.BMP
SLEEP01.BMP
...
SLEEP32.BMP
```

Required image format:

```text
800 × 480
1-bit monochrome
uncompressed BMP
```

Make them at [vaachak.org/images](https://vaachak.org/images/): drop in photos or drawings, choose how to fit and shade them, and download a ZIP that unzips to `/VAACHAK/SLEEP/SLEEP00.BMP` and onward. Pictures are shaded with dots for grey, the way e-ink shows photos. Vaachak always selects randomly from that folder. No settings change is required.

## Manual SD-card starter pack

The repository contains an example SD card tree under:

```text
examples/sd-card/VAACHAK
```

Copy the folders you want from it to `/VAACHAK` on the card.
