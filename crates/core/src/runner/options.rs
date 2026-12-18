//! Argument spans shared by suite configuration and launch-time overrides.
//! Required operands belong to their option even when they look like flags.
use std::ops::Range;

pub(super) const VITEST_SCALARS: &[&str] = &["--maxWorkers", "--retry", "--testTimeout", "--hookTimeout", "--bail"];

fn canonical(name: &str) -> &str {
    match name {
        "--max-workers" => "--maxWorkers",
        "--test-timeout" => "--testTimeout",
        "--hook-timeout" => "--hookTimeout",
        "-j" => "--workers",
        "-g" => "--grep",
        other => other,
    }
}

fn takes_value(name: &str, vitest: bool) -> bool {
    if vitest {
        return VITEST_SCALARS.contains(&name)
            || matches!(
                name,
                "-c" | "--config" | "-t" | "--testNamePattern" | "--test-name-pattern" | "--project" | "--reporter"
            );
    }
    matches!(
        name,
        "--add-reporter"
            | "--browser"
            | "-c"
            | "--config"
            | "--grep"
            | "-G"
            | "--grep-invert"
            | "--global-timeout"
            | "--workers"
            | "--last-failed-file"
            | "--max-failures"
            | "--output"
            | "--project"
            | "--repeat-each"
            | "--reporter"
            | "--retries"
            | "--run-agents"
            | "--shard"
            | "--test-list"
            | "--test-list-invert"
            | "--timeout"
            | "--trace"
            | "--tsconfig"
            | "--ui-host"
            | "--ui-port"
            | "--update-source-method"
    )
}

struct Argument<'a> {
    span: Range<usize>,
    name: &'a str,
    value: Option<&'a str>,
}

fn scan(args: &[String], vitest: bool) -> impl Iterator<Item = Argument<'_>> {
    let mut iter = args.iter().enumerate().take_while(|(_, a)| *a != "--");
    std::iter::from_fn(move || {
        let (i, arg) = iter.next()?;
        let (name, inline) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(name, v)| (name, Some(v)));
        let mut end = i + 1;
        let (name, value) = if !vitest && arg == "-x" {
            ("--max-failures", Some("1"))
        } else if !vitest
            && let Some(short) = ["-j", "-g", "-G"]
                .into_iter()
                .find(|s| arg.starts_with(s) && arg.len() > 2)
        {
            (canonical(short), Some(arg[2..].strip_prefix('=').unwrap_or(&arg[2..])))
        } else {
            let name = canonical(name);
            let value = inline.or_else(|| {
                if !takes_value(name, vitest) {
                    return None;
                }
                let (j, v) = iter.next()?;
                end = j + 1;
                Some(v.as_str())
            });
            (name, value)
        };
        Some(Argument {
            span: i..end,
            name,
            value,
        })
    })
}

/// Validate each source separately before appending flags from another source.
pub fn validate_operands(args: &[String], kind: &super::RunnerKind) -> Result<(), String> {
    let vitest = match kind {
        super::RunnerKind::Vitest => true,
        super::RunnerKind::Playwright => false,
        super::RunnerKind::Command { .. } => return Ok(()),
    };
    if let Some(arg) = scan(args, vitest).find(|a| a.value.is_none() && takes_value(a.name, vitest)) {
        return Err(format!("{} requires a value.", arg.name));
    }
    Ok(())
}

pub fn matches<'a>(flag: &str, args: &'a [String]) -> Vec<(Range<usize>, &'a str)> {
    scan(args, VITEST_SCALARS.contains(&flag))
        .filter(|arg| arg.name == flag)
        .map(|arg| (arg.span, arg.value.unwrap_or_default()))
        .collect()
}
