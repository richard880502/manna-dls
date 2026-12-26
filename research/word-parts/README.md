# Word parts for Part C

The dictionary is built offline. Opening or printing a worksheet never fetches a dictionary or asks a model to split a word.

## Sources and reuse

The English words, parts and short glosses are adapted from [English Wiktionary](https://en.wiktionary.org/) by its contributors, extracted by [Wiktextract](https://github.com/tatuylonen/wiktextract) and distributed by [Kaikki](https://kaikki.org/dictionary/English/index.html). The derived `api/data/word_parts.tsv` are distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). For the contributors to a word or affix, open its entry and select **View history**.

`api/data/word_parts.tsv` contains classroom adaptations of dictionary analyses. English spellings are shown instead of historical forms. Short glosses explain what a part meant or how a suffix changes the part of speech. They do not necessarily add up to the modern meaning of the whole word. For example, [devotion](https://en.wiktionary.org/wiki/devotion#English) follows Latin [dēvoveō](https://en.wiktionary.org/wiki/devoveo#Latin) and its supine stem. [Prediction](https://en.wiktionary.org/wiki/prediction#English) follows [predict](https://en.wiktionary.org/wiki/predict#English). The table also includes transparent English formations such as [unhappy](https://en.wiktionary.org/wiki/unhappy#English).

Selected pairs in `api/data/word_pairs.tsv` are adapted from [MorphyNet English derivations](https://github.com/kbatsuren/MorphyNet/blob/master/eng/eng.derivational.v1.tsv) by Khuyagbaatar Batsuren, Gábor Bella and Fausto Giunchiglia, licensed under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). They use classroom abbreviations and corrections to parts of speech. The [existing family table](../word-families/README.md) checks membership at runtime. This build does not use MorphoLex.

## Snapshot

The input was [English JSONL, gzip](https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz) from the 2026-10-01 dump, SHA-256 `4d03b6cba283744756c57ff661c2c6cbfe34fcf8ff513a966576cf7d97e91a99`. Keep this large input outside the repository.

## Adding entries

1. Open the English entry in Wiktionary. Check its etymology and the individual parts, following linked forms for historical roots. The Kaikki fields `etymology_templates`, `etymology_text` and `senses` help locate candidates. A spelling match alone is insufficient. Reject ambiguous readings and unrelated senses.
2. Add a lowercase key, prefix, root and suffix separated by tabs to `api/data/word_parts.tsv`. Leave a missing prefix empty and omit a missing final suffix column. Give each present part a short gloss in parentheses. Check spelling changes such as *happy* to *happiness*.
3. For a verified family pair, add the base, its part of speech, the derived word and its part of speech to `api/data/word_pairs.tsv` as four tab-separated fields. Keep the tables sorted and run the word family and worksheet tests. Avoid copying unreviewed dictionary dumps into the repository.
