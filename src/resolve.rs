use anyhow::{bail, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// The dist block inside a single version entry.
#[derive(Debug, Clone, Deserialize)]
pub struct Dist {
    pub shasum: String,
    pub tarball: String,
}

/// Metadata for a single resolved version of a package.
#[derive(Debug, Clone, Deserialize)]
pub struct VersionMeta {
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    pub dist: Dist,
}

/// A manifest maps version strings to their metadata.
pub type Manifest = HashMap<String, VersionMeta>;

static CACHE: Mutex<Option<HashMap<String, Arc<Manifest>>>> = Mutex::new(None);
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn get_client() -> &'static reqwest::Client {
    CLIENT.get_or_init(reqwest::Client::new)
}

fn get_registry() -> String {
    std::env::var("REGISTRY").unwrap_or_else(|_| "https://registry.npmjs.org/".to_string())
}

fn with_cache<F, R>(f: F) -> R
where
    F: FnOnce(&mut HashMap<String, Arc<Manifest>>) -> R,
{
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    f(cache)
}

/// Fetch (or return cached) the full manifest for a package.
pub async fn resolve(name: &str) -> Result<Arc<Manifest>> {
    if let Some(cached) = with_cache(|c| c.get(name).cloned()) {
        return Ok(cached);
    }

    let registry = get_registry();
    let url = format!("{registry}{name}");

    let response = get_client().get(&url).send().await?;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RegistryResponse {
        Error { error: String },
        Success { versions: Manifest },
    }

    let body: RegistryResponse = response.json().await?;

    match body {
        RegistryResponse::Error { error } => {
            bail!("No such package: {name} ({error})");
        }
        RegistryResponse::Success { versions } => {
            let manifest = Arc::new(versions);
            with_cache(|c| c.insert(name.to_string(), manifest.clone()));
            Ok(manifest)
        }
    }
}

