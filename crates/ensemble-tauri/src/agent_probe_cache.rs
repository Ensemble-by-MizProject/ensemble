use ensemble_third_party_agents_integration::{
    AgentModelInfo, AgentProviderStatus, AgentUsageReport, PeerQuotaBoard,
};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const AGENT_STATUS_TTL: Duration = Duration::from_secs(30);
pub const AGENT_MODELS_TTL: Duration = Duration::from_secs(10 * 60);
pub const AGENT_USAGE_TTL: Duration = Duration::from_secs(60);
pub const AGENT_QUOTA_BOARD_TTL: Duration = Duration::from_secs(60);

struct Cached<T> {
    value: T,
    fetched_at: Instant,
}

struct Slot<T> {
    inner: tokio::sync::Mutex<Option<Cached<T>>>,
}

impl<T> Slot<T> {
    fn new() -> Self {
        Self {
            inner: tokio::sync::Mutex::new(None),
        }
    }
}

impl<T: Clone> Slot<T> {
    async fn get_or_load<E, F, Fut>(&self, ttl: Duration, force: bool, load: F) -> Result<T, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        // Hold the per-key lock across the probe so concurrent screen mounts share one
        // subprocess run instead of spawning duplicate CLI work.
        let mut guard = self.inner.lock().await;
        if !force {
            if let Some(cached) = guard.as_ref() {
                if cached.fetched_at.elapsed() < ttl {
                    return Ok(cached.value.clone());
                }
            }
        }
        let value = load().await?;
        *guard = Some(Cached {
            value: value.clone(),
            fetched_at: Instant::now(),
        });
        Ok(value)
    }
}

struct KeyedSlots<T> {
    slots: Mutex<HashMap<String, Arc<Slot<T>>>>,
}

impl<T> KeyedSlots<T> {
    fn new() -> Self {
        Self {
            slots: Mutex::new(HashMap::new()),
        }
    }

    fn slot(&self, key: &str) -> Arc<Slot<T>> {
        let mut slots = self.slots.lock();
        slots
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(Slot::new()))
            .clone()
    }

    fn clear(&self) {
        self.slots.lock().clear();
    }
}

pub struct AgentProbeCache {
    statuses: KeyedSlots<Vec<AgentProviderStatus>>,
    models: KeyedSlots<Vec<AgentModelInfo>>,
    usage: KeyedSlots<AgentUsageReport>,
    quota_boards: KeyedSlots<PeerQuotaBoard>,
}

impl Default for AgentProbeCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentProbeCache {
    pub fn new() -> Self {
        Self {
            statuses: KeyedSlots::new(),
            models: KeyedSlots::new(),
            usage: KeyedSlots::new(),
            quota_boards: KeyedSlots::new(),
        }
    }

    pub async fn statuses<E, F, Fut>(
        &self,
        key: &str,
        force: bool,
        load: F,
    ) -> Result<Vec<AgentProviderStatus>, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<AgentProviderStatus>, E>>,
    {
        let slot = self.statuses.slot(key);
        slot.get_or_load(AGENT_STATUS_TTL, force, load).await
    }

    pub async fn models<E, F, Fut>(
        &self,
        provider_id: &str,
        force: bool,
        load: F,
    ) -> Result<Vec<AgentModelInfo>, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<AgentModelInfo>, E>>,
    {
        let slot = self.models.slot(provider_id);
        slot.get_or_load(AGENT_MODELS_TTL, force, load).await
    }

    pub async fn usage<E, F, Fut>(
        &self,
        provider_id: &str,
        force: bool,
        load: F,
    ) -> Result<AgentUsageReport, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<AgentUsageReport, E>>,
    {
        let slot = self.usage.slot(provider_id);
        slot.get_or_load(AGENT_USAGE_TTL, force, load).await
    }

    pub async fn quota_board<E, F, Fut>(
        &self,
        key: &str,
        force: bool,
        load: F,
    ) -> Result<PeerQuotaBoard, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<PeerQuotaBoard, E>>,
    {
        let slot = self.quota_boards.slot(key);
        slot.get_or_load(AGENT_QUOTA_BOARD_TTL, force, load).await
    }

    pub fn invalidate_all(&self) {
        self.statuses.clear();
        self.models.clear();
        self.usage.clear();
        self.quota_boards.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn reuses_fresh_entries_and_honors_force() {
        let slot = Slot::<String>::new();
        let calls = AtomicUsize::new(0);
        let load = || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok::<_, ()>("value".to_string())
        };
        assert_eq!(
            slot.get_or_load(Duration::from_secs(60), false, load)
                .await
                .unwrap(),
            "value"
        );
        assert_eq!(
            slot.get_or_load(Duration::from_secs(60), false, load)
                .await
                .unwrap(),
            "value"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            slot.get_or_load(Duration::from_secs(60), true, load)
                .await
                .unwrap(),
            "value"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn coalesces_concurrent_probes_per_key() {
        let cache = AgentProbeCache::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let run = |calls: Arc<AtomicUsize>| async move {
            calls.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(40)).await;
            Ok::<_, ()>(vec![])
        };
        let (a, b) = tokio::join!(
            cache.models("antigravity", false, || run(calls.clone())),
            cache.models("antigravity", false, || run(calls.clone()))
        );
        assert!(a.is_ok() && b.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn does_not_cache_failed_probes() {
        let cache = AgentProbeCache::new();
        let calls = AtomicUsize::new(0);
        let load = || async {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                Err("boom")
            } else {
                Ok(vec![])
            }
        };
        assert!(cache.models("antigravity", false, load).await.is_err());
        assert!(cache.models("antigravity", false, load).await.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn invalidate_all_clears_all_categories() {
        let cache = AgentProbeCache::new();
        let calls = AtomicUsize::new(0);
        let load_models = || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok::<_, ()>(vec![])
        };
        let _ = cache.models("codex", false, load_models).await;
        let _ = cache.models("codex", false, load_models).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        cache.invalidate_all();
        let _ = cache.models("codex", false, load_models).await;
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
