# Polarbear Vocab datasets

Generated CSV schema:

```
sense_uid,lemma,pos,quiz_prompt_zh,gloss_zh,ipa_us,ipa_uk,example_en,example_zh
```

Datasets:

- `polarbear-primary-pep.csv`: PEP primary grades 3–6, merged and de-duplicated.
- `polarbear-junior.csv`: junior-school vocabulary source list.
- `polarbear-high-school.csv`: high-school vocabulary source list.
- `polarbear-cet4.csv`: CET-4 learning vocabulary source list.
- `polarbear-cet6.csv`: CET-6 learning vocabulary source list.
- `polarbear-ielts.csv`: IELTS learning vocabulary set. IELTS does not publish one single official fixed mandatory word list.

The lexicon builder validates and bundles these files into the six preloaded
Datasets. A regular desktop or iOS build requires no environment variable and
does not download dataset content. `POLARBEAR_PRELOADED_DATASETS_DIR` remains an
optional local override for dataset-builder development.

## Data provenance

The six CSVs derive from [KyleBing/english-vocabulary](https://github.com/KyleBing/english-vocabulary/tree/731240a848dca14e2cf17510f384312b788863c1/full_line_jsonl)
under the [BSD 3-Clause License](LICENSE.txt). The checked-in notice accompanies the source and is packaged as `lexicon-LICENSE.txt` in app resources.

At that revision, case-insensitive matching against the corresponding ordered JSONL word lists covers all 30,211 CSV rows. Membership overlap between datasets is expected. This check verifies headwords only. It does not independently establish the provenance of every translation, pronunciation or example. Recheck sources and license terms when replacing the data. Local overrides are for development only.
