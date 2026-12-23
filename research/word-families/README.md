# Word-family table

`api/data/word_families.txt.gz` is built by `build.py` from the English derivational table of
**MorphyNet** by Khuyagbaatar Batsuren, Gábor Bella and Fausto Giunchiglia
(<https://github.com/kbatsuren/MorphyNet>, file `eng/eng.derivational.v1.tsv`), licensed
**CC BY-SA 3.0** (<https://creativecommons.org/licenses/by-sa/3.0/>). The derived data file is
changed from the original as described below and is under the same licence.

The API uses it to say whether two words are of one family and how a word is built (for a
support box such as "un- + happy"): see `api/src/word_family.rs`.

## What is kept

- Lines where both words are two or more lowercase letters, they differ, and the base is in the
  syllable dictionary (`api/data/syllables.txt.gz`). Parts of speech are dropped.
- `irregular.txt`, written by hand: families the table does not join.
- `not-family.txt`, written by hand: pairs that would mislead a student (organ / organize,
  import / important). The build removes the lines that put them within two steps of each other.

## Rebuild

From the repository root, with the MorphyNet file downloaded:

```sh
python3 research/word-families/build.py path/to/eng.derivational.v1.tsv \
  api/data/syllables.txt.gz api/data/word_families.txt.gz
```

The same inputs give the same bytes.

## Measured

171,628 table lines and 83 families, 913 KB gzipped. Of 156 family pairs written by hand as a
check, all 156 are related; the look-alikes listed in the tests of `word_family.rs` are not. In a
release build the table takes about 0.17 s to load, on first use, and holds about 9.9 MB.

The pairs were chosen while the two hand lists were being written, so these figures say the
lists work on them, not how often the answer is right for other words. The table has lines that
follow spelling or distant history (office / officer is fine, bit / bitter is not); add a line
to `not-family.txt` for one that reaches a worksheet. No Latin roots.
