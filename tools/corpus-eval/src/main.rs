//! `corpus-eval` — the translator corpus harness (EKOS RFC 0278, Phase 0).
//!
//! ```text
//! corpus-eval scoreboard --corpus-dir <dir> [--corpus corpus.toml] [--out <dir>] [--write <file>]
//!                        [--only a,b] [--no-dbt]
//! corpus-eval talend  <dir> [--out <dir>]              one directory, outside the corpus list
//! corpus-eval pentaho <dir> [--out <dir>] [--pg-mode]
//! corpus-eval rootcause <out-dir>                      Pentaho root causes of written reports
//! corpus-eval dbt-parse <out-dir>                      dbt parse of every written package
//! corpus-eval compare <old.json> <new.json>            exit 1 on a regression
//! ```
//!
//! dbt is `EKOS_DBT`, else `dbt` on PATH, and must have the Trino adapter; without one `dbt
//! parse` is recorded as skipped.

use ekos_lakehouse_corpus_eval::corpus::Corpus;
use ekos_lakehouse_corpus_eval::score::top;
use ekos_lakehouse_corpus_eval::scoreboard::{Options, Scoreboard, build};
use ekos_lakehouse_corpus_eval::{compare, dbt, pentaho, rootcause, talend, with_big_stack};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: corpus-eval scoreboard|talend|pentaho|rootcause|dbt-parse|compare … (see the crate docs)";

/// `--name value` options and positional arguments.
struct Args {
    positional: Vec<String>,
    options: BTreeMap<String, String>,
    flags: Vec<String>,
}

fn parse_args(raw: &[String], valued: &[&str]) -> anyhow::Result<Args> {
    let mut a = Args {
        positional: vec![],
        options: BTreeMap::new(),
        flags: vec![],
    };
    let mut it = raw.iter();
    while let Some(x) = it.next() {
        match x.strip_prefix("--") {
            Some(name) if valued.contains(&name) => {
                let v = it
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--{name} needs a value"))?;
                a.options.insert(name.to_string(), v.clone());
            }
            Some(name) => a.flags.push(name.to_string()),
            None => a.positional.push(x.clone()),
        }
    }
    Ok(a)
}

fn dbt_or_skip(disabled: bool) -> Option<PathBuf> {
    if disabled {
        return None;
    }
    match dbt::find() {
        Ok(p) => Some(p),
        Err(why) => {
            eprintln!("dbt parse is skipped: {why}");
            None
        }
    }
}

fn scoreboard(a: &Args) -> anyhow::Result<ExitCode> {
    let corpus_dir = a
        .options
        .get("corpus-dir")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("EKOS_CORPUS_DIR").map(PathBuf::from))
        .ok_or_else(|| anyhow::anyhow!("--corpus-dir (or EKOS_CORPUS_DIR) is required"))?;
    let list = a.options.get("corpus").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus.toml"),
        PathBuf::from,
    );
    let corpus = Corpus::load(&list)?;
    let opts = Options {
        out: a.options.get("out").map(PathBuf::from),
        dbt: dbt_or_skip(a.flags.iter().any(|f| f == "no-dbt")),
        only: a
            .options
            .get("only")
            .map(|s| s.split(',').map(str::to_string).collect())
            .unwrap_or_default(),
    };
    let board = with_big_stack(move || build(&corpus, &corpus_dir, &opts))?;
    let json = board.to_json();
    match a.options.get("write") {
        Some(f) => std::fs::write(f, &json)?,
        None => print!("{json}"),
    }
    let t = &board.totals;
    eprintln!(
        "talend {}/{} · pentaho (pg mode) {}/{} · pentaho {}/{} · dbt parse {:?} · panics {}",
        t.talend.translated,
        t.talend.of,
        t.pentaho_pg.translated,
        t.pentaho_pg.of,
        t.pentaho.translated,
        t.pentaho.of,
        t.dbt_parse,
        t.panics
    );
    Ok(ExitCode::SUCCESS)
}

fn print_runs(
    runs: Vec<talend::Run>,
    out: Option<&Path>,
    dbt: Option<&Path>,
) -> anyhow::Result<()> {
    for mut run in runs {
        if let Some(o) = &run.output {
            if let Some(dbt) = dbt {
                run.score.dbt_parse = dbt::check(dbt, &o.plan, &o.files);
            }
            if let Some(out) = out {
                let mut files = dbt::assemble(&o.plan, &o.files);
                files.insert("_report.json".into(), o.report_json.clone());
                dbt::write(&out.join(run.name.replace('/', "_")), &files)?;
            }
        }
        let mut line = serde_json::to_value(&run.score)?;
        line["project"] = run.name.clone().into();
        println!("{}", serde_json::to_string(&line)?);
    }
    Ok(())
}

fn one_dir(a: &Args, engine: &str) -> anyhow::Result<ExitCode> {
    let [dir] = a.positional.as_slice() else {
        anyhow::bail!("corpus-eval {engine} <dir> [--out <dir>]");
    };
    let dir = PathBuf::from(dir);
    let out = a.options.get("out").map(PathBuf::from);
    let dbt = dbt_or_skip(a.flags.iter().any(|f| f == "no-dbt"));
    let pg = a.flags.iter().any(|f| f == "pg-mode");
    let engine = engine.to_string();
    let locale = match a.options.get("locale") {
        Some(tag) => Some(
            ekos_lakehouse_talend_dbt::Locale::parse(tag)
                .ok_or_else(|| anyhow::anyhow!("unknown locale `{tag}`"))?,
        ),
        None => None,
    };
    with_big_stack(move || {
        let runs = if engine == "talend" {
            talend::projects(&dir)
                .into_iter()
                .map(|(rel, files)| talend::run_with(&rel, &files, locale))
                .collect()
        } else {
            let name = dir
                .file_name()
                .map_or_else(|| "package".into(), |n| n.to_string_lossy().to_string());
            vec![pentaho::run(&name, &pentaho::kettle_files(&dir, pg))]
        };
        print_runs(runs, out.as_deref(), dbt.as_deref())
    })?;
    Ok(ExitCode::SUCCESS)
}

/// Every file named `name` under `dir`, in path order.
fn find_files(dir: &Path, name: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            find_files(&p, name, out);
        } else if p.file_name().is_some_and(|n| n == name) {
            out.push(p);
        }
    }
}

fn rootcause_cmd(a: &Args) -> anyhow::Result<ExitCode> {
    let [dir] = a.positional.as_slice() else {
        anyhow::bail!("corpus-eval rootcause <out-dir>")
    };
    let mut reports = Vec::new();
    find_files(Path::new(dir), "_report.json", &mut reports);
    let mut all_types = BTreeMap::new();
    let mut all_reasons = BTreeMap::new();
    for f in reports {
        let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f)?)?;
        let Some(steps) = r["steps"].as_array() else {
            continue;
        };
        let (mut ok, mut casc, mut root) = (0usize, 0usize, 0usize);
        for s in steps {
            if s["fidelity"] != "gap" {
                ok += 1;
                continue;
            }
            let g = s["gap"].as_str().unwrap_or_default();
            if rootcause::is_cascade(g) {
                casc += 1;
                continue;
            }
            root += 1;
            *all_types
                .entry(s["step_type"].as_str().unwrap_or_default().to_string())
                .or_insert(0usize) += 1;
            *all_reasons.entry(rootcause::fold(g, 85)).or_insert(0usize) += 1;
        }
        let share = 100 * ok / (ok + root).max(1);
        println!(
            "{:60} steps={:5} ok={:5} cascade={:5} root={:4} ok/(ok+root)={share}%",
            f.parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            steps.len(),
            ok,
            casc,
            root
        );
    }
    println!("\nroot-cause step types:");
    for (t, n) in top(all_types, 30) {
        println!("{n:6} {t}");
    }
    println!("\nroot-cause reasons:");
    for (r, n) in top(all_reasons, 30) {
        println!("{n:6} {r}");
    }
    Ok(ExitCode::SUCCESS)
}

fn dbt_parse_cmd(a: &Args) -> anyhow::Result<ExitCode> {
    let [dir] = a.positional.as_slice() else {
        anyhow::bail!("corpus-eval dbt-parse <out-dir>")
    };
    let dbt = dbt::find().map_err(|e| anyhow::anyhow!(e))?;
    let mut projects = Vec::new();
    find_files(Path::new(dir), "dbt_project.yml", &mut projects);
    let mut failed = 0;
    for p in &projects {
        let Some(repo) = p.parent().and_then(Path::parent) else {
            continue;
        };
        let r = dbt::parse(&dbt, repo);
        failed += usize::from(!r.passed());
        println!("{}: {:?}", repo.display(), r);
    }
    println!(
        "{} of {} packages pass dbt parse",
        projects.len() - failed,
        projects.len()
    );
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn compare_cmd(a: &Args) -> anyhow::Result<ExitCode> {
    let [old, new] = a.positional.as_slice() else {
        anyhow::bail!("corpus-eval compare <old.json> <new.json>")
    };
    let d = compare::compare(
        &Scoreboard::load(Path::new(old))?,
        &Scoreboard::load(Path::new(new))?,
    );
    for (title, lines) in [
        ("regressions", &d.regressions),
        ("improvements", &d.improvements),
        ("other changes", &d.other),
    ] {
        if !lines.is_empty() {
            println!("{title} ({}):", lines.len());
            for l in lines {
                println!("  {l}");
            }
        }
    }
    if d.passed() {
        println!("no regression");
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some((cmd, rest)) = raw.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    // A caught translator panic is recorded; its default message would only add noise.
    std::panic::set_hook(Box::new(|_| {}));
    let result = parse_args(
        rest,
        &["corpus-dir", "corpus", "out", "write", "only", "locale"],
    )
    .and_then(|a| match cmd.as_str() {
        "scoreboard" => scoreboard(&a),
        "talend" | "pentaho" => one_dir(&a, cmd),
        "rootcause" => rootcause_cmd(&a),
        "dbt-parse" => dbt_parse_cmd(&a),
        "compare" => compare_cmd(&a),
        _ => anyhow::bail!("{USAGE}"),
    });
    let _ = std::panic::take_hook();
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("corpus-eval: {e}");
            ExitCode::from(2)
        }
    }
}
