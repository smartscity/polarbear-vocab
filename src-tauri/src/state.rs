use polarbear_vocab_application::{ReadingRepository, ReadingService};
use std::sync::Arc;

use polarbear_vocab_application::{
    AppService, ArticleRepository, ArticleService, BackupRepository, BackupService, CsvImportPort,
    DatasetRepository, DatasetService, HomeQueryPort, HomeService, LexiconRepository,
    LexiconService, MistakeQueryPort, MistakeService, SettingsPort, SettingsService, SpeechPort,
    SpeechUseCase, StudyPort, StudyService, SyncRepository, SyncService,
};
use polarbear_vocab_dataset_import::CsvDatasetImporter;
use polarbear_vocab_domain::BuiltinArticle;
use polarbear_vocab_speech::NativeSpeech;
use polarbear_vocab_storage_sqlite::{DatabasePaths, SqliteStore};

pub struct AppRuntime {
    pub reading: ReadingService,
    pub app: AppService,
    pub articles: ArticleService,
    pub backup: BackupService,
    pub home: HomeService,
    pub lexicon: LexiconService,
    pub study: StudyService,
    pub mistakes: MistakeService,
    pub datasets: DatasetService,
    pub settings: SettingsService,
    pub speech: SpeechUseCase,
    pub sync: SyncService,
}

impl AppRuntime {
    pub fn open(
        paths: &DatabasePaths,
        builtin_articles: &[BuiltinArticle],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let store = SqliteStore::open(paths)?;
        store.ensure_builtin_articles(builtin_articles)?;
        let store = Arc::new(store);
        let home_repository: Arc<dyn HomeQueryPort> = store.clone();
        let study_repository: Arc<dyn StudyPort> = store.clone();
        let mistake_repository: Arc<dyn MistakeQueryPort> = store.clone();
        let dataset_repository: Arc<dyn DatasetRepository> = store.clone();
        let settings_repository: Arc<dyn SettingsPort> = store.clone();
        let article_repository: Arc<dyn ArticleRepository> = store.clone();
        let lexicon_repository: Arc<dyn LexiconRepository> = store.clone();
        let reading_repository: Arc<dyn ReadingRepository> = store.clone();
        let backup_repository: Arc<dyn BackupRepository> = store.clone();
        let sync_repository: Arc<dyn SyncRepository> = store.clone();
        let csv_import: Arc<dyn CsvImportPort> = Arc::new(CsvDatasetImporter);
        let speech: Arc<dyn SpeechPort> = Arc::new(NativeSpeech::new()?);
        Ok(Self {
            reading: ReadingService::new(
                reading_repository,
                LexiconService::new(lexicon_repository.clone()),
            ),
            app: AppService::new(),
            articles: ArticleService::new(article_repository),
            backup: BackupService::new(backup_repository),
            home: HomeService::new(home_repository),
            lexicon: LexiconService::new(lexicon_repository),
            study: StudyService::new(study_repository),
            mistakes: MistakeService::new(mistake_repository),
            datasets: DatasetService::new(dataset_repository, csv_import),
            settings: SettingsService::new(settings_repository),
            speech: SpeechUseCase::new(speech),
            sync: SyncService::new(sync_repository),
        })
    }
}
