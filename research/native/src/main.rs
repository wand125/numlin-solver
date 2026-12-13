use numlin_native::{
    solver::{solve, Options, Order, Phase},
    transform::{transform_problem, TRANSFORM_NAMES},
    urls::decode_url,
};
use std::time::Duration;

fn run() -> Result<(), String> {
    let mut o = Options::default();
    let mut transform = 0;
    let mut url = None;
    let mut stats = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--full-cover" => o.full_cover = true,
            "--full-cover-exact" => {
                o.full_cover = true;
                o.full_cover_exact = true;
            }
            "--short-only" => o.short_only = true,
            "--max" => o.max_solutions = value()?.parse().map_err(|_| "invalid --max")?,
            "-j" => {
                o.threads = value()?.parse().map_err(|_| "invalid -j")?;
                if o.threads == 0 {
                    return Err("-j must be positive".into());
                }
            }
            "--transform" => {
                transform = value()?.parse().map_err(|_| "invalid --transform")?;
                if transform >= 8 {
                    return Err("--transform must be 0..7".into());
                }
            }
            "--order" => {
                o.order = match value()?.as_str() {
                    "activity" => Order::Activity,
                    "static" => Order::Static,
                    _ => return Err("--order must be activity|static".into()),
                }
            }
            "--phase" => {
                o.phase = match value()?.as_str() {
                    "line" => Phase::Line,
                    "noline" => Phase::NoLine,
                    "saved" => Phase::Saved,
                    _ => return Err("--phase must be line|noline|saved".into()),
                }
            }
            "--no-restarts" => o.restarts = false,
            "--chronological" => o.backjump = false,
            "--stats" => stats = true,
            "--native-first" => o.native_first = true,
            "--check-learnts" => o.check_learnts = true,
            "--edge-label-reasons" => o.label_literals = false,
            "--label-literals" => o.label_literals = true,
            "--eager-reasons" => o.eager_reasons = true,
            "--active-edges" => o.active_edges = true,
            "--shortcuts" => o.shortcuts = true,
            "--explicit-only" => o.shortcuts = false,
            "--time-limit" => {
                let n: f64 = value()?.parse().map_err(|_| "invalid --time-limit")?;
                if !n.is_finite() || n <= 0. {
                    return Err("--time-limit must be positive seconds".into());
                }
                o.time_limit = Some(Duration::from_secs_f64(n));
            }
            "--rules" => {
                o.diag = false;
                o.wedge = false;
                for rule in value()?.split(',') {
                    match rule {
                        "diag" => o.diag = true,
                        "wedge" => o.wedge = true,
                        "off" | "none" | "" => (),
                        _ => return Err(format!("unsupported rule: {rule}")),
                    }
                }
            }
            "--help" | "-h" => {
                println!("numlin_native [--full-cover | --full-cover-exact] [--short-only] [--max N] [-j N] [--transform 0..7]\n  [--order activity|static] [--phase line|noline|saved] [--no-restarts] [--chronological]\n  [--native-first] [--label-literals | --edge-label-reasons] [--active-edges] [--eager-reasons] [--check-learnts] [--rules diag,wedge] [--explicit-only | --shortcuts] [--stats] [--time-limit SECONDS] URL");
                return Ok(());
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option: {arg}")),
            _ => {
                if url.replace(arg).is_some() {
                    return Err("expected one URL".into());
                }
            }
        }
    }
    let url = url.ok_or("missing URL (use --help)")?;
    let p = transform_problem(&decode_url(&url), transform);
    if o.check_learnts && (p.height() > 4 || p.width() > 4) {
        return Err("--check-learnts requires a board no larger than 4x4".into());
    }
    if o.check_learnts && (o.diag || o.wedge) {
        return Err("--check-learnts supports the core, full-cover and full-cover-exact semantics; disable optional rules".into());
    }
    let s = solve(&p, &o);
    if o.short_only {
        println!(
            "short-circuit: {}",
            if s.solutions > 0 {
                "yes"
            } else if s.complete {
                "no"
            } else {
                "unknown"
            }
        );
    } else {
        println!("solutions (up to {}): {}", o.max_solutions, s.solutions);
    }
    println!(
        "decisions: {}\nconflicts: {}\npropagations: {}\nelapsed: {:.3?}",
        s.decisions, s.conflicts, s.propagations, s.elapsed
    );
    if stats {
        println!(
            "restarts: {}\nbackjumps: {}\nskipped levels: {}\nmaximum depth: {}\ncubes: {}\ntransform: {}\ncomplete: {}",
            s.restarts, s.backjumps, s.skipped_levels, s.maximum_depth, s.cubes, TRANSFORM_NAMES[transform], s.complete
        );
    }
    if stats {
        println!("learnts: {}\nlearnt literals: {}\naverage learnt length: {:.3}\naverage native reason length: {:.3}\nlearnt DB: {}\npeak learnt DB: {}\nreductions: {}\ndeleted clauses: {}\nLBD histogram: {:?}",
            s.learnts, s.learnt_literals, s.learnt_literals as f64 / s.learnts.max(1) as f64,
            s.reason_literals as f64 / s.reason_count.max(1) as f64,
            s.learnt_db, s.peak_learnt_db, s.reductions, s.deleted_clauses, s.lbd_histogram);
    }
    if stats {
        println!(
            "lazy native reasons: {}\nreason replays: {}\nreplayed reason literals: {}",
            s.lazy_reasons, s.reason_replays, s.replay_literals
        );
    }
    if !s.complete && s.solutions < if o.short_only { 1 } else { o.max_solutions } {
        eprintln!("time limit reached; result is incomplete");
        std::process::exit(3);
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
}
