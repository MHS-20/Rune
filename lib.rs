pub mod install;
pub mod list;
pub mod lock;
pub mod log;
pub mod resolve;
pub mod utils;

use anyhow::Result;
use std::path::Path;

/// Main entry point for the package manager logic
pub async fn run(args: &crate::cli::Args) -> Result<()> {
    use std::collections::BTreeMap;

    let json_path = find_package_json()?;
    let json_str = tokio::fs::read_to_string(&json_path).await?;
    let mut root: list::PackageJson = serde_json::from_str(&json_str)?;

    // If adding new packages via CLI args, inject them
    if !args.packages.is_empty() {
        if args.save_dev || args.dev {
            let dev_deps = root.dev_dependencies.get_or_insert_with(BTreeMap::new);
            for pkg in &args.packages {
                dev_deps.entry(pkg.clone()).or_insert_with(String::new);
            }
        } else {
            let deps = root.dependencies.get_or_insert_with(BTreeMap::new);
            for pkg in &args.packages {
                deps.entry(pkg.clone()).or_insert_with(String::new);
            }
        }
    }

    if args.production {
        root.dev_dependencies = None;
    }

    lock::read_lock().await?;

    // Resolve the full dependency tree
    let info = list::list(&root).await?;

    // Write the lock file (fire and forget)
    let lock_write = tokio::spawn(async { lock::write_lock().await });

    let total = info.top_level.len() + info.unsatisfied.len();
    log::prepare_install(total as u64);

    let top_level_installs: Vec<_> = info
        .top_level
        .iter()
        .map(|(name, meta)| install::install(name.clone(), meta.url.clone(), None))
        .collect();
    futures::future::try_join_all(top_level_installs).await?;

    // Install conflicting packages nested under their parent
    let nested_installs: Vec<_> = info
        .unsatisfied
        .iter()
        .map(|item| {
            let location = format!("/node_modules/{}", item.parent);
            install::install(item.name.clone(), item.url.clone(), Some(location))
        })
        .collect();
    futures::future::try_join_all(nested_installs).await?;

    beautify_package_json(&mut root);
    let pretty = serde_json::to_string_pretty(&root)?;
    tokio::fs::write(&json_path, pretty + "\n").await?;

    lock_write.await??;

    Ok(())
}

fn find_package_json() -> Result<std::path::PathBuf> {
    let mut dir = std::env::current_dir()?;
    loop {
        let candidate = dir.join("package.json");
        if candidate.exists() {
            return Ok(candidate);
        }
        if !dir.pop() {
            anyhow::bail!("Could not find package.json in any parent directory");
        }
    }
}

fn beautify_package_json(pkg: &mut list::PackageJson) {
    if let Some(deps) = &mut pkg.dependencies {
        *deps = utils::sort_keys(deps.clone());
    }
    if let Some(dev_deps) = &mut pkg.dev_dependencies {
        *dev_deps = utils::sort_keys(dev_deps.clone());
    }
}

pub mod cli {
    use clap::Parser;

    #[derive(Parser, Debug)]
    #[command(name = "rune", about = "A simple Node.js package manager")]
    pub struct Args {
        #[arg(trailing_var_arg = true)]
        pub packages: Vec<String>,

        #[arg(long)]
        pub production: bool,

        #[arg(long = "save-dev")]
        pub save_dev: bool,

        #[arg(short = 'D', long)]
        pub dev: bool,
    }
}
