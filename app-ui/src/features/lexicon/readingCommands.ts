import { invoke } from "@tauri-apps/api/core";
import type { LexiconEntry } from "../../lib/commands";

export interface ReadingRecord {
  id: string;
  createdAt: string;
  capture: {
    requestId: string;
    selectedText: string;
    senseUid: string | null;
    sentence: string;
    title: string;
    filePath: string | null;
    heading: string;
    line: number | null;
  };
}

export const lookupReadingWord = (text: string) => invoke<LexiconEntry[]>("lookup_reading_word", { text });
export const importReadingWords = (path: string) => invoke<number>("import_reading_words", { path });
export const listReadingSources = (senseUid: string | null) => invoke<ReadingRecord[]>("list_reading_sources", { senseUid });
export const resolveReadingSource = (id: string, senseUid: string) => invoke<void>("resolve_reading_source", { id, senseUid });
export const openReadingSource = (id: string, senseUid: string | null) => invoke<void>("open_reading_source", { id, senseUid });
