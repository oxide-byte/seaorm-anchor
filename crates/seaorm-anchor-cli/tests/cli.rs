//! The command line tool: arguments in, output and exit code out.
use seaorm_anchor_cli::run;
use seaorm_anchor_model::fixtures::{maritime, maritime_version};
use seaorm_anchor_model::{AnchorModel, AnchorNaming};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A scratch directory for one test.
fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(dir: &Path, name: &str, model: &AnchorModel) -> String {
    let p = dir.join(name);
    std::fs::write(&p, model.to_json()).unwrap();
    p.to_str().unwrap().to_owned()
}

/// `(exit code, stdout, stderr)`.
fn cli(args: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<&str> = std::iter::once("seaorm-anchor")
        .chain(args.iter().copied())
        .collect();
    let code = run(args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn edited(model: &AnchorModel, version: u32, f: impl FnOnce(&mut Value)) -> AnchorModel {
    let mut v = serde_json::to_value(model).unwrap();
    v["version"] = json!(version);
    f(&mut v);
    serde_json::from_value(v).unwrap()
}

#[test]
fn example_prints_models_that_read_back() {
    for revision in ["1", "2", "3"] {
        let (code, out, err) = cli(&["example", "--revision", revision]);
        assert_eq!((code, err.as_str()), (0, ""));
        let model = AnchorModel::from_json(&out).unwrap();
        assert_eq!(model.version, revision.parse::<u32>().unwrap());
    }
    let (code, _, err) = cli(&["example", "--revision", "4"]);
    assert_eq!(code, 2);
    assert!(err.contains("not in 1..=3"), "{err}");
}

#[test]
fn generate_prints_the_ddl_of_the_model() {
    let d = dir("generate");
    let path = write(&d, "maritime.json", &maritime());
    let (code, out, _) = cli(&["generate", &path]);
    assert_eq!(code, 0);
    let expected = seaorm_anchor_postgres::plan(&maritime(), AnchorNaming)
        .unwrap()
        .to_sql();
    assert_eq!(out, expected);
    assert!(out.contains("create table maritime.vs_nam_vessel_name"));

    let (_, readable, _) = cli(&["generate", &path, "--naming", "readable"]);
    assert!(
        readable.contains("create table maritime.vessel_name"),
        "{readable}"
    );

    let file = d.join("schema.sql");
    let (code, out, _) = cli(&["generate", &path, "-o", file.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert_eq!(std::fs::read_to_string(file).unwrap(), expected);
}

#[test]
fn check_does_not_touch_a_database_unless_asked() {
    // Even with DATABASE_URL set in the environment.
    let d = dir("nodb");
    let path = write(&d, "maritime.json", &maritime());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_seaorm-anchor"))
        .args(["check", &path])
        .env("DATABASE_URL", "postgres://nobody:none@localhost:1/x")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn check_reports_the_model_and_its_problems() {
    let d = dir("check");
    let path = write(&d, "maritime.json", &maritime());
    let (code, out, _) = cli(&["check", &path]);
    assert_eq!(code, 0);
    assert!(out.contains("model maritime version 1: ok"), "{out}");
    assert!(
        out.contains("2 knot(s), 5 anchor(s), 16 attribute(s), 5 tie(s)"),
        "{out}"
    );
    assert!(out.contains(&maritime().fingerprint().to_string()), "{out}");
    assert!(out.contains("naming anchor: 28 table(s)"), "{out}");

    // A model that breaks the rules: two anchors with one mnemonic.
    let broken = {
        let mut v = serde_json::to_value(maritime()).unwrap();
        v["anchors"][1]["mnemonic"] = json!("VS");
        let p = d.join("broken.json");
        std::fs::write(&p, v.to_string()).unwrap();
        p.to_str().unwrap().to_owned()
    };
    let (code, _, err) = cli(&["check", &broken]);
    assert_eq!(code, 1);
    assert!(
        err.contains("invalid model") && err.contains("mnemonic VS"),
        "{err}"
    );

    let junk = d.join("junk.json");
    std::fs::write(&junk, "{ not json").unwrap();
    let (code, _, err) = cli(&["check", junk.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(err.contains("not a model"), "{err}");

    let (code, _, err) = cli(&["check", d.join("missing.json").to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot read"), "{err}");
}

#[test]
fn diff_prints_the_changes_and_the_migration() {
    let d = dir("diff");
    let (v1, v2) = (
        write(&d, "v1.json", &maritime_version(1)),
        write(&d, "v2.json", &maritime_version(2)),
    );
    let (code, out, _) = cli(&["diff", &v1, &v2]);
    assert_eq!(code, 0);
    assert!(out.starts_with("5 change(s):"), "{out}");
    assert!(
        out.contains("new anchor Crew (CR)") && out.contains("new value \"Tug\""),
        "{out}"
    );
    assert!(out.contains("-- create anchor table cr_crew"), "{out}");
    assert!(out.contains("the migration can be rolled back"), "{out}");

    // Only the SQL, to pipe into psql, and the way back.
    let (_, sql, _) = cli(&["diff", &v1, &v2, "--sql"]);
    assert!(
        sql.contains("create table maritime.cr_crew") && !sql.contains("-- "),
        "{sql}"
    );
    let (code, down, _) = cli(&["diff", &v1, &v2, "--sql", "--down"]);
    assert_eq!(code, 0);
    assert!(down.contains("drop table maritime.cr_crew;"), "{down}");
    assert_eq!(
        cli(&["diff", &v1, &v2, "--down"]).0,
        2,
        "--down needs --sql"
    );
}

#[test]
fn diff_of_equal_models_with_a_new_version_has_no_changes() {
    let d = dir("nochange");
    let bumped = edited(&maritime(), 2, |_| {});
    let (code, out, _) = cli(&[
        "diff",
        &write(&d, "a.json", &maritime()),
        &write(&d, "b.json", &bumped),
    ]);
    assert_eq!(
        (code, out.as_str()),
        (0, "no changes between the two models\n")
    );
    // The version must go up.
    let (code, _, err) = cli(&[
        "diff",
        &write(&d, "a.json", &maritime()),
        &write(&d, "c.json", &maritime()),
    ]);
    assert_eq!(code, 1);
    assert!(err.contains("must be higher"), "{err}");
}

#[test]
fn diff_refuses_what_a_migration_cannot_do() {
    let d = dir("refuse");
    let v1 = write(&d, "v1.json", &maritime());

    let renamed = edited(&maritime(), 2, |v| {
        v["anchors"][0]["attributes"][0]["descriptor"] = json!("title")
    });
    let (code, out, err) = cli(&[
        "diff",
        &v1,
        &write(&d, "renamed.json", &renamed),
        "--allow-drops",
    ]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("names are identity"), "{err}");

    let fewer = edited(&maritime(), 2, |v| {
        v["anchors"][0]["attributes"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["mnemonic"] != "FLG");
    });
    let fewer = write(&d, "fewer.json", &fewer);
    let (code, _, err) = cli(&["diff", &v1, &fewer]);
    assert_eq!(code, 1);
    assert!(err.contains("Force::allow_drops()"), "{err}");
    let (code, out, _) = cli(&["diff", &v1, &fewer, "--allow-drops"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("drop attribute table vs_flg_vessel_flag")
            && out.contains("cannot be rolled back"),
        "{out}"
    );

    let (code, _, err) = cli(&[
        "diff",
        &v1,
        &write(&d, "v2.json", &maritime_version(2)),
        "--new-naming",
        "readable",
    ]);
    assert_eq!(code, 1);
    assert!(err.contains("the naming changed"), "{err}");
}

#[test]
fn help_and_mistakes() {
    let (code, out, _) = cli(&["--help"]);
    assert_eq!(code, 0);
    for command in ["generate", "diff", "check", "example"] {
        assert!(out.contains(command), "{out}");
    }
    let (code, _, err) = cli(&["diff", "only-one.json"]);
    assert_eq!(code, 2);
    assert!(err.contains("required"), "{err}");
    assert_eq!(cli(&[]).0, 2);
}

#[test]
fn the_binary_behaves_like_the_library() {
    let bin = env!("CARGO_BIN_EXE_seaorm-anchor");
    let out = std::process::Command::new(bin)
        .args(["example"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(AnchorModel::from_json(&String::from_utf8(out.stdout).unwrap()).is_ok());
    let d = dir("binary");
    let (v1, v3) = (
        write(&d, "v1.json", &maritime()),
        write(&d, "v1again.json", &maritime()),
    );
    let failed = std::process::Command::new(bin)
        .args(["diff", &v1, &v3])
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("must be higher"));
}

#[test]
#[ignore = "needs database"]
fn check_compares_the_model_with_a_database() {
    use seaorm_anchor_migration::initial;
    use seaorm_anchor_testing::{TestDb, database_url};
    // The tool starts its own runtime, so the setup runs on a separate one, outside of it.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let db = rt.block_on(TestDb::new());
    let (v1, v2) = (
        db.rehome(maritime_version(1)),
        db.rehome(maritime_version(2)),
    );
    rt.block_on(db.run(&initial(&v1, &AnchorNaming).unwrap().up_sql()))
        .unwrap();
    let d = dir("database");
    let (p1, p2) = (write(&d, "v1.json", &v1), write(&d, "v2.json", &v2));
    let url = database_url();

    let (code, out, err) = cli(&["check", &p1, "--database-url", &url]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("database holds exactly this model"), "{out}");

    let (code, _, err) = cli(&["check", &p2, "--database-url", &url]);
    assert_eq!(code, 1);
    assert!(err.contains("the database holds model version 1"), "{err}");
    let (code, _, err) = cli(&["check", &p1, "--naming", "readable", "--database-url", &url]);
    assert_eq!(code, 1);
    assert!(
        err.contains("would rename objects") || err.contains("naming"),
        "{err}"
    );

    let (code, _, err) = cli(&[
        "check",
        &p1,
        "--database-url",
        "postgres://nobody:none@localhost:1/x",
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot connect"), "{err}");
    drop(db);
}
