# Flashcards SD Lua App

Flashcards is displayed from `Home -> Productivity -> Flashcards`.

The physical SD app folder is 8.3-safe:

```text
/VAACHAK/APPS/FLASHCRD
```

Topics are SD-driven. New subjects do not require a Rust firmware change. Add a new uppercase 8.3-safe topic folder under:

```text
/VAACHAK/APPS/FLASHCRD/TOPICS/<TOPIC>
```

Then add one row to:

```text
/VAACHAK/APPS/FLASHCRD/TOPICS/INDEX.TXT
```

Topic index row format:

```text
FOLDER|Display Name|CARDS.TXT
```

Card row format:

```text
front|back|hint
```

Initial topics included:

```text
SANSKRIT|Learn Sanskrit|CARDS.TXT
SPANISH|Learn Spanish|CARDS.TXT
```

Controls on X4:

```text
Prev / Next       change card
PrevJump/NextJump change topic
Select            show/hide answer
Back              return to Productivity
```

This patch also removes the stale Tools QR helper slot by reducing the Tools category item count to the six real entries currently wired in `home.rs`.
