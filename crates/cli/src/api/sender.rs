//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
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

use std::time::Duration;

use console::style;
use reqwest::{Client, StatusCode};

use bichon_core::import::{BatchEmlRequest, BatchEmlResult, FailedItemDetail};

use crate::BichonCliConfig;

/// Header understood by the server's timeout middleware
/// (`crates/server/src/common/timeout.rs`). The middleware defaults to 60 s and
/// caps the value at 600 s.
pub const TIMEOUT_HEADER: &str = "X-Bichon-Timeout-Seconds";
/// A single email gets the full server cap: one huge message on a slow disk can
/// legitimately take minutes, and there is no smaller batch to split into.
pub const SINGLE_EMAIL_TIMEOUT_SECONDS: u64 = 600;
/// Multi-email batches use a shorter timeout so a slow server is detected
/// early: on 408 the batch is split in half and retried, and work already
/// persisted by the cancelled request is skipped as duplicate on retry.
pub const MULTI_EMAIL_TIMEOUT_SECONDS: u64 = 120;
/// Default number of emails per batch (`BatchPolicy` shrinks it on slow servers).
pub const DEFAULT_BATCH_SIZE: usize = 50;
/// A successful batch slower than this marks the server as slow.
const SLOW_BATCH_THRESHOLD: Duration = Duration::from_secs(30);

fn timeout_seconds_for_batch(count: usize) -> u64 {
    if count <= 1 {
        SINGLE_EMAIL_TIMEOUT_SECONDS
    } else {
        MULTI_EMAIL_TIMEOUT_SECONDS
    }
}

/// How many times a transient failure (network error, 5xx, 429, or a 408 for a
/// single-email batch) is retried before the batch is reported as dropped.
const MAX_ATTEMPTS: u32 = 4;
const DEFAULT_RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_RETRY_DELAY_SECS: u64 = 30;

/// Result of sending one batch (after retries/splits).
#[derive(Debug, Default, Clone)]
pub struct BatchOutcome {
    /// Emails submitted in the outermost call.
    pub requested: usize,
    /// Emails the server imported.
    pub imported: usize,
    /// Emails skipped because the same content was already archived.
    pub duplicates: usize,
    /// Emails the server refused (reported per item in `failed_details`).
    pub failed: usize,
    /// Emails this client failed to deliver (network error, timeout, HTTP
    /// error after all retries).
    pub dropped: usize,
    pub failed_details: Vec<FailedItemDetail>,
    /// At least one request hit the server timeout and was split/retried.
    pub timed_out: bool,
    /// The server answered, but slower than [`SLOW_BATCH_THRESHOLD`].
    pub slow: bool,
}

impl BatchOutcome {
    pub fn merge(&mut self, other: BatchOutcome) {
        self.requested += other.requested;
        self.imported += other.imported;
        self.duplicates += other.duplicates;
        self.failed += other.failed;
        self.dropped += other.dropped;
        self.failed_details.extend(other.failed_details);
        self.timed_out |= other.timed_out;
        self.slow |= other.slow;
    }

    pub fn has_failures(&self) -> bool {
        self.failed > 0 || self.dropped > 0
    }

    fn from_result(requested: usize, result: BatchEmlResult) -> Self {
        Self {
            requested,
            imported: result.success,
            duplicates: result.duplicates,
            failed: result.failed,
            dropped: 0,
            failed_details: result.failed_details,
            timed_out: false,
            slow: false,
        }
    }

    fn dropped(requested: usize, timed_out: bool) -> Self {
        Self {
            requested,
            dropped: requested,
            timed_out,
            ..Default::default()
        }
    }
}

/// Adaptive batch size for one import run.
///
/// Starts at [`DEFAULT_BATCH_SIZE`]; a slow or timed-out batch halves it for
/// subsequent batches, and a run of fast batches gradually restores it.
#[derive(Debug, Clone)]
pub struct BatchPolicy {
    limit: usize,
    fast_streak: usize,
}

impl Default for BatchPolicy {
    fn default() -> Self {
        Self {
            limit: DEFAULT_BATCH_SIZE,
            fast_streak: 0,
        }
    }
}

impl BatchPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn observe(&mut self, outcome: &BatchOutcome) {
        if outcome.timed_out || outcome.slow {
            let next = (self.limit / 2).max(1);
            if next < self.limit {
                println!(
                    "  {} Server is slow; reducing batch size from {} to {} for subsequent batches",
                    style("⚠").yellow(),
                    self.limit,
                    next
                );
            }
            self.limit = next;
            self.fast_streak = 0;
        } else if self.limit < DEFAULT_BATCH_SIZE {
            self.fast_streak += 1;
            if self.fast_streak >= 5 {
                self.limit = (self.limit * 2).min(DEFAULT_BATCH_SIZE);
                self.fast_streak = 0;
            }
        }
    }
}

/// Prints the final import summary shared by the EML, MBOX and PST importers.
pub fn print_import_summary(outcome: &BatchOutcome) {
    if outcome.has_failures() {
        println!(
            "{}",
            style(format!(
                "Import finished with problems: {} imported, {} duplicate(s), {} rejected by the server, {} not delivered. \
                 Re-run the same import to retry — already archived emails are skipped as duplicates.",
                outcome.imported, outcome.duplicates, outcome.failed, outcome.dropped
            ))
            .red()
            .bold()
        );
    } else {
        println!(
            "{}",
            style(format!(
                "Import completed: {} imported, {} duplicate(s) skipped.",
                outcome.imported, outcome.duplicates
            ))
            .green()
            .bold()
        );
    }
}

pub async fn send_batch_request(
    client: &Client,
    config: &BichonCliConfig,
    account_id: u64,
    folder: &str,
    emls: Vec<String>,
) -> BatchOutcome {
    send_batch_with_delay(
        client,
        config,
        account_id,
        folder,
        emls,
        DEFAULT_RETRY_DELAY,
    )
    .await
}

fn is_retryable_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::REQUEST_TIMEOUT
            | StatusCode::TOO_MANY_REQUESTS
            | StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
    )
}

fn retry_delay(attempt: u32, base: Duration, retry_after_secs: Option<u64>) -> Duration {
    if base.is_zero() {
        return Duration::ZERO;
    }
    if let Some(secs) = retry_after_secs {
        return Duration::from_secs(secs.min(MAX_RETRY_DELAY_SECS));
    }
    let multiplier = 1u32 << attempt.min(5);
    base.saturating_mul(multiplier)
        .min(Duration::from_secs(MAX_RETRY_DELAY_SECS))
}

fn parse_retry_after(res: &reqwest::Response) -> Option<u64> {
    res.headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

async fn send_batch_with_delay(
    client: &Client,
    config: &BichonCliConfig,
    account_id: u64,
    folder: &str,
    emls: Vec<String>,
    retry_base: Duration,
) -> BatchOutcome {
    let count = emls.len();
    if count == 0 {
        return BatchOutcome::default();
    }

    let url = format!("{}/api/v1/import", config.base_url);
    let mut payload = BatchEmlRequest {
        account_id,
        mail_folder: folder.to_string(),
        emls,
    };
    let mut last_error = String::new();

    let mut timed_out = false;

    for attempt in 0..MAX_ATTEMPTS {
        let attempt_started = std::time::Instant::now();
        let response = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", config.api_token))
            .header(
                TIMEOUT_HEADER,
                timeout_seconds_for_batch(count).to_string(),
            )
            .json(&payload)
            .send()
            .await;

        match response {
            Ok(res) if res.status().is_success() => {
                let body = res.text().await.unwrap_or_default();
                let elapsed = attempt_started.elapsed();
                let slow = elapsed >= SLOW_BATCH_THRESHOLD;
                if slow {
                    eprintln!(
                        "  {} Batch of {} emails to [{}] took {:.1}s; the server is slow",
                        style("⚠").yellow(),
                        count,
                        folder,
                        elapsed.as_secs_f64()
                    );
                }
                return match serde_json::from_str::<BatchEmlResult>(&body) {
                    Ok(result) => {
                        if result.failed > 0 {
                            eprintln!(
                                "  {} Sent {} emails to [{}], but {} failed on the server:",
                                style("⚠").yellow(),
                                count,
                                folder,
                                result.failed
                            );
                            for detail in result.failed_details.iter().take(5) {
                                eprintln!(
                                    "    - item {}: {}",
                                    detail.index, detail.error_message
                                );
                            }
                            if result.failed_details.len() > 5 {
                                eprintln!(
                                    "    ... and {} more",
                                    result.failed_details.len() - 5
                                );
                            }
                        } else {
                            println!(
                                "  {} Sent {} emails to [{}]",
                                style("✔").green(),
                                count,
                                folder
                            );
                        }
                        let mut outcome = BatchOutcome::from_result(count, result);
                        outcome.slow = slow;
                        outcome
                    }
                    Err(e) => {
                        // Older servers still return the same success shape,
                        // but stay resilient if the body is ever unreadable.
                        eprintln!(
                            "  {} Sent {} emails to [{}] (could not parse server summary: {})",
                            style("⚠").yellow(),
                            count,
                            folder,
                            e
                        );
                        BatchOutcome {
                            requested: count,
                            imported: count,
                            slow,
                            ..Default::default()
                        }
                    }
                };
            }
            Ok(res) if res.status() == StatusCode::REQUEST_TIMEOUT => {
                let body = res.text().await.unwrap_or_default();
                timed_out = true;
                if count > 1 {
                    // The server may have persisted part of the timed-out batch
                    // before the request was cancelled; re-sending the halves is
                    // safe because already archived messages are counted as
                    // duplicates by content hash.
                    let mid = count / 2;
                    println!(
                        "  {} Batch of {} emails to [{}] timed out; splitting into {} + {} and retrying...",
                        style("⚠").yellow(),
                        count,
                        folder,
                        mid,
                        count - mid
                    );
                    let mut emls = std::mem::take(&mut payload.emls);
                    let right = emls.split_off(mid);
                    let mut outcome = Box::pin(send_batch_with_delay(
                        client,
                        config,
                        account_id,
                        folder,
                        emls,
                        retry_base,
                    ))
                    .await;
                    let right_outcome = Box::pin(send_batch_with_delay(
                        client,
                        config,
                        account_id,
                        folder,
                        right,
                        retry_base,
                    ))
                    .await;
                    outcome.merge(right_outcome);
                    outcome.timed_out = true;
                    return outcome;
                }
                last_error = format!("408 Request Timeout: {}", body.trim());
                if attempt + 1 < MAX_ATTEMPTS {
                    let delay = retry_delay(attempt, retry_base, None);
                    eprintln!(
                        "  {} Timed out on [{}]; retrying in {:?} ({}/{})...",
                        style("⚠").yellow(),
                        folder,
                        delay,
                        attempt + 1,
                        MAX_ATTEMPTS
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
            }
            Ok(res) => {
                let status = res.status();
                let retry_after = parse_retry_after(&res);
                let body = res.text().await.unwrap_or_default();
                last_error = format!("{}: {}", status, body.trim());
                if is_retryable_status(status) && attempt + 1 < MAX_ATTEMPTS {
                    let delay = retry_delay(attempt, retry_base, retry_after);
                    eprintln!(
                        "  {} Server returned {} for [{}]; retrying in {:?} ({}/{})...",
                        style("⚠").yellow(),
                        status,
                        folder,
                        delay,
                        attempt + 1,
                        MAX_ATTEMPTS
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                eprintln!(
                    "  {} Failed to send {} emails to [{}]. Status: {}\n  Server error: {}",
                    style("✘").red(),
                    count,
                    folder,
                    status,
                    body
                );
                return BatchOutcome::dropped(count, timed_out);
            }
            Err(e) => {
                last_error = e.to_string();
                if attempt + 1 < MAX_ATTEMPTS {
                    let delay = retry_delay(attempt, retry_base, None);
                    eprintln!(
                        "  {} Network error on [{}]: {}; retrying in {:?} ({}/{})...",
                        style("⚠").yellow(),
                        folder,
                        e,
                        delay,
                        attempt + 1,
                        MAX_ATTEMPTS
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                eprintln!(
                    "  {} Network error on [{}]: {}",
                    style("✘").red(),
                    folder,
                    e
                );
                return BatchOutcome::dropped(count, timed_out);
            }
        }
    }

    eprintln!(
        "  {} Failed to send {} emails to [{}] after {} attempts: {}",
        style("✘").red(),
        count,
        folder,
        MAX_ATTEMPTS,
        last_error
    );
    BatchOutcome::dropped(count, timed_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct MockServer {
        base_url: String,
        requests: Arc<Mutex<Vec<(String, Value)>>>,
    }

    /// Minimal HTTP/1.1 mock: reads one request per connection and replies with
    /// the queued (status, body) pairs, always closing the connection.
    async fn start_mock(responses: Vec<(u16, String)>) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured = requests.clone();
        let responses = Arc::new(Mutex::new(VecDeque::from(responses)));

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let captured = captured.clone();
                let responses = responses.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    let header_end = loop {
                        let n = socket.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        if let Some(pos) = find_header_end(&buf) {
                            break pos;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let content_length = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            if name.eq_ignore_ascii_case("content-length") {
                                value.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    let body_start = header_end + 4;
                    while buf.len() < body_start + content_length {
                        let n = socket.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    let body = &buf[body_start..buf.len().min(body_start + content_length)];
                    let parsed: Value =
                        serde_json::from_slice(body).unwrap_or(Value::Null);
                    captured.lock().unwrap().push((head, parsed));

                    let (status, response_body) = responses
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or((500, "no response queued".to_string()));
                    let response = format!(
                        "HTTP/1.1 {} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status,
                        response_body.len(),
                        response_body
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });

        MockServer {
            base_url: format!("http://{}", addr),
            requests,
        }
    }

    fn find_header_end(buf: &[u8]) -> Option<usize> {
        buf.windows(4).position(|w| w == b"\r\n\r\n")
    }

    fn config(base_url: &str) -> BichonCliConfig {
        BichonCliConfig {
            base_url: base_url.to_string(),
            api_token: "test-token".to_string(),
        }
    }

    fn success_body(total: usize, duplicates: usize) -> String {
        serde_json::json!({
            "total": total,
            "success": total - duplicates,
            "duplicates": duplicates,
            "failed": 0,
            "failed_details": []
        })
        .to_string()
    }

    #[tokio::test]
    async fn sends_timeout_header_and_parses_server_result() {
        let server = start_mock(vec![(200, success_body(2, 1))]).await;
        let client = Client::new();
        let outcome = send_batch_with_delay(
            &client,
            &config(&server.base_url),
            1,
            "Inbox",
            vec!["YQ==".to_string(), "Yg==".to_string()],
            Duration::ZERO,
        )
        .await;

        assert_eq!(outcome.requested, 2);
        assert_eq!(outcome.imported, 1);
        assert_eq!(outcome.duplicates, 1);
        assert!(!outcome.has_failures());

        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let head = requests[0].0.to_ascii_lowercase();
        assert!(
            head.contains("x-bichon-timeout-seconds: 120"),
            "multi-email import should ask for the short timeout so a slow server is split early:\n{}",
            requests[0].0
        );
    }

    #[tokio::test]
    async fn splits_batch_in_half_on_request_timeout() {
        let server = start_mock(vec![
            (408, "timeout".to_string()),
            (200, success_body(2, 0)),
            (200, success_body(2, 1)),
        ])
        .await;
        let client = Client::new();
        let outcome = send_batch_with_delay(
            &client,
            &config(&server.base_url),
            1,
            "Postvak IN",
            vec![
                "MQ==".to_string(),
                "Mg==".to_string(),
                "Mw==".to_string(),
                "NA==".to_string(),
            ],
            Duration::ZERO,
        )
        .await;

        assert_eq!(outcome.requested, 4);
        assert_eq!(outcome.imported, 3);
        assert_eq!(outcome.duplicates, 1);
        assert!(!outcome.has_failures());

        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 3, "original + two halves");
        let sizes: Vec<usize> = requests
            .iter()
            .map(|(_, body)| body["emls"].as_array().unwrap().len())
            .collect();
        assert_eq!(sizes, vec![4, 2, 2]);
    }

    #[tokio::test]
    async fn retries_transient_server_errors_then_succeeds() {
        let server = start_mock(vec![
            (503, "busy".to_string()),
            (200, success_body(1, 0)),
        ])
        .await;
        let client = Client::new();
        let outcome = send_batch_with_delay(
            &client,
            &config(&server.base_url),
            1,
            "Inbox",
            vec!["YQ==".to_string()],
            Duration::ZERO,
        )
        .await;

        assert_eq!(outcome.imported, 1);
        assert!(!outcome.has_failures());
        assert_eq!(server.requests.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn reports_dropped_batch_after_retries_are_exhausted() {
        let server = start_mock(vec![
            (500, "boom".to_string()),
            (500, "boom".to_string()),
            (500, "boom".to_string()),
            (500, "boom".to_string()),
        ])
        .await;
        let client = Client::new();
        let outcome = send_batch_with_delay(
            &client,
            &config(&server.base_url),
            1,
            "Inbox",
            vec!["YQ==".to_string(), "Yg==".to_string()],
            Duration::ZERO,
        )
        .await;

        assert_eq!(outcome.dropped, 2);
        assert_eq!(outcome.imported, 0);
        assert!(outcome.has_failures());
        assert_eq!(
            server.requests.lock().unwrap().len(),
            MAX_ATTEMPTS as usize
        );
    }

    #[tokio::test]
    async fn single_email_batch_asks_for_the_max_timeout() {
        let server = start_mock(vec![(200, success_body(1, 0))]).await;
        let client = Client::new();
        let outcome = send_batch_with_delay(
            &client,
            &config(&server.base_url),
            1,
            "Inbox",
            vec!["YQ==".to_string()],
            Duration::ZERO,
        )
        .await;

        assert_eq!(outcome.imported, 1);
        let requests = server.requests.lock().unwrap();
        let head = requests[0].0.to_ascii_lowercase();
        assert!(
            head.contains("x-bichon-timeout-seconds: 600"),
            "single-email import gets the 600 s cap:\n{}",
            requests[0].0
        );
    }

    #[test]
    fn batch_policy_shrinks_on_slow_batches_and_recovers() {
        let mut policy = BatchPolicy::new();
        assert_eq!(policy.limit(), DEFAULT_BATCH_SIZE);

        let timed_out = BatchOutcome {
            requested: 50,
            timed_out: true,
            ..Default::default()
        };
        policy.observe(&timed_out);
        assert_eq!(policy.limit(), 25);

        let slow = BatchOutcome {
            requested: 25,
            slow: true,
            ..Default::default()
        };
        policy.observe(&slow);
        assert_eq!(policy.limit(), 12);

        let fast = BatchOutcome::default();
        for _ in 0..4 {
            policy.observe(&fast);
        }
        assert_eq!(policy.limit(), 12, "recovery needs 5 fast batches");
        policy.observe(&fast);
        assert_eq!(policy.limit(), 24);
        for _ in 0..5 {
            policy.observe(&fast);
        }
        assert_eq!(policy.limit(), 48);
        for _ in 0..5 {
            policy.observe(&fast);
        }
        assert_eq!(policy.limit(), DEFAULT_BATCH_SIZE);
    }

}
