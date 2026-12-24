# Example sentences teachers can search

`api/data/example_sentences.tsv.gz` is built by `build.py` from two open collections (#674). The API
searches it beside the past exam papers: see `api/src/worksheet/examples/` and
`docs/api/worksheets.md`.

## Sources

| | Tatoeba | GUM |
|---|---|---|
| What | short English sentences written by volunteers | documents of several kinds, sentence by sentence |
| From | <https://tatoeba.org/en/downloads>: `eng_sentences_detailed` and `eng_sentences_in_lists`, files of 2026-12-19 | <https://github.com/UniversalDependencies/UD_English-GUM>, commit `c8e8c5768c9e` of 2026-11-02 |
| Licence | [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/): name the author | that of each document: only CC BY 4.0, CC BY 2.5 and public domain are used |
| Credit | the author of each sentence, with its number at Tatoeba | title, author and address of each document; the collection is by Amir Zeldes and the GUM annotators, Georgetown University |

The sentences are unchanged. The selection is ours: it is not endorsed by the authors. GUM's
annotations are used for choosing only and are not in the file.

SHA-256 of the inputs (first 16 digits):

| File | |
|---|---|
| `eng_sentences_detailed.tsv.bz2` | `78882e1309849bc7` |
| `eng_sentences_in_lists.tsv.bz2` | `077c73c349c107e9` |
| `en_gum-ud-train.conllu` | `4672bc446b6f5168` |
| `en_gum-ud-dev.conllu` | `ed955aa38fe62d3c` |
| `en_gum-ud-test.conllu` | `40854b004a147541` |

## What is kept

- **Tatoeba**: sentences of list 907, "Proofread Good English Sentences That CK Uses on His
  Projects" (959,300), that are one whole sentence of 5–18 words. Of these, enough for every word (20
  each), every common pair of neighbouring words (6) and some 50 frames such as "so … that" (60);
  sentences about Tom, Mary and the like fill at most half a share. Sentences that differ only in a
  name or a pronoun count as one.
- **GUM**: the academic, textbook, news, interview and speech documents. Not used: genres under
  CC BY-SA or CC BY-NC-SA (biographies, travel, fiction, letters, essays, podcasts, wikiHow), because
  teachers may share their sheets in public, transcripts of speech (conversation, court, vlogs), speeches
  that are not by the United States government, and the documents named in `NOT_FOR_CLASS`. The
  sentences of a used document that are no examples stay in the file, to show what is before and after.
  Slips in GUM's credits are corrected (`CREDIT_SLIPS`).
- **Left out everywhere**: what `blocked.txt` lists — sexual content, coarse words, insults, slurs,
  sentences that generalise about women, men, nations or religions, and also self-harm, hard drugs,
  atrocities and party politics. A list cannot judge a sentence, so good ones are lost, and some
  unsuitable ones may stay. Managers can hide those in the app (`hidden_examples`).
- `rank` (0–9, 0 best) prefers about 11 words, common words, no names and nothing grim.

## Rebuild

With the files in `RAW/tatoeba` and `RAW/gum`, from the repository root (about 40 s):

```sh
python3 -I research/example-corpora/build.py RAW \
  api/data/syllables.txt.gz api/data/example_sentences.tsv.gz
```

The same inputs give the same bytes. A sentence keeps its key (`tatoeba:<id>`,
`gum:<document>:<line>`) as long as it is in the file. Sheets keep their own copy of what was picked.

## Measured

132,071 sentences of Tatoeba for 15,647 words, by about 1,500 authors, and 1,541 examples in 67 GUM
documents; 2.7 MB. Before the last changes to `blocked.txt`, 14 of 3,000 random sentences were judged
unsuitable; the kinds they stood for were then added. Another 320 read afterwards had none.
