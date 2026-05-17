use indicatif::{ProgressBar, ProgressStyle};
use std::sync::OnceLock;

static PROGRESS: OnceLock<ProgressBar> = OnceLock::new();

pub fn log_resolving(name: &str) {
    if let Some(pb) = PROGRESS.get() {
        pb.println(format!("[1/2] Resolving: {name}"));
    } else {
        eprintln!("[1/2] Resolving: {name}");
    }
}

/// Set up the progress bar for the install phase.
pub fn prepare_install(count: u64) {
    eprintln!("[1/2] Finished resolving.");
    let pb = ProgressBar::new(count);
    pb.set_style(
        ProgressStyle::with_template("[2/2] Installing [{bar:40.cyan/blue}] {pos}/{len}")
            .unwrap()
            .progress_chars("##-"),
    );
    let _ = PROGRESS.set(pb);
}

/// Advance the progress bar by one tick.
pub fn tick_installing() {
    if let Some(pb) = PROGRESS.get() {
        pb.inc(1);
        if pb.position() >= pb.length().unwrap_or(0) {
            pb.finish_and_clear();
        }
    }
}
