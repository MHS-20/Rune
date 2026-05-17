use anyhow::Result;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

pub async fn install(name: String, url: String, location: Option<String>) -> Result<()> {
    let cwd = std::env::current_dir()?;

    let mut path: PathBuf = cwd;
    if let Some(loc) = &location {
        path.push(loc.trim_start_matches('/'));
    }
    path.push("node_modules");
    path.push(&name);

    tokio::fs::create_dir_all(&path).await?;

    let response = reqwest::get(&url).await?.error_for_status()?;
    let bytes = response.bytes().await?;

    let tmp_path = path.with_extension("_tmp.tgz");
    {
        let mut tmp_file = tokio::fs::File::create(&tmp_path).await?;
        tmp_file.write_all(&bytes).await?;
    }

    let path_clone = path.clone();
    let tmp_clone = tmp_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = std::fs::File::open(&tmp_clone)?;
        let decompressed = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(decompressed);

        for entry in archive.entries()? {
            let mut entry = entry?;
            let entry_path = entry.path()?;

            let stripped: PathBuf = entry_path.components().skip(1).collect();
            if stripped.as_os_str().is_empty() {
                continue;
            }

            let dest = path_clone.join(stripped);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            entry.unpack(&dest)?;
        }
        Ok(())
    })
    .await??;

    let _ = tokio::fs::remove_file(&tmp_path).await;
    crate::log::tick_installing();
    Ok(())
}
