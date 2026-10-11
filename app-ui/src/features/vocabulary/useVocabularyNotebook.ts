import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { removeFromMyVocabulary } from "../../lib/commands";
import { listMyVocabulary, VOCABULARY_CHANGED_EVENT, type VocabularyPage } from "./vocabularyCommands";

export function useVocabularyNotebook() {
  const [page, setPage] = useState<VocabularyPage | null>(null);
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const offset = useRef(0);
  const request = useRef(0);
  const mounted = useRef(false);
  const mutation = useRef(false);

  const refresh = useCallback(async (nextOffset = offset.current) => {
    const revision = ++request.current;
    setBusy(true);
    setFailed(false);
    try {
      const result = await listMyVocabulary(nextOffset);
      if (!mounted.current || revision !== request.current) return;
      offset.current = result.offset;
      setPage(result);
    } catch {
      if (mounted.current && revision === request.current) setFailed(true);
    } finally {
      if (mounted.current && revision === request.current) setBusy(false);
    }
  }, []);

  useEffect(() => {
    mounted.current = true;
    const update = () => { void refresh(); };
    const visible = () => { if (document.visibilityState === "visible") update(); };
    update();
    window.addEventListener("focus", update);
    document.addEventListener("visibilitychange", visible);
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if ("__TAURI_INTERNALS__" in window) {
      void listen(VOCABULARY_CHANGED_EVENT, update).then((stop) => {
        if (disposed) stop(); else unlisten = stop;
      }).catch(() => { /* Focus and explicit refresh remain available if event setup fails. */ });
    }
    return () => {
      mounted.current = false;
      disposed = true;
      ++request.current;
      unlisten?.();
      window.removeEventListener("focus", update);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [refresh]);

  const remove = useCallback(async (senseUid: string) => {
    if (mutation.current) return;
    mutation.current = true;
    setRemoving(senseUid);
    setFailed(false);
    try {
      await removeFromMyVocabulary(senseUid);
      if (mounted.current) await refresh();
    } catch {
      if (mounted.current) setFailed(true);
    } finally {
      mutation.current = false;
      if (mounted.current) setRemoving(null);
    }
  }, [refresh]);

  return { page, busy, failed, removing, refresh, remove };
}
