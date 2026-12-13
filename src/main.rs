use sci_resolve::{
    benchmark,
    http::Curl,
    id::Id,
    resolver::{resolve, Options},
};
fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(
        "usage: sci-resolve resolve ID | benchmark FILE [--depth N] [--max-nodes N] [--no-reverse] [--github-cli]",
    )?;
    if command == "--help" || command == "-h" {
        println!(
            "sci-resolve resolve ID | benchmark FILE [--depth N] [--max-nodes N] [--no-reverse] [--github-cli]"
        );
        return Ok(());
    }
    let input = args.next().ok_or("missing identifier or benchmark file")?;
    let mut options = Options::default();
    let mut use_github_cli = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--depth" => {
                options.depth = args
                    .next()
                    .ok_or("missing depth")?
                    .parse()
                    .map_err(|_| "invalid depth")?
            }
            "--max-nodes" => {
                options.max_nodes = args
                    .next()
                    .ok_or("missing max-nodes")?
                    .parse()
                    .map_err(|_| "invalid max-nodes")?
            }
            "--no-reverse" => options.reverse = false,
            "--github-cli" => use_github_cli = true,
            _ => return Err(format!("unknown option: {flag}")),
        }
    }
    if options.max_nodes == 0 || options.max_nodes > 100 || options.depth > 5 {
        return Err("limits: max-nodes 1..100, depth 0..5".into());
    }
    let http = Curl::new(use_github_cli);
    let json = match command.as_str() {
        "resolve" => {
            let seed = Id::parse(&input)
                .ok_or("unsupported identifier; use GitHub repo URL, DOI, or arXiv ID")?;
            serde_json::to_string_pretty(&resolve(&http, seed, options))
        }
        "benchmark" => {
            let text = std::fs::read_to_string(input).map_err(|e| e.to_string())?;
            let cases = benchmark::parse_cases(&text)?;
            serde_json::to_string_pretty(&benchmark::run(&http, &cases, options)?)
        }
        _ => return Err(format!("unknown command: {command}")),
    }
    .map_err(|e| e.to_string())?;
    println!("{json}");
    Ok(())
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
