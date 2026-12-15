use anyhow::{Result, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use resa_core::{
    config as cfg,
    engine::{Builder, Engine},
};
use serde_json::Value;
use std::{fs, path::PathBuf, time::Duration};
const MAX: usize = 96 * 1024 * 1024;
async fn fetch(client: reqwest::Client, url: String) -> Result<PathBuf> {
    let path = cfg::cache().join(format!("{:x}.cache.txt", md5::compute(url.as_bytes())));
    let age = fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok());
    if age.is_some_and(|d| d < Duration::from_secs(86400)) {
        return Ok(path);
    }
    let download = async {
        let mut r = client.get(url).send().await?.error_for_status()?;
        let mut data = Vec::new();
        while let Some(chunk) = r.chunk().await? {
            ensure!(
                data.len() + chunk.len() <= MAX,
                "filter list exceeds size limit"
            );
            data.extend_from_slice(&chunk)
        }
        ensure!(
            !data.is_empty() && !data.starts_with(b"<!DOCTYPE"),
            "invalid filter list"
        );
        cfg::save(&path, &data)
    }
    .await;
    if !path.exists() {
        download?
    }
    Ok(path)
}
pub async fn load(c: Value) -> Result<Engine> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()?;
    let items = c["filter"]["filterLists"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["enabled"] == true)
        .map(|l| {
            (
                l["name"].as_str().unwrap_or("").to_owned(),
                l["url"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let paths = stream::iter(items)
        .map(|(name, url)| {
            let client = client.clone();
            async move {
                let path = fetch(client, url).await?;
                Ok::<_, anyhow::Error>((name, path))
            }
        })
        .buffered(6)
        .try_collect::<Vec<_>>()
        .await?;
    tokio::task::spawn_blocking(move || {
        let mut b = Builder::new();
        let id = b.source("My rules");
        for rule in cfg::strings(&c["filter"]["rules"]) {
            b.add(rule, id);
        }
        for (name, path) in paths {
            let id = b.source(&name);
            let data = fs::read(&path)?;
            ensure!(data.len() <= MAX, "oversize list");
            for line in String::from_utf8_lossy(&data).lines() {
                b.add(line, id);
            }
        }
        Ok(b.finish())
    })
    .await?
}
