import { useCallback, useEffect, useRef, useState } from "react";

import {
  finishSession,
  getResumableSession,
  nextQuestion,
  speak,
  startCollection,
  submitAnswer,
  type AnswerResult,
  type CollectionSession,
  type CollectionSpec,
  type QuizQuestion,
  type SpeechVoice,
} from "../../lib/commands";

interface StudyFlowOptions {
  collectionEmptyMessage: string;
  onError: (error: unknown) => void;
  onExit: () => Promise<void>;
  onStart: () => void;
  speechLocale: string;
  speechRate: number;
  speechVoice: SpeechVoice;
}

export interface SessionSummary {
  answered: number;
  correct: number;
  wrong: number;
  newWords: number;
}

interface Study {
  session: CollectionSession;
  question: QuizQuestion | null;
  result: AnswerResult | null;
  questionStarted: number;
}

function present(session: CollectionSession, question: QuizQuestion | null): Study {
  return { session, question, result: null, questionStarted: performance.now() };
}

function recordResult(study: Study, result: AnswerResult): Study {
  const session = study.session;
  const wrong = session.wrongSenseUids;
  return {
    ...study,
    result,
    session: {
      ...session,
      answeredCount: session.answeredCount + 1,
      correctCount: session.correctCount + Number(result.correct),
      wrongCount: session.wrongCount + Number(!result.correct),
      newWordCount: session.newWordCount + Number(result.wasNew),
      wrongSenseUids: result.correct || wrong.includes(result.correctSenseUid)
        ? wrong
        : [...wrong, result.correctSenseUid],
    },
  };
}

function useInterruptedSession(active: boolean, onError: StudyFlowOptions["onError"]) {
  const [session, setSession] = useState<CollectionSession | null>(null);
  useEffect(() => {
    setSession(null);
    if (active || !("__TAURI_INTERNALS__" in window)) return;
    let current = true;
    void getResumableSession()
      .then((pending) => { if (current) setSession(pending); })
      .catch((error: unknown) => { if (current) onError(error); });
    return () => { current = false; };
  }, [active, onError]);
  return session;
}

function useSessionStart(options: StudyFlowOptions, setStudy: (next: Study) => void) {
  const launch = useRef<symbol | null>(null);
  const cancelStart = useCallback(() => { launch.current = null; }, []);
  const start = async (load: () => Promise<CollectionSession>, resume: boolean, previous?: string) => {
    if (launch.current) return;
    const token = Symbol();
    launch.current = token;
    let created: string | undefined;
    try {
      const session = await load();
      if (!resume) created = session.sessionId;
      if (launch.current !== token) return;
      const first = session.totalCount ? await nextQuestion(session.collectionId) : null;
      if (launch.current !== token) return;
      if (!first) {
        options.onError(options.collectionEmptyMessage);
        return;
      }
      if (previous) await finishSession(previous);
      if (launch.current !== token) return;
      created = undefined;
      setStudy(present(session, first));
      options.onStart();
    } catch (error) {
      if (launch.current === token) options.onError(error);
    } finally {
      // A cancelled or failed launch must not leave a new, empty session as the latest checkpoint.
      if (created) await finishSession(created).catch(options.onError);
      if (launch.current === token) launch.current = null;
    }
  };
  return { cancelStart, launch, start };
}

function useQuestionActions(study: Study | null, options: StudyFlowOptions, setStudy: (next: Study | null) => void) {
  const pending = useRef<Promise<boolean> | null>(null);
  const exiting = useRef(false);
  const run = async (action: () => Promise<void>) => {
    if (pending.current || exiting.current) return false;
    pending.current = action().then(() => true, (error: unknown) => {
      options.onError(error);
      return false;
    });
    try { return await pending.current; } finally { pending.current = null; }
  };
  const answer = async (optionId: string) => {
    const question = study?.question;
    if (!study || !question || study.result) return false;
    return run(async () => {
      const latency = Math.min(0xffffffff, Math.round(performance.now() - study.questionStarted));
      const result = await submitAnswer(study.session.collectionId, question.questionId, optionId, latency);
      setStudy(recordResult(study, result));
      if (!exiting.current) {
        void speak(result.lemma, options.speechLocale, options.speechRate, options.speechVoice).catch(() => undefined);
      }
    });
  };
  const advance = async () => {
    if (!study?.result) return;
    await run(async () => {
      setStudy(present(study.session, await nextQuestion(study.session.collectionId)));
    });
  };
  const exit = async () => {
    if (!study || exiting.current) return;
    exiting.current = true;
    try {
      if (pending.current && !(await pending.current)) return;
      await finishSession(study.session.sessionId);
      setStudy(null);
      await options.onExit();
    } catch (error) {
      options.onError(error);
    } finally {
      exiting.current = false;
    }
  };
  return { advance, answer, exit, exiting };
}

export function useStudyFlow(options: StudyFlowOptions) {
  const [study, setStudy] = useState<Study | null>(null);
  const resumableSession = useInterruptedSession(!!study, options.onError);
  const { cancelStart, launch, start } = useSessionStart(options, setStudy);
  const { advance, answer, exit, exiting } = useQuestionActions(study, options, setStudy);
  const session = study?.session;
  const begin = (spec: CollectionSpec, limit?: number) =>
    start(() => startCollection(spec, limit), false);
  const resume = async () => {
    if (resumableSession) await start(async () => resumableSession, true);
  };
  const practiceMistakes = async () => {
    if (exiting.current || !session?.wrongSenseUids.length) return;
    const spec: CollectionSpec = { type: "custom", senseUids: session.wrongSenseUids };
    await start(() => startCollection(spec), false, session.sessionId);
  };
  const summary: SessionSummary = {
    answered: session?.answeredCount ?? 0,
    correct: session?.correctCount ?? 0,
    wrong: session?.wrongCount ?? 0,
    newWords: session?.newWordCount ?? 0,
  };
  return {
    advance, answer, begin, cancelStart, practiceMistakes, resumableSession, resume, summary,
    exit: async () => { if (!launch.current) await exit(); },
    datasetId: session?.datasetId,
    collectionType: session?.collectionType,
    complete: study?.question === null,
    question: study?.question ?? null,
    result: study?.result ?? null,
  };
}
