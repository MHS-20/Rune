use clap::Parser;
use rune::cli::Args;

#[tokio::main]
async fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    let filtered: Vec<String> = raw_args
        .into_iter()
        .enumerate()
        .filter(|(i, arg)| !(*i == 1 && arg == "install"))
        .map(|(_, arg)| arg)
        .collect();

    let args = Args::parse_from(filtered);

    if let Err(e) = rune::run(&args).await {
        eprintln!("Error: {e:#}");
        std::process::exit(1);
    }
}
