use crate::{lock, log, resolve};
use anyhow::{anyhow, Result};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

// Public types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<BTreeMap<String, String>>,
    #[serde(flatten)]
    pub extra: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct TopLevelMeta {
    pub url: String,
    pub version: String,
}

#[derive(Debug, Clone)]
pub struct UnsatisfiedEntry {
    pub name: String,
    pub parent: String,
    pub url: String,
}

#[derive(Debug)]
pub struct ListResult {
    pub top_level: HashMap<String, TopLevelMeta>,
    pub unsatisfied: Vec<UnsatisfiedEntry>,
}

// Module-level shared state
type TopLevelMap = HashMap<String, TopLevelMeta>;
type UnsatisfiedVec = Vec<UnsatisfiedEntry>;

fn top_level_state() -> Arc<Mutex<TopLevelMap>> {
    static STATE: std::sync::OnceLock<Arc<Mutex<TopLevelMap>>> = std::sync::OnceLock::new();
    STATE.get_or_init(|| Arc::new(Mutex::new(HashMap::new()))).clone()
}

fn unsatisfied_state() -> Arc<Mutex<UnsatisfiedVec>> {
    static STATE: std::sync::OnceLock<Arc<Mutex<UnsatisfiedVec>>> = std::sync::OnceLock::new();
    STATE.get_or_init(|| Arc::new(Mutex::new(Vec::new()))).clone()
}

#[derive(Debug, Clone)]
struct StackEntry {
    name: String,
    version: String,
    dependencies: BTreeMap<String, String>,
}

/// Recursively collect dependencies.
#[async_recursion::async_recursion]
async fn collect_deps(
    name: String,
    constraint: String,
    stack: Vec<StackEntry>,
) -> Result<Option<(String, String)>> {
    // Try the lock first, then fall back to the registry
    let manifest = if let Some(m) = lock::get_item(&name, &constraint) {
        m
    } else {
        resolve::resolve(&name).await.map(|arc| (*arc).clone())?
    };
    log::log_resolving(&name);

    // Pick the best version satisfying constraint
    let versions: Vec<&str> = manifest.keys().map(|s| s.as_str()).collect();
    let matched = best_match(&versions, &constraint)
        .ok_or_else(|| anyhow!("Cannot resolve suitable package for {name}@{constraint}"))?;

    let matched_meta = manifest
        .get(matched)
        .ok_or_else(|| anyhow!("Manifest missing entry for {matched}"))?;

    let top_level = top_level_state();
    let unsatisfied = unsatisfied_state();

    {
        let mut tl = top_level.lock().unwrap();
        if !tl.contains_key(&name) {
            tl.insert(
                name.clone(),
                TopLevelMeta {
                    url: matched_meta.dist.tarball.clone(),
                    version: matched.to_string(),
                },
            );
        } else {
            let existing_version = tl[&name].version.clone();
            if satisfies_constraint(&existing_version, &constraint) {
                let conflict_index = check_stack_dependencies(&name, matched, &stack);
                if conflict_index == -1 {
                    return Ok(None);
                }
                let parent = stack
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .skip(conflict_index.max(0) as usize)
                    .collect::<Vec<_>>()
                    .join("/node_modules/");

                let start = if conflict_index >= 2 {
                    (conflict_index - 2) as usize
                } else {
                    0
                };
                let parent = stack[start..]
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .join("/node_modules/");

                unsatisfied.lock().unwrap().push(UnsatisfiedEntry {
                    name: name.clone(),
                    parent,
                    url: matched_meta.dist.tarball.clone(),
                });
            } else {
                let parent = stack
                    .last()
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                unsatisfied.lock().unwrap().push(UnsatisfiedEntry {
                    name: name.clone(),
                    parent,
                    url: matched_meta.dist.tarball.clone(),
                });
            }
        }
    }

    let dependencies = matched_meta.dependencies.clone();

    lock::update_or_create(
        &format!("{name}@{constraint}"),
        lock::LockEntry {
            version: matched.to_string(),
            url: matched_meta.dist.tarball.clone(),
            shasum: matched_meta.dist.shasum.clone(),
            dependencies: dependencies.clone(),
        },
    );

    // Recurse into transitive dependencies
    if !dependencies.is_empty() {
        let mut new_stack = stack.clone();
        new_stack.push(StackEntry {
            name: name.clone(),
            version: matched.to_string(),
            dependencies: dependencies.clone(),
        });

        let futures: Vec<_> = dependencies
            .iter()
            .filter(|(dep, range)| !has_circulation(dep, range, &new_stack))
            .map(|(dep, range)| {
                collect_deps(dep.clone(), range.clone(), new_stack.clone())
            })
            .collect();

        futures::future::try_join_all(futures).await?;
    }

    if constraint.is_empty() {
        Ok(Some((name, format!("^{matched}"))))
    } else {
        Ok(None)
    }
}

/// Return the highest version string from `versions` that satisfies `constraint`.
fn best_match<'a>(versions: &[&'a str], constraint: &str) -> Option<&'a str> {
    if constraint.is_empty() {
        return versions.last().copied();
    }

    let req = VersionReq::parse(constraint).ok()?;
    versions
        .iter()
        .filter_map(|v| Version::parse(v).ok().map(|parsed| (*v, parsed)))
        .filter(|(_, parsed)| req.matches(parsed))
        .max_by(|(_, a), (_, b)| a.cmp(b))
        .map(|(s, _)| s)
}

fn satisfies_constraint(version: &str, constraint: &str) -> bool {
    if constraint.is_empty() {
        return true;
    }
    let Ok(req) = VersionReq::parse(constraint) else { return false };
    let Ok(ver) = Version::parse(version) else { return false };
    req.matches(&ver)
}

/// Returns the index of the first stack entry whose dependency on `name`
/// is satisfied by `version`, or -1 if none found.
fn check_stack_dependencies(name: &str, version: &str, stack: &[StackEntry]) -> i64 {
    for (i, entry) in stack.iter().enumerate() {
        if let Some(range) = entry.dependencies.get(name) {
            if satisfies_constraint(version, range) {
                return i as i64;
            }
        } else {
            return i as i64;
        }
    }
    -1
}

fn has_circulation(name: &str, range: &str, stack: &[StackEntry]) -> bool {
    stack
        .iter()
        .any(|entry| entry.name == name && satisfies_constraint(&entry.version, range))
}

/// Build the full dependency tree from a `package.json` root manifest.
pub async fn list(root: &PackageJson) -> Result<ListResult> {
    // Reset module-level state for this run
    top_level_state().lock().unwrap().clear();
    unsatisfied_state().lock().unwrap().clear();

    async fn process_deps(
        deps: &BTreeMap<String, String>,
    ) -> Result<Vec<Option<(String, String)>>> {
        let futures: Vec<_> = deps
            .iter()
            .map(|(name, ver)| collect_deps(name.clone(), ver.clone(), vec![]))
            .collect();
        futures::future::try_join_all(futures).await
    }

    // Production dependencies
    if let Some(deps) = &root.dependencies {
        let results = process_deps(deps).await?;
        let _ = results;
    }

    // Dev dependencies
    if let Some(deps) = &root.dev_dependencies {
        process_deps(deps).await?;
    }

    let top_level = top_level_state().lock().unwrap().clone();
    let unsatisfied = unsatisfied_state().lock().unwrap().clone();

    Ok(ListResult {
        top_level,
        unsatisfied,
    })
}
