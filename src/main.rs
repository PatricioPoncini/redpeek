use clap::Parser;
use redpeek::cli::Cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    redpeek::run(cli).await
}
