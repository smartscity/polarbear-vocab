import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "../../design-system/primitives/Button";
import { useI18n } from "../../lib/i18n";
import { readingPlainText, readingSourceTitle } from "./readingPresentation";
import type { LexiconEntry } from "../../lib/commands";
import { listReadingSources, lookupReadingWord, openReadingSource, resolveReadingSource, type ReadingRecord } from "./readingCommands";

export function ReadingSources({ senseUid = null, onResolved, refreshKey }: { senseUid?: string | null; onResolved?: () => void; refreshKey?: unknown }) {
  const { t } = useI18n();
  const [records, setRecords] = useState<ReadingRecord[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  const details = useRef<HTMLDetailsElement>(null);
  const revision = useRef(0);
  const refresh = useCallback(async () => {
    const current = ++revision.current;
    setBusy(true); setError(false);
    try { const next = await listReadingSources(senseUid); if (current === revision.current) setRecords(next); }
    catch { if (current === revision.current) setError(true); }
    finally { if (current === revision.current) setBusy(false); }
  }, [senseUid]);
  useEffect(() => {
    if (details.current?.open) void refresh();
    return () => { ++revision.current; };
  }, [refresh, refreshKey]);
  return <details ref={details} className="reading-sources" onToggle={(event) => {
    if (event.currentTarget.open) void refresh();
  }}>
    <summary>{t(senseUid ? "reading.sources" : "reading.pending")}</summary>
    {busy ? <p role="status">{t("common.loading")}</p> : <>
      {error ? <p role="alert">{t("reading.failed")}</p>
        : records.length === 0 ? <p>{t("reading.empty")}</p>
          : records.map((record) => <ReadingSource key={record.id} record={record} onResolved={() => { void refresh(); onResolved?.(); }} />)}
      <Button onClick={() => void refresh()}>{t("reading.refresh")}</Button>
    </>}
  </details>;
}

function ReadingSource({ record, onResolved }: { record: ReadingRecord; onResolved: () => void }) {
  const { t } = useI18n();
  const [query, setQuery] = useState(record.capture.selectedText);
  const [entries, setEntries] = useState<LexiconEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [searched, setSearched] = useState(false);
  const run = async (action: () => Promise<void>, errorKey = "reading.failed") => {
    setBusy(true); setError("");
    try { await action(); } catch { setError(errorKey); } finally { setBusy(false); }
  };
  return <section className="reading-source">
    <strong lang="en">{record.capture.selectedText}</strong>
    <blockquote lang="en">{readingPlainText(record.capture.sentence)}</blockquote>
    <p title={record.capture.filePath ?? undefined}>{readingSourceTitle(record.capture.title, record.capture.heading)}</p>
    {record.capture.filePath && <Button disabled={busy} onClick={() => void run(
      () => openReadingSource(record.id, record.capture.senseUid), "reading.openFailed",
    )}>{t("reading.openSource")}</Button>}
    {!record.capture.senseUid && <form onSubmit={(event) => {
      event.preventDefault();
      void run(async () => { setEntries(await lookupReadingWord(query)); setSearched(true); });
    }}>
      <label>{t("reading.lookup")}<input className="pb-input" maxLength={80} value={query} disabled={busy}
        onChange={(event) => { setQuery(event.target.value); setEntries([]); setSearched(false); }} /></label>
      <Button type="submit" disabled={busy || !query.trim()}>{t("lexicon.search")}</Button>
      {searched && entries.length === 0 && <p>{t("lexicon.noResults")}</p>}
      {entries.map((entry) => <Button type="button" key={entry.senseUid} disabled={busy} onClick={() => void run(async () => {
        await resolveReadingSource(record.id, entry.senseUid); onResolved();
      })}>{entry.lemma} · {entry.partOfSpeech} · {entry.zhGloss}</Button>)}
    </form>}
    {error && <p role="alert">{t(error)}</p>}
  </section>;
}
