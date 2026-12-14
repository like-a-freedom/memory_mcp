mod agent_eval;
use agent_eval::*;
use clap::{Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "memory-agent-eval",
    about = "Offline native evaluation and external evidence verification"
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    List,
    /// Verify a completed external run. Success means valid evidence only.
    Import {
        #[arg(long)]
        suite: String,
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    Rescore {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    Merge {
        #[arg(long, required = true)]
        input: Vec<PathBuf>,
        #[arg(long)]
        output: PathBuf,
    },
    Run {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        shard: Option<Partition>,
    },
    Validate {
        #[arg(long)]
        profile: PathBuf,
    },
}
async fn dispatch() -> Result<u8> {
    let registry = registry()?;
    match Cli::parse().command {
        Action::Import {
            suite,
            input,
            output,
        } => return import(&registry, &suite, &input, &output).await,
        Action::Run {
            profile,
            output,
            shard,
        } => {
            return run(
                &registry,
                serde_json::from_reader(std::fs::File::open(profile)?)?,
                &output,
                shard,
            )
            .await;
        }
        Action::Rescore { input, output } => return replay(&registry, &[input], &output, false),
        Action::Merge { input, output } => return replay(&registry, &input, &output, true),
        Action::List => {
            for (id, suite) in &registry {
                println!("{id}\t{}", suite.kind());
            }
        }
        Action::Validate { profile } => {
            let plan = prepare(
                serde_json::from_reader(std::fs::File::open(profile)?)?,
                &registry,
            )?;
            println!("{} trials", plan.len());
        }
    }
    Ok(0)
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match dispatch().await {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("invalid evaluation: {error}");
            ExitCode::from(2)
        }
    }
}
