use crate::favorites::RedbFavoritesStore;
use crate::recents::RedbRecentsStore;
use anyhow::{Context, Result as Res};
use redb::Database;
use std::path::PathBuf;
use std::sync::Arc;

/**
 * Shared handle to the persistence database file.
 *
 * All persistence features (favorites, recents, and future user data) live as
 * separate tables inside this single redb database. The file is opened once
 * and the handle is shared, because redb takes an exclusive lock on the file
 * and rejects a second `Database` opened on the same path.
 */
#[derive(Debug, Clone)]
pub struct RedbDatabase {
    db: Arc<Database>,
}

impl RedbDatabase {
    /// Opens the persistence database, creating it (and its parent directory)
    /// if it does not exist.
    pub fn open(path: impl Into<PathBuf>) -> Res<Self> {
        let path = path.into();

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).with_context(|| {
                    format!(
                        "failed to create persistence directory at {}",
                        parent.display()
                    )
                })?;
            }
        }

        let db = match Database::create(&path) {
            Ok(db) => db,
            Err(redb::DatabaseError::DatabaseAlreadyOpen) => anyhow::bail!(
                "persistence database at {} is already open in another process or instance",
                path.display()
            ),
            Err(error) => {
                return Err(anyhow::Error::new(error).context(format!(
                    "failed to open persistence database at {}",
                    path.display()
                )));
            }
        };

        Ok(Self { db: Arc::new(db) })
    }

    /// Returns a store for the `favorites` table.
    pub fn favorites(&self) -> RedbFavoritesStore {
        RedbFavoritesStore::from_db(self.db.clone())
    }

    /// Returns a store for the `recents` table.
    pub fn recents(&self) -> RedbRecentsStore {
        RedbRecentsStore::from_db(self.db.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ports::{FavoritesStore, RecentsStore};
    use std::env::temp_dir;
    use std::sync::atomic::{AtomicU32, Ordering};

    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);

    fn setup_db() -> (RedbDatabase, PathBuf) {
        let counter = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = temp_dir().join(format!("test_persistence_{counter}.redb"));
        let _ = std::fs::remove_file(&path);
        let db = RedbDatabase::open(path.clone()).unwrap();
        (db, path)
    }

    #[test]
    fn favorites_and_recents_share_one_database() {
        let (db, _path) = setup_db();
        let favorites = db.favorites();
        let recents = db.recents();

        favorites.save(&["fav".to_string()]).unwrap();
        recents.save(&["recent".to_string()]).unwrap();

        assert_eq!(favorites.load().unwrap(), vec!["fav"]);
        assert_eq!(recents.load().unwrap(), vec!["recent"]);
    }

    #[test]
    fn both_stores_survive_reopening_the_database() {
        let (db, path) = setup_db();
        db.favorites().save(&["fav".to_string()]).unwrap();
        db.recents().save(&["recent".to_string()]).unwrap();
        drop(db);

        let reopened = RedbDatabase::open(path).unwrap();

        assert_eq!(reopened.favorites().load().unwrap(), vec!["fav"]);
        assert_eq!(reopened.recents().load().unwrap(), vec!["recent"]);
    }

    #[test]
    fn open_creates_missing_parent_directories() {
        let counter = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = temp_dir().join(format!("test_persistence_dir_{counter}"));
        let path = dir.join("nested").join("iptv.redb");
        let _ = std::fs::remove_dir_all(&dir);

        let db = RedbDatabase::open(path.clone()).unwrap();
        db.favorites().save(&["fav".to_string()]).unwrap();
        drop(db);

        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_the_same_path_twice_reports_already_open() {
        let (db, path) = setup_db();

        let error = RedbDatabase::open(path).unwrap_err();

        assert!(error.to_string().contains("already open"));
        drop(db);
    }
}
