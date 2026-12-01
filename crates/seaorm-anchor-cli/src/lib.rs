//! The `seaorm-anchor` command line tool.
//!
//! Models are JSON files, the form [`AnchorModel::to_json`] writes and the migration history
//! records, so the tool needs no access to the code that defines a model. Write one from Rust with
//! `std::fs::write("model.json", model.to_json())`.
//!
//! - `generate MODEL` prints the Postgres DDL of a model.
//! - `diff OLD NEW` classifies the changes between two versions and prints the migration, or
//!   explains why there cannot be one.
//! - `check MODEL` validates a model and the names it produces, and with `--database-url` checks
//!   that a database holds it.
//! - `example` prints the maritime example as JSON.
//!
//! Exit codes: `0` success, `1` the model, the change or the database has a problem, `2` the
//! command line or a file could not be read.
use clap::{Args, Parser, Subcommand, ValueEnum};
use seaorm_anchor_migration::{Force, evolve, verify};
use seaorm_anchor_model::fixtures::maritime_version;
use seaorm_anchor_model::{AnchorModel, AnchorNaming, NamingStrategy, ReadableNaming};
use seaorm_anchor_postgres::plan;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

/// Generate DDL, diff model versions and check models.
#[derive(Debug, Parser)]
#[command(name = "seaorm-anchor", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the Postgres DDL of a model.
    Generate(GenerateArgs),
    /// Compare two model versions and print the migration between them.
    Diff(DiffArgs),
    /// Validate a model, the names it produces, and optionally a database.
    Check(CheckArgs),
    /// Print an example model as JSON.
    Example(ExampleArgs),
}

/// The naming strategy for physical names.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Naming {
    /// Mnemonics and descriptors, `vs_nam_vessel_name`. The default.
    #[default]
    Anchor,
    /// Descriptors only, `vessel_name`.
    Readable,
}

impl Naming {
    fn strategy(self) -> Box<dyn NamingStrategy> {
        match self {
            Self::Anchor => Box::new(AnchorNaming),
            Self::Readable => Box::new(ReadableNaming),
        }
    }
}

#[derive(Debug, Args)]
struct GenerateArgs {
    /// The model, as JSON.
    model: PathBuf,
    /// Naming strategy.
    #[arg(long, value_enum, default_value_t)]
    naming: Naming,
    /// Write the SQL to a file instead of printing it.
    #[arg(long, short)]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct DiffArgs {
    /// The deployed model, as JSON.
    old: PathBuf,
    /// The new model, as JSON. Its version must be higher.
    new: PathBuf,
    /// Naming strategy of the old model.
    #[arg(long, value_enum, default_value_t)]
    naming: Naming,
    /// Naming strategy of the new model, if it differs (which is a breaking change).
    #[arg(long, value_enum)]
    new_naming: Option<Naming>,
    /// Allow dropping tables, and with them data and history.
    #[arg(long)]
    allow_drops: bool,
    /// Allow turning static attributes and ties into historized ones and back.
    #[arg(long)]
    allow_historization_changes: bool,
    /// Allow editing or removing existing knot values.
    #[arg(long)]
    allow_knot_value_edits: bool,
    /// Print only the SQL of the migration, for piping into a database.
    #[arg(long)]
    sql: bool,
    /// Print the rollback instead of the migration.
    #[arg(long, requires = "sql")]
    down: bool,
}

#[derive(Debug, Args)]
struct CheckArgs {
    /// The model, as JSON.
    model: PathBuf,
    /// Naming strategy.
    #[arg(long, value_enum, default_value_t)]
    naming: Naming,
    /// Also check that this Postgres database holds exactly this model with this naming.
    #[arg(long)]
    database_url: Option<String>,
}

#[derive(Debug, Args)]
struct ExampleArgs {
    /// Revision of the maritime example: 1, 2 or 3. Each adds to the previous.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
    revision: u8,
}

/// Why a command did not succeed.
enum Failure {
    /// The model, the change or the database has a problem. Exit code 1.
    Problem(String),
    /// A file or the command line could not be used. Exit code 2.
    Usage(String),
}

fn read_model(path: &PathBuf) -> Result<AnchorModel, Failure> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Failure::Usage(format!("cannot read {}: {e}", path.display())))?;
    AnchorModel::from_json(&text).map_err(|e| Failure::Problem(format!("{}: {e}", path.display())))
}

/// Run the tool with these arguments (the first is the program name). Output goes to `out` and
/// problems to `err`. Returns the exit code.
pub fn run<I, T>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            // Help and version go to stdout with code 0, mistakes to stderr with code 2.
            let code = u8::try_from(e.exit_code()).unwrap_or(2);
            let _ = if code == 0 {
                write!(out, "{e}")
            } else {
                write!(err, "{e}")
            };
            return code;
        }
    };
    let result = match cli.command {
        Command::Generate(a) => generate(&a, out),
        Command::Diff(a) => diff(&a, out),
        Command::Check(a) => check(&a, out),
        Command::Example(a) => {
            let _ = writeln!(out, "{}", maritime_version(a.revision).to_json());
            Ok(())
        }
    };
    match result {
        Ok(()) => 0,
        Err(Failure::Problem(m)) => {
            let _ = writeln!(err, "{m}");
            1
        }
        Err(Failure::Usage(m)) => {
            let _ = writeln!(err, "{m}");
            2
        }
    }
}

fn generate(a: &GenerateArgs, out: &mut dyn Write) -> Result<(), Failure> {
    let model = read_model(&a.model)?;
    let sql = plan(&model, a.naming.strategy())
        .map_err(|e| Failure::Problem(e.to_string()))?
        .to_sql();
    match &a.output {
        Some(path) => std::fs::write(path, sql)
            .map_err(|e| Failure::Usage(format!("cannot write {}: {e}", path.display()))),
        None => write!(out, "{sql}").map_err(|e| Failure::Usage(e.to_string())),
    }
}

fn diff(a: &DiffArgs, out: &mut dyn Write) -> Result<(), Failure> {
    let (old, new) = (read_model(&a.old)?, read_model(&a.new)?);
    let mut force = Force::none();
    if a.allow_drops {
        force = force.allow_drops();
    }
    if a.allow_historization_changes {
        force = force.allow_historization_changes();
    }
    if a.allow_knot_value_edits {
        force = force.allow_knot_value_edits();
    }
    let (old_naming, new_naming) = (
        a.naming.strategy(),
        a.new_naming.unwrap_or(a.naming).strategy(),
    );
    let say = |out: &mut dyn Write, s: &str| {
        write!(out, "{s}").map_err(|e| Failure::Usage(e.to_string()))
    };

    let evolution = evolve(&old, &*old_naming, &new, &*new_naming, &force)
        .map_err(|e| Failure::Problem(e.to_string()))?;
    if a.sql {
        let statements = if a.down {
            evolution
                .down_sql()
                .map_err(|e| Failure::Problem(e.to_string()))?
        } else {
            evolution.up_sql()
        };
        return say(out, &(statements.join("\n\n") + "\n"));
    }
    if evolution.changes.is_empty() {
        return say(out, "no changes between the two models\n");
    }
    let mut text = format!("{} change(s):\n", evolution.changes.len());
    for c in &evolution.changes {
        text += &format!("  - {c}\n");
    }
    text += &format!("\n{}", evolution.script());
    text += &if evolution.is_reversible() {
        "\n-- the migration can be rolled back\n".to_owned()
    } else {
        "\n-- the migration destroys data and cannot be rolled back\n".to_owned()
    };
    say(out, &text)
}

fn check(a: &CheckArgs, out: &mut dyn Write) -> Result<(), Failure> {
    let model = read_model(&a.model)?;
    let strategy = a.naming.strategy();
    let p = plan(&model, &*strategy).map_err(|e| Failure::Problem(e.to_string()))?;
    let attributes: usize = model.anchors.iter().map(|x| x.attributes.len()).sum();
    let mut text = format!(
        "model {} version {}: ok\n  {} knot(s), {} anchor(s), {} attribute(s), {} tie(s)\n  fingerprint {}\n  naming {}: {} table(s), no name collisions\n",
        model.schema,
        model.version,
        model.knots.len(),
        model.anchors.len(),
        attributes,
        model.ties.len(),
        model.fingerprint(),
        strategy.id(),
        p.tables.len(),
    );
    if let Some(url) = &a.database_url {
        verify_database(url, &model, &*strategy)?;
        text += "  database holds exactly this model\n";
    }
    write!(out, "{text}").map_err(|e| Failure::Usage(e.to_string()))
}

fn verify_database(
    url: &str,
    model: &AnchorModel,
    strategy: &dyn NamingStrategy,
) -> Result<(), Failure> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Failure::Usage(e.to_string()))?;
    runtime.block_on(async {
        use sea_orm_migration::sea_orm::{ConnectOptions, Database};
        let mut options = ConnectOptions::new(url);
        options
            .max_connections(1)
            .connect_timeout(std::time::Duration::from_secs(5))
            .acquire_timeout(std::time::Duration::from_secs(5))
            .sqlx_logging(false);
        let db = Database::connect(options)
            .await
            .map_err(|e| Failure::Usage(format!("cannot connect to the database: {e}")))?;
        verify(&db, model, strategy)
            .await
            .map_err(|e| Failure::Problem(e.to_string()))
    })
}
