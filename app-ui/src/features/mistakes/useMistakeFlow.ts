import { useCallback, useEffect, useState } from "react";

import { listWrongWords, type WrongWord } from "../../lib/commands";

export function useMistakeFlow(
  datasetId: string,
  visible: boolean,
  onError: (error: unknown) => void,
  onShow: () => void,
) {
  const [words, setWords] = useState<WrongWord[] | null>(null);
  const [filter, setFilter] = useState({ minimum: 1, lastWrongOnly: false });
  const show = useCallback((minimum: number, lastWrongOnly: boolean) => {
    setWords(null);
    setFilter({ minimum, lastWrongOnly });
    onShow();
  }, [onShow]);

  useEffect(() => {
    if (!visible || !datasetId) return;
    let current = true;
    setWords(null);
    void listWrongWords(datasetId, filter.minimum, filter.lastWrongOnly)
      .then((result) => { if (current) setWords(result); })
      .catch((error: unknown) => {
        if (!current) return;
        setWords([]);
        onError(error);
      });
    return () => { current = false; };
  }, [datasetId, filter, onError, visible]);

  return { filter, show, words };
}
