//! The extra arguments string is the source of truth. Only rewrite it when
//! editing a structured control, never while the user is typing shell syntax.
use testudo_core::discover::SuiteKind;

#[derive(Clone, Copy)]
pub(super) struct OptionSpec {
    pub label: &'static str,
    flag: &'static str,
}

pub(super) const GREP: OptionSpec = OptionSpec::new("Tags", "--grep");

impl OptionSpec {
    const fn new(label: &'static str, flag: &'static str) -> Self {
        Self { label, flag }
    }

    pub(super) fn matches(self, args: &[String]) -> Vec<(std::ops::Range<usize>, &str)> {
        testudo_core::runner::options::matches(self.flag, args)
    }

    pub fn value(self, args: &[String]) -> &str {
        self.matches(args).last().map_or("", |(_, v)| *v)
    }

    pub fn edit(self, raw: &str, value: &str) -> Option<String> {
        let mut args = shlex::split(raw)?;
        let ranges: Vec<_> = self.matches(&args).into_iter().map(|(r, _)| r).collect();
        let insert = ranges.first().map(|r| r.start).unwrap_or_else(|| {
            let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
            GREP.matches(&args)
                .last()
                .filter(|(r, _)| r.end == end)
                .map_or(end, |(r, _)| r.start)
        });
        for range in ranges.into_iter().rev() {
            args.drain(range);
        }
        if !value.trim().is_empty() {
            args.insert(insert, format!("{}={}", self.flag, value.trim()));
        }
        format_args(&args)
    }

    pub fn validate(self, args: &[String]) -> Result<(), String> {
        for (_, value) in self.matches(args) {
            let workers = matches!(self.flag, "--workers" | "--maxWorkers");
            let valid = if workers && value.ends_with('%') {
                value[..value.len() - 1]
                    .parse::<u32>()
                    .is_ok_and(|n| (1..=100).contains(&n))
            } else {
                value
                    .parse::<u32>()
                    .is_ok_and(|n| n > 0 || (!workers && self.flag != "--repeat-each"))
            };
            if !valid {
                let expected = if workers {
                    "a positive count or 1% to 100%"
                } else if self.flag == "--repeat-each" {
                    "a positive count"
                } else {
                    "a whole number of 0 or more"
                };
                return Err(format!("{} needs {expected}.", self.label));
            }
        }
        Ok(())
    }
}

/// shlex conservatively quotes assignments. Runner flags go directly to
/// the executable, so keep simple --name=value tokens readable.
pub(super) fn format_args(args: &[String]) -> Option<String> {
    let mut out = Vec::new();
    for arg in args {
        if arg.starts_with('-') && arg.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_=./%".contains(&c)) {
            out.push(std::borrow::Cow::Borrowed(arg.as_str()));
        } else if let Some(pattern) = arg.strip_prefix("--grep=") {
            out.push(std::borrow::Cow::Owned(format!(
                "--grep={}",
                shlex::try_quote(pattern).ok()?
            )));
        } else {
            out.push(shlex::try_quote(arg).ok()?);
        }
    }
    Some(out.join(" "))
}

const PLAYWRIGHT: &[OptionSpec] = &[
    OptionSpec::new("Workers", "--workers"),
    OptionSpec::new("Retries", "--retries"),
    OptionSpec::new("Test timeout (ms)", "--timeout"),
    OptionSpec::new("Repeat each", "--repeat-each"),
];
const VITEST: &[OptionSpec] = &[
    OptionSpec::new("Workers", "--maxWorkers"),
    OptionSpec::new("Retries", "--retry"),
    OptionSpec::new("Test timeout (ms)", "--testTimeout"),
    OptionSpec::new("Hook timeout (ms)", "--hookTimeout"),
];

pub(super) fn fields(kind: SuiteKind) -> &'static [OptionSpec] {
    match kind {
        SuiteKind::Playwright => PLAYWRIGHT,
        SuiteKind::Vitest => VITEST,
        SuiteKind::Go => &[],
    }
}

pub(super) fn stop_option(kind: SuiteKind) -> OptionSpec {
    OptionSpec::new(
        "Stop after the first failure",
        if kind == SuiteKind::Playwright {
            "--max-failures"
        } else {
            "--bail"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_round_trip_preserves_quoted_arguments_and_separator() {
        let workers = PLAYWRIGHT[0];
        let raw = "--project 'Desktop Chrome' -j 3 --workers=4 -- --workers=7";
        assert_eq!(workers.value(&shlex::split(raw).unwrap()), "4");
        let edited = workers.edit(raw, "50%").unwrap();
        let args = shlex::split(&edited).unwrap();
        assert_eq!(
            args,
            ["--project", "Desktop Chrome", "--workers=50%", "--", "--workers=7"]
        );
        assert_eq!(workers.value(&args), "50%");
        assert_eq!(
            shlex::split(&workers.edit(&edited, "").unwrap()).unwrap(),
            ["--project", "Desktop Chrome", "--", "--workers=7"]
        );
        assert!(workers.edit("--project 'broken", "2").is_none());
    }

    #[test]
    fn edits_preserve_flag_like_grep_operands() {
        for value in ["-x", "-job", "--timeout"] {
            let raw = format!("--grep '{value}'");
            let args = shlex::split(&raw).unwrap();
            let stop = stop_option(SuiteKind::Playwright);
            assert_eq!(stop.value(&args), "");
            assert_eq!(GREP.value(&args), value);
            PLAYWRIGHT[0].validate(&args).unwrap();
            let edited = stop.edit(&raw, "1").unwrap();
            assert_eq!(shlex::split(&stop.edit(&edited, "").unwrap()).unwrap(), args);
        }
    }

    #[test]
    fn unchecking_playwright_stop_preserves_the_following_path() {
        let stop = stop_option(SuiteKind::Playwright);
        let raw = "-x tests/demo.spec.ts";
        assert_eq!(stop.value(&shlex::split(raw).unwrap()), "1");
        assert_eq!(stop.edit(raw, "").unwrap(), "tests/demo.spec.ts");
        assert_eq!(stop.edit("", "1").unwrap(), "--max-failures=1");
        assert_eq!(stop_option(SuiteKind::Vitest).edit("", "1").unwrap(), "--bail=1");
    }

    #[test]
    fn options_use_runner_spelling_and_allow_explicit_zero_where_supported() {
        for (specs, expected) in [
            (PLAYWRIGHT, ["--workers", "--retries", "--timeout", "--repeat-each"]),
            (VITEST, ["--maxWorkers", "--retry", "--testTimeout", "--hookTimeout"]),
        ] {
            assert_eq!(specs.len(), expected.len());
            for (option, flag) in specs.iter().zip(expected) {
                let edited = option.edit("", "2").unwrap();
                assert_eq!(edited, format!("{flag}=2"));
                assert_eq!(option.edit(&edited, "").unwrap(), "");
                let zero = vec![format!("{}=0", option.flag)];
                assert_eq!(
                    option.validate(&zero).is_ok(),
                    !matches!(option.flag, "--workers" | "--maxWorkers" | "--repeat-each")
                );
            }
        }
        assert_eq!(VITEST[0].value(&["--max-workers".into(), "8".into()]), "8");
        assert_eq!(VITEST[0].edit("--max-workers 8", "4").unwrap(), "--maxWorkers=4");
        assert!(VITEST[0].validate(&["--maxWorkers=101%".into()]).is_err());
    }
}
