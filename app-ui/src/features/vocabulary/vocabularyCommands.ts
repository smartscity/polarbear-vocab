import { invoke } from "@tauri-apps/api/core";
import type { LexiconEntry } from "../../lib/commands";

export const NOTEBOOK_DATASET_ID = "polarbear:my-vocabulary";
export const VOCABULARY_CHANGED_EVENT = "vocabulary-changed";

export interface VocabularyItem {
  editableEntry?: EditableVocabularyEntry | null;
  senseUid: string;
  addedAt: number;
  entry: LexiconEntry | null;
}

export interface EditableVocabularyEntry {
  senseUid: string;
  lemma: string;
  partOfSpeech: string;
  quizPromptZh: string;
  glossZh: string;
  ipaUs: string;
  ipaUk: string;
  exampleEn: string;
  exampleZh: string;
}

export const updateVocabularyEntry = (entry: EditableVocabularyEntry) =>
  invoke<void>("update_vocabulary_entry", { entry });

export interface VocabularyPage {
  items: VocabularyItem[];
  total: number;
  offset: number;
  pageSize: number;
  hasMore: boolean;
}

export const listMyVocabulary = (offset = 0) => invoke<VocabularyPage>("list_my_vocabulary", { offset });
