use crate::resolve::Manifest;
use crate::utils::sort_keys;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A single entry in the lock file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockEntry {
    pub version: String,
    pub url: String,
    pub shasum: String,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
}

pub type Lock = BTreeMap<String, LockEntry>;

// Two-lock design: oldLock read-only, newLock write-only
static OLD_LOCK: Mutex<Option<Lock>> = Mutex::new(None);
static NEW_LOCK: Mutex<Option<Lock>> = Mutex::new(None);

fn with_old<F, R>(f: F) -> R
where
    F: FnOnce(&Lock) -> R,
{
    let guard = OLD_LOCK.lock().unwrap();
    let lock = guard.as_ref().expect("old lock not initialised");
    f(lock)
}

fn with_new<F, R>(f: F) -> R
where
    F: FnOnce(&mut Lock) -> R,
{
    let mut guard = NEW_LOCK.lock().unwrap();
    let lock = guard.get_or_insert_with(Lock::new);
    f(lock)
}

pub fn init_locks() {
    *OLD_LOCK.lock().unwrap() = Some(Lock::new());
    *NEW_LOCK.lock().unwrap() = Some(Lock::new());
}

/// Upsert a package entry into the new lock.
pub fn update_or_create(name: &str, info: LockEntry) {
    with_new(|lock| {
        lock.insert(name.to_string(), info);
    });
}

/// Retrieve a package's data from the old lock and reshape it as a Manifest,
pub fn get_item(name: &str, constraint: &str) -> Option<Manifest> {
    with_old(|lock| {
        let key = format!("{name}@{constraint}");
        let entry = lock.get(&key)?;

        use crate::resolve::{Dist, VersionMeta};
        let mut manifest = Manifest::new();
        manifest.insert(
            entry.version.clone(),
            VersionMeta {
                dependencies: entry.dependencies.clone(),
                dist: Dist {
                    shasum: entry.shasum.clone(),
                    tarball: entry.url.clone(),
                },
            },
        );
        Some(manifest)
    })
}

pub async fn write_lock() -> Result<()> {
    let lock_data = with_new(|lock| lock.clone());
    let sorted = sort_keys(
        lock_data
            .into_iter()
            .collect::<std::collections::BTreeMap<String, LockEntry>>()
    );
    let yaml = serde_yaml::to_string(&sorted)?;
    tokio::fs::write("./rune.yml", yaml).await?;
    Ok(())
}

pub async fn read_lock() -> Result<()> {
    init_locks();

    let path = std::path::Path::new("./rune.yml");
    if !path.exists() {
        return Ok(());
    }

    let content = tokio::fs::read_to_string(path).await?;
    let parsed: Lock = serde_yaml::from_str(&content)?;

    let mut guard = OLD_LOCK.lock().unwrap();
    *guard = Some(parsed);
    Ok(())
}
