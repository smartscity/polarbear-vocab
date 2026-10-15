import { useState } from "react";
import { Button } from "../../design-system/primitives/Button";
import { Modal } from "../../design-system/primitives/Dialogs";
import { useI18n } from "../../lib/i18n";
import { updateVocabularyEntry, type EditableVocabularyEntry } from "./vocabularyCommands";

const fields = ["partOfSpeech", "glossZh", "quizPromptZh", "ipaUs", "ipaUk", "exampleEn", "exampleZh"] as const;

export function EditVocabularyEntry({ entry, disabled, onSaved }: {
  entry: EditableVocabularyEntry; disabled: boolean; onSaved: () => Promise<void>;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(entry);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  return <>
    <Button disabled={disabled} onClick={() => { setDraft(entry); setFailed(false); setOpen(true); }}>{t("vocabulary.edit")}</Button>
    <Modal title={`${t("vocabulary.edit")}: ${entry.lemma}`} open={open} onOpenChange={(value) => { if (!busy) setOpen(value); }}>
      <form onSubmit={(event) => {
        event.preventDefault(); if (busy) return;
        setBusy(true); setFailed(false);
        void updateVocabularyEntry(draft).then(onSaved).then(() => setOpen(false))
          .catch(() => setFailed(true)).finally(() => setBusy(false));
      }}>
        {fields.map((field) => <label key={field} className="vocabulary-edit-field">{t(`vocabulary.field.${field}`)}
          <input className="pb-input" value={draft[field]} maxLength={2000} disabled={busy}
            onChange={(event) => setDraft({ ...draft, [field]: event.target.value })} />
        </label>)}
        {failed && <p role="alert">{t("reading.failed")}</p>}
        <div className="pb-dialog-actions"><Button disabled={busy} onClick={() => setOpen(false)}>{t("common.cancel")}</Button>
          <Button disabled={busy} type="submit" variant="primary">{t("vocabulary.saveEntry")}</Button></div>
      </form>
    </Modal>
  </>;
}
