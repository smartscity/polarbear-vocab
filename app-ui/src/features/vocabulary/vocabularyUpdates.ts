import { listen } from "@tauri-apps/api/event";
import { VOCABULARY_CHANGED_EVENT } from "./vocabularyCommands";

export function subscribeToVocabularyUpdates(refresh: () => void, onError?: (error: unknown) => void) {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  const update = () => { if (!disposed) refresh(); };
  const visible = () => { if (document.visibilityState === "visible") update(); };
  window.addEventListener("focus", update);
  document.addEventListener("visibilitychange", visible);
  if ("__TAURI_INTERNALS__" in window) {
    void listen(VOCABULARY_CHANGED_EVENT, update).then((stop) => {
      if (disposed) stop(); else unlisten = stop;
    }).catch((error: unknown) => { if (!disposed) onError?.(error); });
  }
  return () => {
    disposed = true;
    unlisten?.();
    window.removeEventListener("focus", update);
    document.removeEventListener("visibilitychange", visible);
  };
}
