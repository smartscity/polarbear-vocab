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
const click = (selector: string) => act(async () => host.querySelector<HTMLButtonElement>(selector)!.click());
const render = () => act(async () => root.render(<I18nProvider><App /></I18nProvider>));

beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
  articles.mockResolvedValue([]);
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
      case "get_resumable_session": return null;
      case "list_datasets": return list();
      case "get_home": return getHome(args.datasetId);
      case "start_collection": start(payload); return { totalCount: 0 };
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
