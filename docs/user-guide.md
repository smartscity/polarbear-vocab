# Polarbear Vocab User Guide

## Run

macOS requires Node.js 20.19+, pnpm 11, Rust 1.85+, and Xcode Command Line Tools.
Run these commands from the project root:

```bash
pnpm install
pnpm tauri dev
```

If pnpm is missing:

```bash
corepack enable
corepack prepare pnpm@11.19.0 --activate
```

## Build

```bash
pnpm tauri build
```

Artifacts are written to `target/release/bundle/`.

Every build includes the six supplied full datasets (primary, junior/high school, CET-4, CET-6, IELTS). Build and run on a USB-connected iPhone with:

```bash
pnpm tauri ios run
pnpm tauri ios build --open
```

Both commands rebuild and package the same full `content.db` used by macOS. A new build adds missing preloaded entries to an existing app data directory without deleting learning history or user-created datasets. No database deletion is needed. The preloaded dataset license is included in the app resources as `lexicon-LICENSE.txt`.

## Use

- Lexicon: search a word, play its pronunciation, view meaning, examples and learning statistics, then practice it or add it to My Vocabulary.
- Home/Datasets: choose Unseen, Mistakes, or All; choose 10/20/50 words; start. Questions and answer positions vary between sessions. After answering, click or tap any non-action area to continue; pronunciation and example buttons still play audio. The summary can immediately practice mistakes.
- Datasets: use **Create from My Vocabulary** to make a practiceable snapshot of saved words. Drag the handle to reorder datasets on macOS or iPhone; the arrow keys also work. Import or update CSV with Add only, Update existing, or Replace dataset. Export, rename, and delete are under Manage. Required columns: `lemma`, `quiz_prompt_zh`; template: [`data/examples/dataset-template.csv`](../data/examples/dataset-template.csv).
- Listening: choose a scene, then a built-in bilingual pack. There are 16 packs covering everyday speech, dining, hotels, shopping, developer work, and developer interviews. You can also import UTF-8 `.txt`/`.md`. Choose a voice and 0.5×/1×/1.5×/2×. The app reads sentences without Markdown symbols or list numbers. For more natural speech, install an Enhanced or Premium English voice in macOS/iPhone accessibility voice settings; the app uses the best matching voice available locally. Translation and playback remain offline. Select an English word to look it up and add it to My Vocabulary.
- Mistakes: select a filter and choose **Practice this set**.
- Settings: choose language, appearance, voice, rate, and export/import backup.

Study counts a spelling once even if a CSV includes several meanings or case variants. Lexicon and CSV export retain each meaning. When there are too few distinct choices, you can mark whether you recalled the word.

Use `1`–`4` to answer, `Space` to advance, `R` to hear the word, `S` to hear an available example and `Esc` to exit. Space activates a focused button. Exiting ends the session after the current answer is saved. If saving fails, retry on the same question. Home offers Resume for an interrupted session.

## macOS menu bar and selected text

Install and launch the packaged `.app` once. Closing its window leaves Polarbear Vocab in the menu bar; click the bear icon to reopen it or choose Quit from its menu.

Select English text in another macOS app, right-click, then choose Services → **Translate with Polarbear Vocab**. For one selected word, choose **Add Word to Polarbear Vocab**. If macOS hides either item, enable it in System Settings → Keyboard → Keyboard Shortcuts → Services. Both actions are offline and only receive the text you selected.

## Backup

Settings → Data → **Export Backup**. Use **Import Backup** for recovery. Restoring replaces your vocabulary, articles, settings and learning history with the contents of the backup. The app saves a recovery copy first. The receiving device keeps its own sync identity so you can continue exchanging changes with the other device.

## Sync macOS and iPhone

Use Settings → Device sync. Export Changes on macOS, transfer the `.polarbear-vocab-sync` file with AirDrop, Files, or iCloud Drive, then Import Changes on iPhone. Export Changes on iPhone and import that file on macOS to complete the two-way merge. Repeat the same two directions after either device changes data.

Sync merges custom datasets, articles and translations, My Vocabulary, and answer history. Both apps already include the preloaded datasets. Concurrent edits to a dataset or article produce a conflict copy. Each new package creates a recovery copy before changes are applied. Importing the same package twice skips the second copy.

If one device removes a word while the other saves it again before seeing the removal, the word stays saved. To remove it from both devices, complete the exchange, remove it again and sync. Renaming a shared snapshot preserves locally edited reading definitions.

## Startup issues

- Missing pnpm: run the Corepack commands above.
- Rust/macOS linker error: run `xcode-select --install`.
- Port 1420 in use: stop the earlier Vite/Tauri process and retry.
- iPhone import: choose the CSV/TXT/Markdown file through the iOS document picker; files under **On My iPhone** are copied into the app sandbox automatically.
