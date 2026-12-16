//! Coordination-layer retry after a helper disappears mid-request.
//!
//! **Honest limit:** llama.cpp's RPC backend has **no in-flight failover**. If a
//! remote device drops during a graph compute, that `llama-cli` / `llama-server`
//! invocation fails; there is no library API to hot-swap `--rpc` targets mid
//! forward pass. What *can* be proven in this crate is:
//!
//! 1. Detect that the RPC TCP path failed.
//! 2. Re-collect helper announces over SwarmNL gossip.
//! 3. **Retry the whole request** with the surviving `--rpc` list (or local-only
//!    if none remain) until a completion string is produced.
//!
//! The [`ForwardPass`] trait lets CI tests inject a mock RPC worker without
//! shipping llama.cpp into the test binary.

use std::future::Future;
use std::pin::Pin;

use anyhow::{anyhow, Result};

use crate::protocol::HelperAnnounce;

/// One attempt to answer `prompt` using the current RPC endpoint list.
pub type ForwardFut<'a> =
    Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>>;

/// Pluggable forward-pass runner (real `llama-cli` or a test double).
pub trait ForwardPass: Send + Sync {
    /// Run one full request. `rpc_endpoints` is `host:port` list (may be empty =
    /// local-only).
    fn run<'a>(&'a self, prompt: &'a str, rpc_endpoints: &'a [String]) -> ForwardFut<'a>;
}

/// Outcome of [`retry_until_answered`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryReport {
    pub answer: String,
    pub attempts: usize,
    /// Endpoints used on the successful attempt (empty = local-only).
    pub endpoints_used: Vec<String>,
}

/// Re-discover helpers and retry the full request after RPC failures.
///
/// `rediscover` should return the latest helper announces (e.g. from gossip).
/// On each attempt we map announces → `--rpc` endpoints and call `forward`.
pub async fn retry_until_answered<F, R, Fut>(
    prompt: &str,
    forward: &F,
    mut rediscover: R,
    max_attempts: usize,
) -> Result<RetryReport>
where
    F: ForwardPass,
    R: FnMut() -> Fut,
    Fut: Future<Output = Result<Vec<HelperAnnounce>>>,
{
    let mut last_err = None;
    for attempt in 1..=max_attempts {
        let announces = rediscover().await?;
        let mut endpoints: Vec<String> = announces.iter().map(HelperAnnounce::rpc_endpoint).collect();
        endpoints.sort();
        endpoints.dedup();

        match forward.run(prompt, &endpoints).await {
            Ok(answer) => {
                return Ok(RetryReport {
                    answer,
                    attempts: attempt,
                    endpoints_used: endpoints,
                });
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }
    Err(anyhow!(
        "exhausted {max_attempts} forward-pass attempts; last error: {:?}",
        last_err
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct FlakyThenOk {
        fails_left: AtomicUsize,
    }

    impl ForwardPass for FlakyThenOk {
        fn run<'a>(&'a self, prompt: &'a str, rpc_endpoints: &'a [String]) -> ForwardFut<'a> {
            Box::pin(async move {
                let prev = self.fails_left.load(Ordering::SeqCst);
                if prev > 0 {
                    self.fails_left.fetch_sub(1, Ordering::SeqCst);
                    return Err(anyhow!("rpc helper dropped mid forward pass"));
                }
                Ok(format!(
                    "ok:{prompt}:rpc={}",
                    if rpc_endpoints.is_empty() {
                        "local".into()
                    } else {
                        rpc_endpoints.join(",")
                    }
                ))
            })
        }
    }

    #[tokio::test]
    async fn retries_after_helper_drop_then_answers() {
        let forward = FlakyThenOk {
            fails_left: AtomicUsize::new(1),
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let calls2 = calls.clone();
        let report = retry_until_answered(
            "hello",
            &forward,
            || {
                let c = calls2.clone();
                async move {
                    let n = c.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        Ok(vec![HelperAnnounce {
                            peer_id: "dead".into(),
                            rpc_host: "127.0.0.1".into(),
                            rpc_port: 1,
                            free_ram_mb: None,
                            free_vram_mb: None,
                        }])
                    } else {
                        Ok(vec![HelperAnnounce {
                            peer_id: "alive".into(),
                            rpc_host: "127.0.0.1".into(),
                            rpc_port: 50152,
                            free_ram_mb: None,
                            free_vram_mb: None,
                        }])
                    }
                }
            },
            3,
        )
        .await
        .expect("should eventually answer");
        assert!(report.answer.contains("ok:hello"));
        assert_eq!(report.attempts, 2);
        assert_eq!(report.endpoints_used, vec!["127.0.0.1:50152".to_string()]);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
