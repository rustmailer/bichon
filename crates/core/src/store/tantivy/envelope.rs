//
// Copyright (c) 2025 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Bound,
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::Duration,
};

use crate::{
    account::{access::ViewScopeGroup, migration::AccountModel, stats::AccountStats},
    backup::gate::{BACKUP_ACQUIRE_TIMEOUT, WRITE_GATE},
    common::{paginated::DataPage, signal::SIGNAL_MANAGER},
    dashboard::{DashboardStats, Group, LargestEmail, TimeBucket},
    error::{code::ErrorCode, BichonResult},
    ext::timestamp::LeafRecord,
    message::{
        search::{EmailSearchFilter, SortBy},
        tags::{TagCount, TagsRequest},
    },
    raise_error,
    settings::dir::DATA_DIR_MANAGER,
    store::{
        blob::BLOB_MANAGER,
        envelope::Envelope,
        tantivy::{
            attachment::ATTACHMENT_MANAGER,
            dedup_cache::DEDUP_CACHE,
            fatal_commit,
            fields::{
                F_ACCOUNT_ID, F_DATE, F_FROM, F_ID, F_INGEST_AT, F_INTERNAL_DATE,
                F_REGULAR_ATTACHMENT_COUNT, F_SIZE, F_TAGS, F_THREAD_ID, F_UID,
            },
            model::{extract_contacts, merge_contact, EnvelopeWithAttachments},
            schema::SchemaTools,
            tokenizers::{
                any_term_parser, parse_user_query, text_parser, tri_analyzer, word_or_tri,
                word_or_tri_any, EuroTokenizer,
            },
            WriterSlot,
        },
    },
    utc_now,
    utils::html::extract_text,
};

use chrono::Utc;
use mail_parser::MessageParser;
use serde_json::json;
use tantivy::{
    aggregation::{
        agg_req::Aggregations,
        agg_result::{
            AggregationResult, AggregationResults, BucketEntries, BucketResult, MetricResult,
        },
        AggregationCollector, Key,
    },
    collector::{Count, DocSetCollector, FacetCollector, TopDocs},
    indexer::{LogMergePolicy, UserOperation},
    query::{
        AllQuery, BooleanQuery, EmptyQuery, ExistsQuery, Occur, Query, RangeQuery, RegexQuery,
        TermQuery,
    },
    schema::{Field, IndexRecordOption, Value},
    DocAddress, Index, IndexReader, IndexWriter, Order, TantivyDocument, Term,
};
use tantivy::{schema::Facet, Searcher};
use tokio::{
    sync::{mpsc, oneshot, Mutex},
    task::{self, JoinHandle},
};
use tracing::{info, warn};

pub static ENVELOPE_MANAGER: LazyLock<IndexManager> = LazyLock::new(IndexManager::new);

/// Query matching envelopes belonging to `accounts`.
///
/// `None` matches every account; `Some(empty)` matches nothing; `Some(ids)`
/// matches documents whose account id is in the set. One definition so every
/// scoped aggregate (dashboard top lists, totals) applies the same rule.
fn account_scope_query(accounts: &Option<HashSet<u64>>) -> Box<dyn Query> {
    match accounts {
        Some(ids) if !ids.is_empty() => {
            let mut subqueries = Vec::with_capacity(ids.len());
            for &id in ids {
                let term = Term::from_field_u64(SchemaTools::email_fields().f_account_id, id);
                subqueries.push((
                    Occur::Should,
                    Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                ));
            }
            Box::new(BooleanQuery::new(subqueries))
        }
        Some(_) => Box::new(EmptyQuery),
        None => Box::new(AllQuery),
    }
}

/// Lightweight snapshot of a single envelope, used as the local side of
/// the gap-fill diff without materializing full `Envelope` structs.
///
/// Loads every document of the mailbox into memory at once — the caller
/// must not use this for mailboxes too large to hold in a full in-memory
/// pass. Documents without a message-id are excluded by
/// `get_envelope_snapshots_for_mailbox` since the diff relies on
/// message-id / fingerprint matching.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EnvelopeSnapshot {
    pub message_id: String,
    pub uid: u64,
    pub size: u64,
    /// Epoch millis (internal date).
    pub internal_date: i64,
    //pub subject: String,
}

/// The source-side identity of one archived message, read right before a
/// delete so the tombstone store can remember it. `uid` is the IMAP UID on
/// the source mailbox (0 for messages that never came from IMAP).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceRef {
    pub envelope_id: String,
    pub mailbox_id: u64,
    pub uid: u32,
    /// RFC 5322 Date header, epoch millis (0 = unknown).
    pub date: i64,
    /// IMAP INTERNALDATE / import time, epoch millis (0 = unknown).
    pub internal_date: i64,
}

/// One message removed by the retention sweep, captured before the index
/// document disappears so the purge can be audited and tombstoned.
#[derive(Clone, Debug, Default)]
pub struct RetentionDeletedRow {
    pub envelope_id: String,
    pub mailbox_id: u64,
    pub uid: u32,
    pub date: i64,
    pub internal_date: i64,
}

/// What one retention purge removed.
#[derive(Clone, Debug, Default)]
pub struct RetentionPurge {
    pub purged: u64,
    pub rows: Vec<RetentionDeletedRow>,
}

/// The local proof a cleanup candidate is built from: both the Message-ID and
/// the content hash are needed to prove the archived copy before moving the
/// source message. Documents missing either are never candidates.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CleanupCandidate {
    /// Envelope id, used to reassemble attachment-stripped EML before hashing.
    pub envelope_id: String,
    pub message_id: String,
    /// Display subject from the index. Only used to name the message in run
    /// reports; it never takes part in verification.
    pub subject: String,
    pub content_hash: String,
    pub uid: u32,
    pub size: u64,
    /// RFC 5322 Date header (epoch millis; 0 when absent).
    pub date: i64,
    /// IMAP INTERNALDATE (epoch millis; 0 when absent).
    pub internal_date: i64,
    /// Epoch millis when Bichon archived the message.
    pub ingest_at: i64,
}

pub struct IndexManager {
    index: Arc<Index>,
    index_writer: Arc<Mutex<WriterSlot>>,
    sender: mpsc::Sender<TantivyDocument>,
    /// One-shot ack channel used by `prepare_for_backup` to force the writer
    /// loop to commit everything queued and wait for merges before replying.
    flush_tx: mpsc::Sender<oneshot::Sender<()>>,
    reader: IndexReader,
    handle: Mutex<Option<JoinHandle<()>>>,
}

    /// Whether a document may still become a cleanup candidate.
///
/// `cleanup_moved` marks a message source-mailbox cleanup already moved into
/// `bichon_auto_created_trash`. Excluding it is what stops a run from spending
/// its per-run cap re-offering the same (oldest) messages forever.
///
/// A document without the field — an index written before it existed, or a
/// reindex that deliberately resets it — reads as "not moved". Hiding it
/// instead would silently drop mail from cleanup.
fn is_cleanup_candidate_doc(doc: &TantivyDocument) -> bool {
    !doc.get_all(SchemaTools::email_fields().f_cleanup_moved)
        .any(|value| value.as_bool().unwrap_or(false))
}

impl IndexManager {
    pub(crate) fn index_writer(&self) -> &Arc<Mutex<WriterSlot>> {
        &self.index_writer
    }

    pub fn create_reader(&self) -> BichonResult<IndexReader> {
        self.index
            .reader()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))
    }

    pub async fn shutdown(&self) {
        let mut guard = self.handle.lock().await;
        if let Some(handle) = guard.take() {
            let _ = handle.await;
        }
    }
    /// Creates the envelope index writer with Bichon's merge policy. Used at
    /// startup and again after a backup flush consumes the writer while waiting
    /// for in-flight merges to drain.
    fn create_index_writer(index: &Index) -> BichonResult<IndexWriter> {
        let mut merge_policy = LogMergePolicy::default();
        merge_policy.set_min_num_segments(25);
        merge_policy.set_min_layer_size(10_000);
        merge_policy.set_max_docs_before_merge(100_000);

        let index_writer = index.writer_with_num_threads(4, 67_108_864).map_err(|e| {
            raise_error!(
                format!("Failed to create IndexWriter: {e:#?}"),
                ErrorCode::InternalError
            )
        })?;
        index_writer.set_merge_policy(Box::new(merge_policy));
        Ok(index_writer)
    }

    pub fn new() -> Self {
        let index = Arc::new(Self::open_or_create_index(&DATA_DIR_MANAGER.envelope_dir));
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let index_writer = Self::create_index_writer(&index).unwrap_or_else(|e| {
            panic!(
                "Failed to create IndexWriter with 4 threads and 64MB buffer for {:?}: {}",
                &DATA_DIR_MANAGER.envelope_dir, e
            )
        });
        let index_writer = Arc::new(Mutex::new(WriterSlot::new(index_writer)));
        let reader = index.reader().unwrap_or_else(|e| {
            panic!(
                "Failed to create IndexReader for {:?}: {}",
                &DATA_DIR_MANAGER.envelope_dir, e
            )
        });

        let (sender, mut receiver) = mpsc::channel::<TantivyDocument>(100);
        let (flush_tx, mut flush_rx) = mpsc::channel::<oneshot::Sender<()>>(4);

        let writer = index_writer.clone();
        let index_bg = Arc::clone(&index);
        let handler = task::spawn(async move {
            let mut shutdown = SIGNAL_MANAGER.subscribe();
            let mut commit_interval = tokio::time::interval(Duration::from_secs(60));
            let mut pending_count = 0;
            let commit_threshold = 1000;
            loop {
                tokio::select! {
                    flush = flush_rx.recv() => {
                        match flush {
                            Some(done) => {
                                let mut writer = writer.lock().await;
                                // Drain any queued-but-not-yet-added docs so the
                                // commit below includes everything sent before
                                // the flush request.
                                let mut added = 0;
                                while let Ok(next_doc) = receiver.try_recv() {
                                    match writer.add_document(next_doc) {
                                        Ok(_) => added += 1,
                                        Err(e) => {
                                            eprintln!("[ERROR] Failed to add document: {e:?}");
                                            tracing::error!("Tantivy: Failed to add document: {e:?}");
                                        }
                                    }
                                }
                                pending_count += added;
                                if pending_count > 0 {
                                    tracing::info!(
                                        "Tantivy: backup flush committing {} docs",
                                        pending_count
                                    );
                                    tokio::task::block_in_place(|| fatal_commit(&mut writer));
                                    pending_count = 0;
                                    commit_interval.reset();
                                }
                                // Deterministically drain every in-flight merge so
                                // no segment file changes while the backup copies
                                // the index. `wait_merging_threads` takes ownership
                                // of the writer, so take it out of the slot and
                                // install a fresh writer once merges have drained.
                                // The write gate is paused and we hold the writer
                                // lock, so no other code path can observe the slot
                                // as empty.
                                let writer_owned = writer.take();
                                if let Err(e) = tokio::task::block_in_place(|| {
                                    writer_owned.wait_merging_threads()
                                }) {
                                    // Index is still consistent (all commits are
                                    // durable); a failed merge only means segments
                                    // were not re-packed.
                                    tracing::error!(
                                        "Tantivy: wait_merging_threads failed, index stays consistent: {e:#?}"
                                    );
                                }
                                let fresh = loop {
                                    match IndexManager::create_index_writer(&index_bg) {
                                        Ok(w) => break w,
                                        Err(e) => {
                                            tracing::error!(
                                                "Tantivy: failed to recreate index writer after backup flush: {e:#?}; retrying"
                                            );
                                            tokio::time::sleep(Duration::from_millis(500)).await;
                                        }
                                    }
                                };
                                writer.put(fresh);
                                let _ = done.send(());
                            }
                            None => {
                                tracing::info!("Tantivy: flush channel closed.");
                            }
                        }
                    }
                    maybe_msg = receiver.recv() => {
                        match maybe_msg {
                            Some(doc) => {
                                let mut writer = writer.lock().await;
                                let mut batch_count = 0;
                                match writer.add_document(doc) {
                                    Ok(_) => {
                                        batch_count += 1;
                                    }
                                    Err(e) => {
                                        eprintln!("[ERROR] Failed to add document: {e:?}");
                                        tracing::error!("Tantivy: Failed to add document: {e:?}");
                                    }
                                }
                                while let Ok(next_doc) = receiver.try_recv() {
                                    match writer.add_document(next_doc) {
                                        Ok(_) => batch_count += 1,
                                        Err(e) => {
                                            eprintln!("[ERROR] Failed to add document: {e:?}");
                                            tracing::error!("Tantivy: Failed to add document: {e:?}");
                                        }
                                    }
                                }
                                if batch_count > 0 {
                                    pending_count += batch_count;
                                }
                                if pending_count >= commit_threshold {
                                    tracing::info!(
                                        "Tantivy: Reached threshold ({} docs), committing...",
                                        pending_count
                                    );
                                    tokio::task::block_in_place(|| fatal_commit(&mut writer));
                                    tracing::debug!(
                                        "Tantivy: committed {} docs, pending reset to 0",
                                        pending_count
                                    );
                                    pending_count = 0;
                                    commit_interval.reset();
                                }
                            }
                            None => {
                                tracing::info!("Tantivy: Receiver closed. Finalizing...");
                                if pending_count > 0 {
                                    let mut writer = writer.lock().await;
                                    tokio::task::block_in_place(|| fatal_commit(&mut writer));
                                }
                                break;
                            },
                        }
                    }
                    _ = commit_interval.tick() => {
                        if pending_count > 0 {
                            let mut writer = writer.lock().await;
                            tracing::debug!(
                                "Tantivy: periodic commit ({} docs pending)",
                                pending_count
                            );
                            tokio::task::block_in_place(|| fatal_commit(&mut writer));
                            pending_count = 0;
                        }
                    }
                    _ = shutdown.recv() => {
                        tracing::info!("Tantivy: Shutdown signal received. Performing final commit...");
                        if pending_count > 0 {
                            let mut writer = writer.lock().await;
                            tokio::task::block_in_place(|| fatal_commit(&mut writer));
                        }
                        tracing::info!("Tantivy: Shutdown cleanup complete.");
                        break;
                    }
                }
            }
        });
        Self {
            index,
            index_writer,
            sender,
            flush_tx,
            reader,
            handle: Mutex::new(Some(handler)),
        }
    }

    /// Commit every queued document and wait for in-progress merges to finish,
    /// leaving the index directory in a copy-safe state. Called by the backup
    /// manager inside a write window (nothing is queued while we wait, but
    /// anything sent just before the window closed is still flushed here).
    pub async fn prepare_for_backup(&self) -> BichonResult<()> {
        let (done_tx, done_rx) = oneshot::channel();
        self.flush_tx
            .send(done_tx)
            .await
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        done_rx
            .await
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))
    }

    pub async fn queue(&self, doc: TantivyDocument) {
        if let Err(e) = self.sender.send(doc).await {
            tracing::warn!(error = %e, "Failed to queue document into Tantivy writer channel");
        }
    }

    fn open_or_create_index(index_dir: &PathBuf) -> Index {
        let need_create = !index_dir.exists()
            || index_dir
                .read_dir()
                .map(|mut d| d.next().is_none())
                .unwrap_or(true);
        if need_create {
            info!(
                "Email index not found or empty, creating new index at {}",
                index_dir.display()
            );
            std::fs::create_dir_all(&index_dir).unwrap_or_else(|e| {
                panic!("Failed to create index directory {:?}: {}", index_dir, e)
            });
            let index = Index::create_in_dir(&index_dir, SchemaTools::email_schema())
                .unwrap_or_else(|e| panic!("Failed to create index in {:?}: {}", index_dir, e));
            // Fresh installs get stamped with the current index format version.
            // The open branch never writes — this keeps an old index from being
            // silently upgraded in place.
            if let Err(e) = crate::store::tantivy::format::write_index_format_version(index_dir) {
                tracing::warn!(error = %e, "failed to write INDEX_FORMAT marker for {:?}", index_dir);
            }
            index
        } else {
            info!("Opening existing email index at {}", index_dir.display());
            // Self-heal a marker lost to a crash between creating the index and
            // stamping it. Only an index whose schema already carries the trigram
            // sibling field is stamped; a legacy index never is, so it still hits
            // the reindex gate.
            if crate::store::tantivy::format::heal_index_format_marker(index_dir) {
                tracing::warn!(dir = ?index_dir, "restored a missing INDEX_FORMAT marker");
            }
            Self::open(&index_dir)
        }
    }

    fn open(index_dir: &PathBuf) -> Index {
        Index::open_in_dir(index_dir)
            .unwrap_or_else(|e| panic!("Failed to open index in {:?}: {}", index_dir, e))
    }

    fn account_query(&self, account_id: u64) -> Box<TermQuery> {
        let account_term =
            Term::from_field_u64(SchemaTools::email_fields().f_account_id, account_id);
        Box::new(TermQuery::new(account_term, IndexRecordOption::Basic))
    }

    pub(crate) fn mailbox_query(&self, account_id: u64, mailbox_id: u64) -> Box<dyn Query> {
        let account_query = TermQuery::new(
            Term::from_field_u64(SchemaTools::email_fields().f_account_id, account_id),
            IndexRecordOption::Basic,
        );
        let mailbox_query = TermQuery::new(
            Term::from_field_u64(SchemaTools::email_fields().f_mailbox_id, mailbox_id),
            IndexRecordOption::Basic,
        );
        let boolean_query = BooleanQuery::new(vec![
            (Occur::Must, Box::new(account_query)),
            (Occur::Must, Box::new(mailbox_query)),
        ]);
        Box::new(boolean_query)
    }

    /// Return all Message-IDs stored in Tantivy for a given mailbox.
    /// Prefer `mailbox_contains_message_id` for existence checks on large
    /// mailboxes — this method loads everything into a HashSet.
    pub fn get_message_ids_for_mailbox(
        &self,
        account_id: u64,
        mailbox_id: u64,
    ) -> BichonResult<HashSet<String>> {
        let query = self.mailbox_query(account_id, mailbox_id);
        let fields = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;

        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut result = HashSet::new();
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

            if let Some(v) = doc.get_first(fields.f_message_id) {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() {
                        result.insert(s.to_string());
                    }
                }
            }
        }
        Ok(result)
    }

    /// Returns lightweight snapshots of every envelope stored for a mailbox:
    /// message-id, uid, size, internal date (epoch millis), subject.
    /// Used by gap-fill to compute the local side of the diff without
    /// materializing full `Envelope` structs.
    pub fn get_envelope_snapshots_for_mailbox(
        &self,
        account_id: u64,
        mailbox_id: u64,
    ) -> BichonResult<Vec<EnvelopeSnapshot>> {
        let query = self.mailbox_query(account_id, mailbox_id);
        let fields = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;

        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut snapshots = Vec::with_capacity(docs.len());
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let message_id = doc
                .get_first(fields.f_message_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            // Skip documents without a message-id: they are useless for
            // gap-fill (the diff matches on message-id / fingerprint) and
            // would otherwise surface as spurious "missing" entries in the
            // difference set. Other fields keep their fallback defaults.
            if message_id.is_empty() {
                continue;
            }
            let uid = doc
                .get_first(fields.f_uid)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let size = doc
                .get_first(fields.f_size)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let internal_date = doc
                .get_first(fields.f_internal_date)
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            // let subject = doc
            //     .get_first(fields.f_subject)
            //     .and_then(|v| v.as_str())
            //     .unwrap_or("")
            //     .to_string();
            snapshots.push(EnvelopeSnapshot {
                message_id,
                uid,
                size,
                internal_date,
                //subject,
            });
        }
        Ok(snapshots)
    }

    /// Enumerate every envelope id matching the filter, paired with its source
    /// account. Used by the asynchronous batch-delete worker: it deliberately
    /// does not materialize `Envelope` values, whose converter looks up the
    /// account and mailbox rows for every hit.
    pub fn search_ids(
        &self,
        scope: Option<Vec<ViewScopeGroup>>,
        filter: EmailSearchFilter,
    ) -> BichonResult<Vec<(u64, String)>> {
        crate::store::tantivy::catch_search_panic("message search", || {
            self.search_ids_inner(scope, filter)
        })
    }

    fn search_ids_inner(
        &self,
        scope: Option<Vec<ViewScopeGroup>>,
        mut filter: EmailSearchFilter,
    ) -> BichonResult<Vec<(u64, String)>> {
        if scope.is_some() {
            // Same rule as `search_scoped`: the scope already encodes the
            // account constraint, and a view id here would match nothing.
            filter.account_ids = None;
        }
        let query = self.filter_query(scope.as_deref(), filter)?;
        let searcher = self.create_searcher()?;
        let fields = SchemaTools::email_fields();
        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut out = Vec::with_capacity(docs.len());
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let account_id = doc
                .get_first(fields.f_account_id)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let envelope_id = doc
                .get_first(fields.f_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if account_id != 0 && !envelope_id.is_empty() {
                out.push((account_id, envelope_id));
            }
        }
        Ok(out)
    }

    /// Source identities for a batch of envelope ids inside one account.
    ///
    /// One query for the whole batch: the delete path already runs per-id
    /// index work, and one term per id is cheaper than a query per id.
    pub fn get_source_refs(
        &self,
        account_id: u64,
        ids: &[String],
    ) -> BichonResult<Vec<SourceRef>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let fields = SchemaTools::email_fields();
        let id_queries: Vec<(Occur, Box<dyn Query>)> = ids
            .iter()
            .map(|id| {
                (
                    Occur::Should,
                    Box::new(TermQuery::new(
                        Term::from_field_text(fields.f_id, id),
                        IndexRecordOption::Basic,
                    )) as Box<dyn Query>,
                )
            })
            .collect();
        let account_query = TermQuery::new(
            Term::from_field_u64(fields.f_account_id, account_id),
            IndexRecordOption::Basic,
        );
        let query = BooleanQuery::new(vec![
            (Occur::Must, Box::new(account_query) as Box<dyn Query>),
            (Occur::Must, Box::new(BooleanQuery::new(id_queries))),
        ]);

        let searcher = self.create_searcher()?;
        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut out = Vec::with_capacity(docs.len());
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let envelope_id = doc
                .get_first(fields.f_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if envelope_id.is_empty() {
                continue;
            }
            out.push(SourceRef {
                envelope_id,
                mailbox_id: doc
                    .get_first(fields.f_mailbox_id)
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                uid: doc
                    .get_first(fields.f_uid)
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                date: doc
                    .get_first(fields.f_date)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                internal_date: doc
                    .get_first(fields.f_internal_date)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
            });
        }
        Ok(out)
    }

    /// Messages among `ids` whose effective date is still inside the
    /// minimum-retention window. A message with no usable timestamp at all is
    /// treated as locked: without a date there is no proof it is old enough.
    pub fn min_retention_locked_ids(
        &self,
        account_id: u64,
        ids: &[String],
        cutoff_ms: i64,
    ) -> BichonResult<Vec<String>> {
        let refs = self.get_source_refs(account_id, ids)?;
        Ok(refs
            .into_iter()
            .filter(|r| {
                crate::retention::effective_date_ms(r.date, r.internal_date)
                    .is_none_or(|date| date >= cutoff_ms)
            })
            .map(|r| r.envelope_id)
            .collect())
    }

/// Everything the source-mailbox cleanup needs about one archived message.
    pub fn get_cleanup_candidates(
        &self,
        account_id: u64,
        mailbox_id: u64,
    ) -> BichonResult<Vec<CleanupCandidate>> {
        let query = self.mailbox_query(account_id, mailbox_id);
        let fields = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;

        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut candidates = Vec::with_capacity(docs.len());
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let message_id = doc
                .get_first(fields.f_message_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let content_hash = doc
                .get_first(fields.f_content_hash)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            // A message without both keys cannot be proved locally and must
            // never become a cleanup candidate.
            if message_id.is_empty() || content_hash.is_empty() {
                continue;
            }
            let envelope_id = doc
                .get_first(fields.f_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            // A message cleanup already moved out of its source folder must
            // not come back as a candidate: it would keep occupying a slot in
            // the per-run cap forever (candidates are ordered oldest-first, and
            // the oldest are exactly the ones already moved).
            if !is_cleanup_candidate_doc(&doc) {
                continue;
            }
            candidates.push(CleanupCandidate {
                envelope_id,
                message_id,
                // A report that lists only counts cannot tell an operator
                // which messages were skipped; the subject makes each entry
                // identifiable. Missing subjects stay empty rather than
                // failing the scan.
                subject: doc
                    .get_first(fields.f_subject)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                content_hash,
                uid: doc.get_first(fields.f_uid).and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                size: doc.get_first(fields.f_size).and_then(|v| v.as_u64()).unwrap_or(0),
                date: doc.get_first(fields.f_date).and_then(|v| v.as_i64()).unwrap_or(0),
                internal_date: doc
                    .get_first(fields.f_internal_date)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                ingest_at: doc
                    .get_first(fields.f_ingest_at)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
            });
        }
        Ok(candidates)
    }

    /// Check whether a specific Message-ID exists in a mailbox.
    /// Uses a TermQuery — O(1) per call, no allocation proportional to
    /// mailbox size. Suitable for large mailboxes where
    /// `get_message_ids_for_mailbox` would allocate too much memory.
    pub fn mailbox_contains_message_id(
        &self,
        account_id: u64,
        mailbox_id: u64,
        message_id: &str,
    ) -> BichonResult<bool> {
        let fields = SchemaTools::email_fields();
        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(fields.f_account_id, account_id),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(fields.f_mailbox_id, mailbox_id),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(fields.f_message_id, message_id),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);
        let searcher = self.create_searcher()?;
        let count = searcher
            .search(&query, &Count)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Ok(count > 0)
    }

    fn envelope_query(&self, account_id: u64, eid: &str) -> Box<dyn Query> {
        let account_id_query = TermQuery::new(
            Term::from_field_u64(SchemaTools::email_fields().f_account_id, account_id),
            IndexRecordOption::Basic,
        );
        let envelope_id_query = TermQuery::new(
            Term::from_field_text(SchemaTools::email_fields().f_id, eid),
            IndexRecordOption::Basic,
        );
        let boolean_query = BooleanQuery::new(vec![
            (Occur::Must, Box::new(account_id_query)),
            (Occur::Must, Box::new(envelope_id_query)),
        ]);
        Box::new(boolean_query)
    }

    /// Build the query for one search.
    ///
    /// `scope` replaces the old "authorized account ids" set: each group is
    /// `(account_id, optional exact participant filter)`, ORed together and
    /// ANDed with everything else. An ordinary search passes one unbounded
    /// group per readable account and behaves exactly as before; a view search
    /// passes one filtered group per view source (see
    /// `crate::account::access::search_scope`).
    /// Exact, case-insensitive address match on the stored address fields.
    ///
    /// `f_from` / `f_to` / `f_cc` / `f_bcc` are `STRING` fields holding one value
    /// per address, so an anchored case-insensitive regex matches exactly that
    /// address. This is deliberately *not* the full-text `any_participant` filter:
    /// that one tokenizes and stems, so `zhang@firma.de` would also match unrelated
    /// mail mentioning `firma.de` — acceptable for a convenience filter, not for
    /// an authorization boundary. `crate::account::access` compares the same way,
    /// so a hit the search returns is a message the viewer may open.
    fn participant_exact_query(
        addresses: &[String],
        include_sender: bool,
    ) -> BichonResult<Box<dyn Query>> {
        let f = SchemaTools::email_fields();
        // Each address is matched against the requested address fields; addresses
        // within one field-filter are ORed (a view may name several people or
        // several addresses of one person). The caller ANDs the participant group
        // with the recipient group.
        //
        // Blank addresses are dropped rather than compiled: the empty pattern
        // matches *every* term, so a malformed row would turn a filter into a
        // wildcard and offer messages the read check refuses. Creation and update
        // reject such a value, but a row can predate that check or be written by
        // hand, and the two sides must still agree. See
        // `tests::view_filter_and_read_check_agree`.
        let addresses: Vec<&String> = addresses
            .iter()
            .filter(|address| !address.trim().is_empty())
            .collect();
        if addresses.is_empty() {
            return Ok(Self::match_nothing());
        }
        let mut address_queries: Vec<(Occur, Box<dyn Query>)> = Vec::with_capacity(addresses.len());
        for address in addresses {
            let pattern = format!("(?i){}", Self::regex_escape(address.trim()));
            let fields = if include_sender {
                vec![f.f_from, f.f_to, f.f_cc, f.f_bcc]
            } else {
                vec![f.f_to, f.f_cc, f.f_bcc]
            };
            let mut field_queries: Vec<(Occur, Box<dyn Query>)> = Vec::with_capacity(fields.len());
            for field in fields {
                let query = RegexQuery::from_pattern(&pattern, field)
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                field_queries.push((Occur::Should, Box::new(query)));
            }
            address_queries.push((
                Occur::Should,
                Box::new(BooleanQuery::new(field_queries)) as Box<dyn Query>,
            ));
        }
        Ok(Box::new(BooleanQuery::new(address_queries)))
    }

    /// A query that matches nothing.
    ///
    /// Used where a filter degenerates to no usable constraint: the read check
    /// refuses those messages, so the index must not offer them. `u64::MAX` is not
    /// an account id any account can have (`id!` hashes a token), and the same
    /// trick is used for an empty scope in `filter_query`.
    fn match_nothing() -> Box<dyn Query> {
        let f = SchemaTools::email_fields();
        Box::new(TermQuery::new(
            Term::from_field_u64(f.f_account_id, u64::MAX),
            IndexRecordOption::Basic,
        ))
    }

    /// Escape regex metacharacters so an address is matched literally.
    fn regex_escape(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            if matches!(
                ch,
                '\\' | '.'
                    | '^'
                    | '$'
                    | '*'
                    | '+'
                    | '?'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '|'
                    | '/'
            ) {
                out.push('\\');
            }
            out.push(ch);
        }
        out
    }

    /// Build the tag-presence query used by [`Self::filter_query`].
    ///
    /// Facet values live in a fast field, so `ExistsQuery` yields exactly the
    /// set of messages carrying at least one tag, which is `has_tags = true`.
    /// The complement needs an explicit `AllQuery`: a `BooleanQuery` made only
    /// of `MustNot` clauses has no positive clause to subtract from and
    /// matches nothing.
    fn has_tags_query(has_tags: bool) -> Box<dyn Query> {
        let tagged: Box<dyn Query> = Box::new(ExistsQuery::new(F_TAGS.to_string(), false));
        if has_tags {
            return tagged;
        }
        Box::new(BooleanQuery::new(vec![
            (Occur::Must, Box::new(AllQuery)),
            (Occur::MustNot, tagged),
        ]))
    }

    /// Exact match on a message's own envelope id.
    ///
    /// `f_id` is a `STRING` field, so the term is the whole value: no
    /// tokenisation, no prefix matching, and case-sensitive as stored. A
    /// non-existent id yields no documents rather than an error.
    fn envelope_id_query(id: &str) -> Box<dyn Query> {
        let f = SchemaTools::email_fields();
        let term = Term::from_field_text(f.f_id, id);
        Box::new(TermQuery::new(term, IndexRecordOption::Basic))
    }

    fn filter_query(
        &self,
        scope: Option<&[ViewScopeGroup]>,
        filter: EmailSearchFilter,
    ) -> BichonResult<Box<dyn Query>> {
        filter.validate_text_lengths()?;
        let f = SchemaTools::email_fields();
        let mut subqueries: Vec<(Occur, Box<dyn Query>)> = Vec::new();

        // Default: space-separated terms are AND-ed. A legacy saved search
        // carries `match_all: false`, restoring the OR behaviour it was authored
        // under — for the word layer and the trigram layer alike.
        let match_all = filter.match_all.unwrap_or(true);
        let parse: fn(&Index, Vec<tantivy::schema::Field>) -> tantivy::query::QueryParser =
            if match_all { text_parser } else { any_term_parser };
        let combine: fn(Box<dyn Query>, &[tantivy::schema::Field], &str) -> Box<dyn Query> =
            if match_all { word_or_tri } else { word_or_tri_any };

        if let Some(groups) = scope {
            if groups.is_empty() {
                let term = Term::from_field_u64(f.f_account_id, u64::MAX);
                subqueries.push((
                    Occur::Must,
                    Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
                ));
            } else {
                let mut group_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();
                for group in groups {
                    let term = Term::from_field_u64(f.f_account_id, group.account_id);
                    let mut must: Vec<(Occur, Box<dyn Query>)> = vec![(
                        Occur::Must,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    )];
                    // A view source's filter is ANDed with the caller's own
                    // search: a view can only narrow, never widen.
                    if !group.any_participant.is_empty() {
                        must.push((
                            Occur::Must,
                            Self::participant_exact_query(&group.any_participant, true)?,
                        ));
                    }
                    if !group.any_recipient.is_empty() {
                        must.push((
                            Occur::Must,
                            Self::participant_exact_query(&group.any_recipient, false)?,
                        ));
                    }
                    group_queries.push((
                        Occur::Should,
                        Box::new(BooleanQuery::new(must)) as Box<dyn Query>,
                    ));
                }
                subqueries.push((Occur::Must, Box::new(BooleanQuery::new(group_queries))));
            }
        }

        if let Some(ref text) = filter.text {
            let query_parser = parse(&self.index, SchemaTools::email_default_fields());

            let word = parse_user_query(&query_parser, text);
            let tri_fields = [
                f.f_subject_tri,
                f.f_from_text_tri,
                f.f_to_text_tri,
                f.f_cc_text_tri,
                f.f_bcc_text_tri,
                f.f_attachment_name_text_tri,
            ];
            subqueries.push((Occur::Must, combine(word, &tri_fields, text)));
        }

        if let Some(ref subject_val) = filter.subject {
            let query_parser = parse(&self.index, vec![f.f_subject]);
            let word = parse_user_query(&query_parser, subject_val);
            subqueries.push((
                Occur::Must,
                combine(word, &[f.f_subject_tri], subject_val),
            ));
        }

        if let Some(ref body_val) = filter.body {
            let query_parser = parse(&self.index, vec![f.f_body]);

            let q = parse_user_query(&query_parser, body_val);
            subqueries.push((Occur::Must, q));
        }

        if let Some(ref tags) = filter.tags {
            if !tags.is_empty() {
                let mut should_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();

                for tag in tags {
                    let facet = Facet::from_text(tag).map_err(|e| {
                        raise_error!(format!("{:#?}", e), ErrorCode::InvalidParameter)
                    })?;

                    let term = Term::from_facet(f.f_tags, &facet);

                    should_queries.push((
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
                    ));
                }
                subqueries.push((Occur::Must, Box::new(BooleanQuery::new(should_queries))));
            }
        }

        // Independent of `tags` above: `Some(true)` is then redundant with a
        // non-empty selection, while `Some(false)` next to one is rejected by
        // `EmailSearchRequest::validate`.
        if let Some(has_tags) = filter.has_tags {
            subqueries.push((Occur::Must, Self::has_tags_query(has_tags)));
        }

        for (field, tri_field, opt_value) in [
            (f.f_from_text, f.f_from_text_tri, &filter.from),
            (f.f_to_text, f.f_to_text_tri, &filter.to),
            (f.f_cc_text, f.f_cc_text_tri, &filter.cc),
            (f.f_bcc_text, f.f_bcc_text_tri, &filter.bcc),
        ] {
            if let Some(ref v) = opt_value {
                let query_parser = parse(&self.index, vec![field]);
                let word = parse_user_query(&query_parser, v);
                subqueries.push((Occur::Must, combine(word, &[tri_field], v)));
            }
        }

        // any_recipient: OR across to, cc, bcc
        if let Some(ref v) = filter.any_recipient {
            let mut recipient_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for (field, tri_field) in [
                (f.f_to_text, f.f_to_text_tri),
                (f.f_cc_text, f.f_cc_text_tri),
                (f.f_bcc_text, f.f_bcc_text_tri),
            ] {
                let query_parser = parse(&self.index, vec![field]);
                let word = parse_user_query(&query_parser, v);
                recipient_queries.push((Occur::Should, combine(word, &[tri_field], v)));
            }
            if !recipient_queries.is_empty() {
                subqueries.push((Occur::Must, Box::new(BooleanQuery::new(recipient_queries))));
            }
        }

        // any_participant: OR across from, to, cc, bcc
        if let Some(ref v) = filter.any_participant {
            let mut participant_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for (field, tri_field) in [
                (f.f_from_text, f.f_from_text_tri),
                (f.f_to_text, f.f_to_text_tri),
                (f.f_cc_text, f.f_cc_text_tri),
                (f.f_bcc_text, f.f_bcc_text_tri),
            ] {
                let query_parser = parse(&self.index, vec![field]);
                let word = parse_user_query(&query_parser, v);
                participant_queries.push((Occur::Should, combine(word, &[tri_field], v)));
            }
            if !participant_queries.is_empty() {
                subqueries.push((
                    Occur::Must,
                    Box::new(BooleanQuery::new(participant_queries)),
                ));
            }
        }

        if let Some(has) = filter.has_attachment {
            let lower: Bound<Term>;
            let upper: Bound<Term>;

            if has {
                lower = Bound::Included(Term::from_field_u64(f.f_regular_attachment_count, 1));
                upper =
                    Bound::Included(Term::from_field_u64(f.f_regular_attachment_count, u64::MAX));
            } else {
                lower = Bound::Included(Term::from_field_u64(f.f_regular_attachment_count, 0));
                upper = Bound::Included(Term::from_field_u64(f.f_regular_attachment_count, 0));
            }

            subqueries.push((Occur::Must, Box::new(RangeQuery::new(lower, upper))));
        }

        if let Some(ref name) = filter.attachment_name {
            if name.contains('.') {
                let term = Term::from_field_text(f.f_attachment_name_exact, name);
                let exact_query = TermQuery::new(term, IndexRecordOption::Basic);

                let query_parser = parse(&self.index, vec![f.f_attachment_name_text]);
                let word = parse_user_query(&query_parser, name);
                let query = BooleanQuery::new(vec![
                    (Occur::Should, Box::new(exact_query)),
                    (
                        Occur::Should,
                        combine(word, &[f.f_attachment_name_text_tri], name),
                    ),
                ]);
                subqueries.push((Occur::Must, Box::new(query)));
            } else {
                let query_parser = parse(&self.index, vec![f.f_attachment_name_text]);
                let word = parse_user_query(&query_parser, name);
                subqueries.push((
                    Occur::Must,
                    combine(word, &[f.f_attachment_name_text_tri], name),
                ));
            }
        }

        if let Some(ref id) = filter.id {
            subqueries.push((Occur::Must, Self::envelope_id_query(id)));
        }

        if let Some(ref extension) = filter.attachment_extension {
            let term = Term::from_field_text(f.f_attachment_ext, extension);
            let query = TermQuery::new(term, IndexRecordOption::Basic);
            subqueries.push((Occur::Must, Box::new(query)));
        }

        if let Some(ref category) = filter.attachment_category {
            let term = Term::from_field_text(f.f_attachment_category, category);
            let query = TermQuery::new(term, IndexRecordOption::Basic);
            subqueries.push((Occur::Must, Box::new(query)));
        }

        if let Some(ref content_type) = filter.attachment_content_type {
            let term = Term::from_field_text(f.f_attachment_content_type, content_type);
            let query = TermQuery::new(term, IndexRecordOption::Basic);
            subqueries.push((Occur::Must, Box::new(query)));
        }

        let start_bound = if let Some(from) = filter.since {
            Bound::Included(Term::from_field_i64(f.f_date, from))
        } else {
            Bound::Unbounded
        };

        let end_bound = if let Some(to) = filter.before {
            Bound::Included(Term::from_field_i64(f.f_date, to))
        } else {
            Bound::Unbounded
        };

        if start_bound != Bound::Unbounded || end_bound != Bound::Unbounded {
            let q = RangeQuery::new(start_bound, end_bound);
            subqueries.push((Occur::Must, Box::new(q)));
        }

        let start_bound = if let Some(from) = filter.internal_date_since {
            Bound::Included(Term::from_field_i64(f.f_internal_date, from))
        } else {
            Bound::Unbounded
        };

        let end_bound = if let Some(to) = filter.internal_date_before {
            Bound::Included(Term::from_field_i64(f.f_internal_date, to))
        } else {
            Bound::Unbounded
        };

        if start_bound != Bound::Unbounded || end_bound != Bound::Unbounded {
            let q = RangeQuery::new(start_bound, end_bound);
            subqueries.push((Occur::Must, Box::new(q)));
        }

        let start_bound = if let Some(from) = filter.ingest_since {
            Bound::Included(Term::from_field_i64(f.f_ingest_at, from))
        } else {
            Bound::Unbounded
        };

        let end_bound = if let Some(to) = filter.ingest_before {
            Bound::Included(Term::from_field_i64(f.f_ingest_at, to))
        } else {
            Bound::Unbounded
        };

        if start_bound != Bound::Unbounded || end_bound != Bound::Unbounded {
            let q = RangeQuery::new(start_bound, end_bound);
            subqueries.push((Occur::Must, Box::new(q)));
        }

        if let Some(account_ids) = filter.account_ids {
            let mut should_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for id in account_ids {
                let term = Term::from_field_u64(f.f_account_id, id);
                should_queries.push((
                    Occur::Should,
                    Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
                ));
            }
            subqueries.push((Occur::Must, Box::new(BooleanQuery::new(should_queries))));
        }

        if let Some(mailbox_ids) = filter.mailbox_ids {
            let mut should_queries: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for id in mailbox_ids {
                let term = Term::from_field_u64(f.f_mailbox_id, id);
                should_queries.push((
                    Occur::Should,
                    Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
                ));
            }
            subqueries.push((Occur::Must, Box::new(BooleanQuery::new(should_queries))));
        }

        let start_bound = if let Some(from) = filter.min_size {
            Bound::Included(Term::from_field_u64(f.f_size, from))
        } else {
            Bound::Unbounded
        };

        let end_bound = if let Some(to) = filter.max_size {
            Bound::Included(Term::from_field_u64(f.f_size, to))
        } else {
            Bound::Unbounded
        };

        if start_bound != Bound::Unbounded || end_bound != Bound::Unbounded {
            let q = RangeQuery::new(start_bound, end_bound);
            subqueries.push((Occur::Must, Box::new(q)));
        }

        if let Some(ref msg_id) = filter.message_id {
            let term = Term::from_field_text(f.f_message_id, msg_id);
            subqueries.push((
                Occur::Must,
                Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
            ));
        }

        if subqueries.is_empty() {
            return Ok(Box::new(AllQuery));
        }

        Ok(Box::new(BooleanQuery::new(subqueries)))
    }

    fn thread_query(&self, account_id: u64, thread_id: &str) -> Box<dyn Query> {
        let account_query = TermQuery::new(
            Term::from_field_u64(SchemaTools::email_fields().f_account_id, account_id),
            IndexRecordOption::Basic,
        );
        let thread_query = TermQuery::new(
            Term::from_field_text(SchemaTools::email_fields().f_thread_id, thread_id),
            IndexRecordOption::Basic,
        );
        let boolean_query = BooleanQuery::new(vec![
            (Occur::Must, Box::new(account_query)),
            (Occur::Must, Box::new(thread_query)),
        ]);
        Box::new(boolean_query)
    }

    pub fn get_envelope_by_id(
        &self,
        account_id: u64,
        envelope_id: &str,
    ) -> BichonResult<Option<EnvelopeWithAttachments>> {
        let searcher = self.create_searcher()?;
        let f = SchemaTools::email_fields();

        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, account_id),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_id, envelope_id),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);

        let docs: Vec<(f32, DocAddress)> = searcher
            .search(&query, &TopDocs::with_limit(1).order_by_score())
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        if let Some((_, doc_address)) = docs.first() {
            let doc: TantivyDocument = searcher
                .doc(*doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let envelope = EnvelopeWithAttachments::from_tantivy_doc(&doc)?;
            Ok(Some(envelope))
        } else {
            Ok(None)
        }
    }

    /// Batch [`get_envelope_by_id`](Self::get_envelope_by_id): resolve many
    /// `(account_id, envelope_id)` pairs with one reader reload and one search
    /// per chunk. Used by view-scope visibility checks that otherwise reload
    /// the index once per occurrence.
    pub fn get_envelopes_by_ids(
        &self,
        ids: &[(u64, String)],
    ) -> BichonResult<HashMap<(u64, String), EnvelopeWithAttachments>> {
        const ID_BATCH: usize = 128;
        let mut out = HashMap::new();
        if ids.is_empty() {
            return Ok(out);
        }
        let searcher = self.create_searcher()?;
        let f = SchemaTools::email_fields();
        let mut seen = HashSet::new();
        let unique: Vec<&(u64, String)> = ids
            .iter()
            .filter(|(account_id, envelope_id)| seen.insert((*account_id, envelope_id.clone())))
            .collect();
        for chunk in unique.chunks(ID_BATCH) {
            let should_queries: Vec<(Occur, Box<dyn Query>)> = chunk
                .iter()
                .map(|(account_id, envelope_id)| {
                    let query = BooleanQuery::new(vec![
                        (
                            Occur::Must,
                            Box::new(TermQuery::new(
                                Term::from_field_u64(f.f_account_id, *account_id),
                                IndexRecordOption::Basic,
                            )) as Box<dyn Query>,
                        ),
                        (
                            Occur::Must,
                            Box::new(TermQuery::new(
                                Term::from_field_text(f.f_id, envelope_id),
                                IndexRecordOption::Basic,
                            )) as Box<dyn Query>,
                        ),
                    ]);
                    (Occur::Should, Box::new(query) as Box<dyn Query>)
                })
                .collect();
            let query = BooleanQuery::new(should_queries);
            let addresses = searcher
                .search(&query, &DocSetCollector)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            for addr in addresses {
                let doc: TantivyDocument = searcher
                    .doc(addr)
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                if let Some(envelope) = EnvelopeWithAttachments::from_tantivy_doc_opt(&doc)? {
                    out.insert(
                        (envelope.envelope.account_id, envelope.envelope.id.clone()),
                        envelope,
                    );
                }
            }
        }
        Ok(out)
    }

    /// Resolve an envelope id from its content hash within one account.
    ///
    /// The same content hash may occur in several mailboxes; any of them is
    /// equally valid because the caller only uses the envelope to reassemble
    /// and re-hash the archived EML.
    pub fn find_envelope_id_by_content_hash(
        &self,
        account_id: u64,
        content_hash: &str,
    ) -> BichonResult<Option<String>> {
        let searcher = self.create_searcher()?;
        let f = SchemaTools::email_fields();

        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, account_id),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_content_hash, content_hash),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);

        let docs: Vec<(f32, DocAddress)> = searcher
            .search(&query, &TopDocs::with_limit(1).order_by_score())
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        if let Some((_, doc_address)) = docs.first() {
            let doc: TantivyDocument = searcher
                .doc(*doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let id = doc
                .get_first(f.f_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Ok((!id.is_empty()).then_some(id))
        } else {
            Ok(None)
        }
    }

    pub fn top_10_largest_emails(
        &self,
        accounts: &Option<HashSet<u64>>,
    ) -> BichonResult<Vec<LargestEmail>> {
        self.reader
            .reload()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let searcher = self.reader.searcher();

        let query = account_scope_query(accounts);

        let mailbox_docs: Vec<(Option<u64>, DocAddress)> = searcher
            .search(
                &query,
                &TopDocs::with_limit(10).order_by_fast_field(F_SIZE, Order::Desc),
            )
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let mut result = Vec::new();

        for (_, doc_address) in mailbox_docs {
            let doc: TantivyDocument = searcher
                .doc(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let envelope = LargestEmail::from_tantivy_doc(&doc)?;
            result.push(envelope);
        }
        Ok(result)
    }

    /// How many messages live in these mailboxes of this account.
    ///
    /// Used to tell an approver the blast radius of a mailbox deletion before
    /// they sign off on it. Takes the whole subtree at once rather than one
    /// mailbox at a time because the delete is recursive: counting only the
    /// named mailbox would understate a folder with subfolders by however much
    /// they hold, and the approver would be approving a number that is wrong
    /// in the direction that matters.
    pub fn count_mailbox_envelopes(
        &self,
        account_id: u64,
        mailbox_ids: &[u64],
    ) -> BichonResult<u64> {
        if mailbox_ids.is_empty() {
            return Ok(0);
        }
        let mut subqueries: Vec<(Occur, Box<dyn Query>)> = Vec::with_capacity(mailbox_ids.len());
        for mailbox_id in mailbox_ids {
            subqueries.push((
                Occur::Should,
                Box::new(self.mailbox_query(account_id, *mailbox_id)),
            ));
        }
        let query = Box::new(BooleanQuery::new(subqueries)) as Box<dyn Query>;
        let searcher = self.create_searcher()?;
        let count = searcher
            .search(&query, &Count)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Ok(count as u64)
    }

    pub fn total_emails(&self, accounts: &Option<HashSet<u64>>) -> BichonResult<u64> {
        let searcher = self.create_searcher()?;

        match accounts {
            Some(ref ids) if !ids.is_empty() => {
                let mut subqueries = Vec::new();
                for &id in ids {
                    let term = Term::from_field_u64(SchemaTools::email_fields().f_account_id, id);
                    subqueries.push((
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    ));
                }
                let query = Box::new(BooleanQuery::new(subqueries)) as Box<dyn Query>;
                let count = searcher
                    .search(&query, &Count)
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                Ok(count as u64)
            }
            Some(_) => Ok(0),
            None => Ok(searcher.num_docs()),
        }
    }

    /// Total archived emails grouped by account id. One aggregation over the
    /// whole index instead of one query per account, so the metrics endpoint
    /// can refresh per-account gauges in a single pass.
    pub fn total_emails_by_account(&self) -> BichonResult<BTreeMap<u64, u64>> {
        let searcher = self.create_searcher()?;

        // The terms aggregation needs a bucket limit; this is far above any
        // realistic number of accounts on one server (and far below a size
        // that would make the collector allocate excessively).
        const MAX_ACCOUNT_BUCKETS: usize = 10_000;
        let aggregations: Aggregations = serde_json::from_value(json!({
            "by_account": {
                "terms": {
                    "field": F_ACCOUNT_ID,
                    "size": MAX_ACCOUNT_BUCKETS
                }
            }
        }))
        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let collector = AggregationCollector::from_aggs(aggregations, Default::default());
        let agg_results = searcher
            .search(&AllQuery, &collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut counts = BTreeMap::new();
        if let Some(AggregationResult::BucketResult(BucketResult::Terms { buckets, .. })) =
            agg_results.0.get("by_account")
        {
            for entry in buckets {
                if let Key::U64(account_id) = &entry.key {
                    counts.insert(*account_id, entry.doc_count);
                }
            }
        }
        Ok(counts)
    }

    pub fn get_max_uid(&self, account_id: u64, mailbox_id: u64) -> BichonResult<Option<u64>> {
        let searcher = self.create_searcher()?;

        let query = self.mailbox_query(account_id, mailbox_id);
        let agg_req: Aggregations = serde_json::from_value(json!({
            "max_uid": {
                "max": {
                    "field": F_UID
                }
            }
        }))
        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let collector = AggregationCollector::from_aggs(agg_req, Default::default());

        let agg_res = searcher
            .search(query.as_ref(), &collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let result = Self::extract_max_uid(&agg_res);
        tracing::debug!(
            "[account {}][mailbox {}] get_max_uid = {:?} (num_docs in searcher = {})",
            account_id,
            mailbox_id,
            result,
            searcher.num_docs()
        );
        Ok(result)
    }

    /// UIDs archived for `mailbox_id` that fall inside `[from, to]`.
    ///
    /// The full-download paths enumerate the whole (date-filtered) mailbox.
    /// When part of it is already archived — a lost download state, a restore,
    /// a round that was interrupted after the bodies were stored but before
    /// the watermark was written — they can ask which UIDs are already present
    /// and skip re-downloading those bodies, which the content-hash dedup would
    /// discard anyway. The range query is bounded by the documents in the UID
    /// interval, not by the mailbox size.
    pub fn get_uids_in_range(
        &self,
        account_id: u64,
        mailbox_id: u64,
        from: u32,
        to: u32,
    ) -> BichonResult<HashSet<u32>> {
        let mut uids = HashSet::new();
        if from > to {
            return Ok(uids);
        }
        let fields = SchemaTools::email_fields();
        let range = RangeQuery::new(
            Bound::Included(Term::from_field_u64(fields.f_uid, from as u64)),
            Bound::Included(Term::from_field_u64(fields.f_uid, to as u64)),
        );
        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                self.mailbox_query(account_id, mailbox_id),
            ),
            (Occur::Must, Box::new(range)),
        ]);

        let searcher = self.create_searcher()?;
        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        for address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            if let Some(uid) = doc.get_first(fields.f_uid).and_then(|v| v.as_u64()) {
                if uid >= from as u64 && uid <= to as u64 {
                    uids.insert(uid as u32);
                }
            }
        }
        tracing::debug!(
            "[account {}][mailbox {}] get_uids_in_range({}, {}) = {} archived",
            account_id,
            mailbox_id,
            from,
            to,
            uids.len()
        );
        Ok(uids)
    }

    pub fn get_account_stats(&self, account_id: u64) -> BichonResult<AccountStats> {
        let searcher = self.create_searcher()?;
        let query = self.account_query(account_id);

        let agg_req: Aggregations = serde_json::from_value(json!({
            "total_count": {
                "value_count": {
                    "field": F_ID
                }
            },
            "total_size": {
                "sum": {
                    "field": F_SIZE
                }
            }
        }))
        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let collector = AggregationCollector::from_aggs(agg_req, Default::default());
        let agg_res = searcher
            .search(query.as_ref(), &collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut stats = AccountStats::default();

        stats.total_count = Self::extract_value_count(&agg_res, "total_count")?;

        let result = agg_res.0.get("total_size").ok_or_else(|| {
            raise_error!(
                "missing 'total_size' aggregation result".into(),
                ErrorCode::InternalError
            )
        })?;

        if let AggregationResult::MetricResult(MetricResult::Sum(v)) = result {
            stats.total_size = v.value.map(|v| v as u64).ok_or_else(|| {
                raise_error!(
                    "'total_size' sum metric has no value".into(),
                    ErrorCode::InternalError
                )
            })?;
        }
        Ok(stats)
    }

    fn extract_max_uid(agg_res: &AggregationResults) -> Option<u64> {
        agg_res.0.get("max_uid").and_then(|result| match result {
            AggregationResult::MetricResult(MetricResult::Max(max)) => {
                max.value.and_then(|value| {
                    (value >= 0.0 && value <= u64::MAX as f64).then(|| value.trunc() as u64)
                })
            }
            _ => None,
        })
    }

    pub async fn delete_account_envelopes(&self, account_id: u64) -> BichonResult<()> {
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;
        let query = self.account_query(account_id);
        let (eml_content_hashes, attachments_content_hashes, leafs) =
            self.collect_content_hashes(query)?;

        // Delete this index's documents and release the writer before touching
        // the attachment index. Its manager has its own writer lock; taking it
        // while this one is still held nests two index locks across an `.await`
        // — a second purge then waits on this one instead of making progress.
        {
            let query = self.account_query(account_id);
            let mut writer = self.index_writer.lock().await;
            writer
                .delete_query(query)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            writer
                .commit()
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        }

        ATTACHMENT_MANAGER
            .delete_account_attachments(account_id)
            .await?;

        if !eml_content_hashes.is_empty() || !attachments_content_hashes.is_empty() {
            // Re-acquire rather than holding both locks. `cleanup_unused_content`
            // commits and reloads before counting references, so a write that
            // landed in the gap is still visible to the reference check.
            let mut writer = self.index_writer.lock().await;
            self.cleanup_unused_content(
                &mut writer,
                eml_content_hashes,
                attachments_content_hashes,
            )?;
        }

        DEDUP_CACHE.remove_by_account(account_id);
        crate::ext::timestamp::record_deletions(leafs, crate::utc_now!());
        Ok(())
    }

    pub async fn delete_mailbox_envelopes(
        &self,
        account_id: u64,
        mailbox_ids: Vec<u64>,
    ) -> BichonResult<()> {
        if mailbox_ids.is_empty() {
            return Ok(());
        }
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        let mut eml_content_hashes: HashSet<String> = HashSet::new();
        let mut attachments_content_hashes: HashSet<String> = HashSet::new();
        let mut leafs: Vec<LeafRecord> = Vec::new();

        for mailbox_id in &mailbox_ids {
            let query = self.mailbox_query(account_id, *mailbox_id);
            let (eml_hashes, attachment_hashes, mailbox_leafs) =
                self.collect_content_hashes(query)?;
            eml_content_hashes.extend(eml_hashes);
            attachments_content_hashes.extend(attachment_hashes);
            leafs.extend(mailbox_leafs);
        }

        let mut queries: Vec<Box<dyn Query>> = Vec::with_capacity(mailbox_ids.len());
        for mailbox_id in &mailbox_ids {
            queries.push(self.mailbox_query(account_id, *mailbox_id));
        }
        let mut writer = self.index_writer.lock().await;
        for query in queries {
            writer
                .delete_query(query)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        }
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        if !eml_content_hashes.is_empty() || !attachments_content_hashes.is_empty() {
            self.cleanup_unused_content(
                &mut writer,
                eml_content_hashes,
                attachments_content_hashes,
            )?;
        }

        for mailbox_id in mailbox_ids {
            DEDUP_CACHE.remove_by_mailbox(mailbox_id);
        }

        crate::ext::timestamp::record_deletions(leafs, crate::utc_now!());
        Ok(())
    }

    /// Purge every envelope of an account whose effective date
    /// (`min(date, internal_date)`) is strictly older than `cutoff_ms`.
    ///
    /// Retention semantics (see `retention.rs`): a message is out of window when
    /// the *older* of its two timestamps is before the cutoff, with `0` treated
    /// as "unknown" (never counted as old). Messages whose timestamps are all
    /// unknown are never purged: retention cannot know how old they are, so it
    /// leaves them alone.
    ///
    /// Returns the number of envelopes purged.
    pub async fn delete_envelopes_before(
        &self,
        account_id: u64,
        cutoff_ms: i64,
    ) -> BichonResult<RetentionPurge> {
        // Capture the rows before they disappear: the purge must be auditable
        // and every IMAP-sourced message needs a tombstone so gap-fill does
        // not treat it as a failed download.
        let rows = self.retention_rows(account_id, cutoff_ms)?;
        if rows.is_empty() {
            return Ok(RetentionPurge::default());
        }

        // Tombstones must exist before the index documents are gone, or
        // gap-fill would treat the purged messages as failed downloads. The
        // writes take the backup gate themselves, so they happen before we
        // acquire it for the index delete.
        let mut by_mailbox: std::collections::HashMap<u64, Vec<u32>> =
            std::collections::HashMap::new();
        for row in &rows {
            // uid == 0: imported / SMTP-journal messages have no remote copy.
            if row.uid != 0 && row.mailbox_id != 0 {
                by_mailbox.entry(row.mailbox_id).or_default().push(row.uid);
            }
        }
        crate::message::delete::record_tombstones_by_mailbox(account_id, by_mailbox).await?;

        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        let (eml_hashes_with_mailbox, attachments_content_hashes, leafs) = self
            .collect_content_hashes_with_mailbox(
                self.retention_purge_query(account_id, cutoff_ms),
            )?;

        let mut writer = self.index_writer.lock().await;
        writer
            .delete_query(self.retention_purge_query(account_id, cutoff_ms))
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let eml_content_hashes: HashSet<String> = eml_hashes_with_mailbox
            .iter()
            .map(|(hash, _)| hash.clone())
            .collect();
        if !eml_content_hashes.is_empty() || !attachments_content_hashes.is_empty() {
            self.cleanup_unused_content(
                &mut writer,
                eml_content_hashes,
                attachments_content_hashes,
            )?;
        }

        for (hash, mailbox_id) in eml_hashes_with_mailbox {
            DEDUP_CACHE.remove(account_id, mailbox_id, &hash);
        }

        crate::ext::timestamp::record_deletions(leafs, crate::utc_now!());
        Ok(RetentionPurge {
            purged: rows.len() as u64,
            rows,
        })
    }

    /// The messages a retention purge would remove, with the metadata needed
    /// for tombstones and the purge audit record.
    fn retention_rows(
        &self,
        account_id: u64,
        cutoff_ms: i64,
    ) -> BichonResult<Vec<RetentionDeletedRow>> {
        let fields = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;
        let docs = searcher
            .search(
                &self.retention_purge_query(account_id, cutoff_ms),
                &DocSetCollector,
            )
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut out = Vec::with_capacity(docs.len());
        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let envelope_id = doc
                .get_first(fields.f_id)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if envelope_id.is_empty() {
                continue;
            }
            out.push(RetentionDeletedRow {
                envelope_id,
                mailbox_id: doc
                    .get_first(fields.f_mailbox_id)
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                uid: doc
                    .get_first(fields.f_uid)
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                date: doc
                    .get_first(fields.f_date)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                internal_date: doc
                    .get_first(fields.f_internal_date)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
            });
        }
        Ok(out)
    }

    /// Boolean query matching envelopes of `account_id` whose effective date is
    /// strictly older than `cutoff_ms`.
    ///
    /// Retention semantics (see `retention.rs`): a message is out of window when
    /// the *older* of its two timestamps is before the cutoff, with `0` treated
    /// as "unknown" (never counted as old). So the predicate is
    /// `(0 < date < cutoff) OR (0 < internal_date < cutoff)` — a message whose
    /// only known timestamp is recent is kept, and one with no timestamp at all
    /// is kept, mirroring `retention::effective_date_ms`.
    fn retention_purge_query(&self, account_id: u64, cutoff_ms: i64) -> Box<dyn Query> {
        let fields = SchemaTools::email_fields();

        let date_before = RangeQuery::new(
            Bound::Excluded(Term::from_field_i64(fields.f_date, 0)),
            Bound::Excluded(Term::from_field_i64(fields.f_date, cutoff_ms)),
        );
        let internal_date_before = RangeQuery::new(
            Bound::Excluded(Term::from_field_i64(fields.f_internal_date, 0)),
            Bound::Excluded(Term::from_field_i64(fields.f_internal_date, cutoff_ms)),
        );

        let older_than_cutoff = BooleanQuery::new(vec![
            (Occur::Should, Box::new(date_before)),
            (Occur::Should, Box::new(internal_date_before)),
        ]);

        Box::new(BooleanQuery::new(vec![
            (Occur::Must, self.account_query(account_id)),
            (Occur::Must, Box::new(older_than_cutoff)),
        ]))
    }

    fn collect_content_hashes(
        &self,
        query: Box<dyn Query>,
    ) -> BichonResult<(HashSet<String>, HashSet<String>, Vec<LeafRecord>)> {
        let (eml_with_mailbox, attachments_content_hashes, leafs) =
            self.collect_content_hashes_with_mailbox(query)?;

        let eml_content_hashes = eml_with_mailbox
            .into_iter()
            .map(|(hash, _mailbox_id)| hash)
            .collect();

        Ok((eml_content_hashes, attachments_content_hashes, leafs))
    }

    fn collect_content_hashes_with_mailbox(
        &self,
        query: Box<dyn Query>,
    ) -> BichonResult<(HashSet<(String, u64)>, HashSet<String>, Vec<LeafRecord>)> {
        let mut eml_content_hashes = HashSet::new();
        let mut attachments_content_hashes = HashSet::new();
        let mut leafs: Vec<LeafRecord> = Vec::new();

        let fields = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;

        let docs = searcher
            .search(&query, &DocSetCollector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        for doc_address in docs {
            let doc = searcher
                .doc::<TantivyDocument>(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

            let mailbox_id = doc.get_first(fields.f_mailbox_id).and_then(|v| v.as_u64());

            // Capture the deletion-leaf identity (Enterprise anchor tree): an
            // email removed before the watermark scan ever saw it still gets a
            // leaf so the archive stays complete.
            let envelope_id = doc.get_first(fields.f_id).and_then(|v| v.as_str());
            let ingest_at = doc.get_first(fields.f_ingest_at).and_then(|v| v.as_i64());

            // Extract content_hash
            if let Some(content_hash_value) = doc.get_first(fields.f_content_hash) {
                if let (Some(hash_str), Some(mailbox_id)) =
                    (content_hash_value.as_str(), mailbox_id)
                {
                    eml_content_hashes.insert((hash_str.to_string(), mailbox_id));
                }
                if let (Some(hash_str), Some(envelope_id), Some(ingest_at)) =
                    (content_hash_value.as_str(), envelope_id, ingest_at)
                {
                    leafs.push(LeafRecord {
                        envelope_id: envelope_id.to_string(),
                        content_hash: hash_str.to_string(),
                        ingest_at,
                    });
                }
            }

            // Extract attachment_content_hash
            let attachment_hash_values = doc.get_all(fields.f_attachment_content_hash);
            for hash_value in attachment_hash_values {
                if let Some(str) = hash_value.as_str() {
                    attachments_content_hashes.insert(str.to_string());
                }
            }
        }

        Ok((eml_content_hashes, attachments_content_hashes, leafs))
    }

    fn cleanup_unused_content(
        &self,
        writer: &mut IndexWriter,
        eml_content_hashes: HashSet<String>,
        attachments_content_hashes: HashSet<String>,
    ) -> BichonResult<()> {
        // Reference-count barrier: commit the writer and reload the reader so the
        // `Count` below is evaluated against a fully committed, freshly-reloaded
        // index state. Without this, an envelope that shares a content hash but
        // is still sitting uncommitted in the writer buffer (e.g. added by the
        // background ingest task before this delete acquired the writer lock)
        // would be invisible to the searcher, the count would read 0, and a
        // still-referenced blob would be deleted.
        fatal_commit(writer);
        let searcher = self.create_searcher()?;
        let fields = SchemaTools::email_fields();

        // Email blobs and attachment blobs share one key space, so a single key
        // can be referenced both as an email content hash and as an attachment
        // content hash (e.g. a nested `.eml` attachment that was also archived
        // standalone). Only delete a key when no remaining document references
        // it in either field; otherwise the shared blob would be deleted while
        // still in use by the other reference type.
        let mut candidates: HashSet<String> = eml_content_hashes;
        candidates.extend(attachments_content_hashes);

        let mut to_delete: HashSet<String> = HashSet::new();
        for content_hash in candidates {
            // Check whether any remaining email still references this content hash.
            let email_term = Term::from_field_text(fields.f_content_hash, &content_hash);
            let email_query = TermQuery::new(email_term, IndexRecordOption::Basic);
            let email_count = searcher
                .search(&email_query, &Count)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

            // Check whether any remaining email still references it as an attachment.
            let attachment_term =
                Term::from_field_text(fields.f_attachment_content_hash, &content_hash);
            let attachment_query = TermQuery::new(attachment_term, IndexRecordOption::Basic);
            let attachment_count = searcher
                .search(&attachment_query, &Count)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

            // Only delete when neither reference type still uses the key.
            if email_count == 0 && attachment_count == 0 {
                to_delete.insert(content_hash);
            }
        }

        BLOB_MANAGER.delete(&to_delete, &to_delete)
    }

    pub async fn delete_envelopes_multi_account(
        &self,
        deletes: HashMap<u64, Vec<String>>,
    ) -> BichonResult<()> {
        if deletes.is_empty() {
            tracing::warn!("delete_envelopes_multi_account: deletes is empty, nothing to delete");
            return Ok(());
        }
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        let mut eml_content_hash_triples: HashSet<(u64, u64, String)> = HashSet::new();
        let mut attachments_content_hashes: HashSet<String> = HashSet::new();
        let mut leafs: Vec<LeafRecord> = Vec::new();

        for (account_id, envelope_ids) in &deletes {
            let unique_ids: HashSet<&String> = envelope_ids.iter().collect();
            if unique_ids.is_empty() {
                continue;
            }

            for eid in unique_ids {
                let query = self.envelope_query(*account_id, eid);
                let (eml_hashes_with_mailbox, attachment_hashes, envelope_leafs) =
                    self.collect_content_hashes_with_mailbox(query)?;

                eml_content_hash_triples.extend(
                    eml_hashes_with_mailbox
                        .into_iter()
                        .map(|(hash, mailbox_id)| (*account_id, mailbox_id, hash)),
                );
                attachments_content_hashes.extend(attachment_hashes);
                leafs.extend(envelope_leafs);
            }
        }

        let mut writer = self.index_writer.lock().await;

        for (account_id, envelope_ids) in deletes {
            let unique_ids: HashSet<&String> = envelope_ids.iter().collect();
            if unique_ids.is_empty() {
                continue;
            }
            for eid in unique_ids {
                let query = self.envelope_query(account_id, eid);
                writer
                    .delete_query(query)
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            }
        }
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        if !eml_content_hash_triples.is_empty() || !attachments_content_hashes.is_empty() {
            let eml_content_hashes: HashSet<String> = eml_content_hash_triples
                .iter()
                .map(|(_, _, hash)| hash.clone())
                .collect();

            self.cleanup_unused_content(
                &mut writer,
                eml_content_hashes,
                attachments_content_hashes,
            )?;
        }

        for (aid, mid, hash) in eml_content_hash_triples {
            DEDUP_CACHE.remove(aid, mid, &hash);
        }

        crate::ext::timestamp::record_deletions(leafs, crate::utc_now!());
        Ok(())
    }

    fn collect_facets_recursive(
        query: &dyn Query,
        searcher: &Searcher,
        parent_facet: &str,
        all_facets: &mut Vec<TagCount>,
    ) -> BichonResult<()> {
        let mut facet_collector = FacetCollector::for_field(F_TAGS);
        facet_collector.add_facet(parent_facet);

        let facet_counts = searcher
            .search(query, &facet_collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        for (facet, count) in facet_counts.get(parent_facet) {
            all_facets.push(TagCount {
                tag: facet.to_string(),
                count,
            });
            Self::collect_facets_recursive(query, searcher, &facet.to_string(), all_facets)?;
        }

        Ok(())
    }

    pub fn get_all_tags(&self, accounts: Option<HashSet<u64>>) -> BichonResult<Vec<TagCount>> {
        let searcher = self.reader.searcher();

        let query: Box<dyn Query> = match accounts {
            Some(ref ids) if !ids.is_empty() => {
                let mut subqueries = Vec::new();
                for &id in ids {
                    let term = Term::from_field_u64(SchemaTools::email_fields().f_account_id, id);
                    subqueries.push((
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    ));
                }
                Box::new(BooleanQuery::new(subqueries))
            }
            Some(_) => Box::new(EmptyQuery),
            None => Box::new(AllQuery),
        };

        let mut all_facets = Vec::new();
        Self::collect_facets_recursive(&query, &searcher, "/", &mut all_facets)?;
        Ok(all_facets)
    }

    /// Facet counts over a **resolved view scope**.
    ///
    /// The counts are taken over the same query a scoped search runs, so a
    /// filtered view source contributes exactly the tags of the messages the
    /// view exposes — a tag that appears on no visible message is not listed,
    /// and no tag is counted that the viewer cannot see. That is why this is
    /// not [`Self::get_all_tags`] with an account list: account ids alone would
    /// either miss a view (it owns no documents) or report a filtered source's
    /// whole account.
    pub fn get_all_tags_scoped(
        &self,
        scope: Option<&[ViewScopeGroup]>,
    ) -> BichonResult<Vec<TagCount>> {
        let searcher = self.reader.searcher();
        // `account_ids` is empty by construction: the scope encodes the
        // accounts, and `filter_query` would AND a second constraint on top.
        let query = self.filter_query(scope, EmailSearchFilter::default())?;

        let mut all_facets = Vec::new();
        Self::collect_facets_recursive(&query, &searcher, "/", &mut all_facets)?;
        Ok(all_facets)
    }

    pub fn get_all_contacts(
        &self,
        accounts: Option<HashSet<u64>>,
    ) -> BichonResult<HashMap<String, Option<String>>> {
        let searcher = self.create_searcher()?;

        let query: Box<dyn Query> = match accounts {
            Some(ref ids) if !ids.is_empty() => {
                let mut subqueries = Vec::new();
                for &id in ids {
                    let term = Term::from_field_u64(SchemaTools::email_fields().f_account_id, id);
                    subqueries.push((
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    ));
                }
                Box::new(BooleanQuery::new(subqueries))
            }
            Some(_) => Box::new(EmptyQuery),
            None => Box::new(AllQuery),
        };

        let mut contacts_set: HashMap<String, Option<String>> = HashMap::new();

        let top_docs = searcher
            .search(&query, &TopDocs::with_limit(1_000_000).order_by_score())
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        for (_score, doc_address) in top_docs {
            let doc: TantivyDocument = searcher
                .doc(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            for (address, name) in extract_contacts(&doc)? {
                merge_contact(&mut contacts_set, address, name);
            }
        }
        Ok(contacts_set)
    }

    pub async fn update_envelope_tags(&self, request: TagsRequest) -> BichonResult<()> {
        if request.updates.is_empty() {
            tracing::warn!("update_envelope_tags: request is empty, nothing to update");
            return Ok(());
        }
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        // Legal hold: tag edits rewrite the envelope index for the account.
        // A held account's messages must stay findable and classified exactly
        // as they were at the hold date — folder/tag filters are part of how
        // compliance locates and produces evidence — so refuse metadata edits
        // for any held account. In the community edition `legal_hold` is always
        // false, so this guard is a no-op there.
        for account_id in request.updates.keys() {
            let account = AccountModel::get(*account_id)?;
            if account.is_on_hold() {
                return Err(raise_error!(
                    format!(
                        "Account {} ({}) is under a legal hold; editing message metadata (tags) is disabled while the hold is active",
                        account.id, account.email
                    ),
                    ErrorCode::Forbidden
                ));
            }
        }

        let searcher = self.create_searcher()?;
        let mut writer = self.index_writer.lock().await;

        let f = SchemaTools::email_fields();
        let f_tags = f.f_tags;
        let f_id = f.f_id;
        let deduplicated_updates: HashMap<u64, HashSet<String>> = request
            .updates
            .into_iter()
            .map(|(account_id, envelope_ids)| (account_id, envelope_ids.into_iter().collect()))
            .collect();

        let mut operations = Vec::new();

        for (account_id, envelope_ids) in &deduplicated_updates {
            for eid in envelope_ids {
                let query = self.envelope_query(*account_id, eid);
                let docs = searcher
                    .search(query.as_ref(), &TopDocs::with_limit(1).order_by_score())
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

                if let Some((_, doc_address)) = docs.first() {
                    let old_doc: TantivyDocument = searcher
                        .doc(*doc_address)
                        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

                    let mut current_tags =
                        crate::store::tantivy::read_facet_tags(&old_doc, f_tags);
                    crate::store::tantivy::apply_tag_action(
                        &mut current_tags,
                        &request.action,
                        &request.tags,
                    );

                    let new_doc = rebuild_envelope_doc(&old_doc, current_tags, |hash| {
                        match BLOB_MANAGER.get_email(hash) {
                            Ok(Some(bytes)) => Some(bytes.to_vec()),
                            Ok(None) => {
                                tracing::warn!(
                                    content_hash = hash,
                                    "EML not found in blob store during tag update"
                                );
                                None
                            }
                            Err(e) => {
                                tracing::warn!(
                                    content_hash = hash,
                                    error = %e,
                                    "Failed to fetch EML during tag update"
                                );
                                None
                            }
                        }
                    }, None, None);

                    let delete_term = Term::from_field_text(f_id, eid);
                    operations.push(UserOperation::Delete(delete_term));
                    operations.push(UserOperation::Add(new_doc));
                }
            }
        }

        writer
            .run(operations)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        // commit
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        Ok(())
    }

    /// Replaces the presentation fields a repair re-derived from the archived
    /// EML.
    ///
    /// Identity, timestamps, tags, cleanup state and attachment metadata are
    /// copied from the existing document — see [`DerivedFieldOverrides`] for
    /// the allow-list. This is the index half of `repair-message`: blob
    /// integrity and document correctness are independent, so a healthy blob
    /// can still hold a document decoded by a buggy build.
    ///
    /// Returns `true` when the document existed and was rewritten.
    pub async fn update_envelope_derived_fields(
        &self,
        account_id: u64,
        envelope_id: &str,
        overrides: DerivedFieldOverrides,
    ) -> BichonResult<bool> {
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        // Legal hold: the same reason `update_envelope_tags` refuses metadata
        // edits — rewriting the document changes what searches return for a
        // held account. A no-op in the community edition, where holds are off.
        let account = AccountModel::get(account_id)?;
        if account.is_on_hold() {
            return Err(raise_error!(
                format!(
                    "Account {} ({}) is under a legal hold; rewriting message metadata is disabled while the hold is active",
                    account.id, account.email
                ),
                ErrorCode::Forbidden
            ));
        }

        let f = SchemaTools::email_fields();
        let searcher = self.create_searcher()?;
        let query = self.envelope_query(account_id, envelope_id);
        let docs = searcher
            .search(query.as_ref(), &TopDocs::with_limit(1).order_by_score())
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let Some((_, doc_address)) = docs.first() else {
            return Ok(false);
        };
        let old_doc: TantivyDocument = searcher
            .doc(*doc_address)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        // `as_facet()` yields the encoded form, which `add_facet` rejects.
        // Decode through `Facet::from_encoded`, exactly like the tag path.
        let tags: Vec<String> = old_doc
            .get_all(f.f_tags)
            .filter_map(|v| v.as_facet())
            .filter_map(|encoded| {
                Facet::from_encoded(encoded.as_bytes().to_vec())
                    .ok()
                    .map(|facet| facet.to_string())
            })
            .collect();
        let new_doc = rebuild_envelope_doc_with_overrides(
            &old_doc,
            tags,
            |hash| match BLOB_MANAGER.get_email(hash) {
                Ok(bytes) => bytes.map(|b| b.to_vec()),
                Err(e) => {
                    warn!(
                        content_hash = hash,
                        error = %e,
                        "failed to read EML during derived-field repair"
                    );
                    None
                }
            },
            None,
            None,
            &overrides,
        );
        let mut writer = self.index_writer.lock().await;
        writer
            .run([
                UserOperation::Delete(Term::from_field_text(f.f_id, envelope_id)),
                UserOperation::Add(new_doc),
            ])
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Ok(true)
    }

    /// Mark archived messages as moved out of their source mailbox.
    ///
    /// Called by source-mailbox cleanup right after a message was moved into
    /// `bichon_auto_created_trash`. Candidate collection filters on the flag, so
    /// a moved message does not occupy a slot in every later run — without it
    /// the oldest (= first moved) messages would fill the per-run cap forever.
    ///
    /// Mirrors [`Self::update_envelope_tags`]: tantivy cannot patch one field,
    /// so each document is deleted and re-added through
    /// [`rebuild_envelope_doc`], which is what keeps the body, attachment names
    /// and trigram siblings from being lost. Idempotent — an already-flagged
    /// document is left untouched.
    ///
    /// Returns how many documents were newly flagged. A message that could not
    /// be flagged is not an error: the move already happened, and the ledger is
    /// still the record that purge relies on.
    pub async fn mark_cleanup_moved(
        &self,
        account_id: u64,
        envelope_ids: &[String],
    ) -> BichonResult<usize> {
        if envelope_ids.is_empty() {
            return Ok(0);
        }
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;

        let f = SchemaTools::email_fields();
        let f_cleanup_moved = f.f_cleanup_moved;
        let f_id = f.f_id;
        let searcher = self.create_searcher()?;
        let mut writer = self.index_writer.lock().await;

        let mut operations = Vec::new();
        let mut flagged = 0usize;
        for eid in envelope_ids {
            let query = self.envelope_query(account_id, eid);
            let docs = searcher
                .search(query.as_ref(), &TopDocs::with_limit(1).order_by_score())
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let Some((_, doc_address)) = docs.first() else {
                continue;
            };
            let old_doc: TantivyDocument = searcher
                .doc(*doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            if old_doc
                .get_first(f_cleanup_moved)
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                continue;
            }

            // Tags are re-added from the old document by the rebuild; passing
            // an empty iterator would drop them, so carry them explicitly.
            let tags = crate::store::tantivy::read_facet_tags(&old_doc, f.f_tags);

            let new_doc = rebuild_envelope_doc(
                &old_doc,
                tags,
                |hash| {
                    match BLOB_MANAGER.get_email(hash) {
                        Ok(Some(bytes)) => Some(bytes.to_vec()),
                        Ok(None) => {
                            tracing::warn!(
                                content_hash = hash,
                                "EML not found in blob store while marking a cleanup move"
                            );
                            None
                        }
                        Err(e) => {
                            tracing::warn!(
                                content_hash = hash,
                                error = %e,
                                "Failed to fetch EML while marking a cleanup move"
                            );
                            None
                        }
                    }
                },
                None,
                Some(true),
            );

            operations.push(UserOperation::Delete(Term::from_field_text(f_id, eid)));
            operations.push(UserOperation::Add(new_doc));
            flagged += 1;
        }

        if operations.is_empty() {
            return Ok(0);
        }
        writer
            .run(operations)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        writer
            .commit()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Ok(flagged)
    }

    /// Assign a stable IMAP UID to every document of `account_id` that has none,
    /// returning how many were assigned.
    ///
    /// This is a safety net, not a normal path: ingest assigns a UID to every
    /// document it writes, and a rebuild carries or assigns one for every
    /// document it re-creates. A document without one therefore means a restore
    /// or a hand-written index, and the caller logs it loudly for that reason.
    ///
    /// Documents are processed per mailbox in `(ingest_at, uid)` order, which is
    /// the order the downloader produced them in, so the enumeration order —
    /// which is the `imap_uid` order — stays equal to the UID order.
    ///
    /// Blocking: it takes the writer lock and fsyncs the counter reservation, so
    /// call it from a blocking context (`spawn_blocking`).
    pub async fn assign_missing_uids(&self, account_id: u64) -> BichonResult<usize> {
        let _write_guard = WRITE_GATE.acquire(BACKUP_ACQUIRE_TIMEOUT).await?;
        let searcher = self.create_searcher()?;
        let f = SchemaTools::email_fields();

        // `imap_uid` is indexed, so the zero term is a real posting list rather
        // than a scan over the account.
        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, account_id),
                    IndexRecordOption::Basic,
                )) as Box<dyn Query>,
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_imap_uid, 0),
                    IndexRecordOption::Basic,
                )) as Box<dyn Query>,
            ),
        ]);

        let total = searcher
            .search(&query, &Count)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        if total == 0 {
            return Ok(0);
        }

        // Relevance is irrelevant here — the hits are re-ordered below — but
        // `TopDocs` needs an order to become a collector.
        let hits = searcher
            .search(&query, &TopDocs::with_limit(total).order_by_score())
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        // Read the ordering key before touching the writer: the doc store is
        // what the delete/add below has to round-trip, and sorting first keeps
        // the assignment order deterministic.
        let mut ordered: Vec<(u64, i64, u32, DocAddress)> = Vec::with_capacity(hits.len());
        for (_, addr) in hits {
            let doc: TantivyDocument = searcher
                .doc(addr)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let mailbox_id = doc
                .get_first(f.f_mailbox_id)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let ingest_at = doc
                .get_first(f.f_ingest_at)
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let source_uid = doc
                .get_first(f.f_uid)
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            ordered.push((mailbox_id, ingest_at, source_uid, addr));
        }
        ordered.sort_by_key(|(mailbox_id, ingest_at, source_uid, _)| {
            (*mailbox_id, *ingest_at, *source_uid)
        });

        let mut writer = self.index_writer.lock().await;
        let mut operations = Vec::with_capacity(ordered.len() * 2);
        let mut assigned = 0usize;

        for (_, _, _, addr) in ordered {
            let old_doc: TantivyDocument = searcher
                .doc(addr)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            let eid = old_doc
                .get_first(f.f_id)
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            if eid.is_empty() {
                continue;
            }

            let uid = crate::archive::imap::stable_uid::next_uid(account_id)?;
            // Same reconstruction the tag path uses, so the non-stored fields
            // (address text, trigram siblings, body) are re-derived instead of
            // being dropped with the document.
            let new_doc = rebuild_envelope_doc(
                &old_doc,
                Vec::new(),
                |hash| match BLOB_MANAGER.get_email(hash) {
                    Ok(Some(bytes)) => Some(bytes.to_vec()),
                    Ok(None) => {
                        tracing::warn!(content_hash = hash, "EML not found in blob store");
                        None
                    }
                    Err(e) => {
                        tracing::warn!(content_hash = hash, error = %e, "failed to fetch EML");
                        None
                    }
                },
                Some(uid),
                None,
            );

            operations.push(UserOperation::Delete(Term::from_field_text(f.f_id, &eid)));
            operations.push(UserOperation::Add(new_doc));
            assigned += 1;
        }

        if assigned > 0 {
            writer
                .run(operations)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            writer
                .commit()
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            tracing::error!(
                account_id,
                assigned,
                "assigned stable IMAP UIDs to documents that had none — an ingest or \
                 rebuild path failed to assign them"
            );
        }

        Ok(assigned)
    }

    pub fn search(
        &self,
        accounts: Option<HashSet<u64>>,
        filter: EmailSearchFilter,
        page: u64,
        page_size: u64,
        desc: bool,
        sort_by: SortBy,
    ) -> BichonResult<DataPage<Envelope>> {
        let scope: Option<Vec<ViewScopeGroup>> = accounts.map(|ids| {
            ids.into_iter()
                .map(ViewScopeGroup::unbounded)
                .collect::<Vec<_>>()
        });
        self.search_inner(scope.as_deref(), filter, page, page_size, desc, sort_by)
    }

    /// Search with an explicit scope, as produced by
    /// `crate::account::access::search_scope`.
    ///
    /// The scope already encodes which accounts may be read and with which
    /// per-source filter, so `filter.account_ids` is cleared here — leaving it
    /// set would apply a second, conflicting account constraint (and would
    /// contain the view's own id, which matches no document).
    pub fn search_scoped(
        &self,
        scope: Option<Vec<ViewScopeGroup>>,
        mut filter: EmailSearchFilter,
        page: u64,
        page_size: u64,
        desc: bool,
        sort_by: SortBy,
    ) -> BichonResult<DataPage<Envelope>> {
        filter.account_ids = None;
        self.search_inner(scope.as_deref(), filter, page, page_size, desc, sort_by)
    }

    fn search_inner(
        &self,
        scope: Option<&[ViewScopeGroup]>,
        filter: EmailSearchFilter,
        page: u64,
        page_size: u64,
        desc: bool,
        sort_by: SortBy,
    ) -> BichonResult<DataPage<Envelope>> {
        crate::store::tantivy::catch_search_panic("message search", || {
            self.search_inner_unwrapped(scope, filter, page, page_size, desc, sort_by)
        })
    }

    fn search_inner_unwrapped(
        &self,
        scope: Option<&[ViewScopeGroup]>,
        filter: EmailSearchFilter,
        page: u64,
        page_size: u64,
        desc: bool,
        sort_by: SortBy,
    ) -> BichonResult<DataPage<Envelope>> {
        assert!(page > 0, "Page number must be greater than 0");
        assert!(page_size > 0, "Page size must be greater than 0");
        let query = self.filter_query(scope, filter)?;
        let searcher = self.create_searcher()?;
        let offset = (page - 1) * page_size;
        let order = if desc { Order::Desc } else { Order::Asc };
        let (mailbox_docs, total): (Vec<DocAddress>, u64) = match sort_by {
            SortBy::DATE => {
                let (docs, count): (Vec<(Option<i64>, DocAddress)>, usize) = searcher
                    .search(
                        &query,
                        &(
                            TopDocs::with_limit(page_size as usize)
                                .and_offset(offset as usize)
                                .order_by_fast_field(F_DATE, order),
                            Count,
                        ),
                    )
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                (docs.into_iter().map(|(_, addr)| addr).collect(), count as u64)
            }
            SortBy::SIZE => {
                let (docs, count): (Vec<(Option<u64>, DocAddress)>, usize) = searcher
                    .search(
                        &query,
                        &(
                            TopDocs::with_limit(page_size as usize)
                                .and_offset(offset as usize)
                                .order_by_fast_field(F_SIZE, order),
                            Count,
                        ),
                    )
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                (docs.into_iter().map(|(_, addr)| addr).collect(), count as u64)
            }
            SortBy::InternalDate => {
                let (docs, count): (Vec<(Option<i64>, DocAddress)>, usize) = searcher
                    .search(
                        &query,
                        &(
                            TopDocs::with_limit(page_size as usize)
                                .and_offset(offset as usize)
                                .order_by_fast_field(F_INTERNAL_DATE, order),
                            Count,
                        ),
                    )
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                (docs.into_iter().map(|(_, addr)| addr).collect(), count as u64)
            }
            SortBy::IngestAt => {
                let (docs, count): (Vec<(Option<i64>, DocAddress)>, usize) = searcher
                    .search(
                        &query,
                        &(
                            TopDocs::with_limit(page_size as usize)
                                .and_offset(offset as usize)
                                .order_by_fast_field(F_INGEST_AT, order),
                            Count,
                        ),
                    )
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                (docs.into_iter().map(|(_, addr)| addr).collect(), count as u64)
            }
            SortBy::Relevance => {
                // BM25 relevance: Tantivy scores the whole query. Always
                // descending (a higher score = more relevant); the `desc`
                // flag has no meaning here.
                let (docs, count): (Vec<(f32, DocAddress)>, usize) = searcher
                    .search(
                        &query,
                        &(
                            TopDocs::with_limit(page_size as usize)
                                .and_offset(offset as usize)
                                .order_by_score(),
                            Count,
                        ),
                    )
                    .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
                (docs.into_iter().map(|(_, addr)| addr).collect(), count as u64)
            }
        };

        if total == 0 {
            return Ok(DataPage {
                current_page: Some(page),
                page_size: Some(page_size),
                total_items: 0,
                items: vec![],
                total_pages: Some(0),
            });
        }
        let total_pages = total.div_ceil(page_size);
        if offset > total {
            return Ok(DataPage {
                current_page: Some(page),
                page_size: Some(page_size),
                total_items: total,
                items: vec![],
                total_pages: Some(total_pages),
            });
        }

        let mut result = Vec::new();
        let mut orphaned = 0usize;

        for doc_address in mailbox_docs {
            let doc: TantivyDocument = searcher
                .doc(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            match EnvelopeWithAttachments::from_tantivy_doc_opt(&doc)? {
                Some(document) => result.push(document.envelope),
                // A document left behind by an interrupted account deletion
                // must not fail the whole search; skip it and keep the page.
                None => orphaned += 1,
            }
        }
        if orphaned > 0 {
            warn!(
                "search: skipped {} envelope document(s) whose account or mailbox no longer exists",
                orphaned
            );
        }
        Ok(DataPage {
            current_page: Some(page),
            page_size: Some(page_size),
            total_items: total,
            items: result,
            total_pages: Some(total_pages),
        })
    }

    pub(crate) fn create_searcher(&self) -> BichonResult<Searcher> {
        self.reader
            .reload()
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Ok(self.reader.searcher())
    }

    pub fn num_messages_in_thread(
        &self,
        searcher: &Searcher,
        account_id: u64,
        thread_id: &str,
    ) -> BichonResult<u64> {
        let query = self.thread_query(account_id, thread_id);

        let agg_req: Aggregations = serde_json::from_value(json!({
            "thread_count": {
                "value_count": {
                    "field": F_THREAD_ID
                }
            }
        }))
        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let collector = AggregationCollector::from_aggs(agg_req, Default::default());

        let agg_res = searcher
            .search(query.as_ref(), &collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        Self::extract_value_count(&agg_res, "thread_count")
    }

    fn extract_value_count(agg_res: &AggregationResults, name: &str) -> BichonResult<u64> {
        let Some(result) = agg_res.0.get(name) else {
            return Err(raise_error!(
                format!("Missing aggregation result: '{}'", name),
                ErrorCode::InternalError
            ));
        };

        match result {
            AggregationResult::MetricResult(MetricResult::Count(count)) => {
                Ok(count.value.map(|v| v as u64).ok_or_else(|| {
                    raise_error!(
                        "Failed to get count value from aggregation result: value is None".into(),
                        ErrorCode::InternalError
                    )
                })?)
            }
            other => Err(raise_error!(
                format!("Unexpected aggregation result type: {other:?}"),
                ErrorCode::InternalError
            )),
        }
    }

    pub fn list_thread_envelopes(
        &self,
        account_id: u64,
        thread_id: &str,
        page: u64,
        page_size: u64,
        desc: bool,
    ) -> BichonResult<DataPage<Envelope>> {
        assert!(page > 0, "Page number must be greater than 0");
        assert!(page_size > 0, "Page size must be greater than 0");
        let searcher = self.create_searcher()?;
        let total = self.num_messages_in_thread(&searcher, account_id, thread_id)?;
        if total == 0 {
            return Ok(DataPage {
                current_page: Some(page),
                page_size: Some(page_size),
                total_items: 0,
                items: vec![],
                total_pages: Some(0),
            });
        }
        let offset = (page - 1) * page_size;
        let total_pages = total.div_ceil(page_size);
        if offset > total {
            return Ok(DataPage {
                current_page: Some(page),
                page_size: Some(page_size),
                total_items: total,
                items: vec![],
                total_pages: Some(total_pages),
            });
        }

        let query = self.thread_query(account_id, thread_id);

        let order = if desc { Order::Desc } else { Order::Asc };
        let thread_docs: Vec<(Option<i64>, DocAddress)> = searcher
            .search(
                query.as_ref(),
                &TopDocs::with_limit(page_size as usize)
                    .and_offset(offset as usize)
                    .order_by_fast_field(F_DATE, order),
            )
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
        let mut result = Vec::new();
        let mut orphaned = 0usize;

        for (_, doc_address) in thread_docs {
            let doc: TantivyDocument = searcher
                .doc(doc_address)
                .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;
            match EnvelopeWithAttachments::from_tantivy_doc_opt(&doc)? {
                Some(document) => result.push(document.envelope),
                None => orphaned += 1,
            }
        }
        if orphaned > 0 {
            warn!(
                "thread view: skipped {} envelope document(s) whose account or mailbox no longer exists",
                orphaned
            );
        }
        Ok(DataPage {
            current_page: Some(page),
            page_size: Some(page_size),
            total_items: total,
            items: result,
            total_pages: Some(total_pages),
        })
    }

    /// Top 10 sender addresses among the messages in `accounts`.
    ///
    /// Same scope semantics as [`account_scope_query`]: `None` covers every
    /// account, `Some(empty)` matches nothing. The dashboard uses this with
    /// the caller's readable accounts so a privacy administrator (root
    /// without mail access) cannot see the archive-wide sender list (#451).
    pub fn top_10_senders(&self, accounts: &Option<HashSet<u64>>) -> BichonResult<Vec<Group>> {
        let searcher = self.create_searcher()?;
        let query = account_scope_query(accounts);
        let aggregations: Aggregations = serde_json::from_value(json!({
            "top_from_values": {
                "terms": {
                    "field": F_FROM,
                    "size": 10
                }
            }
        }))
        .unwrap();
        let agg_collector = AggregationCollector::from_aggs(aggregations, Default::default());
        let agg_results = searcher
            .search(&query, &agg_collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut senders = Vec::new();
        if let Some(AggregationResult::BucketResult(BucketResult::Terms { buckets, .. })) =
            agg_results.0.get("top_from_values")
        {
            for entry in buckets {
                if let Key::Str(sender) = &entry.key {
                    senders.push(Group {
                        key: sender.clone(),
                        count: entry.doc_count,
                        account_id: None,
                    });
                }
            }
        }
        Ok(senders)
    }

    pub fn get_dashboard_stats(
        &self,
        accounts: &Option<HashSet<u64>>,
    ) -> BichonResult<DashboardStats> {
        let searcher = self.create_searcher()?;
        let now_ms = utc_now!();
        let week_ago_ms = (Utc::now() - Duration::from_secs(60 * 60 * 24 * 30)).timestamp_millis();

        let aggregations: Aggregations = serde_json::from_value(json!({
            "total_size": {
                "sum": { "field": F_SIZE }
            },
            "recent_30d_histogram": {
                "histogram": {
                    "field": F_DATE,
                    "interval": 86400000,
                    "hard_bounds": {
                        "min": week_ago_ms,
                        "max": now_ms
                    }
                }
            },
            "top_from_values": {
                "terms": {
                    "field": F_FROM,
                    "size": 10
                }
            },
            "top_account_values": {
                "terms": {
                    "field": F_ACCOUNT_ID,
                    "size": 10
                }
            },
            "attachment_stats": {
                "range": {
                    "field": F_REGULAR_ATTACHMENT_COUNT,
                    "ranges": [
                        { "to": 1, "key": "no_attachment" },
                        { "from": 1, "key": "has_attachment" }
                    ]
                }
            }
        }))
        .unwrap();

        let query = account_scope_query(accounts);

        let agg_collector = AggregationCollector::from_aggs(aggregations, Default::default());
        let agg_results = searcher
            .search(&query, &agg_collector)
            .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::InternalError))?;

        let mut stats = DashboardStats::default();
        let total_size = agg_results.0.get("total_size").ok_or_else(|| {
            raise_error!(
                "missing 'total_size' aggregation result".into(),
                ErrorCode::InternalError
            )
        })?;

        if let AggregationResult::MetricResult(MetricResult::Sum(v)) = total_size {
            let total_size = v.value.map(|v| v as u64).ok_or_else(|| {
                raise_error!(
                    "'total_size' sum metric has no value".into(),
                    ErrorCode::InternalError
                )
            })?;
            stats.total_size_bytes = total_size;
        }

        let recent_30d_histogram = agg_results.0.get("recent_30d_histogram").ok_or_else(|| {
            raise_error!(
                "missing 'recent_30d_histogram' aggregation result".into(),
                ErrorCode::InternalError
            )
        })?;

        let mut recent_activity = Vec::with_capacity(31);
        if let AggregationResult::BucketResult(BucketResult::Histogram { buckets, .. }) =
            recent_30d_histogram
        {
            if let BucketEntries::Vec(bucket_list) = buckets {
                for entry in bucket_list {
                    if let Key::F64(ms) = entry.key {
                        recent_activity.push(TimeBucket {
                            timestamp_ms: ms as i64,
                            count: entry.doc_count,
                        });
                    }
                }
            }
        }
        stats.recent_activity = recent_activity;
        let mut top_senders = Vec::with_capacity(11);
        let top_from_values = agg_results.0.get("top_from_values").unwrap();
        if let AggregationResult::BucketResult(BucketResult::Terms { buckets, .. }) =
            top_from_values
        {
            for entry in buckets {
                if let Key::Str(sender) = &entry.key {
                    top_senders.push(Group {
                        key: sender.clone(),
                        count: entry.doc_count,
                        account_id: None,
                    });
                }
            }
        }
        stats.top_senders = top_senders;

        let mut top_accounts = Vec::with_capacity(11);
        let top_account_values = agg_results.0.get("top_account_values").unwrap();
        if let AggregationResult::BucketResult(BucketResult::Terms { buckets, .. }) =
            top_account_values
        {
            for entry in buckets {
                if let Key::U64(account_id) = &entry.key {
                    match AccountModel::get(*account_id) {
                        Ok(account) => {
                            top_accounts.push(Group {
                                key: account.email,
                                account_id: Some(*account_id),
                                count: entry.doc_count,
                            });
                        }
                        Err(e) => {
                            warn!(
                                account_id = account_id,
                                error = %e,
                                "orphaned account index detected, scheduling cleanup"
                            );
                            let account_id = *account_id;
                            tokio::spawn(async move {
                                if let Err(e) =
                                    ENVELOPE_MANAGER.delete_account_envelopes(account_id).await
                                {
                                    tracing::error!(
                                        account_id = account_id,
                                        error = %e,
                                        "failed to cleanup envelope index"
                                    );
                                }
                            });
                        }
                    }
                }
            }
        }
        stats.top_accounts = top_accounts;

        let attachment_stats = agg_results.0.get("attachment_stats").unwrap();
        if let AggregationResult::BucketResult(BucketResult::Range { buckets, .. }) =
            attachment_stats
        {
            match buckets {
                BucketEntries::Vec(bucket_vec) => {
                    for entry in bucket_vec {
                        match entry.key.to_string().as_str() {
                            "no_attachment" => {
                                stats.without_attachment_count = entry.doc_count;
                            }
                            "has_attachment" => {
                                stats.with_attachment_count = entry.doc_count;
                            }
                            _ => {}
                        }
                    }
                }
                BucketEntries::HashMap(bucket_map) => {
                    if let Some(entry) = bucket_map.get("no_attachment") {
                        stats.without_attachment_count = entry.doc_count;
                    }
                    if let Some(entry) = bucket_map.get("has_attachment") {
                        stats.with_attachment_count = entry.doc_count;
                    }
                }
            }
        }
        Ok(stats)
    }
}

/// Presentation fields re-derived from the archived EML by a repair.
///
/// This is an explicit allow-list: only fields named here are ever replaced.
/// Every other stored field — identity (`id`, `uid`, `imap_uid`, `thread_id`,
/// `content_hash`, `message_id`), timestamps, state (`tags`, `cleanup_moved`),
/// attachment metadata — is copied verbatim from the existing document.
/// `None` means "keep the stored value".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DerivedFieldOverrides {
    pub subject: Option<String>,
    pub preview: Option<String>,
    pub from: Option<String>,
    /// Outer `None` keeps the stored value; `Some(None)` clears it (the
    /// reparsed message has no display name).
    pub from_name: Option<Option<String>>,
    /// See [`Self::from_name`].
    pub wire_from: Option<Option<String>>,
    /// Re-extracted body text. `None` means "re-extract it from the blob".
    pub body: Option<String>,
}

/// Rebuild an envelope document from an existing one, replacing its tags.
///
/// `body_of` supplies the raw EML for a content hash — the live tag-update path
/// reads it from the blob store, the regression test from an in-memory cache.
///
/// `imap_uid_override` replaces the stored stable UID. The tag path passes
/// `None`, which carries the stored value verbatim (UIDs are write-once); the
/// backfill passes `Some(uid)` for documents that never had one.
///
/// Every non-stored text field is re-derived here: the word-level address text,
/// their trigram siblings, the attachment names and the body. `field_values()`
/// only returns *stored* fields, so anything not stored would silently vanish
/// from the rebuilt document otherwise. Shared by the live path and the test so
/// the two cannot drift.
fn rebuild_envelope_doc(
    old_doc: &TantivyDocument,
    new_tags: impl IntoIterator<Item = String>,
    body_of: impl Fn(&str) -> Option<Vec<u8>>,
    imap_uid_override: Option<u32>,
    cleanup_moved_override: Option<bool>,
) -> TantivyDocument {
    rebuild_envelope_doc_with_overrides(
        old_doc,
        new_tags,
        body_of,
        imap_uid_override,
        cleanup_moved_override,
        &DerivedFieldOverrides::default(),
    )
}

fn rebuild_envelope_doc_with_overrides(
    old_doc: &TantivyDocument,
    new_tags: impl IntoIterator<Item = String>,
    body_of: impl Fn(&str) -> Option<Vec<u8>>,
    imap_uid_override: Option<u32>,
    cleanup_moved_override: Option<bool>,
    overrides: &DerivedFieldOverrides,
) -> TantivyDocument {
    let f = SchemaTools::email_fields();
    let mut new_doc = TantivyDocument::new();

    // Stored fields, except tags (re-added at the end) and the fields an
    // override replaces. Skipping the override must happen *here*: copying the
    // stored value and then adding a second one would leave the stale value
    // first, and `get_first` would keep reading it.
    for (field, value) in old_doc.field_values() {
        if field == f.f_tags
            || (imap_uid_override.is_some() && field == f.f_imap_uid)
            || (cleanup_moved_override.is_some() && field == f.f_cleanup_moved)
            || (overrides.subject.is_some() && field == f.f_subject)
            || (overrides.preview.is_some() && field == f.f_preview)
            || (overrides.from.is_some() && field == f.f_from)
            || (overrides.from_name.is_some() && field == f.f_from_name)
            || (overrides.wire_from.is_some() && field == f.f_wire_from)
        {
            continue;
        }
        new_doc.add_field_value(field, value);
    }

    // The replaced stored values themselves. They go in after the copy loop
    // because the loop above skipped them.
    if let Some(value) = &overrides.subject {
        new_doc.add_text(f.f_subject, value);
    }
    if let Some(value) = &overrides.preview {
        new_doc.add_text(f.f_preview, value);
    }
    if let Some(value) = &overrides.from {
        new_doc.add_text(f.f_from, value);
    }
    if let Some(Some(value)) = &overrides.from_name {
        new_doc.add_text(f.f_from_name, value);
    }
    if let Some(Some(value)) = &overrides.wire_from {
        new_doc.add_text(f.f_wire_from, value);
    }

    // Non-stored text fields: word level plus trigram siblings. `subject` is
    // stored, but its trigram sibling is not. An overridden value must feed
    // the sibling too, or search would keep matching the stale text.
    let values_of = |field: Field| -> Vec<String> {
        old_doc
            .get_all(field)
            .filter_map(|v| v.as_str().map(String::from))
            .collect()
    };
    let subject_values = match &overrides.subject {
        Some(value) => vec![value.clone()],
        None => values_of(f.f_subject),
    };
    for s in &subject_values {
        new_doc.add_text(f.f_subject_tri, s);
    }

    let from_values = match &overrides.from {
        Some(value) => vec![value.clone()],
        None => values_of(f.f_from),
    };
    for s in &from_values {
        new_doc.add_text(f.f_from_text, s);
        new_doc.add_text(f.f_from_text_tri, s);
    }
    // The stored name/original address are copied by the generic loop above;
    // their searchable copies have to be rebuilt like `from`.
    let from_name_values = match &overrides.from_name {
        Some(value) => value.iter().cloned().collect(),
        None => values_of(f.f_from_name),
    };
    let wire_from_values = match &overrides.wire_from {
        Some(value) => value.iter().cloned().collect(),
        None => values_of(f.f_wire_from),
    };
    for s in from_name_values.iter().chain(wire_from_values.iter()) {
        new_doc.add_text(f.f_from_text, s);
        new_doc.add_text(f.f_from_text_tri, s);
    }
    for val in old_doc.get_all(f.f_to) {
        if let Some(s) = val.as_str() {
            new_doc.add_text(f.f_to_text, s);
            new_doc.add_text(f.f_to_text_tri, s);
        }
    }
    for val in old_doc.get_all(f.f_cc) {
        if let Some(s) = val.as_str() {
            new_doc.add_text(f.f_cc_text, s);
            new_doc.add_text(f.f_cc_text_tri, s);
        }
    }
    for val in old_doc.get_all(f.f_bcc) {
        if let Some(s) = val.as_str() {
            new_doc.add_text(f.f_bcc_text, s);
            new_doc.add_text(f.f_bcc_text_tri, s);
        }
    }

    // Attachment-name fields, rebuilt from the stored f_attachments JSON.
    if let Some(json_str) = old_doc
        .get_first(f.f_attachments)
        .and_then(|v| v.as_str())
    {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str(json_str) {
            for att in arr {
                let is_inline = att
                    .get("inline")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let has_cid = att
                    .get("content_id")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);
                if is_inline && has_cid {
                    continue;
                }
                if let Some(filename) = att
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    new_doc.add_text(f.f_attachment_name_text, filename);
                    new_doc.add_text(f.f_attachment_name_text_tri, filename);
                    new_doc.add_text(f.f_attachment_name_exact, filename);
                }
            }
        }
    }

    // Body text: the repair path already parsed the EML, so use its text
    // directly. Otherwise re-extract it from the stored EML.
    if let Some(body) = &overrides.body {
        if !body.is_empty() {
            new_doc.add_text(f.f_body, body);
        }
    } else if let Some(content_hash) = old_doc
        .get_first(f.f_content_hash)
        .and_then(|v| v.as_str())
    {
        if let Some(eml_bytes) = body_of(content_hash) {
            if let Some(message) = MessageParser::new().parse(&eml_bytes) {
                let text = crate::envelope::extractor::first_body_text(&message)
                    .or_else(|| {
                        crate::envelope::extractor::first_body_html(&message)
                            .map(|html| extract_text(&html))
                    })
                    .unwrap_or_default();
                let body_text = crate::utils::normalize_whitespace(&text);
                if !body_text.is_empty() {
                    new_doc.add_text(f.f_body, &body_text);
                }
            }
        }
    }

    for tag in new_tags {
        new_doc.add_facet(f.f_tags, &tag);
    }

    if let Some(uid) = imap_uid_override {
        new_doc.add_u64(f.f_imap_uid, uid as u64);
    }
    if let Some(moved) = cleanup_moved_override {
        new_doc.add_bool(f.f_cleanup_moved, moved);
    }

    new_doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::tags::TagAction;
    use crate::store::tantivy::tokenizers::{tri_query, EuroTokenizer};
    use serde_json::json;
    use tantivy::{
        collector::Count,
        query::{QueryParser, TermQuery},
        schema::IndexRecordOption,
        Index, Term,
    };

    /// Build a complete test document with known values across all
    /// stored and non-stored fields so we can verify reconstruction.
    fn build_test_doc() -> TantivyDocument {
        let f = SchemaTools::email_fields();
        let mut doc = TantivyDocument::new();

        doc.add_text(f.f_id, "test-eid-001");
        doc.add_text(f.f_message_id, "<test@msg.id>");
        doc.add_u64(f.f_account_id, 1);
        doc.add_u64(f.f_mailbox_id, 10);
        doc.add_u64(f.f_uid, 100);
        doc.add_u64(f.f_imap_uid, 4242);
        doc.add_text(f.f_subject, "Test Subject Line");
        doc.add_text(f.f_subject_tri, "Test Subject Line");
        doc.add_text(f.f_body, "the quick brown fox jumps over the lazy dog");
        doc.add_text(f.f_preview, "the quick brown fox...");
        doc.add_text(f.f_content_hash, "test-content-hash-001");
        // f_from / f_from_text carry the same data, and the trigram sibling mirrors them
        doc.add_text(f.f_from, "alice@example.com");
        doc.add_text(f.f_from_text, "alice@example.com");
        doc.add_text(f.f_from_text_tri, "alice@example.com");
        doc.add_text(f.f_to, "bob@example.com");
        doc.add_text(f.f_to_text, "bob@example.com");
        doc.add_text(f.f_to_text_tri, "bob@example.com");
        doc.add_text(f.f_cc, "carol@example.com");
        doc.add_text(f.f_cc_text, "carol@example.com");
        doc.add_text(f.f_cc_text_tri, "carol@example.com");
        doc.add_text(f.f_bcc, "dave@example.com");
        doc.add_text(f.f_bcc_text, "dave@example.com");
        doc.add_text(f.f_bcc_text_tri, "dave@example.com");
        doc.add_i64(f.f_date, 1_700_000_000_000);
        doc.add_i64(f.f_internal_date, 1_700_000_000_000);
        doc.add_i64(f.f_ingest_at, 1_700_000_000_000);
        doc.add_u64(f.f_size, 999);
        doc.add_text(f.f_thread_id, "thread-xyz");

        // Attachment metadata (stored as JSON).
        let atts = json!([{
            "filename": "invoice.pdf",
            "file_type": "application/pdf",
            "inline": false,
            "size": 5000,
            "content_id": null,
            "content_hash": "att-hash-pdf",
            "is_message": false
        }]);
        doc.add_text(f.f_attachments, atts.to_string());
        doc.add_text(f.f_attachment_name_text, "invoice.pdf");
        doc.add_text(f.f_attachment_name_text_tri, "invoice.pdf");
        doc.add_text(f.f_attachment_name_exact, "invoice.pdf");
        doc.add_text(f.f_attachment_ext, "pdf");
        doc.add_text(f.f_attachment_category, "document");
        doc.add_text(f.f_attachment_content_type, "application/pdf");
        doc.add_text(f.f_attachment_content_hash, "att-hash-pdf");
        doc.add_u64(f.f_attachment_count, 1);
        doc.add_u64(f.f_regular_attachment_count, 1);
        doc.add_u64(f.f_shard_id, 0);

        // Initial tags.
        doc.add_facet(f.f_tags, "/inbox");
        doc.add_facet(f.f_tags, "/unread");

        doc
    }

    /// Drive the **production** reconstruction with an in-memory EML cache
    /// standing in for the blob store. Deliberately a thin wrapper: the test used
    /// to carry its own copy of the logic, and the copy silently missed the
    /// trigram fields when they were added.
    fn reconstruct_for_test(
        old_doc: &TantivyDocument,
        new_tags: &HashSet<String>,
        eml_cache: &HashMap<String, Vec<u8>>,
    ) -> TantivyDocument {
        rebuild_envelope_doc(
            old_doc,
            new_tags.iter().cloned(),
            |hash| eml_cache.get(hash).cloned(),
            None,
            None,
        )
    }

    /// Read a document's tags back as display paths (`/inbox`).
    ///
    /// `as_facet()` yields tantivy's *encoded* form, which has no leading `/`.
    /// Feeding that straight back into `add_facet` panics, so every read has to
    /// go through `Facet::from_encoded` — the same conversion the production tag
    /// update uses.
    fn tag_paths(doc: &TantivyDocument) -> Vec<String> {
        let f = SchemaTools::email_fields();
        let mut out: Vec<String> = doc
            .get_all(f.f_tags)
            .filter_map(|v| v.as_facet())
            .filter_map(|encoded| {
                Facet::from_encoded(encoded.as_bytes().to_vec())
                    .ok()
                    .map(|facet| facet.to_string())
            })
            .collect();
        out.sort();
        out
    }

    /// Snapshot every field of a document as `name -> sorted values`, so two
    /// documents can be compared field-by-field. Only stored fields are visible
    /// here, which is exactly what a rebuild has to round-trip.
    fn field_snapshot(doc: &TantivyDocument) -> std::collections::BTreeMap<String, Vec<String>> {
        use tantivy::schema::FieldType;
        let schema = SchemaTools::email_schema();
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for (field, value) in doc.field_values() {
            let name = schema.get_field_name(field).to_string();
            // Extract the typed value, not the debug form: `{value:?}` prints
            // the whole backing container, which differs between a copied and a
            // re-added value even when the value itself is identical.
            let rendered = match schema.get_field_entry(field).field_type() {
                FieldType::U64(_) => value.as_u64().map(|v| v.to_string()),
                FieldType::I64(_) => value.as_i64().map(|v| v.to_string()),
                FieldType::Bool(_) => value.as_bool().map(|v| v.to_string()),
                FieldType::Str(_) => value.as_str().map(|v| v.to_string()),
                FieldType::Facet(_) => value.as_facet().map(|v| v.to_string()),
                _ => None,
            };
            if let Some(rendered) = rendered {
                out.entry(name).or_default().push(rendered);
            }
        }
        for values in out.values_mut() {
            values.sort();
        }
        out
    }

    /// The same indexed document must survive every in-place edit intact.
    ///
    /// Tantivy has no field-level update: tags and the cleanup-move marker are
    /// both applied by deleting the document and re-adding a rebuilt copy. If
    /// the rebuild ever drops a field, the loss is silent — the message stays
    /// findable but loses its body, attachment names or trigram siblings.
    ///
    /// This drives the exact production reconstruction through a tag add, a tag
    /// overwrite and a cleanup-move mark, and asserts that every field other
    /// than the one being edited is byte-for-byte unchanged at each step.
    #[test]
    fn tags_and_the_move_marker_leave_every_other_field_intact() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let eml = b"From: alice@example.com
                         Subject: Test
                         Message-ID: <test@msg.id>
                         
                         the quick brown fox jumps over the lazy dog
";
        let mut eml_cache = HashMap::new();
        eml_cache.insert("test-content-hash-001".to_string(), eml.to_vec());

        // Read the live document back the way production does: through the
        // searcher, so only STORED fields are present. Rebuilding from an
        // in-memory document would include fields the index never keeps and
        // hide real regressions behind false duplicates.
        let read_back = |index: &Index| -> TantivyDocument {
            let reader = index.reader().unwrap();
            reader.reload().unwrap();
            let searcher = reader.searcher();
            let query = TermQuery::new(
                Term::from_field_text(f.f_id, "test-eid-001"),
                IndexRecordOption::Basic,
            );
            let hits = searcher
                .search(&query, &TopDocs::with_limit(1).order_by_score())
                .unwrap();
            assert_eq!(hits.len(), 1, "the test document must be indexed");
            searcher.doc(hits[0].1).unwrap()
        };

        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer.add_document(build_test_doc()).unwrap();
            writer.commit().unwrap();
        }

        let baseline = field_snapshot(&read_back(&index));

        // Every edit is a real index round trip: rebuild, delete, re-add,
        // commit, read back.
        let apply = |tags: Vec<String>, moved: Option<bool>| -> TantivyDocument {
            let old = read_back(&index);
            let new_doc = rebuild_envelope_doc(
                &old,
                tags,
                |hash| eml_cache.get(hash).cloned(),
                None,
                moved,
            );
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer.delete_term(Term::from_field_text(f.f_id, "test-eid-001"));
            writer.add_document(new_doc).unwrap();
            writer.commit().unwrap();
            drop(writer);
            read_back(&index)
        };

        let assert_unchanged_except = |doc: &TantivyDocument, excluded: &[&str], step: &str| {
            let after = field_snapshot(doc);
            for (name, values) in &baseline {
                if excluded.contains(&name.as_str()) {
                    continue;
                }
                assert_eq!(
                    after.get(name),
                    Some(values),
                    "field '{name}' changed during {step}"
                );
            }
        };

        // ── 1. Add a tag ────────────────────────────────────────────
        let mut tags: HashSet<String> = tag_paths(&read_back(&index)).into_iter().collect();
        tags.insert("/new-tag".to_string());
        let after_add = apply(tags.iter().cloned().collect(), None);
        assert_unchanged_except(&after_add, &["tags"], "a tag add");
        assert!(
            tag_paths(&after_add).contains(&"/new-tag".to_string()),
            "the added tag must be present"
        );

        // ── 2. Overwrite the tag set ────────────────────────────────
        let after_overwrite = apply(vec!["/only-this".to_string()], None);
        assert_unchanged_except(&after_overwrite, &["tags"], "a tag overwrite");
        assert_eq!(tag_paths(&after_overwrite), vec!["/only-this".to_string()]);

        // ── 3. Mark it as moved by cleanup ──────────────────────────
        let after_moved = apply(vec!["/only-this".to_string()], Some(true));
        assert_unchanged_except(
            &after_moved,
            &["tags", "cleanup_moved"],
            "a cleanup-move mark",
        );
        assert_eq!(
            tag_paths(&after_moved),
            vec!["/only-this".to_string()],
            "the tags written in step 2 must survive step 3"
        );
        assert_eq!(
            after_moved
                .get_all(f.f_cleanup_moved)
                .filter_map(|v| v.as_bool())
                .collect::<Vec<_>>(),
            vec![true],
            "exactly one marker value"
        );

        // ── 4. A later tag edit must not reset the marker ───────────
        let after_later_tag_edit = apply(vec!["/later".to_string()], None);
        assert_unchanged_except(&after_later_tag_edit, &["tags"], "a tag edit after the move");
        assert_eq!(
            after_later_tag_edit
                .get_all(f.f_cleanup_moved)
                .filter_map(|v| v.as_bool())
                .collect::<Vec<_>>(),
            vec![true],
            "a tag edit must carry the cleanup marker forward"
        );
    }

    #[test]
    fn update_tags_preserves_non_stored_fields() {
        let f = SchemaTools::email_fields();

        // ---- setup: in-memory index + document --------------------
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");
            let doc = build_test_doc();
            writer.add_document(doc).unwrap();
            writer.commit().unwrap();
        } // drop writer so the next one can acquire the lock

        // ---- build a minimal EML so body reconstruction works ------
        let eml = b"From: alice@example.com\r\n\
                         To: bob@example.com\r\n\
                         Subject: Test\r\n\
                         Date: Thu, 01 Jan 2023 00:00:00 +0000\r\n\
                         Message-ID: <test@msg.id>\r\n\
                         \r\n\
                         the quick brown fox jumps over the lazy dog\r\n";
        let mut eml_cache = HashMap::new();
        eml_cache.insert("test-content-hash-001".to_string(), eml.to_vec());

        // ---- read old doc, reconstruct, delete + add --------------
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();
        let query = TermQuery::new(
            Term::from_field_text(f.f_id, "test-eid-001"),
            IndexRecordOption::Basic,
        );
        let hits = searcher
            .search(&query, &TopDocs::with_limit(1).order_by_score())
            .unwrap();
        assert_eq!(hits.len(), 1);

        let old_doc: TantivyDocument = searcher.doc(hits[0].1).unwrap();

        let mut new_tags = HashSet::new();
        new_tags.insert("/important".to_string());
        new_tags.insert("/inbox".to_string());

        let new_doc = reconstruct_for_test(&old_doc, &new_tags, &eml_cache);

        let mut writer2 = index
            .writer_with_num_threads(1, 15_000_000)
            .expect("writer2");
        writer2.delete_term(Term::from_field_text(f.f_id, "test-eid-001"));
        writer2.add_document(new_doc).unwrap();
        writer2.commit().unwrap();

        // ---- verify: search for non-stored fields still works -----
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        // Body text (tokenized via "euro")
        let body_parser = QueryParser::for_index(&index, vec![f.f_body]);
        let body_hits = searcher
            .search(&body_parser.parse_query("quick brown fox").unwrap(), &Count)
            .unwrap();
        assert_eq!(body_hits, 1, "body text should survive tag update");

        // from_text (tokenized via "euro")
        let from_parser = QueryParser::for_index(&index, vec![f.f_from_text]);
        let from_hits = searcher
            .search(
                &from_parser.parse_query("alice@example.com").unwrap(),
                &Count,
            )
            .unwrap();
        assert_eq!(from_hits, 1, "from_text should survive tag update");

        // to_text
        let to_parser = QueryParser::for_index(&index, vec![f.f_to_text]);
        let to_hits = searcher
            .search(&to_parser.parse_query("bob@example.com").unwrap(), &Count)
            .unwrap();
        assert_eq!(to_hits, 1, "to_text should survive tag update");

        // attachment_name_exact (STRING — not tokenized)
        let att_hits = searcher
            .search(
                &TermQuery::new(
                    Term::from_field_text(f.f_attachment_name_exact, "invoice.pdf"),
                    IndexRecordOption::Basic,
                ),
                &Count,
            )
            .unwrap();
        assert_eq!(
            att_hits, 1,
            "attachment_name_exact should survive tag update"
        );

        // Trigram siblings are not stored either, so a tag update must re-derive
        // them — otherwise fuzzy/inflectional recall silently disappears for this
        // message. `subjec` is a partial word: the word field holds `subject`,
        // never `subjec`, so only the trigram field can answer it.
        let subj_tri = searcher
            .search(&tri_query(&[f.f_subject_tri], "subjec"), &Count)
            .unwrap();
        assert_eq!(subj_tri, 1, "subject trigram should survive tag update");

        let name_tri = searcher
            .search(&tri_query(&[f.f_attachment_name_text_tri], "invoic"), &Count)
            .unwrap();
        assert_eq!(
            name_tri, 1,
            "attachment-name trigram should survive tag update"
        );

        // Updated tags
        let tags_hits = searcher
            .search(
                &TermQuery::new(
                    Term::from_facet(f.f_tags, &Facet::from_text("/important").unwrap()),
                    IndexRecordOption::Basic,
                ),
                &Count,
            )
            .unwrap();
        assert_eq!(tags_hits, 1, "new tag /important should be present");

        // Old tag /unread should be gone since we overwrote with new_tags
        let old_tag_hits = searcher
            .search(
                &TermQuery::new(
                    Term::from_facet(f.f_tags, &Facet::from_text("/unread").unwrap()),
                    IndexRecordOption::Basic,
                ),
                &Count,
            )
            .unwrap();
        assert_eq!(old_tag_hits, 0, "old tag /unread should have been removed");

        // The stable IMAP UID is stored, so a tag update carries it verbatim:
        // it is write-once, and re-minting it would move the message for every
        // incremental IMAP client that already fetched it.
        let uid_hits = searcher
            .search(
                &TermQuery::new(
                    Term::from_field_u64(f.f_imap_uid, 4242),
                    IndexRecordOption::Basic,
                ),
                &Count,
            )
            .unwrap();
        assert_eq!(uid_hits, 1, "stable IMAP UID should survive a tag update");
    }

    /// Regression for the bulk "Update Tags" 500: existing tags read from the
    /// stored document must be decoded back to `/tag` paths before being
    /// re-added during the delete+re-add rebuild. Passing tantivy's encoded
    /// form (which has no leading `/`) into `add_facet` panics with
    /// `FacetParseError`.
    #[test]
    fn tag_update_keeps_existing_tags_without_panicking() {
        let f = SchemaTools::email_fields();
        let tags = |paths: &[&str]| -> HashSet<String> {
            paths.iter().map(|s| s.to_string()).collect()
        };

        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer.add_document(build_test_doc()).unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();
        let hits = searcher
            .search(
                &TermQuery::new(
                    Term::from_field_text(f.f_id, "test-eid-001"),
                    IndexRecordOption::Basic,
                ),
                &TopDocs::with_limit(1).order_by_score(),
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        let old_doc: TantivyDocument = searcher.doc(hits[0].1).unwrap();

        let rebuild_with = |action: TagAction, requested: &[&str]| -> HashSet<String> {
            let mut current = crate::store::tantivy::read_facet_tags(&old_doc, f.f_tags);
            assert_eq!(current, tags(&["/inbox", "/unread"]));
            let requested: Vec<String> = requested.iter().map(|s| s.to_string()).collect();
            crate::store::tantivy::apply_tag_action(&mut current, &action, &requested);
            let new_doc = rebuild_envelope_doc(&old_doc, current.clone(), |_| None, None, None);
            let written = crate::store::tantivy::read_facet_tags(&new_doc, f.f_tags);
            assert_eq!(written, current);
            written
        };

        assert_eq!(
            rebuild_with(TagAction::Add, &["/alternate"]),
            tags(&["/inbox", "/unread", "/alternate"])
        );
        assert_eq!(
            rebuild_with(TagAction::Remove, &["/inbox"]),
            tags(&["/unread"])
        );
        assert_eq!(
            rebuild_with(TagAction::Overwrite, &["/only"]),
            tags(&["/only"])
        );
    }

    /// The backfill path passes an override; carrying passes `None`. Either way
    /// the rebuilt document must hold exactly one stable UID.
    #[test]
    /// The whole point of the flag: a message cleanup already moved must not
    /// come back as a candidate. Candidates are ordered oldest-first and the
    /// oldest are exactly the ones already moved, so without this a run would
    /// spend its entire per-run cap re-offering the same messages and never
    /// reach newer mail.
    #[test]
    fn a_moved_message_is_not_a_cleanup_candidate() {
        let f = SchemaTools::email_fields();

        let mut moved = build_test_doc();
        moved.add_bool(f.f_cleanup_moved, true);

        let mut kept = build_test_doc();
        kept.add_bool(f.f_cleanup_moved, false);

        assert!(
            !is_cleanup_candidate_doc(&moved),
            "a moved message must be excluded"
        );
        assert!(
            is_cleanup_candidate_doc(&kept),
            "an unmoved message stays a candidate"
        );

        // A document written before the field existed reads as "not moved", so
        // upgrading does not silently hide messages.
        let legacy = build_test_doc();
        assert!(is_cleanup_candidate_doc(&legacy));
    }

    /// Setting the cleanup flag must REPLACE the stored value, never append a
    /// second one: `get_first` would keep reading the stale `false` and the
    /// message would stay a candidate forever.
    #[test]
    fn cleanup_flag_override_replaces_the_stored_value() {
        let f = SchemaTools::email_fields();
        let mut old = build_test_doc();
        old.add_bool(f.f_cleanup_moved, false);

        let flagged = rebuild_envelope_doc(&old, Vec::new(), |_| None, None, Some(true));
        let values: Vec<bool> = flagged
            .get_all(f.f_cleanup_moved)
            .filter_map(|v| v.as_bool())
            .collect();
        assert_eq!(values, vec![true], "the override must replace, not duplicate");
    }

    /// Carrying (no override) keeps whatever the document had, which is how a
    /// tag edit or a stable-UID backfill avoids resetting the flag.
    #[test]
    fn cleanup_flag_is_carried_when_not_overridden() {
        let f = SchemaTools::email_fields();
        let mut old = build_test_doc();
        old.add_bool(f.f_cleanup_moved, true);

        let carried = rebuild_envelope_doc(&old, Vec::new(), |_| None, None, None);
        let values: Vec<bool> = carried
            .get_all(f.f_cleanup_moved)
            .filter_map(|v| v.as_bool())
            .collect();
        assert_eq!(values, vec![true]);
    }

    /// A derived-field repair (issue #406) replaces only the presentation
    /// fields whose decode was wrong, and leaves every special field —
    /// identity, stable UIDs, timestamps, tags, cleanup state, attachment
    /// metadata — byte-for-byte intact.
    #[test]
    fn derived_field_overrides_replace_presentation_and_preserve_special_fields() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let mut seed = build_test_doc();
        seed.add_bool(f.f_cleanup_moved, true);
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer.add_document(seed).unwrap();
            writer.commit().unwrap();
        }

        // Production reads the old document through the searcher, so only
        // stored fields are present. Rebuilding from the in-memory fixture
        // would mask a regression behind non-stored values.
        let old = {
            let reader = index.reader().unwrap();
            reader.reload().unwrap();
            let searcher = reader.searcher();
            let query = TermQuery::new(
                Term::from_field_text(f.f_id, "test-eid-001"),
                IndexRecordOption::Basic,
            );
            let hits = searcher
                .search(&query, &TopDocs::with_limit(1).order_by_score())
                .unwrap();
            assert_eq!(hits.len(), 1, "the test document must be indexed");
            searcher.doc(hits[0].1).unwrap()
        };
        let baseline = field_snapshot(&old);

        let overrides = DerivedFieldOverrides {
            subject: Some("喵喵喵的喵喵喵".into()),
            preview: Some("喵喵喵的喵喵喵".into()),
            from: None,
            from_name: Some(Some("喵".into())),
            wire_from: None,
            body: Some("喵喵喵的喵喵喵".into()),
        };
        let rebuilt = rebuild_envelope_doc_with_overrides(
            &old,
            tag_paths(&old),
            |_| None,
            None,
            None,
            &overrides,
        );

        // Replaced stored values and their non-stored search siblings.
        let values = |field: Field| -> Vec<&str> {
            rebuilt.get_all(field).filter_map(|v| v.as_str()).collect()
        };
        assert_eq!(values(f.f_subject), vec!["喵喵喵的喵喵喵"]);
        assert_eq!(
            values(f.f_subject_tri),
            vec!["喵喵喵的喵喵喵"],
            "the trigram sibling must follow the overridden subject"
        );
        assert_eq!(values(f.f_preview), vec!["喵喵喵的喵喵喵"]);
        assert_eq!(values(f.f_from_name), vec!["喵"]);
        assert_eq!(values(f.f_body), vec!["喵喵喵的喵喵喵"]);
        assert!(
            values(f.f_from_text).contains(&"喵"),
            "from_text must include the repaired display name"
        );
        assert!(
            values(f.f_from_text).contains(&"alice@example.com"),
            "from_text must keep the original address"
        );

        // Special fields are copied verbatim, never recomputed. Compare
        // through a real index round trip so only STORED fields are in play —
        // the rebuilt document also carries non-stored search fields, which
        // the baseline read-back never sees.
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer.delete_term(Term::from_field_text(f.f_id, "test-eid-001"));
            writer.add_document(rebuilt).unwrap();
            writer.commit().unwrap();
        }
        let after = field_snapshot(&{
            let reader = index.reader().unwrap();
            reader.reload().unwrap();
            let searcher = reader.searcher();
            let query = TermQuery::new(
                Term::from_field_text(f.f_id, "test-eid-001"),
                IndexRecordOption::Basic,
            );
            let hits = searcher
                .search(&query, &TopDocs::with_limit(1).order_by_score())
                .unwrap();
            assert_eq!(hits.len(), 1, "the rebuilt document must be indexed");
            searcher.doc(hits[0].1).unwrap()
        });
        for field in [
            "id",
            "message_id",
            "account_id",
            "mailbox_id",
            "uid",
            "imap_uid",
            "content_hash",
            "thread_id",
            "date",
            "internal_date",
            "ingest_at",
            "size",
            "cleanup_moved",
            "tags",
            "attachments",
            "attachment_name_exact",
            "attachment_count",
            "regular_attachment_count",
            "shard_id",
            "from",
            "wire_from",
            "to",
            "cc",
            "bcc",
        ] {
            assert_eq!(
                after.get(field),
                baseline.get(field),
                "special field '{field}' must be preserved"
            );
        }
    }

    fn uid_override_replaces_the_stored_value() {
        let f = SchemaTools::email_fields();
        let old = build_test_doc();

        let overridden = rebuild_envelope_doc(&old, Vec::new(), |_| None, Some(7777), None);
        let uids: Vec<u64> = overridden
            .get_all(f.f_imap_uid)
            .filter_map(|v| v.as_u64())
            .collect();
        assert_eq!(uids, vec![7777], "the override must replace, not duplicate");

        let carried = rebuild_envelope_doc(&old, Vec::new(), |_| None, None, None);
        let uids: Vec<u64> = carried
            .get_all(f.f_imap_uid)
            .filter_map(|v| v.as_u64())
            .collect();
        assert_eq!(uids, vec![4242], "carrying keeps the stored UID");
    }

    #[test]
    fn body_reconstruction_from_eml_cache() {
        // Verify the EML → body_text extraction used inside
        // reconstruct_for_test (and therefore update_envelope_tags).
        let eml = b"From: x@y\r\n\
                         Subject: testing\r\n\
                         Date: Thu, 01 Jan 2023 00:00:00 +0000\r\n\
                         \r\n\
                         hello world from the test suite\r\n";

        let mut cache = HashMap::new();
        cache.insert("hash-abc".to_string(), eml.to_vec());

        let f = SchemaTools::email_fields();
        let mut old = TantivyDocument::new();
        old.add_text(f.f_content_hash, "hash-abc");

        let reconstructed = reconstruct_for_test(&old, &HashSet::new(), &cache);

        // The body should have been extracted from the EML and added
        // back to the document.  Search for it.
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        let mut writer = index
            .writer_with_num_threads(1, 15_000_000)
            .expect("writer");
        writer.add_document(reconstructed).unwrap();
        writer.commit().unwrap();

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();
        let parser = QueryParser::for_index(&index, vec![f.f_body]);
        let hits = searcher
            .search(&parser.parse_query("hello world").unwrap(), &Count)
            .unwrap();
        assert_eq!(hits, 1, "body text should be reconstructed from EML");
    }

    #[test]
    fn body_reconstruction_missing_eml_is_graceful() {
        // When the EML is not in the cache (simulating a blob-store
        // miss), the document should still be produced without body.
        let f = SchemaTools::email_fields();
        let mut old = TantivyDocument::new();
        old.add_text(f.f_content_hash, "nonexistent-hash");

        let cache = HashMap::new(); // empty
        let reconstructed = reconstruct_for_test(&old, &HashSet::new(), &cache);

        // The document exists but has no body field.
        let body_vals: Vec<_> = reconstructed.get_all(f.f_body).collect();
        assert!(
            body_vals.is_empty(),
            "body should be absent when EML is missing"
        );
    }

    // ── get_message_ids_for_mailbox ─────────────────────────────────

    #[test]
    fn get_message_ids_returns_stored_ids() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        // Insert two docs for mailbox 10, one for mailbox 20
        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            let mut doc1 = TantivyDocument::new();
            doc1.add_u64(f.f_account_id, 1);
            doc1.add_u64(f.f_mailbox_id, 10);
            doc1.add_text(f.f_message_id, "<msg-a@test>");
            doc1.add_text(f.f_id, "id-a");
            doc1.add_u64(f.f_uid, 1);
            doc1.add_text(f.f_content_hash, "hash-a");
            writer.add_document(doc1).unwrap();

            let mut doc2 = TantivyDocument::new();
            doc2.add_u64(f.f_account_id, 1);
            doc2.add_u64(f.f_mailbox_id, 10);
            doc2.add_text(f.f_message_id, "<msg-b@test>");
            doc2.add_text(f.f_id, "id-b");
            doc2.add_u64(f.f_uid, 2);
            doc2.add_text(f.f_content_hash, "hash-b");
            writer.add_document(doc2).unwrap();

            let mut doc3 = TantivyDocument::new();
            doc3.add_u64(f.f_account_id, 1);
            doc3.add_u64(f.f_mailbox_id, 20);
            doc3.add_text(f.f_message_id, "<msg-c@test>");
            doc3.add_text(f.f_id, "id-c");
            doc3.add_u64(f.f_uid, 3);
            doc3.add_text(f.f_content_hash, "hash-c");
            writer.add_document(doc3).unwrap();

            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        // We can't easily call ENVELOPE_MANAGER.get_message_ids_for_mailbox
        // because it reads from ENVELOPE_MANAGER's own index, not our in-memory one.
        // Instead, test the query pattern directly.
        let query: Box<dyn Query> = {
            let account_query = TermQuery::new(
                Term::from_field_u64(f.f_account_id, 1),
                IndexRecordOption::Basic,
            );
            let mailbox_query = TermQuery::new(
                Term::from_field_u64(f.f_mailbox_id, 10),
                IndexRecordOption::Basic,
            );
            Box::new(BooleanQuery::new(vec![
                (Occur::Must, Box::new(account_query)),
                (Occur::Must, Box::new(mailbox_query)),
            ]))
        };

        let docs = searcher.search(&query, &DocSetCollector).unwrap();

        let mut ids: Vec<String> = Vec::new();
        for addr in docs {
            let doc: TantivyDocument = searcher.doc(addr).unwrap();
            if let Some(v) = doc.get_first(f.f_message_id) {
                if let Some(s) = v.as_str() {
                    ids.push(s.to_string());
                }
            }
        }
        ids.sort();

        assert_eq!(ids, vec!["<msg-a@test>", "<msg-b@test>"]);
    }

    #[test]
    fn get_message_ids_empty_mailbox_returns_empty() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            // Doc for a different mailbox
            let mut doc = TantivyDocument::new();
            doc.add_u64(f.f_account_id, 1);
            doc.add_u64(f.f_mailbox_id, 99);
            doc.add_text(f.f_message_id, "<other@test>");
            doc.add_text(f.f_id, "id-other");
            doc.add_u64(f.f_uid, 1);
            doc.add_text(f.f_content_hash, "hash-other");
            writer.add_document(doc).unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let query: Box<dyn Query> = {
            let account_query = TermQuery::new(
                Term::from_field_u64(f.f_account_id, 1),
                IndexRecordOption::Basic,
            );
            let mailbox_query = TermQuery::new(
                Term::from_field_u64(f.f_mailbox_id, 10),
                IndexRecordOption::Basic,
            );
            Box::new(BooleanQuery::new(vec![
                (Occur::Must, Box::new(account_query)),
                (Occur::Must, Box::new(mailbox_query)),
            ]))
        };

        let docs = searcher.search(&query, &DocSetCollector).unwrap();
        assert!(docs.is_empty());
    }

    // ── mailbox_contains_message_id ───────────────────────────────

    #[test]
    fn mailbox_contains_message_id_finds_existing() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            let mut doc = TantivyDocument::new();
            doc.add_u64(f.f_account_id, 1);
            doc.add_u64(f.f_mailbox_id, 10);
            doc.add_text(f.f_message_id, "abc@example.com");
            doc.add_text(f.f_id, "id-1");
            doc.add_u64(f.f_uid, 1);
            doc.add_text(f.f_content_hash, "hash-1");
            writer.add_document(doc).unwrap();
            writer.commit().unwrap();
        }

        // We test the query pattern directly (can't call ENVELOPE_MANAGER
        // which uses a different index).
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, 1),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_mailbox_id, 10),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_message_id, "abc@example.com"),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);

        let count = searcher.search(&query, &Count).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn mailbox_contains_message_id_returns_zero_for_missing() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            let mut doc = TantivyDocument::new();
            doc.add_u64(f.f_account_id, 1);
            doc.add_u64(f.f_mailbox_id, 10);
            doc.add_text(f.f_message_id, "existing@example.com");
            doc.add_text(f.f_id, "id-1");
            doc.add_u64(f.f_uid, 1);
            doc.add_text(f.f_content_hash, "hash-1");
            writer.add_document(doc).unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let query = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, 1),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_mailbox_id, 10),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_message_id, "nonexistent@example.com"),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);

        let count = searcher.search(&query, &Count).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn mailbox_contains_message_id_respects_mailbox_boundary() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            // Same Message-ID in mailbox 10
            let mut doc1 = TantivyDocument::new();
            doc1.add_u64(f.f_account_id, 1);
            doc1.add_u64(f.f_mailbox_id, 10);
            doc1.add_text(f.f_message_id, "shared@example.com");
            doc1.add_text(f.f_id, "id-1");
            doc1.add_u64(f.f_uid, 1);
            doc1.add_text(f.f_content_hash, "hash-1");
            writer.add_document(doc1).unwrap();

            // Same Message-ID in mailbox 20 (different mailbox)
            let mut doc2 = TantivyDocument::new();
            doc2.add_u64(f.f_account_id, 1);
            doc2.add_u64(f.f_mailbox_id, 20);
            doc2.add_text(f.f_message_id, "shared@example.com");
            doc2.add_text(f.f_id, "id-2");
            doc2.add_u64(f.f_uid, 2);
            doc2.add_text(f.f_content_hash, "hash-2");
            writer.add_document(doc2).unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        // Query mailbox 10: should find 1
        let q10 = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, 1),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_mailbox_id, 10),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_message_id, "shared@example.com"),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);
        assert_eq!(searcher.search(&q10, &Count).unwrap(), 1);

        // Query mailbox 20: should find 1
        let q20 = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, 1),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_mailbox_id, 20),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_message_id, "shared@example.com"),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);
        assert_eq!(searcher.search(&q20, &Count).unwrap(), 1);

        // Query mailbox 99 (no docs): should find 0
        let q99 = BooleanQuery::new(vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_account_id, 1),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_u64(f.f_mailbox_id, 99),
                    IndexRecordOption::Basic,
                )),
            ),
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.f_message_id, "shared@example.com"),
                    IndexRecordOption::Basic,
                )),
            ),
        ]);
        assert_eq!(searcher.search(&q99, &Count).unwrap(), 0);
    }

    // ── IMAP UID concept: order_by_fast_field(ingest_at) ─────────────

    #[test]
    fn stable_uid_ordering_by_ingest_at() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let mailbox_id = 42u64;

        // 10 emails, some sharing the same ingest_at (simulating batch import)
        #[rustfmt::skip]
        let test_data: Vec<(u64, u64, i64)> = vec![
            // (account_id, uid, ingest_at)
            (1, 101, 1_700_000_000_000), // epoch #1
            (1, 102, 1_700_000_000_000), // epoch #1 — same ms, different uid
            (1, 201, 1_700_000_000_100), // epoch #2
            (1, 202, 1_700_000_000_100), // epoch #2 — same ms
            (1, 203, 1_700_000_000_100), // epoch #2 — 3 in same ms
            (1, 301, 1_700_000_000_200),
            (1, 401, 1_700_000_000_300),
            (2, 501, 1_700_000_000_300), // different account, same ms — different mailbox
            (1, 402, 1_700_000_000_400),
            (1, 501, 1_700_000_000_500),
        ];

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            for (i, (account_id, uid, ingest_at)) in test_data.iter().enumerate() {
                let mut doc = TantivyDocument::new();
                doc.add_text(f.f_id, format!("eid-{}", i));
                doc.add_text(f.f_message_id, format!("<msg-{}@test>", i));
                doc.add_u64(f.f_account_id, *account_id);
                doc.add_u64(f.f_mailbox_id, mailbox_id);
                doc.add_u64(f.f_uid, *uid);
                doc.add_i64(f.f_ingest_at, *ingest_at);
                doc.add_i64(f.f_date, *ingest_at);
                doc.add_i64(f.f_internal_date, *ingest_at);
                doc.add_u64(f.f_size, 100);
                doc.add_text(f.f_subject, "test");
                doc.add_text(f.f_preview, "preview");
                doc.add_text(f.f_content_hash, format!("hash-{}", i));
                doc.add_text(f.f_from, "a@b.com");
                doc.add_text(f.f_thread_id, "t1");
                writer.add_document(doc).unwrap();
            }
            writer.commit().unwrap();
        }

        let reader = index.reader().expect("reader");
        let searcher = reader.searcher();

        let query = TermQuery::new(
            Term::from_field_u64(f.f_mailbox_id, mailbox_id),
            IndexRecordOption::Basic,
        );

        // Primary sort: Tantivy fast field on ingest_at
        let top_docs: Vec<(Option<i64>, DocAddress)> = searcher
            .search(
                &query,
                &tantivy::collector::TopDocs::with_limit(100)
                    .order_by_fast_field::<i64>(F_INGEST_AT, tantivy::Order::Asc),
            )
            .unwrap();

        assert_eq!(top_docs.len(), 10, "all 10 docs should be returned");

        // Read each doc, extract (ingest_at, uid) for app-level tie-break
        let mut results: Vec<(i64, u64)> = Vec::new();
        for (_, addr) in &top_docs {
            let doc: TantivyDocument = searcher.doc(*addr).unwrap();
            let ingest_at = doc
                .get_first(f.f_ingest_at)
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let uid = doc.get_first(f.f_uid).and_then(|v| v.as_u64()).unwrap_or(0);
            results.push((ingest_at, uid));
        }

        // Verify primary sort by ingest_at is correct
        for w in results.windows(2) {
            assert!(w[0].0 <= w[1].0, "ingest_at must be non-decreasing");
        }

        // Verify deterministic: run again, same order
        let top_docs2: Vec<DocAddress> = searcher
            .search(
                &query,
                &tantivy::collector::TopDocs::with_limit(100)
                    .order_by_fast_field::<i64>(F_INGEST_AT, tantivy::Order::Asc),
            )
            .unwrap()
            .into_iter()
            .map(|(_, addr)| addr)
            .collect();

        for (i, addr) in top_docs.iter().map(|(_, a)| *a).enumerate() {
            assert_eq!(addr, top_docs2[i], "order must be stable across queries");
        }

        // Demonstrate tie-break: same ingest_at groups MUST be ordered by uid
        let mut current_group: Vec<u64> = Vec::new();
        for w in results.windows(2) {
            current_group.push(w[0].1);
            if w[0].0 != w[1].0 {
                current_group.push(w[0].1);
                let mut sorted = current_group.clone();
                sorted.sort();
                assert_eq!(
                    current_group, sorted,
                    "within same ingest_at, uids must be ascending"
                );
                current_group = Vec::new();
            }
        }

        println!("IMAP UID mapping (position → ingest_at, uid):");
        for (pos, (ingest_at, uid)) in results.iter().enumerate() {
            println!(
                "  UID {} → (ingest_at={}, original_uid={})",
                pos + 1,
                ingest_at,
                uid
            );
        }
    }

    // ── retention purge query ────────────────────────────────────────
    //
    // Replicates `retention_purge_query` against an in-RAM index to verify the
    // Tantivy semantics: matches `account_id AND ((0 < date < cutoff) OR (0 <
    // internal_date < cutoff))` — the older of the two known timestamps, never
    // counting an unknown `0` as old — and never crosses account boundaries.

    #[test]
    fn retention_purge_query_matches_older_of_two_dates() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let cutoff = 1_700_000_000_000i64;
        let old = cutoff - 1_000;
        let new = cutoff + 1_000;

        // (account, date, internal_date) — see assertions below.
        let docs: Vec<(u64, i64, i64, &str)> = vec![
            (1, old, old, "d1-old-old"),       // min old → purge
            (1, old, new, "d2-old-new"),       // min old → purge
            (1, new, old, "d3-new-old"),       // min old → purge
            (1, new, new, "d4-new-new"),       // recent → keep
            (1, 0, new, "d5-no-date"),         // effective = new → keep
            (1, 0, old, "d6-no-date-old"),     // effective = old → purge
            (1, 0, 0, "d7-no-timestamps"),     // unknown → keep
            (2, old, old, "d8-other-account"), // other account → keep
        ];

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");
            for (account_id, date, internal_date, id) in &docs {
                let mut doc = TantivyDocument::new();
                doc.add_u64(f.f_account_id, *account_id);
                doc.add_u64(f.f_mailbox_id, 10);
                doc.add_text(f.f_id, *id);
                doc.add_u64(f.f_uid, 1);
                doc.add_text(f.f_content_hash, format!("hash-{id}"));
                doc.add_i64(f.f_date, *date);
                doc.add_i64(f.f_internal_date, *internal_date);
                writer.add_document(doc).unwrap();
            }
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let date_before = RangeQuery::new(
            Bound::Excluded(Term::from_field_i64(f.f_date, 0)),
            Bound::Excluded(Term::from_field_i64(f.f_date, cutoff)),
        );
        let internal_date_before = RangeQuery::new(
            Bound::Excluded(Term::from_field_i64(f.f_internal_date, 0)),
            Bound::Excluded(Term::from_field_i64(f.f_internal_date, cutoff)),
        );
        let older_than_cutoff = BooleanQuery::new(vec![
            (Occur::Should, Box::new(date_before)),
            (Occur::Should, Box::new(internal_date_before)),
        ]);
        let account_query = TermQuery::new(
            Term::from_field_u64(f.f_account_id, 1),
            IndexRecordOption::Basic,
        );
        let query: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
            (Occur::Must, Box::new(account_query)),
            (Occur::Must, Box::new(older_than_cutoff)),
        ]));

        let docs = searcher.search(&query, &DocSetCollector).unwrap();
        let matched: HashSet<String> = docs
            .iter()
            .map(|addr| {
                let doc: TantivyDocument = searcher.doc(*addr).unwrap();
                doc.get_first(f.f_id)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();

        assert_eq!(matched.len(), 4, "expected d1,d2,d3,d6 to match");
        for id in ["d1-old-old", "d2-old-new", "d3-new-old", "d6-no-date-old"] {
            assert!(
                matched.contains(id),
                "{id} should be matched, got {matched:?}"
            );
        }
        for id in [
            "d4-new-new",
            "d5-no-date",
            "d7-no-timestamps",
            "d8-other-account",
        ] {
            assert!(
                !matched.contains(id),
                "{id} should NOT be matched, got {matched:?}"
            );
        }
    }

    #[tokio::test]
    async fn update_envelope_tags_guard_fires_for_held_account() {
        // This test writes the process-global envelope index; serialize with the
        // other modules that do too (see `crate::test_support`).
        let _global = crate::test_support::GLOBAL_INDEX_LOCK.lock().await;
        // The account insert and tag update write through the backup write
        // gate, which backup tests pause during their capture window;
        // serialize against them via the shared state-test lock (see the
        // note on BACKUP_STATE_TESTS in backup/manager.rs).
        let _run_guard = crate::backup::BACKUP_STATE_TESTS.lock().await;

        use std::sync::Once;

        use crate::account::migration::{AccountModel, AccountType};
        use crate::account::payload::AccountCreateRequest;
        use crate::database::{insert_impl, manager::DB_MANAGER};
        use crate::message::tags::{TagAction, TagsRequest};
        use crate::settings::cli::SETTINGS;
        use crate::settings::dir::DATA_DIR_MANAGER;

        static TEST_ENV: Once = Once::new();
        TEST_ENV.call_once(|| {
            let root = crate::test_support::unique_test_root("bichon-core-test");
            std::env::set_var("BICHON_ROOT_DIR", &root);
            std::env::set_var("BICHON_ENCRYPT_PASSWORD", "test-password");
            let _ = &*SETTINGS;
            let _ = &*DATA_DIR_MANAGER;
            let _ = &*DB_MANAGER;
        });

        let request = AccountCreateRequest {
            email: "hold-tags@test.example".to_string(),
            login_name: None,
            account_name: None,
            imap: None,
            enabled: true,
            date_since: None,
            date_before: None,
            account_type: AccountType::NoSync,
            download_interval_min: None,
            download_batch_size: None,
            max_email_size_bytes: None,
            use_dangerous: false,
            pgp_key: None,
            imap_quota_bytes: None,
            imap_quota_window: None,
            auto_download_new_mailboxes: None,
            download_schedule: None,
            archive_rules: None,
            extraction_rules: None,
            override_from_headers: None,
            retention_days: None,
            min_retention_days: None,
            remote_cleanup: None,
            kind: None,
            view: None,
        };
        let account = AccountModel::new(9021, request).unwrap();
        insert_impl(DB_MANAGER.db(), account.clone()).unwrap();

        let req = TagsRequest {
            updates: HashMap::from([(account.id, vec!["some-eid".to_string()])]),
            tags: vec!["important".to_string()],
            action: TagAction::Add,
        };

        // No hold: the guard passes and the call returns Ok (the envelope id
        // simply does not exist) — proving the guard is what blocks the held case.
        let result = ENVELOPE_MANAGER.update_envelope_tags(req.clone()).await;
        assert!(
            result.is_ok(),
            "tag update for a non-held account should reach the index path: {:?}",
            result.err()
        );

        // The derived-field rewrite path (repair) carries the same guard. A
        // non-held account reaches the index path and gets Ok(false) because
        // the envelope id does not exist.
        let overrides = || DerivedFieldOverrides {
            subject: Some("喵".into()),
            ..Default::default()
        };
        let result = ENVELOPE_MANAGER
            .update_envelope_derived_fields(account.id, "some-eid", overrides())
            .await;
        assert!(
            result.is_ok(),
            "derived-field repair for a non-held account should reach the index path: {:?}",
            result.err()
        );

        // Under a hold: refused with Forbidden before touching the index.
        AccountModel::place_legal_hold(account.id, 7, Some("freeze".into())).unwrap();
        let err = ENVELOPE_MANAGER
            .update_envelope_tags(req)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);

        let err = ENVELOPE_MANAGER
            .update_envelope_derived_fields(account.id, "some-eid", overrides())
            .await
            .unwrap_err();
        assert_eq!(
            err.code(),
            ErrorCode::Forbidden,
            "repair must not rewrite a held account's document"
        );
    }

    // ── BM25 relevance vs DATE desc ordering ──────────────────────
    //
    // Regression scenario from the "RELEVANCE sort" feature request: a
    // multi-term text query is OR'ed across the default fields, and results
    // are ordered by DATE desc (the API default), so the mail matching all
    // terms gets buried under a newer, one-term-only hit. The BM25 score that
    // Tantivy already computes internally ranks the both-terms match first —
    // it is just never surfaced or used for ordering.
    #[test]
    fn bm25_relevance_ranks_both_terms_match_first_while_date_desc_buries_it() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            // The mail the user is actually looking for: 2025-01-16, subject
            // "Bienvenue chez Primagaz !" — contains BOTH query terms.
            let mut target = TantivyDocument::new();
            target.add_u64(f.f_account_id, 1);
            target.add_u64(f.f_mailbox_id, 10);
            target.add_text(f.f_message_id, "<target@test>");
            target.add_text(f.f_id, "id-target");
            target.add_u64(f.f_uid, 1);
            target.add_text(f.f_content_hash, "hash-target");
            target.add_text(f.f_subject, "Bienvenue chez Primagaz !");
            target.add_text(f.f_body, "Bienvenue chez Primagaz, votre compte est prêt.");
            target.add_i64(f.f_date, 1_736_985_600_000); // 2025-01-16
            writer.add_document(target).unwrap();

            // Newer mail (2025-09-01) that only mentions "bienvenue": it
            // matches the OR query but is irrelevant to "primagaz".
            let mut recent = TantivyDocument::new();
            recent.add_u64(f.f_account_id, 1);
            recent.add_u64(f.f_mailbox_id, 10);
            recent.add_text(f.f_message_id, "<recent@test>");
            recent.add_text(f.f_id, "id-recent");
            recent.add_u64(f.f_uid, 2);
            recent.add_text(f.f_content_hash, "hash-recent");
            recent.add_text(f.f_subject, "Welcome to our September newsletter");
            recent.add_text(f.f_body, "bienvenue à tous nos nouveaux abonnés");
            recent.add_i64(f.f_date, 1_755_705_600_000); // 2025-09-01
            writer.add_document(recent).unwrap();

            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        // The exact query the search path builds for a text filter
        // (filter_query in this file: QueryParser over email_default_fields,
        // default OR conjunction).
        let query = QueryParser::for_index(&index, SchemaTools::email_default_fields())
            .parse_query("bienvenue primagaz")
            .unwrap();

        // ── Current behaviour: DATE desc (the API default) ─────────
        let date_top: Vec<(Option<i64>, DocAddress)> = searcher
            .search(
                &query,
                &TopDocs::with_limit(2).order_by_fast_field(F_DATE, Order::Desc),
            )
            .unwrap();
        let date_order: Vec<String> = date_top
            .iter()
            .map(|(_, addr)| {
                let doc: TantivyDocument = searcher.doc(*addr).unwrap();
                doc.get_first(f.f_message_id)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(
            date_order[0], "<recent@test>",
            "DATE desc must put the newer one-term mail first, burying the best match"
        );

        // ── Desired: BM25 relevance ordering ───────────────────────
        let score_top: Vec<(f32, DocAddress)> = searcher
            .search(&query, &TopDocs::with_limit(2).order_by_score())
            .unwrap();
        let score_order: Vec<String> = score_top
            .iter()
            .map(|(_, addr)| {
                let doc: TantivyDocument = searcher.doc(*addr).unwrap();
                doc.get_first(f.f_message_id)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(
            score_order[0], "<target@test>",
            "BM25 must rank the both-terms match first"
        );

        // The both-terms doc must genuinely outscore the one-term doc.
        assert!(
            score_top[0].0 > score_top[1].0,
            "target score {:.4} should exceed recent score {:.4}",
            score_top[0].0,
            score_top[1].0
        );
    }

    /// The view filter must match **exactly one address**, case-insensitively,
    /// and only in the requested fields. This is the authorization-relevant
    /// half of view support: the full-text `any_participant` filter tokenizes
    /// and stems, so it would also match unrelated mail from the same domain.
    #[test]
    fn participant_exact_query_matches_only_the_address() {
        fn doc(id: &str, from: &str, to: &str) -> TantivyDocument {
            let f = SchemaTools::email_fields();
            let mut doc = TantivyDocument::new();
            doc.add_text(f.f_id, id);
            doc.add_text(f.f_from, from);
            doc.add_text(f.f_to, to);
            doc
        }

        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            // Sent by the person, to someone else.
            writer
                .add_document(doc("sent", "Zhang@Firma.DE", "other@example.com"))
                .unwrap();
            // Received by the person (mixed case on purpose).
            writer
                .add_document(doc("received", "someone@firma.de", "ZHANG@firma.de"))
                .unwrap();
            // Same domain, different local part: must not match.
            writer
                .add_document(doc("other", "someone@firma.de", "not-zhang@firma.de"))
                .unwrap();
            // Matches only through the second address in the multi-address
            // filter below.
            writer
                .add_document(doc(
                    "second-address",
                    "x@elsewhere.example",
                    "other@example.com",
                ))
                .unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let recipients =
            IndexManager::participant_exact_query(&["zhang@firma.de".to_string()], false).unwrap();
        assert_eq!(
            searcher.search(&recipients, &Count).unwrap(),
            1,
            "recipient filter must match exactly the message addressed to the person"
        );

        let participants =
            IndexManager::participant_exact_query(&["ZHANG@FIRMA.DE".to_string()], true).unwrap();
        assert_eq!(
            searcher.search(&participants, &Count).unwrap(),
            2,
            "participant filter must match both sent and received mail, case-insensitively"
        );

        // A bare domain is not an address and must match nothing.
        let domain_only =
            IndexManager::participant_exact_query(&["firma.de".to_string()], true).unwrap();
        assert_eq!(searcher.search(&domain_only, &Count).unwrap(), 0);

        // Several addresses are ORed within the field: a view over a team (or
        // a person with two addresses) matches every named participant.
        let two_people = IndexManager::participant_exact_query(
            &[
                "zhang@firma.de".to_string(),
                "other@example.com".to_string(),
            ],
            true,
        )
        .unwrap();
        assert_eq!(
            searcher.search(&two_people, &Count).unwrap(),
            3,
            "each named address must match: sent, received, and the second address's mail"
        );
    }

    /// The index folds case the way `crate::account::access` does, including
    /// **outside ASCII**.
    ///
    /// `(?i)` in the regex is Unicode-aware while `eq_ignore_ascii_case` is
    /// not, so folding only ASCII in the read check would let a search return a
    /// message that opening then refuses — the one thing the two
    /// implementations are not allowed to disagree on. Pinned from this side
    /// with the same address pair as
    /// `access::tests::participant_matching_folds_case_like_the_index`.
    #[test]
    fn participant_exact_query_folds_case_the_same_way() {
        fn doc(id: &str, from: &str, to: &str) -> TantivyDocument {
            let f = SchemaTools::email_fields();
            let mut doc = TantivyDocument::new();
            doc.add_text(f.f_id, id);
            doc.add_text(f.f_from, from);
            doc.add_text(f.f_to, to);
            doc
        }

        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            writer
                .add_document(doc("umlaut-sender", "JÜRGEN@firma.de", "other@example.com"))
                .unwrap();
            writer
                .add_document(doc(
                    "umlaut-recipient",
                    "someone@firma.de",
                    "info@MÜNCHEN.de",
                ))
                .unwrap();
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let sender =
            IndexManager::participant_exact_query(&["jürgen@firma.de".to_string()], true).unwrap();
        assert_eq!(
            searcher.search(&sender, &Count).unwrap(),
            1,
            "the index must fold non-ASCII case, or the read check cannot agree with it"
        );

        let recipient =
            IndexManager::participant_exact_query(&["info@münchen.de".to_string()], false).unwrap();
        assert_eq!(searcher.search(&recipient, &Count).unwrap(), 1);

        // Folding must not become a substring match.
        let partial =
            IndexManager::participant_exact_query(&["ürgen@firma.de".to_string()], true).unwrap();
        assert_eq!(searcher.search(&partial, &Count).unwrap(), 0);
    }

    /// **The view invariant, checked across both layers.**
    ///
    /// A message the search returns must be a message the read check accepts —
    /// otherwise a viewer sees a row and gets a `403` when opening it, which is
    /// exactly what a permission boundary must never do. The two sides are
    /// independent implementations (a tantivy regex over the address fields;
    /// exact comparison against the envelope), so each fixture is pushed
    /// through both and the answers are compared.
    ///
    /// The fixtures are the shapes the two could disagree on: ASCII and
    /// non-ASCII case, an address that is a prefix of another, a bare domain, a
    /// blank address (an empty regex matches *every* term), and an address that
    /// appears only in Cc/Bcc.
    #[test]
    fn view_filter_and_read_check_agree() {
        use crate::account::access::participant_matches;
        use crate::store::envelope::Envelope;

        // (from, to, cc, bcc)
        let fixtures: [(&str, &str, &str, &str); 7] = [
            ("zhang@firma.de", "other@example.com", "", ""),
            ("Zhang@Firma.DE", "ZHANG@firma.de", "", ""),
            ("JÜRGEN@firma.de", "other@example.com", "", ""),
            ("someone@firma.de", "info@MÜNCHEN.de", "", ""),
            ("not-zhang@firma.de", "other@example.com", "", ""),
            (
                "other@example.com",
                "zhang@firma.de",
                "cc@firma.de",
                "bcc@firma.de",
            ),
            ("other@example.com", "", "", ""),
        ];
        // Filters a view can carry, plus the values that must match nothing.
        let filters = [
            "zhang@firma.de",
            "ZHANG@FIRMA.DE",
            "jürgen@firma.de",
            "JÜRGEN@FIRMA.DE",
            "info@münchen.de",
            "cc@firma.de",
            "bcc@firma.de",
            "other@example.com",
            "firma.de",
            "zhang",
            "not-zhang@firma.de",
            "unknown@firma.de",
            "",
            "   ",
        ];

        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            for (i, (from, to, cc, bcc)) in fixtures.iter().enumerate() {
                let mut doc = TantivyDocument::new();
                doc.add_text(f.f_id, format!("doc{i}"));
                doc.add_text(f.f_from, *from);
                for (field, value) in [(f.f_to, to), (f.f_cc, cc), (f.f_bcc, bcc)] {
                    if !value.is_empty() {
                        doc.add_text(field, *value);
                    }
                }
                writer.add_document(doc).unwrap();
            }
            writer.commit().unwrap();
        }

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        for (i, (from, to, cc, bcc)) in fixtures.iter().enumerate() {
            let list = |value: &&str| {
                if value.is_empty() {
                    Vec::new()
                } else {
                    vec![value.to_string()]
                }
            };
            let envelope = Envelope {
                from: from.to_string(),
                to: list(to),
                cc: list(cc),
                bcc: list(bcc),
                ..Default::default()
            };

            for filter in filters {
                for include_sender in [true, false] {
                    let address_query = IndexManager::participant_exact_query(
                        &[filter.to_string()],
                        include_sender,
                    )
                    .unwrap();
                    let id_query = TermQuery::new(
                        Term::from_field_text(f.f_id, &format!("doc{i}")),
                        IndexRecordOption::Basic,
                    );
                    let both: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
                        (Occur::Must, Box::new(id_query) as Box<dyn Query>),
                        (Occur::Must, address_query),
                    ]));
                    let indexed = searcher.search(&both, &Count).unwrap() == 1;
                    let checked = participant_matches(&envelope, filter, include_sender);

                    assert_eq!(
                        indexed, checked,
                        "doc{i} {from:?}/{to:?}/{cc:?}/{bcc:?} with filter {filter:?} \
                         (include_sender={include_sender}): the index says {indexed}, \
                         the read check says {checked}"
                    );
                }
            }
        }
    }

    /// `has_tags_query(false)` must return exactly the untagged messages.
    ///
    /// This is the part of the tag filter that is easy to get wrong: in
    /// Tantivy a `BooleanQuery` holding a single `MustNot` clause has no
    /// positive clause to subtract from and matches nothing, so "no tags"
    /// is `AllQuery` minus the tagged set.
    #[test]
    fn has_tags_query_separates_tagged_from_untagged() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        // A message with no facet value at all must coexist with tagged ones
        // in the same segment: the fast field is then sparse, which is what
        // the existence check has to interpret.
        let messages: [(&str, &[&str]); 3] = [
            ("id-untagged", &[]),
            ("id-one-tag", &["/work"]),
            ("id-two-tags", &["/work", "/important"]),
        ];

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            for (i, (id, tags)) in messages.iter().enumerate() {
                let mut doc = TantivyDocument::new();
                doc.add_text(f.f_id, *id);
                doc.add_text(f.f_message_id, format!("<{id}@test>"));
                doc.add_u64(f.f_account_id, 1);
                doc.add_u64(f.f_mailbox_id, 10);
                doc.add_u64(f.f_uid, i as u64 + 1);
                doc.add_text(f.f_content_hash, format!("hash-{id}"));
                for tag in tags.iter() {
                    doc.add_facet(f.f_tags, *tag);
                }
                writer.add_document(doc).unwrap();
            }

            writer.commit().unwrap();
        }

        let reader = index.reader().expect("reader");
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let matching_ids = |query: Box<dyn Query>| -> Vec<String> {
            let mut ids: Vec<String> = searcher
                .search(&*query, &DocSetCollector)
                .expect("search")
                .into_iter()
                .map(|addr| {
                    let doc: TantivyDocument = searcher.doc(addr).unwrap();
                    doc.get_first(f.f_id).unwrap().as_str().unwrap().to_string()
                })
                .collect();
            ids.sort();
            ids
        };

        assert_eq!(
            matching_ids(IndexManager::has_tags_query(false)),
            vec!["id-untagged".to_string()],
            "has_tags=false must keep only messages carrying no tag"
        );
        assert_eq!(
            matching_ids(IndexManager::has_tags_query(true)),
            vec!["id-one-tag".to_string(), "id-two-tags".to_string()],
            "has_tags=true must keep every tagged message"
        );
    }

    /// The envelope-id filter has to be a whole-value match.
    ///
    /// The ids below share a 34-character prefix and two of them differ only
    /// in case, which is what an exact lookup must not confuse: a tokenised or
    /// case-folding query would return the wrong message, and returning a
    /// near-miss is worse than returning nothing when the caller pasted an id
    /// to identify one specific mail.
    #[test]
    fn envelope_id_query_is_an_exact_match() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());

        let ids = [
            "550e8400-e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440001",
            "550E8400-E29B-41D4-A716-446655440000",
        ];

        {
            let mut writer = index
                .writer_with_num_threads(1, 15_000_000)
                .expect("writer");

            for (i, id) in ids.iter().enumerate() {
                let mut doc = TantivyDocument::new();
                doc.add_text(f.f_id, *id);
                doc.add_text(f.f_message_id, format!("<{id}@test>"));
                doc.add_u64(f.f_account_id, 1);
                doc.add_u64(f.f_mailbox_id, 10);
                doc.add_u64(f.f_uid, i as u64 + 1);
                doc.add_text(f.f_content_hash, format!("hash-{i}"));
                writer.add_document(doc).unwrap();
            }

            writer.commit().unwrap();
        }

        let reader = index.reader().expect("reader");
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let matching_ids = |query: Box<dyn Query>| -> Vec<String> {
            let mut found: Vec<String> = searcher
                .search(&*query, &DocSetCollector)
                .expect("search")
                .into_iter()
                .map(|addr| {
                    let doc: TantivyDocument = searcher.doc(addr).unwrap();
                    doc.get_first(f.f_id).unwrap().as_str().unwrap().to_string()
                })
                .collect();
            found.sort();
            found
        };

        for id in ids.iter() {
            assert_eq!(
                matching_ids(IndexManager::envelope_id_query(id)),
                vec![id.to_string()],
                "the id {id} must match itself and nothing that shares its prefix or differs only in case"
            );
        }

        assert!(
            matching_ids(IndexManager::envelope_id_query("no-such-id")).is_empty(),
            "an unknown id must match nothing rather than fall back to a fuzzy hit"
        );
    }
}

/// Regression cases for the search fix (#361 / #215): deterministic word-level
/// plus the thresholded trigram layer.
#[cfg(test)]
mod search_fix_tests {
    use super::*;
    use crate::store::tantivy::tokenizers::{
        any_term_parser, text_parser, tri_analyzer, tri_query, tri_query_any, trigrams,
        word_or_tri, EuroTokenizer,
    };
    use tantivy::query::{BooleanQuery, Occur, TermQuery};
    use tantivy::schema::IndexRecordOption;
    use tantivy::{collector::Count, query::QueryParser, Index, Term};

    /// Build an in-memory index with trigram fields and write (subject, body)
    /// messages; the id is the subject to make assertions easy.
    fn build_index(docs: &[(&str, &str)]) -> Index {
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        let f = SchemaTools::email_fields();
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            for (subject, body) in docs {
                let mut d = TantivyDocument::new();
                d.add_text(f.f_id, *subject);
                d.add_text(f.f_subject, *subject);
                d.add_text(f.f_subject_tri, *subject);
                d.add_text(f.f_body, *body);
                writer.add_document(d).unwrap();
            }
            writer.commit().unwrap();
        }
        index
    }

    /// Build an in-memory index whose documents carry only an attachment name
    /// (id = the name, so assertions read the name back).
    fn build_index_with_names(names: &[&str]) -> Index {
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        let f = SchemaTools::email_fields();
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            for name in names {
                let mut d = TantivyDocument::new();
                d.add_text(f.f_id, *name);
                d.add_text(f.f_attachment_name_text, *name);
                d.add_text(f.f_attachment_name_text_tri, *name);
                writer.add_document(d).unwrap();
            }
            writer.commit().unwrap();
        }
        index
    }

    fn count(index: &Index, query: &dyn Query) -> usize {
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        reader.searcher().search(query, &Count).unwrap()
    }

    /// Ids (i.e. subjects) of the matching messages, sorted.
    fn matching_ids(index: &Index, query: &dyn Query) -> Vec<String> {
        let f = SchemaTools::email_fields();
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();
        let mut ids: Vec<String> = searcher
            .search(query, &DocSetCollector)
            .unwrap()
            .into_iter()
            .map(|addr| {
                let doc: TantivyDocument = searcher.doc(addr).unwrap();
                doc.get_first(f.f_id).unwrap().as_str().unwrap().to_string()
            })
            .collect();
        ids.sort();
        ids
    }

    fn word_query(index: &Index, field: tantivy::schema::Field, term: &str) -> Box<dyn Query> {
        QueryParser::for_index(index, vec![field])
            .parse_query(term)
            .unwrap()
    }

    /// #361 core: words in a Danish subject must be findable no matter what
    /// language the whole string is judged to be. This case necessarily fails
    /// under the old whichlang tokenizer (the whole string was judged Danish and
    /// stemmed, the single word was judged another language, so the index term
    /// differed from the query term).
    #[test]
    fn issue_361_danish_subject_is_findable() {
        let index = build_index(&[("VS: Sejlerferie i Kroatien med skipper", "body here")]);
        let f = SchemaTools::email_fields();

        for term in ["Sejlerferie", "Kroatien", "skipper"] {
            assert_eq!(
                count(&index, word_query(&index, f.f_subject, term).as_ref()),
                1,
                "word-level: {term}"
            );
            let combined = word_or_tri(
                word_query(&index, f.f_subject, term),
                &[f.f_subject_tri],
                term,
            );
            assert_eq!(count(&index, combined.as_ref()), 1, "word+tri: {term}");
        }
    }

    /// #215 scenario: a body word hits, and a two-word query (both words in the
    /// body) hits.
    #[test]
    fn issue_215_body_word_and_multiword() {
        let index = build_index(&[("Rechnung", "laserdrucker brother toner")]);
        let f = SchemaTools::email_fields();

        assert_eq!(
            count(
                &index,
                word_query(&index, f.f_body, "laserdrucker").as_ref()
            ),
            1
        );
        assert_eq!(
            count(
                &index,
                word_query(&index, f.f_body, "laserdrucker brother").as_ref()
            ),
            1
        );
    }

    /// Space-separated terms are AND-ed, the way email clients behave: adding a
    /// word narrows the result instead of widening it. Explicit `OR` still works.
    #[test]
    fn multiword_query_is_and() {
        let index = build_index(&[
            ("both", "alert for rustmailer git"),
            ("only alert", "alert only"),
        ]);
        let f = SchemaTools::email_fields();

        let word = |term: &str| {
            matching_ids(
                &index,
                text_parser(&index, vec![f.f_body])
                    .parse_query(term)
                    .unwrap()
                    .as_ref(),
            )
        };

        // A single term matches both documents.
        assert_eq!(word("alert"), ["both", "only alert"]);

        // A second term narrows it to the one that has both — under OR this
        // would still return both.
        assert_eq!(word("alert rustmailer"), ["both"]);

        // Explicit OR is still honoured.
        assert_eq!(word("rustmailer OR alert"), ["both", "only alert"]);

        // A quoted phrase still requires adjacency (the default conjunction does
        // not turn it into "both words anywhere").
        assert_eq!(word("\"alert for\""), ["both"]);

        // Explicit exclusion still works.
        assert_eq!(word("alert -rustmailer"), ["only alert"]);
    }

    /// The legacy mode (`match_all: false`, used when replaying saved searches
    /// authored before the switch) still ORs terms, at both layers.
    #[test]
    fn legacy_or_mode_still_works() {
        let index = build_index(&[
            ("both", "alert for rustmailer git"),
            ("only alert", "alert only"),
        ]);
        let f = SchemaTools::email_fields();

        // Word layer: OR matches documents that contain either term.
        let word = matching_ids(
            &index,
            any_term_parser(&index, vec![f.f_body])
                .parse_query("alert rustmailer")
                .unwrap()
                .as_ref(),
        );
        assert_eq!(word, ["both", "only alert"]);

        // Trigram layer: AND finds nothing (no subject has both terms), OR finds
        // each document through one term.
        let subj_tri = [f.f_subject_tri];
        assert!(
            matching_ids(&index, tri_query(&subj_tri, "both alert").as_ref()).is_empty(),
            "AND: no document carries both terms"
        );
        assert_eq!(
            matching_ids(&index, tri_query_any(&subj_tri, "both alert").as_ref()),
            ["both", "only alert"],
            "OR: each document matches through one term"
        );
    }

    /// Morphology coverage across Nordic and Southern-European languages, plus
    /// the short-term precision boundary of the trigram layer.
    ///
    /// Measured behaviour this pins down:
    /// - the word level is exact and accent-insensitive (deunicode folds `café`,
    ///   so `cafe` finds it);
    /// - the trigram layer recovers one level of morphology: Danish definite
    ///   forms (`bil` → `bilen`), Nordic compounds (`ferie` ⊂ `sejlerferie`),
    ///   Romance conjugation (`mangio` → `mangiare`), German/Latin inflection
    ///   (`Kroatiens` → `Kroatien`);
    /// - a 4-character term must NOT over-match: `haus` must not drag in
    ///   `Mauser`, even though both contain the `aus` gram;
    /// - a 3-character term is a pure substring match (a single gram), which is
    ///   intended.
    #[test]
    fn nordic_and_romance_morphology() {
        let index = build_index(&[
            ("Sejlerferie i Kroatien", ""),
            ("bilen er rod", ""),
            ("café con leche", ""),
            ("mangiare la pasta", ""),
            ("Haus am See", ""),
            ("Mauser Gewehr", ""),
        ]);
        let f = SchemaTools::email_fields();
        let subj_tri = [f.f_subject_tri];

        let word = |term: &str| {
            matching_ids(
                &index,
                QueryParser::for_index(&index, vec![f.f_subject])
                    .parse_query(term)
                    .unwrap()
                    .as_ref(),
            )
        };
        let tri = |term: &str| matching_ids(&index, tri_query(&subj_tri, term).as_ref());

        // ── exact word level, accent-insensitive ──
        assert_eq!(word("Kroatien"), ["Sejlerferie i Kroatien"]);
        assert_eq!(
            word("cafe"),
            ["café con leche"],
            "deunicode folds the accent"
        );
        assert_eq!(word("Haus"), ["Haus am See"]);

        // ── trigram recovers one level of morphology ──
        assert_eq!(
            tri("Kroatiens"),
            ["Sejlerferie i Kroatien"],
            "one-level inflection"
        );
        assert_eq!(tri("bil"), ["bilen er rod"], "Danish definite form");
        assert_eq!(tri("ferie"), ["Sejlerferie i Kroatien"], "Nordic compound");
        assert_eq!(tri("mangio"), ["mangiare la pasta"], "Romance conjugation");

        // ── a 4-character term must not over-match ──
        // Two grams means no leave-one-out variant, so both grams are required —
        // i.e. an exact 4-character substring.
        assert_eq!(tri("haus"), ["Haus am See"], "must not drag in Mauser");
        assert_eq!(
            tri("Haus"),
            ["Haus am See"],
            "case-insensitive, same result"
        );

        // ── a 3-character term is a single gram = pure substring match ──
        assert_eq!(
            tri("aus"),
            ["Haus am See", "Mauser Gewehr"],
            "intended substring semantics for 3-char terms"
        );
    }

    /// Attachment-name recall.
    ///
    /// Filenames mix case, underscores, digits and brackets, so a query is rarely
    /// the exact token stored for the name — the word field holds the split
    /// tokens (`invoice`, `2024`, `final`, `pdf`), never the typed run
    /// `invoice_2024`. The trigram layer on the name field is what bridges that.
    #[test]
    fn attachment_name_trigram_recall() {
        let index = build_index_with_names(&[
            "Invoice_2024_final.pdf",
            "Rechnung(2024).pdf",
            "report.docx",
        ]);
        let f = SchemaTools::email_fields();
        let tri = |term: &str| {
            matching_ids(
                &index,
                tri_query(&[f.f_attachment_name_text_tri], term).as_ref(),
            )
        };

        // A partial word inside the name still finds it: the word field holds
        // `invoice`, never `invoic`.
        assert_eq!(tri("invoic"), ["Invoice_2024_final.pdf"]);

        // The 4-character boundary: `orts` shares only the `ort` gram with
        // `report`, and must not match on that single gram.
        assert!(
            tri("orts").is_empty(),
            "a 4-char term must not match on one shared gram"
        );

        // An exact 4-character substring does match.
        assert_eq!(tri("rech"), ["Rechnung(2024).pdf"]);
    }

    /// §8.3 trigram threshold: tolerate one level of inflection, reject noise
    /// driven by a single common gram.
    #[test]
    fn trigram_recall_and_threshold() {
        let index = build_index(&[
            ("Kroatien", ""),
            ("Laserdrucker", ""),
            ("Versandinformation", ""),
        ]);
        let f = SchemaTools::email_fields();
        let subj_tri = [f.f_subject_tri];

        // Inflection: kroatiens and kroatien share 6/7 grams → hit
        assert_eq!(
            matching_ids(&index, tri_query(&subj_tri, "Kroatiens").as_ref()),
            vec!["Kroatien".to_string()]
        );
        // All-gram substring: laserdruck ⊂ laserdrucker → hit
        assert_eq!(
            matching_ids(&index, tri_query(&subj_tri, "laserdruck").as_ref()),
            vec!["Laserdrucker".to_string()]
        );
        // A single shared gram must not hit: laserdruckers and
        // versandinformation share only "ers", so only the genuine one-level
        // inflection target (laserdrucker) should match.
        assert_eq!(
            matching_ids(&index, tri_query(&subj_tri, "laserdruckers").as_ref()),
            vec!["Laserdrucker".to_string()],
            "a single shared gram must not drag in Versandinformation"
        );
    }

    /// A single long unbroken query term must stay linear in the number of
    /// grams. The old leave-one-out construction built O(n²) term queries per
    /// field and could exhaust server memory on a pasted URL. The public
    /// search-field limit is now 256 characters; this exercises the query
    /// builder directly with a 1020-character term as defence in depth.
    #[test]
    fn trigram_long_unbroken_term_is_bounded_and_matches() {
        let long: String = "a1b2c3d4e5f6g7h8i9j0".repeat(51).chars().take(1020).collect();
        let docs = [(long.as_str(), "")];
        let index = build_index(&docs);
        let f = SchemaTools::email_fields();
        let started = std::time::Instant::now();
        let hits = matching_ids(
            &index,
            tri_query(&[f.f_subject_tri], &long).as_ref(),
        );
        assert_eq!(hits, vec![long.clone()]);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "long trigram query took {:?}",
            started.elapsed()
        );
    }

    /// Thresholded trigram matching keeps the same set as the old
    /// leave-one-out variants and still ranks a full-gram hit above a
    /// one-gram-missing hit.
    #[test]
    fn trigram_threshold_matches_and_ranks_full_gram_first() {
        let index = build_index(&[
            ("exact-abcdefgh", ""),
            ("near-abcdefgx", ""),
            ("far-abcdxxxxxz", ""),
        ]);
        let f = SchemaTools::email_fields();
        let query = tri_query(&[f.f_subject_tri], "abcdefgh");
        let mut ids = matching_ids(&index, query.as_ref());
        ids.sort();
        assert_eq!(ids, vec!["exact-abcdefgh", "near-abcdefgx"]);

        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let top: Vec<(f32, tantivy::DocAddress)> = reader
            .searcher()
            .search(query.as_ref(), &tantivy::collector::TopDocs::with_limit(3).order_by_score())
            .unwrap();
        let id_of = |addr: tantivy::DocAddress| {
            let doc: TantivyDocument = reader.searcher().doc(addr).unwrap();
            doc.get_first(f.f_id).unwrap().as_str().unwrap().to_string()
        };
        assert_eq!(top.len(), 2);
        assert_eq!(id_of(top[0].1), "exact-abcdefgh");
        assert!(top[0].0 > top[1].0);
    }

    /// Compare the thresholded query against the original leave-one-out
    /// construction on a real index: same documents and same BM25 scores.
    #[test]
    fn new_trigram_query_matches_legacy_matches_and_scores() {
        fn legacy(field: tantivy::schema::Field, term: &str) -> Box<dyn Query> {
            let grams = trigrams(term);
            if grams.is_empty() {
                return Box::new(tantivy::query::EmptyQuery);
            }
            let gram_terms: Vec<Term> = grams
                .iter()
                .map(|g| Term::from_field_text(field, g))
                .collect();
            let mk = |skip: Option<usize>| -> Vec<(Occur, Box<dyn Query>)> {
                gram_terms
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| Some(*i) != skip)
                    .map(|(i, _)| {
                        (
                            Occur::Must,
                            Box::new(TermQuery::new(
                                gram_terms[i].clone(),
                                IndexRecordOption::Basic,
                            )) as Box<dyn Query>,
                        )
                    })
                    .collect()
            };
            let mut variants: Vec<(Occur, Box<dyn Query>)> =
                vec![(Occur::Should, Box::new(BooleanQuery::new(mk(None))))];
            if gram_terms.len() >= 3 {
                for skip in 0..gram_terms.len() {
                    let clauses = mk(Some(skip));
                    variants.push((Occur::Should, Box::new(BooleanQuery::new(clauses))));
                }
            }
            Box::new(BooleanQuery::new(variants))
        }

        let index = build_index(&[
            ("exact-abcdefgh", ""),
            ("near-abcdefgx", ""),
            ("short-haus", ""),
            ("short-mauser", ""),
            ("long-kroatiens", ""),
            ("long-kroatien", ""),
            ("dups-banana", ""),
            ("dups-bananas", ""),
        ]);
        let f = SchemaTools::email_fields();
        let reader = index.reader().unwrap();
        reader.reload().unwrap();
        let searcher = reader.searcher();

        let scored = |query: &dyn Query| -> Vec<(String, f32)> {
            let top = searcher
                .search(
                    query,
                    &tantivy::collector::TopDocs::with_limit(20).order_by_score(),
                )
                .unwrap();
            let mut out: Vec<(String, f32)> = top
                .into_iter()
                .map(|(score, addr)| {
                    let doc: TantivyDocument = searcher.doc(addr).unwrap();
                    let id = doc.get_first(f.f_id).unwrap().as_str().unwrap().to_string();
                    (id, score)
                })
                .collect();
            out.sort_by(|a, b| a.0.cmp(&b.0));
            out
        };

        for term in [
            "abcdefgh",
            "abcdefgx",
            "Kroatiens",
            "kroatien",
            "banana",
            "haus",
            "aus",
            "abcdefghij",
        ] {
            let old = scored(legacy(f.f_subject_tri, term).as_ref());
            let new = scored(tri_query(&[f.f_subject_tri], term).as_ref());
            assert_eq!(
                old.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
                new.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
                "documents differ for term {term}"
            );
            for ((id, old_score), (_, new_score)) in old.iter().zip(new.iter()) {
                let diff = (old_score - new_score).abs();
                let scale = old_score.abs().max(1.0);
                assert!(
                    diff <= 1e-4 * scale,
                    "score differs for term {term}, doc {id}: old={old_score} new={new_score}"
                );
            }
        }
    }

    /// #474: ordinary mail text is not a query language.
    ///
    /// Index one message per punctuation shape and drive every assertion
    /// through `parse_user_query` — the same helper the filter builder uses,
    /// with the same `text_parser` (space-separated terms AND-ed).
    fn build_user_query_index() -> Index {
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        let f = SchemaTools::email_fields();
        let docs: &[(&str, &str, &str, Option<&str>, Option<&str>)] = &[
            (
                "d-activite",
                "Rapport d'activité",
                "Voir le document joint",
                None,
                Some("Rapport d'activité.pdf"),
            ),
            ("re-invoice", "RE: invoice 123", "please pay", None, None),
            (
                "obrien",
                "Question",
                "from the client",
                Some("O'Brien <obrien@example.com>"),
                None,
            ),
            ("quote", "quick brown fox", "the quick brown fox jumps", None, None),
            (
                "unbalanced",
                "check",
                "unbalanced documents are attached",
                None,
                None,
            ),
            ("a-b", "a b report", "plain", None, None),
            (
                "hyphen",
                "Re-issue request",
                "please re-issue the invoice",
                None,
                None,
            ),
            ("control", "unrelated", "nothing here", None, None),
        ];
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            for (id, subject, body, from, attachment) in docs {
                let mut d = TantivyDocument::new();
                d.add_text(f.f_id, *id);
                d.add_text(f.f_subject, *subject);
                d.add_text(f.f_subject_tri, *subject);
                d.add_text(f.f_body, *body);
                if let Some(from) = from {
                    d.add_text(f.f_from_text, *from);
                    d.add_text(f.f_from_text_tri, *from);
                }
                if let Some(name) = attachment {
                    d.add_text(f.f_attachment_name_text, *name);
                    d.add_text(f.f_attachment_name_text_tri, *name);
                }
                writer.add_document(d).unwrap();
            }
            writer.commit().unwrap();
        }
        index
    }

    fn ids_with(
        index: &Index,
        fields: Vec<tantivy::schema::Field>,
        query: &str,
    ) -> Vec<String> {
        let parser = text_parser(index, fields);
        matching_ids(index, parse_user_query(&parser, query).as_ref())
    }

    #[test]
    fn issue_474_ordinary_punctuation_is_searchable() {
        let index = build_user_query_index();
        let f = SchemaTools::email_fields();
        let all = || {
            vec![
                f.f_subject,
                f.f_body,
                f.f_attachment_name_text,
                f.f_from_text,
            ]
        };

        // Apostrophes in filenames, subjects and names.
        assert_eq!(
            ids_with(&index, vec![f.f_attachment_name_text], "Rapport d'activité.pdf"),
            ["d-activite"]
        );
        assert_eq!(ids_with(&index, vec![f.f_from_text], "O'Brien"), ["obrien"]);

        // `RE:` is read as a field selector by the strict parser.
        assert_eq!(
            ids_with(&index, vec![f.f_subject], "RE: invoice"),
            ["re-invoice"]
        );

        // Documented syntax keeps working.
        assert_eq!(
            ids_with(&index, vec![f.f_body], "\"quick brown\""),
            ["quote"],
            "quoted phrase"
        );
        assert_eq!(
            ids_with(&index, all(), "quick OR unrelated"),
            ["control", "quote"],
            "OR"
        );
        assert_eq!(
            ids_with(&index, all(), "quick -unrelated"),
            ["quote"],
            "-term exclusion"
        );

        // Broken syntax degrades to words rather than a 400.
        assert_eq!(
            ids_with(&index, vec![f.f_body], "\"unbalanced"),
            ["unbalanced"],
            "unmatched quote"
        );
        assert_eq!(
            ids_with(&index, vec![f.f_subject], "a:b"),
            ["a-b"],
            "colon read as a missing field"
        );

        // A hyphen inside a word is a literal; a leading `-` stays exclusion.
        assert_eq!(
            ids_with(&index, vec![f.f_subject], "Re-issue"),
            ["hyphen"],
            "intra-word hyphen"
        );

        // Punctuation-only input is no results, not an error.
        assert!(ids_with(&index, all(), "'''").is_empty());
    }
}

/// Regression for #451: the dashboard sender list must follow the readable
/// account scope, not the whole index.
#[cfg(test)]
mod dashboard_scope_tests {
    use super::*;
    use crate::store::tantivy::fields::F_FROM;
    use crate::store::tantivy::tokenizers::{tri_analyzer, EuroTokenizer};

    fn top_senders_in(index: &Index, accounts: &Option<HashSet<u64>>) -> Vec<(String, u64)> {
        let reader = index.reader().unwrap();
        let searcher = reader.searcher();
        let aggregations: Aggregations = serde_json::from_value(json!({
            "top_from_values": { "terms": { "field": F_FROM, "size": 10 } }
        }))
        .unwrap();
        let collector = AggregationCollector::from_aggs(aggregations, Default::default());
        let results = searcher
            .search(&account_scope_query(accounts), &collector)
            .unwrap();
        let mut out = Vec::new();
        if let Some(AggregationResult::BucketResult(BucketResult::Terms { buckets, .. })) =
            results.0.get("top_from_values")
        {
            for entry in buckets {
                if let Key::Str(sender) = &entry.key {
                    out.push((sender.clone(), entry.doc_count));
                }
            }
        }
        out
    }

    #[test]
    fn top_senders_follow_the_readable_account_scope() {
        let f = SchemaTools::email_fields();
        let index = Index::create_in_ram(SchemaTools::email_schema());
        index.tokenizers().register("euro", EuroTokenizer::new());
        index.tokenizers().register("tri", tri_analyzer());
        {
            let mut writer = index.writer_with_num_threads(1, 15_000_000).unwrap();
            for (account_id, sender) in [
                (1u64, "alice@example.com"),
                (1u64, "alice@example.com"),
                (2u64, "bob@example.com"),
            ] {
                let mut doc = TantivyDocument::new();
                doc.add_u64(f.f_account_id, account_id);
                doc.add_text(f.f_from, sender);
                doc.add_text(f.f_id, format!("{account_id}-{sender}"));
                writer.add_document(doc).unwrap();
            }
            writer.commit().unwrap();
        }

        let scoped = top_senders_in(&index, &Some(HashSet::from([1u64])));
        assert_eq!(scoped, vec![("alice@example.com".to_string(), 2)]);

        assert!(top_senders_in(&index, &Some(HashSet::new())).is_empty());

        let mut all = top_senders_in(&index, &None);
        all.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            all,
            vec![
                ("alice@example.com".to_string(), 2),
                ("bob@example.com".to_string(), 1),
            ]
        );
    }
}
