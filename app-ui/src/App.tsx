import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";

import { DatasetsView } from "./features/datasets/DatasetsView";
import { HomeView } from "./features/home/HomeView";
import { LexiconView } from "./features/lexicon/LexiconView";
import { MacosServicePanel } from "./features/macos/MacosServicePanel";
import { useLexiconSearch } from "./features/lexicon/useLexiconSearch";
import { ListeningView } from "./features/listening/ListeningView";
import { useListeningFlow } from "./features/listening/useListeningFlow";
import { MistakesView } from "./features/mistakes/MistakesView";
import { useMistakeFlow } from "./features/mistakes/useMistakeFlow";
import { SettingsView } from "./features/settings/SettingsView";
import { SessionSetupView } from "./features/study/SessionSetupView";
import { StudyView } from "./features/study/StudyView";
import { useStudyFlow } from "./features/study/useStudyFlow";
import { NOTEBOOK_DATASET_ID } from "./features/vocabulary/vocabularyCommands";
import { AppShell, type NavScreen } from "./layout/AppShell";
import { speak, type CollectionSpec, type DatasetSummary, type HomeDto } from "./lib/commands";
import { useAppData } from "./lib/useAppData";
import { useI18n } from "./lib/i18n";

type Screen = NavScreen | "session" | "study";
type SessionCollection = "unseen" | "mistakes" | "all";

export function App() {
  const { speechLocale, speechRatePercent, speechVoice, t } = useI18n();
  const data = useAppData();
  const [screen, setScreen] = useState<Screen>("home");
  const [sessionCollection, setSessionCollection] = useState<SessionCollection>("unseen");
  const studyReturnScreen = useRef<NavScreen>("home");
  const showMistakesScreen = useCallback(() => setScreen("mistakes"), []);
  const showStudyScreen = useCallback(() => {
    if (screen !== "study" && screen !== "session") studyReturnScreen.current = "home";
    setScreen("study");
  }, [screen]);
  const mistakes = useMistakeFlow(data.selectedDatasetId, screen === "mistakes", data.reportError, showMistakesScreen);
  const listening = useListeningFlow(data.reportError);
  const lexicon = useLexiconSearch(data.reportError);
  const exitStudy = useCallback(async () => {
    setScreen(studyReturnScreen.current);
    if (data.selectedDatasetId) {
      data.changeDataset(data.selectedDatasetId);
    }
  }, [data.changeDataset, data.selectedDatasetId]);
  const study = useStudyFlow({
    collectionEmptyMessage: t("error.collectionEmpty"),
    onError: data.reportError,
    onExit: exitStudy,
    onStart: showStudyScreen,
    speechLocale,
    speechRate: speechRatePercent / 100,
    speechVoice,
  });
  useLayoutEffect(() => study.cancelStart, [screen, data.selectedDatasetId, study.cancelStart]);
  const currentDataset = useMemo(
    () => data.datasets.find((dataset) => dataset.id === data.selectedDatasetId),
    [data.datasets, data.selectedDatasetId],
  );
  const openSession = useCallback((datasetId: string, collection: SessionCollection = "unseen") => {
    if (datasetId !== data.home?.dataset.id || datasetId === NOTEBOOK_DATASET_ID) data.changeDataset(datasetId);
    studyReturnScreen.current = screen === "datasets" ? "datasets" : "home";
    setSessionCollection(collection);
    setScreen("session");
  }, [data.changeDataset, data.home?.dataset.id, screen]);
  const navigate = (destination: NavScreen) => {
    if (destination === "mistakes") void mistakes.show(1, false);
    else setScreen(destination);
  };

  return (
    <AppShell appName={data.appInfo.name} footer="Copyright © 2020-2026 smartscity All rights reserved." onNavigate={navigate} screen={screen}>
      {data.error ? <ErrorBanner message={data.error} onClose={() => data.setError(null)} /> : null}
      <MacosServicePanel onError={data.reportError} />
      <ScreenView
        currentDataset={currentDataset}
        data={data}
        mistakes={mistakes}
        listening={listening}
        lexicon={lexicon}
        screen={screen}
        sessionCollection={sessionCollection}
        study={study}
        onOpenSession={openSession}
        onCancelSession={() => setScreen(studyReturnScreen.current)}
      />
    </AppShell>
  );
}

function ErrorBanner({ message, onClose }: { message: string; onClose: () => void }) {
  const { t } = useI18n();
  return <div className="pb-error-banner" role="alert">{message}<button aria-label={t("common.close")} type="button" onClick={onClose}>×</button></div>;
}

type AppData = ReturnType<typeof useAppData>;
type StudyFlow = ReturnType<typeof useStudyFlow>;
type MistakeFlow = ReturnType<typeof useMistakeFlow>;
type ListeningFlow = ReturnType<typeof useListeningFlow>;
type LexiconSearch = ReturnType<typeof useLexiconSearch>;

interface ScreenViewProps {
  currentDataset?: DatasetSummary;
  data: AppData;
  mistakes: MistakeFlow;
  listening: ListeningFlow;
  lexicon: LexiconSearch;
  screen: Screen;
  sessionCollection: SessionCollection;
  study: StudyFlow;
  onOpenSession: (datasetId: string, collection?: SessionCollection) => void;
  onCancelSession: () => void;
}

function ScreenView(props: ScreenViewProps) {
  const { speechLocale, speechRatePercent, speechVoice, t } = useI18n();
  if (props.screen === "home") {
    return <HomeScreen data={props.data} home={props.data.home} mistakes={props.mistakes} onOpenSession={props.onOpenSession} study={props.study} />;
  }
  if (props.screen === "datasets") {
    return (
      <DatasetsView
        datasets={props.data.datasets}
        onChanged={props.data.refreshDatasets}
        onError={props.data.reportError}
        onSelect={(datasetId) => void props.data.changeDataset(datasetId)}
        onStart={(datasetId) => void props.onOpenSession(datasetId)}
        selectedDatasetId={props.data.selectedDatasetId}
      />
    );
  }
  if (props.screen === "lexicon") {
    return (
      <LexiconView
        busy={props.lexicon.busy}
        onPractice={(senseUid) => void props.study.begin({ type: "custom", senseUids: [senseUid] })}
        onQueryChange={props.lexicon.setQuery}
        onSearch={() => void props.lexicon.search()}
        onSpeak={(text) => void speak(text, speechLocale, speechRatePercent / 100, speechVoice).catch(props.data.reportError)}
        onToggleVocabulary={(entry) => void props.lexicon.toggleVocabulary(entry)}
        query={props.lexicon.query}
        results={props.lexicon.results}
        searched={props.lexicon.searched}
      />
    );
  }
  if (props.screen === "settings") {
    return <SettingsView onError={props.data.reportError} onSyncImported={async () => {
      await Promise.all([props.data.refreshDatasets(), props.listening.refresh()]);
    }} />;
  }
  if (props.screen === "session") {
    if (!props.data.home) return <DatasetLoading data={props.data} />;
    return (
      <SessionSetupView
        home={props.data.home}
        initialCollection={props.sessionCollection}
        onCancel={props.onCancelSession}
        onStart={(spec, limit) => void props.study.begin(spec, limit)}
      />
    );
  }
  if (props.screen === "listening") {
    return (
      <ListeningView
        articles={props.listening.articles}
        onDelete={() => void props.listening.remove()}
        onImport={() => void props.listening.chooseFile()}
        onError={props.data.reportError}
        onPause={() => void props.listening.pause()}
        onPlay={() => void props.listening.play()}
        onRateChange={(rate) => void props.listening.changeRate(rate)}
        onResume={() => void props.listening.resume()}
        onSelect={(articleId) => void props.listening.select(articleId)}
        onStop={() => void props.listening.stop()}
        onTranslate={() => void props.listening.translate()}
        onVoiceChange={(voice) => void props.listening.changeVoice(voice)}
        importPhase={props.listening.importPhase}
        playback={props.listening.playback}
        rate={props.listening.speechRatePercent}
        selected={props.listening.selected}
        translating={props.listening.translating}
        voice={props.listening.speechVoice}
      />
    );
  }
  if (props.screen === "study") {
    const notebook = props.study.collectionType === "my_vocabulary" || props.study.datasetId === NOTEBOOK_DATASET_ID;
    const dataset = props.data.datasets.find((item) => item.id === props.study.datasetId);
    return (
      <StudyView
        complete={props.study.complete}
        onAnswer={props.study.answer}
        onExit={() => void props.study.exit()}
        onNext={() => void props.study.advance()}
        onPracticeMistakes={() => void props.study.practiceMistakes()}
        onSpeak={(text) => void speak(text, speechLocale, speechRatePercent / 100, speechVoice).catch(props.data.reportError)}
        question={props.study.question}
        result={props.study.result}
        summary={props.study.summary}
        title={notebook ? t("vocabulary.title") : dataset?.name ?? t("session.eyebrow")}
      />
    );
  }
  return (
    <MistakesView
      datasetName={props.currentDataset?.name ?? t("mistakes.all")}
      lastWrongOnly={props.mistakes.filter.lastWrongOnly}
      minimum={props.mistakes.filter.minimum}
      onFilter={(minimum, lastWrongOnly) => void props.mistakes.show(minimum, lastWrongOnly)}
      onPractice={() => void props.study.begin(mistakeSpec(props.data.selectedDatasetId, props.mistakes.filter))}
      words={props.mistakes.words}
    />
  );
}

function DatasetLoading({ data }: { data: AppData }) {
  const { t } = useI18n();
  if (data.loadFailed) {
    return <section className="loading-panel">
      <button type="button" onClick={() => { data.setError(null); void data.refreshDatasets(); }}>{t("reading.refresh")}</button>
    </section>;
  }
  const message = "__TAURI_INTERNALS__" in window ? t("error.lexiconLoading") : t("error.desktopOnly");
  return <section className="loading-panel"><h2>{message}</h2></section>;
}

function HomeScreen(props: {
  data: AppData;
  home: HomeDto | null;
  mistakes: MistakeFlow;
  onOpenSession: ScreenViewProps["onOpenSession"];
  study: StudyFlow;
}) {
  if (!props.home) return <DatasetLoading data={props.data} />;
  const datasetId = props.data.selectedDatasetId;
  return (
    <HomeView
      datasets={props.data.datasets}
      home={props.home}
      onContinue={() => void props.onOpenSession(datasetId, "unseen")}
      onDatasetChange={(id) => void props.data.changeDataset(id)}
      onMistakes={(minimum, lastWrongOnly) => void props.mistakes.show(minimum, lastWrongOnly)}
      onPracticeCollection={(type) => void props.study.begin({ type, datasetId })}
      onResume={() => void props.study.resume()}
      resumableCount={props.study.resumableSession ? props.study.resumableSession.totalCount - props.study.resumableSession.answeredCount : undefined}
    />
  );
}

function mistakeSpec(
  datasetId: string,
  filter: { minimum: number; lastWrongOnly: boolean },
): CollectionSpec {
  return filter.lastWrongOnly
    ? { type: "lastWrong", datasetId }
    : { type: "wrong", datasetId, minWrongCount: filter.minimum };
}
