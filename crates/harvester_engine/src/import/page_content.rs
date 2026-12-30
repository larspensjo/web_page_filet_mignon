//! Reading one saved page: its size, encoding, text and quality.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use scraper::Html;

use super::page_metadata::{extract_canonical_url, extract_published_utc, extract_title};
use super::{ImportFailure, ImportFailureStage, ImportedDocument};
use crate::content_extraction::{ExtractionPipeline, ExtractionPolicy};
use crate::content_prep::{
    derive_clean_text, BoilerplatePolicy, ContentPrepConfig, NormalizationPolicy,
};
use crate::decode::decode_html;
use crate::token::WhitespaceTokenCounter;

/// Maximum accepted file size before decode/DOM parse.
pub(super) const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Minimum normalized clean text length in Unicode scalar values.
const MIN_CLEAN_TEXT_CHARS: usize = 200;

pub(super) fn extract_webpage_content(
    path: &Path,
) -> Result<(ImportedDocument, Vec<String>), ImportFailure> {
    // 1. Pre-flight size guard.
    let metadata = fs::metadata(path).map_err(|e| ImportFailure {
        source_path: path.to_path_buf(),
        stage: ImportFailureStage::FileRead,
        reason: format!("cannot read metadata: {e}"),
    })?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(ImportFailure {
            source_path: path.to_path_buf(),
            stage: ImportFailureStage::OversizeRejection,
            reason: format!(
                "file size {} bytes exceeds {MAX_FILE_BYTES} byte limit",
                metadata.len()
            ),
        });
    }

    // 2. Read raw bytes.
    let raw_bytes = fs::read(path).map_err(|e| ImportFailure {
        source_path: path.to_path_buf(),
        stage: ImportFailureStage::FileRead,
        reason: format!("cannot read file: {e}"),
    })?;

    // 3. Decode HTML.
    let decoded = decode_html(&raw_bytes, None).map_err(|e| ImportFailure {
        source_path: path.to_path_buf(),
        stage: ImportFailureStage::Decode,
        reason: format!("decode failure: {e}"),
    })?;
    let html = &decoded.html;
    let encoding = decoded.encoding_label;

    // 4. Extract metadata.
    let doc_tree = Html::parse_document(html);
    let mut warnings: Vec<String> = Vec::new();

    let canonical_url =
        extract_canonical_url(&doc_tree, &raw_bytes).ok_or_else(|| ImportFailure {
            source_path: path.to_path_buf(),
            stage: ImportFailureStage::CanonicalUrlExtraction,
            reason: "canonical URL not recoverable after all fallbacks".to_string(),
        })?;

    let title = extract_title(&doc_tree, &mut warnings);
    let published_utc = extract_published_utc(&doc_tree);

    // 5. Extract article body and convert to markdown.
    let pipeline = ExtractionPipeline::new(ExtractionPolicy::default());
    let extracted_article = pipeline.extract(html, Some(&canonical_url));
    let markdown_body = extracted_article.markdown;

    // 6. Derive clean text and validate quality threshold.
    let config = ContentPrepConfig {
        normalization: NormalizationPolicy::default(),
        boilerplate: BoilerplatePolicy::default(),
        token_counter: Arc::new(WhitespaceTokenCounter),
    };
    let clean = derive_clean_text(&markdown_body, &canonical_url, title.as_deref(), &config);
    let char_count = clean.text().chars().count();
    if char_count < MIN_CLEAN_TEXT_CHARS {
        return Err(ImportFailure {
            source_path: path.to_path_buf(),
            stage: ImportFailureStage::QualityThreshold,
            reason: format!(
                "normalized clean text has {char_count} chars, minimum is {MIN_CLEAN_TEXT_CHARS}"
            ),
        });
    }

    let doc = ImportedDocument {
        canonical_url,
        title,
        encoding,
        fetched_utc: String::new(), // filled by callers
        published_utc,
        markdown_body,
        clean_text: clean.text().to_string(),
        content_hash: clean.content_hash().to_string(),
        warnings: warnings.clone(),
    };

    Ok((doc, warnings))
}
