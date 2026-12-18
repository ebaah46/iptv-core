use crate::ports::RecentsStore;
use anyhow::{Result as Res, bail};
use log::warn;
use parking_lot::RwLock;
use std::sync::Arc;

/// Maximum number of recently played channels kept by the service.
pub const MAX_RECENTS: usize = 50;

/**
 * Business logic for the user's recently played channels.
 *
 * Recents are stored as channel ids, the in-memory list is
 * the read path and every mutation is written through to the `RecentsStore`
 * before it is committed in memory. Recording a channel moves it to the front,
 * so the list is always ordered most-recent-first and capped at `MAX_RECENTS`.
 */
pub trait RecentsService: Send + Sync {
    /// Records a channel as recently played. Idempotent, except that an
    /// existing entry is moved to the front.
    fn record(&self, channel_id: &str) -> Res<()>;

    /// Recent channel ids, most-recent-first.
    fn get_recent_ids(&self) -> Vec<String>;

    /// Removes all recent channels. Idempotent.
    fn clear(&self) -> Res<()>;
}

#[derive(Debug)]
pub struct IptvRecentsService {
    store: Arc<dyn RecentsStore>,
    recents: RwLock<Vec<String>>,
}

impl IptvRecentsService {
    /// Creates the service and loads persisted recents.
    ///
    /// A load failure is logged and treated as "no recents" so a broken store
    /// cannot prevent the application from starting. Mutations still surface
    /// persistence errors to the caller.
    pub fn new(store: Arc<dyn RecentsStore>) -> Self {
        let recents = match store.load() {
            Ok(ids) => ids,
            Err(error) => {
                warn!("IptvRecentsService - new - to load recents: {error}");
                Vec::new()
            }
        };
        Self {
            store,
            recents: RwLock::new(recents),
        }
    }

    fn normalize(channel_id: &str) -> Res<&str> {
        let trimmed = channel_id.trim();
        if trimmed.is_empty() {
            bail!("IptvRecentsService - normalize - channel id must not be empty");
        }
        Ok(trimmed)
    }

    fn persist(&self, channel_ids: &[String]) -> Res<()> {
        self.store.save(channel_ids)
    }
}

impl RecentsService for IptvRecentsService {
    fn record(&self, channel_id: &str) -> Res<()> {
        let channel_id = Self::normalize(channel_id)?;
        let mut guard = self.recents.write();

        // Already the most recent entry: nothing to change.
        if guard.first().is_some_and(|id| id == channel_id) {
            return Ok(());
        }

        let mut next: Vec<String> = guard
            .iter()
            .filter(|id| id.as_str() != channel_id)
            .cloned()
            .collect();
        next.insert(0, channel_id.to_string());
        next.truncate(MAX_RECENTS);

        self.persist(&next)?;
        *guard = next;
        Ok(())
    }

    fn get_recent_ids(&self) -> Vec<String> {
        self.recents.read().clone()
    }

    fn clear(&self) -> Res<()> {
        let mut guard = self.recents.write();
        if guard.is_empty() {
            return Ok(());
        }
        self.persist(&[])?;
        guard.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_support::MockRecentsStore;

    #[test]
    fn new_loads_persisted_recents() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a", "b"]));
        let service = IptvRecentsService::new(store);

        assert_eq!(service.get_recent_ids(), vec!["a", "b"]);
    }

    #[test]
    fn new_starts_empty_when_load_fails() {
        let store = Arc::new(MockRecentsStore::default().failing_load());
        let service = IptvRecentsService::new(store);

        assert!(service.get_recent_ids().is_empty());
    }

    #[test]
    fn record_persists_and_puts_newest_first() {
        let store = Arc::new(MockRecentsStore::default());
        let service = IptvRecentsService::new(store.clone());

        service.record("a").unwrap();
        service.record("b").unwrap();

        assert_eq!(service.get_recent_ids(), vec!["b", "a"]);
        assert_eq!(store.ids(), vec!["b", "a"]);
        assert_eq!(store.save_calls(), 2);
    }

    #[test]
    fn record_moves_existing_id_to_front() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a", "b", "c"]));
        let service = IptvRecentsService::new(store.clone());

        service.record("c").unwrap();

        assert_eq!(service.get_recent_ids(), vec!["c", "a", "b"]);
        assert_eq!(store.ids(), vec!["c", "a", "b"]);
    }

    #[test]
    fn record_same_front_id_is_noop() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a", "b"]));
        let service = IptvRecentsService::new(store.clone());

        service.record("a").unwrap();

        assert_eq!(service.get_recent_ids(), vec!["a", "b"]);
        assert_eq!(store.save_calls(), 0);
    }

    #[test]
    fn record_caps_at_max_recents() {
        let store = Arc::new(MockRecentsStore::default());
        let service = IptvRecentsService::new(store.clone());

        for i in 0..(MAX_RECENTS + 5) {
            service.record(&format!("ch{i}")).unwrap();
        }

        let ids = service.get_recent_ids();
        assert_eq!(ids.len(), MAX_RECENTS);
        assert_eq!(ids[0], format!("ch{}", MAX_RECENTS + 4));
        assert!(!ids.contains(&"ch0".to_string()));
        assert_eq!(store.ids().len(), MAX_RECENTS);
    }

    #[test]
    fn record_rejects_blank_id() {
        let store = Arc::new(MockRecentsStore::default());
        let service = IptvRecentsService::new(store.clone());

        assert!(service.record("   ").is_err());
        assert!(service.get_recent_ids().is_empty());
        assert_eq!(store.save_calls(), 0);
    }

    #[test]
    fn record_trims_surrounding_whitespace() {
        let store = Arc::new(MockRecentsStore::default());
        let service = IptvRecentsService::new(store);

        service.record("  a  ").unwrap();

        assert_eq!(service.get_recent_ids(), vec!["a"]);
    }

    #[test]
    fn record_leaves_memory_unchanged_when_persist_fails() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a"]).failing_save());
        let service = IptvRecentsService::new(store);

        assert!(service.record("b").is_err());
        assert_eq!(service.get_recent_ids(), vec!["a"]);
    }

    #[test]
    fn clear_persists_empty_list() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a", "b"]));
        let service = IptvRecentsService::new(store.clone());

        service.clear().unwrap();

        assert!(service.get_recent_ids().is_empty());
        assert!(store.ids().is_empty());
        assert_eq!(store.save_calls(), 1);
    }

    #[test]
    fn clear_is_idempotent_when_already_empty() {
        let store = Arc::new(MockRecentsStore::default());
        let service = IptvRecentsService::new(store.clone());

        service.clear().unwrap();

        assert_eq!(store.save_calls(), 0);
    }

    #[test]
    fn clear_keeps_recents_when_persist_fails() {
        let store = Arc::new(MockRecentsStore::with_ids(&["a"]).failing_save());
        let service = IptvRecentsService::new(store);

        assert!(service.clear().is_err());
        assert_eq!(service.get_recent_ids(), vec!["a"]);
    }
}
