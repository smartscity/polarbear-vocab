import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { importReadingWords } from "../lexicon/readingCommands";
import { Button } from "../../design-system/primitives/Button";
import { useI18n } from "../../lib/i18n";

export function ImportReadingWords({ onImported }: { onImported: () => Promise<void> }) {
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const run = async () => {
    setBusy(true); setFailed(false); setResult(null);
    try {
      const path = await open({ multiple: false, directory: false, filters: [{ name: t("reading.transferFile"), extensions: ["json"] }] });
      if (!path) return;
      const count = await importReadingWords(path);
      setResult(count);
      await onImported();
    } catch { setFailed(true); } finally { setBusy(false); }
  };
  return <div>
    <Button disabled={busy} onClick={() => void run()}>{t("reading.importWords")}</Button>
    {result !== null && <p role="status">{t("reading.importedWords", { count: result })}</p>}
    {failed && <p role="alert">{t("reading.importFailed")}</p>}
  </div>;
}
