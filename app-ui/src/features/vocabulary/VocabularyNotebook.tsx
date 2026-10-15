import { useState } from "react";
import { Button } from "../../design-system/primitives/Button";
import { speak } from "../../lib/commands";
import { useI18n } from "../../lib/i18n";
import { ReadingSources } from "../lexicon/ReadingSources";
import { useVocabularyNotebook } from "./useVocabularyNotebook";
import type { VocabularyItem } from "./vocabularyCommands";
import "../lexicon/reading-sources.css";
import "./vocabulary.css";
import { ImportReadingWords } from "./ImportReadingWords";
import { EditVocabularyEntry } from "./EditVocabularyEntry";

export function VocabularyNotebook({ onPractice }: { onPractice: () => Promise<void> }) {
  const { t } = useI18n();
  const notebook = useVocabularyNotebook();
  const [starting, setStarting] = useState(false);
  const [practiceFailed, setPracticeFailed] = useState(false);
  const page = notebook.page;
  const start = async () => {
    setStarting(true); setPracticeFailed(false);
    try { await onPractice(); } catch { setPracticeFailed(true); } finally { setStarting(false); }
  };
  return <section className="vocabulary-notebook" aria-label={t("vocabulary.title")} aria-busy={notebook.busy}>
    <header>
      <div><h2>{t("vocabulary.title")}</h2>{page && <p>{t("vocabulary.count", { count: page.total })}</p>}</div>
      <div className="vocabulary-actions">
        <Button disabled={notebook.busy || !!notebook.removing} onClick={() => void notebook.refresh()}>{t("reading.refresh")}</Button>
        <Button variant="primary" disabled={starting || notebook.busy || !!notebook.removing || !page?.total} onClick={() => void start()}>{t("dataset.start")}</Button>
      </div>
    </header>
    {(notebook.failed || practiceFailed) && <p role="alert">{t("reading.failed")}</p>}
    <ImportReadingWords onImported={() => notebook.refresh(0)} />
    {notebook.busy && <p role="status">{t("common.loading")}</p>}
    {page?.total === 0 && <p>{t("vocabulary.empty")}</p>}
    <ul className="vocabulary-list">
      {page?.items.map((item) => <VocabularyRow key={item.senseUid} item={item} disabled={notebook.busy || !!notebook.removing}
        onSaved={() => notebook.refresh()}
        onRemove={() => void notebook.remove(item.senseUid)} />)}
    </ul>
    {page && page.total > page.pageSize && <nav className="vocabulary-pagination" aria-label={t("vocabulary.pages")}>
      <Button disabled={notebook.busy || !!notebook.removing || page.offset === 0} onClick={() => void notebook.refresh(Math.max(0, page.offset - page.pageSize))}>{t("vocabulary.previousPage")}</Button>
      <span>{t("vocabulary.range", { start: page.total ? page.offset + 1 : 0, end: page.offset + page.items.length, total: page.total })}</span>
      <Button disabled={notebook.busy || !!notebook.removing || !page.hasMore} onClick={() => void notebook.refresh(page.offset + page.items.length)}>{t("vocabulary.nextPage")}</Button>
    </nav>}
  </section>;
}

function VocabularyRow({ item, disabled, onRemove, onSaved }: { item: VocabularyItem; disabled: boolean; onRemove: () => void; onSaved: () => Promise<void> }) {
  const { speechLocale, speechRatePercent, speechVoice, t } = useI18n();
  const [failed, setFailed] = useState(false);
  const [playing, setPlaying] = useState(false);
  const entry = item.entry;
  const play = async () => {
    if (!entry) return;
    setFailed(false); setPlaying(true);
    try { await speak(entry.lemma, speechLocale, speechRatePercent / 100, speechVoice); }
    catch { setFailed(true); } finally { setPlaying(false); }
  };
  return <li className="vocabulary-row">
    <div className="vocabulary-word">
      <strong lang="en">{entry?.lemma ?? item.senseUid}</strong>
      {entry && <span>{[entry.ipa, entry.partOfSpeech].filter(Boolean).join(" · ")}</span>}
      <time dateTime={new Date(item.addedAt).toISOString()}>{new Date(item.addedAt).toLocaleDateString()}</time>
    </div>
    <p>{entry ? entry.zhGloss || t("vocabulary.incomplete") : t("vocabulary.unavailable")}</p>
    {entry?.exampleEn && <p lang="en">{entry.exampleEn}</p>}
    <div className="vocabulary-actions">
      <Button disabled={disabled || playing || !entry} onClick={() => void play()}>{t("lexicon.playPronunciation")}</Button>
      <Button disabled={disabled} onClick={onRemove}>{t("lexicon.removeVocabulary")}</Button>
      {item.editableEntry && <EditVocabularyEntry entry={item.editableEntry} disabled={disabled} onSaved={onSaved} />}
    </div>
    {failed && <p role="alert">{t("reading.failed")}</p>}
    <ReadingSources senseUid={item.senseUid} />
  </li>;
}
