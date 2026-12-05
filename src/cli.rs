//! Command-line arguments.

use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Clone, Parser)]
#[command(
    name = "redpeek",
    version,
    about = "A lightweight terminal UI to browse, inspect and edit Redis keys",
    after_help = "Press ? inside the app to see every shortcut."
)]
pub struct Cli {
    /// Redis URL, e.g. redis://[user:pass@]host:6379[/db] or rediss:// for TLS
    #[arg(short, long, conflicts_with = "profile")]
    pub url: Option<String>,

    /// Connection profile defined in the config file
    #[arg(short, long)]
    pub profile: Option<String>,

    /// Database index to select (overrides the URL/profile)
    #[arg(short = 'n', long)]
    pub db: Option<i64>,

    /// Block every command that could modify data
    #[arg(long)]
    pub readonly: bool,

    /// Separator used to group keys into a tree (default ":")
    #[arg(short, long)]
    pub separator: Option<String>,

    /// Path to the config file (default ~/.config/redpeek/config.toml)
    #[arg(short, long, env = "REDPEEK_CONFIG")]
    pub config: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_common_flags() {
        let cli = Cli::parse_from(["redpeek", "-u", "redis://h:1/2", "-n", "3", "--readonly"]);
        assert_eq!(cli.url.as_deref(), Some("redis://h:1/2"));
        assert_eq!(cli.db, Some(3));
        assert!(cli.readonly);
    }
}
