import { useCallback, useEffect, useRef, useState } from "react";
import { subscribeToVocabularyUpdates } from "../features/vocabulary/vocabularyUpdates";
import { NOTEBOOK_DATASET_ID } from "../features/vocabulary/vocabularyCommands";

import { browserAppInfo } from "./branding";
import {
  getAppInfo,
  getHome,
  listDatasets,
  type AppInfo,
  type DatasetSummary,
  type HomeDto,
} from "./commands";

export function useAppData() {
  const [appInfo, setAppInfo] = useState<AppInfo>(browserAppInfo);
  const [error, setError] = useState<string | null>(null);
  const reportError = useCallback((reason: unknown) => setError(String(reason)), []);
  const data = useDatasets(reportError);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let active = true;
    void getAppInfo()
      .then((info) => { if (active) setAppInfo(info); })
      .catch((error: unknown) => { if (active) reportError(error); });
    return () => { active = false; };
  }, [reportError]);

  return { appInfo, ...data, error, reportError, setError };
}

function useDatasets(reportError: (error: unknown) => void) {
  const [datasets, setDatasets] = useState<DatasetSummary[]>([]);
  const [selection, setSelection] = useState({ id: "" });
  const [home, setHome] = useState<HomeDto | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const request = useRef(0);
  const changeDataset = useCallback((id: string) => {
    setSelection({ id });
    setHome(null);
    setLoadFailed(false);
  }, []);
  const refreshDatasets = useCallback(async (preferredId?: string, vocabularyOnly = false) => {
    const revision = ++request.current;
    try {
      const available = await listDatasets();
      if (revision !== request.current) return;
      setDatasets(available);
      setSelection((current) => {
        const id = available.find((item) => item.id === (preferredId ?? current.id))?.id ?? available[0]?.id ?? "";
        if (vocabularyOnly && id === current.id && id !== NOTEBOOK_DATASET_ID) return current;
        return { id };
      });
    } catch (error) {
      if (revision === request.current) {
        setLoadFailed(true);
        reportError(error);
      }
    }
  }, [reportError]);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const update = () => { void refreshDatasets(undefined, true); };
    update();
    const unsubscribe = subscribeToVocabularyUpdates(update, reportError);
    return () => {
      ++request.current;
      unsubscribe();
    };
  }, [refreshDatasets, reportError]);

  useEffect(() => {
    if (!selection.id) return;
    let active = true;
    setLoadFailed(false);
    void getHome(selection.id)
      .then((next) => { if (active) setHome(next); })
      .catch((error: unknown) => {
        if (!active) return;
        setLoadFailed(true);
        reportError(error);
      });
    return () => { active = false; };
  }, [reportError, selection]);

  const selectedDatasetId = selection.id;
  return {
    changeDataset,
    datasets,
    home: home?.dataset.id === selectedDatasetId ? home : null,
    loadFailed,
    refreshDatasets,
    selectedDatasetId,
  };
}
