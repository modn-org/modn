use clap::Args;
use std::path::PathBuf;

/// Options for running a game module's declared deploy tool.
#[derive(Args)]
pub(crate) struct DeployArgs {
    /// Game ID whose module declares the deploy tool.
    pub(crate) game: String,
    /// Select one installation when several are registered.
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
    #[arg(
        long,
        help = "Confirm running the external tool and writing game outputs",
        conflicts_with = "dry_run"
    )]
    pub(crate) yes: bool,
    #[arg(
        long,
        help = "Show the plan without running the tool or writing game outputs",
        conflicts_with = "yes"
    )]
    pub(crate) dry_run: bool,
    /// Lower the module's declared run deadline, in whole seconds.
    #[arg(long, value_name = "SECONDS")]
    pub(crate) timeout: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::super::{Cli, Command};
    use super::DeployArgs;
    use clap::Parser;

    fn deploy(arguments: &[&str]) -> DeployArgs {
        let mut argv = vec!["modn", "deploy"];
        argv.extend_from_slice(arguments);
        let cli = Cli::try_parse_from(argv).expect("deploy arguments parse");
        match cli.command {
            Command::Deploy(args) => args,
            _ => panic!("expected the deploy command"),
        }
    }

    #[test]
    fn deploy_takes_a_game_and_an_optional_timeout() {
        let args = deploy(&["cyberpunk-2077", "--timeout", "90"]);
        assert_eq!(args.game, "cyberpunk-2077");
        assert_eq!(args.timeout, Some(90));
        assert!(!args.yes);
        assert!(!args.dry_run);
        assert!(args.path.is_none());
    }

    #[test]
    fn deploy_refuses_dry_run_with_yes() {
        assert!(Cli::try_parse_from(["modn", "deploy", "game", "--dry-run", "--yes"]).is_err());
    }

    #[test]
    fn deploy_requires_a_game() {
        assert!(Cli::try_parse_from(["modn", "deploy"]).is_err());
    }
}
