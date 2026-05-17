use anyhow::Result;
use futures::StreamExt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;

pub async fn install(name: String, url: String, location: Option<String>) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let mut path: PathBuf = cwd;
    if let Some(loc) = &location {
        path.push(loc.trim_start_matches('/'));
    }
    path.push("node_modules");
    path.push(&name);

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let tmp_path = path.with_file_name(format!(".{}_{}_tmp.tgz", &name.replace('/', "_"), unique));

    // Create both the package dir and the temp file's parent dir
    tokio::fs::create_dir_all(&path).await?;
    if let Some(tmp_parent) = tmp_path.parent() {
        tokio::fs::create_dir_all(tmp_parent).await?;
    }

    let response = reqwest::get(&url).await?.error_for_status()?;

    {
        let mut tmp_file = tokio::fs::File::create(&tmp_path).await?;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            tmp_file.write_all(&chunk?).await?;
        }
        tmp_file.flush().await?;
        tmp_file.shutdown().await?;
    }

    let path_clone = path.clone();
    let tmp_clone = tmp_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = std::fs::File::open(&tmp_clone)?;
        let decompressed = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(decompressed);

        for entry in archive.entries()? {
            let mut entry = entry?;

            let entry_path = entry.path()?.into_owned();
            let stripped: PathBuf = entry_path.components().skip(1).collect();
            if stripped.as_os_str().is_empty() {
                continue;
            }

            let dest = path_clone.join(&stripped);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }

            if entry.header().entry_type().is_file() {
                entry.unpack(&dest).map_err(|e| {
                    anyhow::anyhow!("Failed to unpack {:?} to {:?}: {}", entry_path, dest, e)
                })?;
            }
        }
        Ok(())
    })
    .await??;

    let _ = tokio::fs::remove_file(&tmp_path).await;
    crate::log::tick_installing();
    Ok(())
}
