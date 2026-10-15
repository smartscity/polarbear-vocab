// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { EditVocabularyEntry } from "./EditVocabularyEntry";

const update = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));
vi.mock("./vocabularyCommands", () => ({ updateVocabularyEntry: update }));
vi.mock("../../lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key }) }));

it("saves canonical entry fields without changing word identity", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  const host = document.createElement("div"); document.body.append(host);
  const root = createRoot(host);
  const saved = vi.fn().mockResolvedValue(undefined);
  const entry = { senseUid: "local-entry", lemma: "neologism", partOfSpeech: "noun", glossZh: "新词", quizPromptZh: "新词",
    ipaUs: "", ipaUk: "", exampleEn: "A neologism.", exampleZh: "一个新词。" };
  try {
    await act(async () => root.render(<EditVocabularyEntry entry={entry} disabled={false} onSaved={saved} />));
    await act(async () => host.querySelector("button")!.click());
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.querySelectorAll("input")).toHaveLength(7);
    await act(async () => dialog.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    expect(update).toHaveBeenCalledWith(entry);
    expect(saved).toHaveBeenCalledOnce();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  } finally { await act(async () => root.unmount()); host.remove(); }
});
