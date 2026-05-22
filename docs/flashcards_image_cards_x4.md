# Flashcards image cards for X4

Flashcards can now use pre-rendered X4 image cards to avoid runtime font issues for Spanish accents, Sanskrit transliteration, and Devanagari glyphs.

## SD layout

```text
/VAACHAK/APPS/FLASHCRD/
  APP.TOM
  MAIN.LUA
  TOPICS/
    INDEX.TXT
    SANSKRIT/
      CARDS.TXT
      IMG/SA001.X4B ... SA108.X4B
    SPANISH/
      CARDS.TXT
      IMG/SP001.X4B ... SP135.X4B
```

`TOPICS/INDEX.TXT` keeps topic discovery data-driven. A new topic can be added by creating another topic folder, adding `CARDS.TXT`, placing `.X4B` files in `IMG/`, and adding one row to `INDEX.TXT`.

## Card row format

```text
IMG|IMG/<front>.X4B|IMG/<back>.X4B|label
```

The current generated decks use the same image for front and back because the source PDFs are printable sheet/card images. The runtime supports separate front/back image paths when a future deck provides them.

## X4B image format

- Magic: `X4B1`
- Width: `480`
- Height: `800`
- Stride: `60`
- Header: 12 bytes
- Payload: 48000 bytes
- Bit order: MSB-first
- Pixel convention: 1 = black, 0 = white
