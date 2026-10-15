// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { VocabularyNotebook } from "./VocabularyNotebook";
import type { VocabularyPage } from "./vocabularyCommands";

const api = vi.hoisted(() => ({ list: vi.fn(), remove: vi.fn(), speak: vi.fn(), listen: vi.fn(), stop: vi.fn() }));
vi.mock("./vocabularyCommands", () => ({ listMyVocabulary: api.list, VOCABULARY_CHANGED_EVENT: "vocabulary-changed" }));
vi.mock("../../lib/commands", () => ({ removeFromMyVocabulary: api.remove, speak: api.speak }));
vi.mock("@tauri-apps/api/event", () => ({ listen: api.listen }));
vi.mock("../../lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key, speechLocale: "en-US", speechRatePercent: 100, speechVoice: "female" }) }));
vi.mock("../lexicon/ReadingSources", () => ({ ReadingSources: ({ senseUid, onResolved }: { senseUid?: string; onResolved?: () => void }) => <button onClick={onResolved}>{senseUid ?? "pending"}</button> }));

const host = document.createElement("div");
document.body.append(host);
let root = createRoot(host);
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
const practice = vi.fn().mockResolvedValue(undefined);
const page = (total = 1): VocabularyPage => ({
  total, offset: 0, pageSize: 50, hasMore: false,
  items: total ? [{ senseUid: "sense-1", addedAt: 1000, entry: { senseUid: "sense-1", lemma: "resilient", ipa: "/test/", partOfSpeech: "adjective", zhGloss: "resilient meaning", exampleEn: "", datasetNames: [], inMyVocabulary: true, attemptCount: 0, correctCount: 0, wrongCount: 0 } }] : [],
});
const button = (label: string) => [...host.querySelectorAll("button")].find((item) => item.textContent === label)!;
beforeEach(() => {
  api.list.mockResolvedValue(page());
  api.listen.mockResolvedValue(api.stop);
});
afterEach(async () => {
  await act(async () => root.unmount());
  root = createRoot(host);
  Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  vi.resetAllMocks();
});
const render = () => act(async () => root.render(<VocabularyNotebook onPractice={practice} />));

it("shows saved words and sources and starts live vocabulary practice", async () => {
  await render();
  expect(host.textContent).toContain("resilient meaning");
  expect(host.textContent).toContain("sense-1");
  expect(host.textContent).not.toContain("pending");
  expect(host.querySelector(".vocabulary-pagination")).toBeNull();
  await act(async () => button("dataset.start").click());
  expect(practice).toHaveBeenCalledOnce();
  await act(async () => button("lexicon.playPronunciation").click());
  expect(api.speak).toHaveBeenCalledWith("resilient", "en-US", 1, "female");
});

it("removes membership and refreshes without a dataset snapshot", async () => {
  await render();
  api.list.mockResolvedValue(page(0));
  await act(async () => button("lexicon.removeVocabulary").click());
  expect(api.remove).toHaveBeenCalledWith("sense-1");
  expect(host.textContent).toContain("vocabulary.empty");
  expect(button("dataset.start").disabled).toBe(true);
  expect(host.querySelector(".vocabulary-pagination")).toBeNull();
});

it("reloads on focus and bridge saves and cleans up listeners", async () => {
  Object.assign(window, { __TAURI_INTERNALS__: {} });
  await render();
  expect(api.listen).toHaveBeenCalledWith("vocabulary-changed", expect.any(Function));
  const update = api.listen.mock.calls[0]![1] as () => void;
  await act(async () => update());
  await act(async () => window.dispatchEvent(new Event("focus")));
  expect(api.list).toHaveBeenCalledTimes(3);
  await act(async () => root.unmount());
  root = createRoot(host);
  expect(api.stop).toHaveBeenCalledOnce();
  window.dispatchEvent(new Event("focus"));
  expect(api.list).toHaveBeenCalledTimes(3);
});

it("keeps the latest response when an earlier load finishes late", async () => {
  let finish!: (value: VocabularyPage) => void;
  api.list.mockReturnValueOnce(new Promise<VocabularyPage>((resolve) => { finish = resolve; }));
  await render();
  api.list.mockResolvedValue(page(0));
  await act(async () => window.dispatchEvent(new Event("focus")));
  await act(async () => finish(page()));
  expect(host.textContent).toContain("vocabulary.empty");
  expect(host.textContent).not.toContain("resilient meaning");
});

it("keeps failed removal visible and offers an explicit retry after loading errors", async () => {
  await render();
  api.remove.mockRejectedValue(new Error("disk error"));
  await act(async () => button("lexicon.removeVocabulary").click());
  expect(host.textContent).toContain("resilient meaning");
  expect(host.querySelector('[role="alert"]')?.textContent).toBe("reading.failed");
  api.list.mockRejectedValueOnce(new Error("unavailable"));
  await act(async () => button("reading.refresh").click());
  expect(host.querySelector('[role="alert"]')).not.toBeNull();
  await act(async () => button("reading.refresh").click());
  expect(host.querySelector('[role="alert"]')).toBeNull();
});

it("uses the server page size and offset for navigation", async () => {
  const first = { ...page(60), hasMore: true };
  first.items = Array.from({ length: 50 }, (_, index) => ({ ...first.items[0]!, senseUid: `sense-${index}` }));
  api.list.mockResolvedValue(first);
  await render();
  api.list.mockResolvedValue({ ...page(60), offset: 50 });
  await act(async () => button("vocabulary.nextPage").click());
  expect(api.list).toHaveBeenLastCalledWith(50);
  await act(async () => button("vocabulary.previousPage").click());
  expect(api.list).toHaveBeenLastCalledWith(0);
});
