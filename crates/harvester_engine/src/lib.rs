//! Harvester engine: IO pipeline and effect execution.
mod archive_url;
mod blocker_page;
mod brave_poll;
mod brave_search_log;
mod brave_seen_set;
pub mod briefing;
pub mod content_extraction;
pub mod content_prep;
mod convert;
mod corpus_manifest;
mod decode;
mod domain;
mod engine;
mod export;
mod extract;
mod fetch;
mod fetch_outcome;
mod filename;
mod frontmatter;
pub mod import;
mod links;
pub mod llm;
mod path_policy;
mod persist;
mod quota;
mod rss_parse;
mod rss_seen_set;
pub mod since_filter;
mod source_config;
mod source_poll;
mod text_safety;
mod token;
mod types;
mod url_policy;

pub use archive_url::archive_url_key;
pub use brave_poll::{parse_brave_news_response, BraveNewsItem, BravePollError};
pub use brave_search_log::{
    brave_skip_reason, BraveSearchLog, BRAVE_MIN_SEARCH_INTERVAL_HOURS, BRAVE_MONTHLY_LIMIT,
    BRAVE_TRIAL_MONTHLY_LIMIT,
};
pub use brave_seen_set::{normalize_url_for_dedupe, BraveSeenSet};
pub use briefing::{
    scan_archive_article_metadata, scan_archive_window_metadata, summary_preparation_budget,
    ArchiveArticleMeta, ArchiveReadHints, ArticleScanProgress, CorpusScanIndex, CorpusScanStats,
    HeldArticle, LoadedArticle, TriageArticleDelta, TriageLoadEntry, WindowArticle,
};
pub use convert::{Converter, Html2MdConverter};
pub use corpus_manifest::{
    build_corpus_manifest, write_corpus_manifest, CORPUS_MANIFEST_FILENAME, CORPUS_SCHEMA_VERSION,
};
pub use decode::{decode_html, DecodeError, DecodedHtml};
pub use domain::registrable_domain;
pub use engine::{EngineConfig, EngineHandle};
pub use export::{
    build_triage_archive, build_triage_archive_with, format_archive_timestamp,
    is_safe_archive_basename, prepare_triage_archive_with, ArchiveDocAnnotations,
    ArchiveFoldReason, ArchiveFoldReport, ArchiveFoldedArticle, ArchiveReadProgress, ArchiveTarget,
    ArchiveWindow, ExportError, ExportSummary, MorningMembership, PreparedArchive,
    MAX_FALLBACK_BODY_CHARS,
};
pub use extract::{ExtractedContent, Extractor, ReadabilityLikeExtractor};
pub use fetch::{FetchSettings, Fetcher, ProgressSink, ReqwestFetcher, RetrySettings};
pub use fetch_outcome::{classify_failure, classify_fetch_outcome, FetchOutcomeClass};
pub use filename::{
    deterministic_filename, import_filename_base, resolve_non_overwriting_filename,
};
pub use frontmatter::{
    build_imported_markdown_document, build_markdown_document, parse_frontmatter,
    unescape_yaml_value, FrontmatterFields, ImportedFrontmatterFields,
};
pub use import::{
    import_saved_webpages, import_single_saved_webpage, scan_saved_webpage_dir, ImportFailure,
    ImportFailureStage, ImportOptions, ImportReport, ImportedArchiveRef, ImportedDocument,
    SavedWebpageFile, SavedWebpageScanResult,
};
pub use links::{ConversionOutput, ExtractedLink, LinkExtractingConverter, LinkKind};
pub use path_policy::is_confined_to;
pub use persist::{
    atomic_temp_prefix, ensure_output_dir, replace_atomic_file, stage_atomic_file,
    AtomicFileWriter, PersistError,
};
pub use quota::{QuotaTracker, RunQuotas};
pub use source_config::{
    BraveNewsSourceConfig, SourceConfig, SourceId, SourceIdError, SourceKind, SourceRegistry,
    SourceRegistryValidationError, SourceType, DEFAULT_FEED_MAX_AGE_DAYS,
};
pub use source_poll::{
    poll_curated_source, poll_file_source, poll_rss_source, validate_source_file_path, LinkOffer,
    OfferedLink, SourcePollError, SourcePollResult,
};
pub use text_safety::truncate_to_char_boundary;
pub use token::{TokenCounter, WhitespaceTokenCounter};
pub use types::{
    EngineEvent, FailureKind, FetchError, FetchMetadata, FetchOutput, JobId, JobOutcome,
    JobProgress, JobTiming, Stage,
};
pub use url_policy::{UrlPolicy, UrlPolicyViolation};

pub use rss_parse::{parse_feed_content, FeedEntry, FeedParseError, RssPollItem};
pub use rss_seen_set::{FeedPollRules, FeedSelection, RssSeenSet};

pub use content_extraction::{
    BlockDropCounts, CandidateKind, ExtractedArticle, ExtractionDiagnostics, ExtractionOutcome,
    ExtractionPipeline, ExtractionPolicy,
};

pub use content_prep::{
    compute_prompt_overhead, derive_clean_text, truncate_to_budget, BoilerplatePolicy,
    BoilerplateResult, CleanText, CleanTextReport, ContentBudget, ContentPrepConfig,
    NormalizationPolicy, PreparedCollection, PreparedInput, TruncationBoundary,
    NONCE_OVERHEAD_BYTES, TRUNCATION_MARKER,
};
