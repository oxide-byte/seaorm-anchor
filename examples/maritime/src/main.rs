//! `maritime migrate | seed | run`. Without an argument it runs the scenarios.
use maritime::migrator::Migrator;
use maritime::model::{Vessel, model};
use maritime::{connect, database_url, scenarios, seed};
use sea_orm_migration::MigratorTrait;
use seaorm_anchor::prelude::*;
use std::error::Error;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let command = std::env::args().nth(1).unwrap_or_else(|| "run".into());
    let model = model();
    let db = connect(&database_url(), &model.schema.snake_case()).await?;
    let catalog = Catalog::new(model.clone(), AnchorNaming)?;

    match command.as_str() {
        "migrate" => {
            Migrator::up(&db, None).await?;
            seaorm_anchor::migration::verify(&db, &model, &AnchorNaming).await?;
            println!(
                "schema {} is at model version {}",
                model.schema, model.version
            );
        }
        "seed" => {
            if catalog.find::<Vessel>().count(&db).await? > 0 {
                println!("already seeded");
            } else {
                let s = seed::seed(&catalog, &db).await?;
                println!("seeded: Kestrel is vessel {}", s.kestrel);
            }
        }
        "run" => {
            // Seed if empty, then run every scenario.
            let ids = match seed::find(&catalog, &db).await? {
                Some(ids) => ids,
                None => seed::seed(&catalog, &db).await?,
            };
            for line in scenarios::run_all(&catalog, &db, &ids).await? {
                println!("{line}");
            }
        }
        other => {
            eprintln!("unknown command {other:?}, use migrate, seed or run");
            std::process::exit(2);
        }
    }
    Ok(())
}
