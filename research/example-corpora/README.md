# Example sentences teachers can search

`api/data/example_sentences.tsv.gz` is built by `build.py` from five open collections (#674, #644). The API
searches it beside the past exam papers: see `api/src/worksheet/examples/` and
`docs/api/worksheets.md`.

## Sources

| | What | From | Licence and credit |
|---|---|---|---|
| Tatoeba | short English sentences written by volunteers | <https://tatoeba.org/en/downloads>: `eng_sentences_detailed` and `eng_sentences_in_lists`, files of 2026-12-19 | [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/); the author of each sentence, with its number |
| GUM | documents of several kinds, sentence by sentence | <https://github.com/UniversalDependencies/UD_English-GUM>, commit `c8e8c5768c9e` of 2026-11-02 | that of each document: only CC BY 4.0, CC BY 2.5 and public domain are used; title, author and address of each. The collection is by Amir Zeldes and the GUM annotators, Georgetown University |
| Global Voices | reports by citizen journalists | the site's own API, <https://globalvoices.org/wp-json/>, 2026-12-25 | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/); author, title and a link, as its [attribution policy](https://globalvoices.org/about/global-voices-attribution-policy/) asks |
| VOA | news and talks in easy English by Voice of America's Learning English | the articles of <https://learningenglish.voanews.com>, 2026-12-25 | public domain, for what VOA wrote itself ([terms](https://learningenglish.voanews.com/p/6861.html)); title and the article's page, with credit to learningenglish.voanews.com as the site asks |
| Gutenberg | ten English novels and story books | plain text from the mirror <https://gutenberg.pglaf.org/cache/epub/>, 2026-12-25 | public domain; author, title and the eBook's page |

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
| `gutenberg/11.txt` | `01b38ea4c710a84b` |
| `gutenberg/45.txt` | `89a5e9fb2e0bb445` |
| `gutenberg/55.txt` | `969bffab7740d4d8` |
| `gutenberg/113.txt` | `40709a2894f0816a` |
| `gutenberg/271.txt` | `493a70f2cd5580db` |
| `gutenberg/289.txt` | `98f6b6cda2008785` |
| `gutenberg/514.txt` | `36831477b339dbcd` |
| `gutenberg/902.txt` | `77ae1b3c7be77aea` |
| `gutenberg/1661.txt` | `922e2a12ccb43a4c` |
| `gutenberg/1874.txt` | `8050f391661c1c45` |

The articles of Global Voices are those `global_voices.tsv` lists by post number and author, those of VOA the
2,000 that `voa.tsv` lists by number and address. The sites may correct or remove an article after that day,
so there are no checksums for them.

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
- **Global Voices**: posts since 2015 (earlier ones have many more slips) on culture, nature, school, food, music, sport, travel, language and
  science that are filed under none of politics, war, protest, religion, migration, disaster and the like;
  by authors with 8 such posts or more since 2012, up to 60 each. Not used: posts taken over from others,
  which may have other terms (`TAKEN_OVER`), the accounts of `PARTNERS`, and quotations, captions and lists. An example is never a sentence with
  a quotation, nor one about the post itself (`ABOUT_POST`).
- **VOA**: articles since 2019. Most of the site's news is rewritten from the Associated Press, Reuters or AFP,
  and that is not free. So an article is used only if its credit says, in the forms of `WRITTEN_FOR_VOA` or
  `WRITTEN`, that someone wrote or reported it for VOA or Learning English, and nothing else in the credit
  speaks against it:
  - Other lines may name an editor or who adapted a VOA report (`ALSO_IN_CREDIT`). Adapted from anything else: out.
  - "Based on reports from …" and "with information from …" are fine when every source is a body that writes
    about its own work: space agencies and other government bodies, universities, institutes, learned
    societies, museums, scientific journals, UN bodies, and a company the article is about (`FREE_SOURCE`).
  - News agencies, newspapers, broadcasters, magazines and news sites (`NEWS`), "online sources", Twitter and
    names the rule does not know: out, also beside a good source. A new good source has to be added to `FREE_SOURCE`.
  - A credit that names no writer, and an agency named anywhere in the text (`AGENCIES`): out.

  That loses good articles; the build prints how many go for each reason. "No text" are pages without an
  article: quizzes that share an article's title. Not used either: short stories by others, letters from readers,
  grammar lessons, courses and the lives of presidents (`SECTIONS_OUT`), articles with a heated title or more
  than two heated paragraphs, and those of `VOA_NOT_FOR_CLASS`, which no rule finds: one by reporters of Reuters
  whom its credit calls VOA's, 18 on war, disputed land and politics, and three more. An example is never a
  quotation, a heading, a dialogue, a sentence in slanted or bold letters, nor one about the programme
  (`PROGRAMME`, `ABOUT_VOA`), and from the talks about sayings only what says nothing about words (`IN_LESSON`).
  A sentence with a soft hyphen or a zero-width character is left out, not mended.
- **Gutenberg**: the ten books of `BOOKS`, all published before 1931 by authors who died before 1950. Not
  used: what Project Gutenberg wrote around them, verse and headings, speech spelt as it sounds (`SPELT`),
  and what books of their time say of other peoples, of women and of beating (`DATED`).
- **`left_out.txt`**: every example of Global Voices and of VOA was read; these had wrong English, were no whole
  sentence or did not suit a class. An example that a later change of the rules brings in is unread.
- These three have more sentences than we need. Examples are chosen as in Tatoeba (`ARTICLES_QUOTA`,
  `VOA_QUOTA`, `STORIES_QUOTA`), and only the sentences next to an example stay as context.
- **Left out everywhere**: what `blocked.txt` lists — sexual content, coarse words, insults, slurs,
  sentences that generalise about women, men, nations or religions, and also self-harm, hard drugs,
  atrocities and party politics. A list cannot judge a sentence, so good ones are lost, and some
  unsuitable ones may stay. Managers can hide those in the app (`hidden_examples`).
- `rank` (0–9, 0 best) prefers about 11 words, common words, no names and nothing grim.

## Rebuild

With the files in `RAW/tatoeba`, `RAW/gum` and `RAW/gutenberg`, from the repository root. The articles of
Global Voices take about 5 minutes, because the site asks for ten seconds between requests; those of VOA, one page
every four seconds, about two and a half hours (started again, it goes on where it stopped); the file takes about a
minute:

```sh
python3 -I research/example-corpora/fetch_global_voices.py RAW/global_voices posts
python3 -I research/example-corpora/fetch_voa.py RAW/voa posts
python3 -I research/example-corpora/build.py RAW \
  api/data/syllables.txt.gz api/data/example_sentences.tsv.gz
```

`fetch_voa.py RAW/voa choose` writes a new `voa.tsv` from the site maps: articles whose address names no quiz, no
recording and none of the subjects of `NOT_READ`, evenly over the years.

The same inputs give the same bytes. A sentence keeps its key (`tatoeba:<id>`,
`<source>:<document>:<line>` for the others) as long as it is in the file. Sheets keep their own copy of what was picked.

## Measured

| | Examples | From |
|---|---|---|
| Tatoeba | 132,071 | about 1,500 authors, for 15,647 words |
| GUM | 1,541 | 67 documents |
| Global Voices | 6,089 | 631 posts by 41 authors |
| VOA | 3,954 | 197 articles, of 2,000 |
| Gutenberg | 11,490 | 10 books |

4.3 MB. How they were checked:

- Tatoeba and GUM: before the last changes to `blocked.txt`, 14 of 3,000 random sentences were judged
  unsuitable; the kinds they stood for were then added. Another 320 read afterwards had none.
- Global Voices: about 5% of a first sample had slips of English, so all 6,847 chosen examples were read by a
  model (Claude Sonnet), and 758 were left out.
- VOA: all 4,222 chosen examples, and the 1,072 sentences shown beside them, were read by a model (Claude Opus).
  239 were left out: slips of English, sentences that explain a saying, claims that are out of date and what does
  not suit a class; so were two whole articles. Of 130 random examples read afterwards none was wrong. Every
  sentence was looked up in the page it comes from.
- Gutenberg: of 800 random examples 21 were verse, fragments, dialect or unsuitable; rules for these kinds
  were then added. Another 90 read afterwards had one, and a rule for it was added.
