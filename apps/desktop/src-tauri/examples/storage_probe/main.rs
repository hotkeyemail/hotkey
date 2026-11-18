//! Run only against a newly created synthetic experiment directory.
mod database;

use std::{path::PathBuf, time::Instant};

use database::{Database, foreground_read};
use tokio::sync::{mpsc, oneshot, watch};

type Failure = Box<dyn std::error::Error + Send + Sync>;

struct SaveRequest {
    submitted: Instant,
    completed: oneshot::Sender<Result<(u128, u128), sqlx::Error>>,
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Failure> {
    let Some(directory) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return Err("usage: storage_probe <new-synthetic-directory>".into());
    };
    // create_dir deliberately refuses existing directories. Never overwrite mail.
    std::fs::create_dir(&directory)?;
    let database = Database::open(&directory.join("account.sqlite")).await?;
    let (save_sender, save_receiver) = mpsc::channel(8);
    let (finished_sender, finished_receiver) = watch::channel(false);
    let readers = database.readers();
    let writer = tokio::spawn(import(database, save_receiver, finished_sender));
    let foreground = observe(readers, save_sender, finished_receiver).await;
    // Always join the writer, including when the foreground workload fails.
    let imported = writer.await?;
    let samples = foreground?;
    let version = imported?;
    let report = serde_json::json!({
        "sqlite": version,
        "messages": 100_000,
        "accounts": 1,
        "batch_size": 100,
        "reader_limit": 2,
        "writer_limit": 1,
        "journal_mode": "WAL",
        "synchronous": "FULL",
        "fullfsync": true,
        "samples": samples,
        "limitations": "warm synthetic single-account probe; not production acceptance"
    });
    std::fs::write(
        directory.join("measurements.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("Synthetic storage probe completed; measurements.json contains timings.");
    Ok(())
}

async fn import(
    mut database: Database,
    mut saves: mpsc::Receiver<SaveRequest>,
    finished: watch::Sender<bool>,
) -> Result<String, Failure> {
    let version = database.engine_version().await?;
    if version != "3.51.3" {
        return Err("unexpected SQLite engine; assess version before continuing".into());
    }
    let mut saves_served: u64 = 0;
    for start in (0..100_000).step_by(100) {
        // At most eight urgent saves precede each batch, so neither class starves.
        for _ in 0..8 {
            let Ok(request) = saves.try_recv() else { break };
            serve_save(&mut database, request, &mut saves_served).await;
        }
        database.import_batch(start, 100).await?;
    }
    // Stop admitting foreground work, then drain already accepted saves.
    saves.close();
    while let Some(request) = saves.recv().await {
        serve_save(&mut database, request, &mut saves_served).await;
    }
    finished.send_replace(true);
    database.close().await?;
    Ok(version)
}

/// Each save stores different text: SQLite skips rewriting a row whose new content is
/// identical, which would make the measured commit time meaningless.
async fn serve_save(database: &mut Database, request: SaveRequest, saves_served: &mut u64) {
    *saves_served += 1;
    let body = format!("Synthetic unsent local work, revision {saves_served}");
    let queue_us = request.submitted.elapsed().as_micros();
    let began = Instant::now();
    let result = database
        .save_draft(&body)
        .await
        .map(|()| (queue_us, began.elapsed().as_micros()));
    let _ = request.completed.send(result);
}

async fn observe(
    readers: sqlx::SqlitePool,
    saves: mpsc::Sender<SaveRequest>,
    finished: watch::Receiver<bool>,
) -> Result<Vec<serde_json::Value>, Failure> {
    let mut samples = Vec::new();
    while !*finished.borrow() && samples.len() < 10_000 {
        let began = Instant::now();
        foreground_read(&readers).await?;
        let read_us = began.elapsed().as_micros();
        let (completed, completion) = oneshot::channel();
        if saves
            .send(SaveRequest {
                submitted: Instant::now(),
                completed,
            })
            .await
            .is_err()
        {
            break;
        }
        let (queue_us, commit_us) = completion.await??;
        samples.push(serde_json::json!({
            "read_pair_us": read_us,
            "draft_queue_us": queue_us,
            "draft_commit_us": commit_us
        }));
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    Ok(samples)
}

#[cfg(test)]
mod tests;
