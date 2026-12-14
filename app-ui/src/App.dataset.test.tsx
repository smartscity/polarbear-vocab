// @vitest-environment jsdom
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { App } from "./App";
import { NOTEBOOK_DATASET_ID, VOCABULARY_CHANGED_EVENT } from "./features/vocabulary/vocabularyCommands";
import type { Article, DatasetSummary, HomeDto } from "./lib/commands";
import { I18nProvider } from "./lib/i18n";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
const host = document.createElement("div");
document.body.append(host);
let root = createRoot(host);
const dataset = (id: string, wordCount: number): DatasetSummary => ({
  id, name: id, wordCount, createdAt: 1, updatedAt: 1, preloaded: false,
});
const home = (dataset: DatasetSummary): HomeDto => ({
  dataset,
  progress: { total: dataset.wordCount, answered: 0, unseen: dataset.wordCount },
  totals: { explored: 0, correct: 0, mistakes: 0 },
  mistakeBuckets: { atLeastOne: 0, atLeastTwo: 0, atLeastThree: 0, atLeastFive: 0, lastWrong: 0 },
  dailyActivity: [],
});
const list = vi.fn<() => Promise<DatasetSummary[]>>();
const getHome = vi.fn<(id: string) => Promise<HomeDto>>();
const articles = vi.fn<() => Promise<Article[]>>();
const importSync = vi.fn();
const start = vi.fn();
const resume = vi.fn();
const next = vi.fn();
const submit = vi.fn();
const finish = vi.fn();
const mistakes = vi.fn();
const speak = vi.fn();
const click = (selector: string) => act(async () => host.querySelector<HTMLButtonElement>(selector)!.click());
const render = () => act(async () => root.render(<I18nProvider><App /></I18nProvider>));

beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
  articles.mockResolvedValue([]);
  start.mockResolvedValue({ totalCount: 0 });
  resume.mockResolvedValue(null);
  finish.mockResolvedValue(undefined);
  mistakes.mockResolvedValue([]);
  mockIPC((command, payload) => {
    const args = payload as { datasetId: string };
    switch (command) {
      case "get_app_info": return { name: "Polarbear Vocab" };
      case "get_settings": return { uiLanguage: "en", uiTheme: "light", speechRatePercent: 100, speechVoice: "female", speechLocale: "en-US" };
      case "take_macos_service_requests":
      case "ensure_automatic_backup": return [];
      case "list_articles": return articles();
      case "get_backup_status": return {};
      case "get_sync_status": return { pendingChangeCount: 0, peerCount: 1 };
      case "plugin:dialog|open": return "/fixture.polarbear-vocab-sync";
      case "import_sync": return importSync();
      case "list_backup_versions": return [{ id: "backup", reason: "preSync", createdAt: "2025-01-01T00:00:00Z", sizeBytes: 1024 }];
      case "get_resumable_session": return resume();
      case "next_question": return next(payload);
      case "submit_answer": return submit(payload);
      case "finish_session": return finish(payload);
      case "list_wrong_words": return mistakes(payload);
      case "speak": return speak(payload);
      case "list_datasets": return list();
      case "get_home": return getHome(args.datasetId);
      case "start_collection": return start(payload);
      default: throw new Error(`Unexpected command: ${command}`);
    }
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  await act(async () => root.unmount());
  root = createRoot(host);
  clearMocks();
  Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

it("enables practice after saving the first word into the selected notebook", async () => {
  let notebook = dataset(NOTEBOOK_DATASET_ID, 0);
  list.mockImplementation(async () => [notebook]);
  getHome.mockImplementation(async () => home(notebook));
  await render();
  expect(host.querySelector<HTMLButtonElement>(".home-hero button")!.disabled).toBe(true);
  notebook = dataset(NOTEBOOK_DATASET_ID, 1);
  await act(async () => emit(VOCABULARY_CHANGED_EVENT));
  expect(host.querySelector<HTMLButtonElement>(".home-hero button")!.disabled).toBe(false);
  await click(".home-hero button");
  await click(".session-setup > button:last-child");
  expect(start).toHaveBeenCalledWith({ spec: { type: "unseen", datasetId: NOTEBOOK_DATASET_ID }, limit: 20 });
});

it("ignores a late home response from a previous selection", async () => {
  const first = dataset("first", 2);
  const second = dataset("second", 5);
  list.mockResolvedValue([first, second]);
  let finish!: (value: HomeDto) => void;
  getHome.mockImplementation(async (id) => id === first.id ? home(first) : new Promise((resolve) => { finish = resolve; }));
  await render();
  await click("nav button:nth-child(3)");
  await click('[data-dataset-id="second"] .dataset-select');
  await click('[data-dataset-id="first"] .dataset-select');
  await act(async () => finish(home(second)));
  await click("nav button:first-child");
  expect(host.querySelector<HTMLSelectElement>(".dataset-picker select")!.value).toBe(first.id);
  await click(".home-hero button");
  await click(".session-setup > button:last-child");
  expect(start).toHaveBeenCalledWith({ spec: { type: "unseen", datasetId: first.id }, limit: 20 });
});

it("preserves the active dataset across delayed catalog responses and refreshes a deleted selection", async () => {
  const first = dataset("first", 2);
  const second = dataset("second", 5);
  list.mockResolvedValue([first, second]);
  getHome.mockImplementation(async (id) => home(id === first.id ? first : second));
  await render();
  let finish!: (value: DatasetSummary[]) => void;
  list.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  list.mockResolvedValue([second]);
  await act(async () => emit(VOCABULARY_CHANGED_EVENT));
  await act(async () => finish([first, second]));
  const picker = host.querySelector<HTMLSelectElement>(".dataset-picker select")!;
  expect(picker.value).toBe(second.id);
  expect(picker.options.length).toBe(1);
});

it("reloads datasets, statistics, articles and backups after sync while keeping both selections", async () => {
  const first = dataset("first", 1);
  let second = dataset("second", 0);
  list.mockImplementation(async () => [first, second]);
  getHome.mockImplementation(async (id) => home(id === first.id ? first : second));
  const article = (id: string, body: string): Article => ({
    id, body, title: id, translatedBody: null, builtin: false, createdAt: 1,
  });
  articles.mockResolvedValue([article("one", "first text"), article("two", "old text")]);
  await render();
  await click("nav button:nth-child(3)");
  await click('[data-dataset-id="second"] .dataset-select');
  await click("nav button:nth-child(4)");
  await click(".article-list__items button:nth-child(2)");
  await click("nav button:last-child");
  importSync.mockImplementation(async () => {
    second = dataset("second", 3);
    articles.mockResolvedValue([article("one", "first text"), article("two", "merged text")]);
    return { alreadyApplied: false, datasetCount: 1, articleCount: 1, reviewEventCount: 0, conflictCount: 0 };
  });
  await click(".sync-panel button:last-child");
  expect(host.querySelector(".backup-version-row")).not.toBeNull();
  expect(host.querySelector(".sync-panel")!.textContent).toContain("Merged 1");
  await click("nav button:first-child");
  expect(host.querySelector<HTMLSelectElement>(".dataset-picker select")!.value).toBe("second");
  expect(host.querySelector(".progress-copy")!.textContent).toContain("3");
  await click("nav button:nth-child(4)");
  expect(host.querySelector(".article-reader h2")!.textContent).toBe("two");
  expect(host.querySelector(".article-body")!.textContent).toBe("merged text");
}, 30_000);

it("keeps retry available after a failed setup load without exposing the previous dataset", async () => {
  const notebook = dataset(NOTEBOOK_DATASET_ID, 1);
  list.mockResolvedValue([notebook]);
  getHome.mockResolvedValue(home(notebook));
  await render();
  getHome.mockRejectedValueOnce(new Error("temporarily unavailable"));
  await click(".home-hero button");
  expect(host.querySelector(".session-setup")).toBeNull();
  await click('[role="alert"] button');
  await click(".loading-panel button");
  expect(host.querySelector(".session-setup h1")!.textContent).toBe(notebook.name);
});

const session = {
  collectionId: "quiz", sessionId: "quiz", datasetId: "first", collectionType: "unseen",
  totalCount: 2, answeredCount: 0, correctCount: 0, wrongCount: 0, newWordCount: 0, wrongSenseUids: [],
};
const question = {
  questionId: "quiz:0", promptZh: "Example", senseUid: "s1", answeredCount: 0, totalCount: 2,
  options: [{ optionId: "s1", senseUid: "s1", lemma: "word" }],
};
const answer = {
  correct: true, wasNew: true, correctSenseUid: "s1", selectedSenseUid: "s1",
  lemma: "word", ipa: "", zhGloss: "meaning", exampleEn: "", exampleZh: "",
};
async function setupPractice() {
  list.mockResolvedValue([dataset("first", 2), dataset("second", 2)]);
  getHome.mockImplementation(async (id) => home(dataset(id, 2)));
  start.mockResolvedValue(session);
  next.mockResolvedValue(question);
  submit.mockResolvedValue(answer);
  await render();
}
async function beginPractice() {
  await setupPractice();
  await click(".home-hero button");
  await click(".session-setup > button:last-child");
}

it("creates just one session when Start is clicked twice while creating it", async () => {
  await setupPractice();
  await click(".home-hero button");
  await act(async () => {
    const button = host.querySelector<HTMLButtonElement>(".session-setup > button:last-child")!;
    button.click();
    button.click();
  });
  expect(start).toHaveBeenCalledOnce();
  expect(next).toHaveBeenCalledOnce();
});

it("closes a newly created session if the user already left setup before its first question arrived", async () => {
  let resolve!: (value: typeof question) => void;
  next.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  await beginPractice();
  await click(".session-setup .pb-back");
  await act(async () => resolve(question));
  expect(host.querySelector(".home-page")).not.toBeNull();
  expect(finish).toHaveBeenCalledWith({ sessionId: session.sessionId });
});

it("waits for an in-flight answer before ending the session and refreshing the dashboard", async () => {
  let resolve!: (value: typeof answer) => void;
  submit.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  await beginPractice();
  await click(".answer-option");
  await click(".study-toolbar button");
  expect(finish).not.toHaveBeenCalled();
  await act(async () => resolve(answer));
  expect(finish).toHaveBeenCalledOnce();
  expect(host.querySelector(".home-page")).not.toBeNull();
  expect(getHome).toHaveBeenCalledTimes(2);
});

it("preserves the current session and allows retry when finishing fails", async () => {
  finish.mockRejectedValueOnce(new Error("storage busy"));
  await beginPractice();
  await click(".study-toolbar button");
  expect(host.querySelector('[role="alert"]')?.textContent).toContain("storage busy");
  expect(host.querySelector(".question-card")).not.toBeNull();
  await click(".study-toolbar button");
  expect(host.querySelector(".home-page")).not.toBeNull();
});

it("shows the accepted answer immediately and lets Space activate a focused pronunciation button", async () => {
  await beginPractice();
  await click(".answer-option");
  expect(host.querySelector(".study-toolbar span")?.textContent).toBe("1 answered");
  const speaker = host.querySelector<HTMLButtonElement>(".speak-title")!;
  await act(async () => {
    speaker.focus();
    speaker.dispatchEvent(new KeyboardEvent("keydown", { code: "Space", key: " ", bubbles: true }));
  });
  expect(next).toHaveBeenCalledOnce();
  expect(host.querySelector(".example")).toBeNull();
});

it("shows the resumed dataset, preserves its totals, and returns to the previously selected dataset", async () => {
  resume.mockResolvedValueOnce({ ...session, datasetId: "second", answeredCount: 1, wrongCount: 1, wrongSenseUids: ["s0"] });
  next.mockResolvedValueOnce({ ...question, answeredCount: 1 }).mockResolvedValueOnce(null);
  await setupPractice();
  await click(".home-hero button:last-child");
  expect(host.querySelector(".study-toolbar button")?.textContent).toContain("second");
  await click(".answer-option");
  await click(".answer-result .pb-button--primary");
  expect([...host.querySelectorAll(".session-summary dd")].map((item) => item.textContent)).toEqual(["2", "1", "1", "1"]);
  await click(".session-summary-actions button:last-child");
  expect(host.querySelector<HTMLSelectElement>(".dataset-picker select")?.value).toBe("first");
});

it("keeps the previous interrupted session available after a different session ends", async () => {
  resume.mockResolvedValue({ ...session, datasetId: "second", collectionId: "other", sessionId: "other" });
  await beginPractice();
  await click(".study-toolbar button");
  expect(host.querySelector(".home-hero")?.textContent).toContain("Resume session");
});

it("returns to the dataset list after cancelling setup or exiting a session opened there", async () => {
  await setupPractice();
  await click("nav button:nth-child(3)");
  await click(".dataset-detail .pb-button--primary");
  await click(".session-setup .pb-back");
  expect(host.querySelector(".datasets-page")).not.toBeNull();
  await click(".dataset-detail .pb-button--primary");
  await click(".session-setup > button:last-child");
  await click(".study-toolbar button");
  expect(host.querySelector(".datasets-page")).not.toBeNull();
});

it("does not reopen Mistakes after a delayed response when the user has navigated away", async () => {
  let resolve!: (value: unknown[]) => void;
  mistakes.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  await setupPractice();
  await click("nav button:nth-child(5)");
  await click("nav button:nth-child(3)");
  await act(async () => resolve([]));
  expect(host.querySelector(".datasets-page")).not.toBeNull();
});

it("keeps the latest mistake filter when an earlier response arrives last", async () => {
  let resolve!: (value: unknown[]) => void;
  await setupPractice();
  await click("nav button:nth-child(5)");
  mistakes.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  await click(".pb-filter-chip:nth-child(2)");
  await click(".pb-filter-chip:nth-child(3)");
  await act(async () => resolve([]));
  expect(host.querySelector('.pb-filter-chip[data-active="true"]')?.textContent).toBe("≥ 3");
});

it("keeps an interrupted session resumable if navigation cancels its question load", async () => {
  let resolve!: (value: typeof question) => void;
  resume.mockResolvedValue(session);
  next.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  await setupPractice();
  await click(".home-hero button:last-child");
  await click("nav button:nth-child(3)");
  await act(async () => resolve(question));
  expect(finish).not.toHaveBeenCalled();
  expect(host.querySelector(".datasets-page")).not.toBeNull();
  await click("nav button:first-child");
  await click(".home-hero button:last-child");
  expect(host.querySelector(".question-card")).not.toBeNull();
});

it("does not end a session when the pending answer fails and can retry the same question", async () => {
  let reject!: (reason: unknown) => void;
  submit.mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  await beginPractice();
  await click(".answer-option");
  await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
  await act(async () => reject(new Error("answer failed")));
  expect(finish).not.toHaveBeenCalled();
  expect(host.querySelector('[role="alert"]')?.textContent).toContain("answer failed");
  await click(".answer-option");
  expect(submit).toHaveBeenCalledTimes(2);
  expect(host.querySelector(".study-toolbar span")?.textContent).toBe("1 answered");
});

it("preserves the summary if loading a mistake retry fails and finishes the original only after a successful retry", async () => {
  await beginPractice();
  submit.mockResolvedValueOnce({ ...answer, correct: false });
  await click(".answer-option");
  next.mockResolvedValueOnce(null);
  await click(".answer-result .pb-button--primary");
  start.mockResolvedValue({ ...session, collectionId: "retry", sessionId: "retry" });
  next.mockRejectedValueOnce(new Error("question unavailable"));
  await click(".session-summary-actions button:first-child");
  expect(finish).toHaveBeenCalledExactlyOnceWith({ sessionId: "retry" });
  expect(host.querySelector(".session-summary")).not.toBeNull();
  await click(".session-summary-actions button:first-child");
  expect(start).toHaveBeenLastCalledWith({ spec: { type: "custom", senseUids: ["s1"] }, limit: undefined });
  expect(finish).toHaveBeenLastCalledWith({ sessionId: "quiz" });
  expect(host.querySelector(".study-toolbar span")?.textContent).toBe("0 answered");
});
