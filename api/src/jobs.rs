//! Shared isolation for background work. The caller owns persistence and finalization:
//! OCR/images resume guarded runs, Graphiti retries durable leases, and text jobs close
//! their existing result rows. This module does not silently replay model calls.
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::error::{AppError, AppResult};

/// Join an isolated task without letting its panic skip the caller's finalization.
/// Model pins must be captured before spawning and explicitly scoped around `work`.
/// A typed application error is preserved so a feature can retain its public message.
pub(crate) async fn run<T, F>(kind: &'static str, id: i64, work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: Future<Output = AppResult<T>> + Send + 'static,
{
    let result = match tokio::spawn(work).await {
        Ok(result) => result,
        Err(error) => Err(AppError::Internal(anyhow::anyhow!(error))),
    };
    if let Err(error) = &result {
        tracing::error!(job_kind = kind, job_id = id, error = %error, "background work failed");
    }
    result
}

/// Which rows have a job in this process, so recovery and stale checks leave them alone.
#[derive(Clone, Default)]
pub struct Live(Arc<Mutex<HashMap<i64, usize>>>);

/// Keeps a row in [`Live`] while it is held.
pub struct LiveGuard {
    live: Live,
    id: i64,
}

impl Drop for LiveGuard {
    fn drop(&mut self) {
        if let Ok(mut live) = self.live.0.lock() {
            if let Some(n) = live.get_mut(&self.id) {
                *n -= 1;
                if *n == 0 {
                    live.remove(&self.id);
                }
            }
        }
    }
}

impl Live {
    pub fn track(&self, id: i64) -> LiveGuard {
        if let Ok(mut live) = self.0.lock() {
            *live.entry(id).or_insert(0) += 1;
        }
        LiveGuard {
            live: self.clone(),
            id,
        }
    }

    /// The rows with a job, in no particular order.
    pub fn ids(&self) -> Vec<i64> {
        self.0
            .lock()
            .map(|l| l.keys().copied().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{AiClient, AiSource};
    use crate::config::{AiProviderKind, Config};

    #[tokio::test]
    async fn failures_and_panics_return_to_the_owner_for_finalization() {
        assert_eq!(run("test", 1, async { Ok(7) }).await.unwrap(), 7);
        let bad = run::<(), _>("test", 2, async { Err(AppError::bad_request("retry")) }).await;
        assert!(matches!(bad, Err(AppError::BadRequest(message)) if message == "retry"));
        let panic = run::<(), _>("test", 3, async { panic!("provider task panicked") }).await;
        assert!(matches!(panic, Err(AppError::Internal(_))));
        // The owner still runs after either failure, with the original panic isolated.
        assert_eq!(run("test", 4, async { Ok(8) }).await.unwrap(), 8);
    }

    #[test]
    fn a_row_tracked_twice_stays_until_both_guards_are_gone() {
        let live = Live::default();
        let first = live.track(5);
        let second = live.track(5);
        drop(first);
        assert_eq!(live.ids(), [5]);
        drop(second);
        assert!(live.ids().is_empty());
    }

    #[tokio::test]
    async fn a_job_uses_its_pin_even_when_the_global_provider_is_disabled() {
        let ai = std::sync::Arc::new(AiClient::from_config(&Config::for_tests("unused")));
        let pin = ai.active();
        let (mut off, _) = ai.active_settings();
        off.kind = AiProviderKind::None;
        ai.set_active(off, AiSource::Admin);
        assert!(!ai.enabled());
        let work_ai = ai.clone();
        let enabled = run("test", 1, pin.scope(async move { Ok(work_ai.enabled()) }))
            .await
            .unwrap();
        assert!(enabled);
        assert!(!ai.enabled());
    }
}
