use sci_resolve::{
    benchmark::{self, Baseline},
    http::{drift_evidence, sha256, Curl, Frozen, Measured},
    id::Id,
    resolver::{resolve, Options},
};
use std::path::Path;

const USAGE: &str =
    "sci-resolve resolve ID [--depth N] [--max-nodes N] [--no-reverse] [--github-cli]\n\
sci-resolve benchmark [FILE] [--frozen | --live] [--fixtures FILE]\n\
  [--baseline federation|github|datacite|crossref] [--predictions FILE]\n\
  [--depth N] [--max-nodes N] [--no-reverse] [--github-cli]\n\
Benchmark defaults: benchmark/cases.jsonl, frozen inputs, depth 0.\n\
Live mode rechecks gold evidence for drift; it does not rewrite gold.\n\
Imported predictions are evaluated offline and do not invoke a model.";

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let command = args.next().ok_or(USAGE)?;
    if command == "--help" || command == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    if !matches!(command.as_str(), "resolve" | "benchmark") {
        return Err(format!("unknown command: {command}\n{USAGE}"));
    }
    if matches!(args.peek().map(String::as_str), Some("--help" | "-h")) {
        println!("{USAGE}");
        return Ok(());
    }
    let input = match args.peek() {
        Some(value) if !value.starts_with("--") => args.next().unwrap(),
        _ if command == "benchmark" => "benchmark/cases.jsonl".into(),
        _ => return Err("missing identifier".into()),
    };
    let mut options = Options::default();
    if command == "benchmark" {
        options.depth = 0;
    }
    let mut github_cli = false;
    let mut mode = None;
    let mut fixtures = None;
    let mut predictions = None;
    let mut baseline = Baseline::Federation;
    let mut baseline_set = false;
    let mut traversal_set = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--depth" => {
                traversal_set = true;
                options.depth = args
                    .next()
                    .ok_or("missing depth")?
                    .parse()
                    .map_err(|_| "invalid depth")?
            }
            "--max-nodes" => {
                traversal_set = true;
                options.max_nodes = args
                    .next()
                    .ok_or("missing max-nodes")?
                    .parse()
                    .map_err(|_| "invalid max-nodes")?
            }
            "--no-reverse" => {
                options.reverse = false;
                traversal_set = true;
            }
            "--github-cli" => github_cli = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--frozen" | "--live" if command == "benchmark" => {
                if mode.is_some() {
                    return Err("choose exactly one of --frozen and --live".into());
                }
                mode = Some(flag == "--live");
            }
            "--fixtures" if command == "benchmark" => {
                fixtures = Some(args.next().ok_or("missing fixture file")?)
            }
            "--predictions" if command == "benchmark" => {
                predictions = Some(args.next().ok_or("missing prediction file")?)
            }
            "--baseline" if command == "benchmark" => {
                baseline = args.next().ok_or("missing baseline")?.parse()?;
                baseline_set = true;
            }
            _ => return Err(format!("unknown option: {flag}")),
        }
    }
    if options.max_nodes == 0 || options.max_nodes > 100 || options.depth > 5 {
        return Err("limits: max-nodes 1..100, depth 0..5".into());
    }
    let live = mode.unwrap_or(false);
    let http = Curl::new(github_cli);
    let mut json = if command == "resolve" {
        let seed = Id::parse(&input)
            .ok_or("unsupported identifier; use GitHub repo URL, DOI, or arXiv ID")?;
        serde_json::to_value(resolve(&http, seed, options)).map_err(|e| e.to_string())?
    } else {
        if github_cli && !live {
            return Err("--github-cli requires --live for benchmark".into());
        }
        let text = std::fs::read_to_string(&input).map_err(|e| format!("benchmark file: {e}"))?;
        let cases = benchmark::parse_cases(&text)?;
        let corpus_sha256 = sha256(&text);
        let imported = predictions.is_some();
        let mut value = if let Some(path) = predictions {
            if mode.is_some() || fixtures.is_some() || baseline_set || traversal_set {
                return Err(
                    "--predictions cannot be combined with execution modes, fixtures, baselines, or traversal options"
                        .into(),
                );
            }
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("prediction file: {e}"))?;
            let predictions_sha256 = sha256(&text);
            let predictions = benchmark::parse_predictions(&text)?;
            let mut value =
                serde_json::to_value(benchmark::evaluate_predictions(&cases, &predictions)?)
                    .map_err(|e| e.to_string())?;
            value["execution"] = serde_json::json!({"mode":"imported_predictions","network_requests":0,"predictions_sha256":predictions_sha256});
            value
        } else if live {
            if fixtures.is_some() {
                return Err("--fixtures is used only with --frozen".into());
            }
            let measured = Measured::new(&http);
            let mut value = serde_json::to_value(benchmark::run_with_baseline(
                &measured, &cases, options, baseline,
            )?)
            .map_err(|e| e.to_string())?;
            let resolver_requests = measured.calls();
            value["drift"] = serde_json::to_value(drift_evidence(&measured, &cases))
                .map_err(|e| e.to_string())?;
            value["execution"] = serde_json::json!({
                "mode":"live", "network_requests": measured.calls(),
                "resolver_http_requests":resolver_requests,
                "evidence_http_requests":measured.calls() - resolver_requests,
                "gold_modified":false
            });
            value
        } else {
            let path = fixtures.map(std::path::PathBuf::from).unwrap_or_else(|| {
                Path::new(&input)
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join("fixtures/http.jsonl")
            });
            let frozen = Frozen::from_file(&path)?;
            let measured = Measured::new(&frozen);
            let mut value = serde_json::to_value(benchmark::run_with_baseline(
                &measured, &cases, options, baseline,
            )?)
            .map_err(|e| e.to_string())?;
            value["execution"] = serde_json::json!({
                "mode":"frozen", "network_requests":0, "replayed_http_requests":measured.calls(),
                "fixture_file":path, "captured_response_count": frozen.fixtures().count(),
                "fixtures_sha256": frozen.manifest_sha256()
            });
            value
        };
        value["execution"]["corpus_sha256"] = serde_json::json!(corpus_sha256);
        value["execution"]["evaluator"] =
            serde_json::json!({"name":env!("CARGO_PKG_NAME"),"version":env!("CARGO_PKG_VERSION")});
        if !imported {
            value["execution"]["predictor"] = serde_json::json!({"name":env!("CARGO_PKG_NAME"),"version":env!("CARGO_PKG_VERSION"),"baseline":baseline});
            value["execution"]["options"] = serde_json::json!({"depth":options.depth,"max_nodes":options.max_nodes,"reverse":options.reverse});
        }
        value
    };
    let incomplete = command == "benchmark"
        && (json["incomplete"].as_bool().unwrap_or(false)
            || json["errored_cases"].as_u64().unwrap_or(0) > 0
            || json["drift"]
                .as_array()
                .map(|items| items.iter().any(|item| item["status"] == "unavailable"))
                .unwrap_or(false));
    if incomplete {
        json["incomplete"] = serde_json::json!(true);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?
    );
    if incomplete {
        Err(
            "benchmark incomplete: see resolver errors or unavailable evidence in the JSON report"
                .into(),
        )
    } else {
        Ok(())
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
