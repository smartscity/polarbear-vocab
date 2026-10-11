import { invoke } from "@tauri-apps/api/core";
import type { LexiconEntry } from "../../lib/commands";

export const VOCABULARY_CHANGED_EVENT = "vocabulary-changed";

export interface VocabularyItem {
  senseUid: string;
  addedAt: number;
  entry: LexiconEntry | null;
}

export interface VocabularyPage {
  items: VocabularyItem[];
  total: number;
  offset: number;
  pageSize: number;
  hasMore: boolean;
}

export const listMyVocabulary = (offset = 0) => invoke<VocabularyPage>("list_my_vocabulary", { offset });
