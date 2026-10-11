import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { VocabularyItem } from "../features/vocabulary/vocabularyCommands";

export function mockVocabularyNotebook() {
  let items: VocabularyItem[] = [{
    senseUid: "sense-resilient", addedAt: 1788220800000,
    entry: { senseUid: "sense-resilient", lemma: "resilient", ipa: "/rɪˈzɪliənt/", partOfSpeech: "adjective",
      zhGloss: "有韧性的；能迅速恢复的", exampleEn: "Small teams are often surprisingly resilient.",
      datasetNames: [], inMyVocabulary: true, attemptCount: 2, correctCount: 1, wrongCount: 1 },
  }];
  mockIPC((command, payload) => {
    const args = payload as Record<string, unknown> | undefined;
    if (command === "get_settings") return { uiLanguage: "system", uiTheme: "system", speechLocale: "en-US", speechRatePercent: 100, speechVoice: "female" };
    if (command === "list_my_vocabulary") return { items, total: items.length, offset: 0, pageSize: 50, hasMore: false };
    if (command === "remove_from_my_vocabulary") { items = items.filter((item) => item.senseUid !== args?.senseUid); return; }
    if (command === "list_reading_sources") return args?.senseUid ? [{
      id: "source-1", createdAt: "2026-09-01T00:00:00Z",
      capture: { requestId: "capture-1", senseUid: "sense-resilient", selectedText: "resilient",
        sentence: "Small teams are often surprisingly resilient.", title: "English reading", heading: "Small teams", line: 3, filePath: null },
    }] : [];
    if (command === "speak") return;
    throw new Error(`Unexpected notebook fixture command: ${command}`);
  }, { shouldMockEvents: true });
  return () => { clearMocks(); Reflect.deleteProperty(window, "__TAURI_INTERNALS__"); };
}
