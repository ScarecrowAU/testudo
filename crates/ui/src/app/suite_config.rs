use super::runner_options::{GREP, OptionSpec, fields, format_args, stop_option};
use super::*;
use gpui_kit::component::input::{Textarea, TextareaState};
use std::collections::HashSet;
use testudo_core::discover::SuiteKind;

#[derive(Default)]
struct Tags {
    loading: Option<gpui::Task<()>>,
    error: Option<String>,
    loaded: bool,
    items: Vec<String>,
    by_literal: HashMap<String, usize>,
}

// Slash delimiters disable Playwright’s default case-insensitive grep.
const START: &str = r"/(?:^|\s)(?:";
const END: &str = r")(?=\s|$)/";

fn literal(tag: &str) -> String {
    let mut out = String::new();
    for c in tag.chars() {
        if r"\.^$|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl Tags {
    fn set_items(&mut self, names: Vec<String>) {
        self.by_literal = names.iter().enumerate().map(|(i, tag)| (literal(tag), i)).collect();
        self.items = names;
        self.loaded = true;
    }

    // Only adopt expressions that round-trip exactly to known tag literals.
    // In particular, an arbitrary --grep=@foo can also match @foobar.
    fn selected(&self, args: &[String]) -> Option<HashSet<usize>> {
        let filters = GREP.matches(args);
        if filters.is_empty() {
            return Some(HashSet::new());
        }
        let [(_, pattern)] = filters.as_slice() else {
            return None;
        };
        let body = pattern.strip_prefix(START)?.strip_suffix(END)?;
        let mut selected = HashSet::new();
        let mut escaped = false;
        for part in body.split(|c| {
            let separator = c == '|' && !escaped;
            escaped = c == '\\' && !escaped;
            separator
        }) {
            selected.insert(*self.by_literal.get(part)?);
        }
        Some(selected)
    }

    fn edit(&self, raw: &str, change: Option<(usize, bool)>) -> Option<String> {
        let mut args = complete_args(raw, SuiteKind::Playwright).ok()?;
        let mut selected = self.selected(&args)?;
        match change {
            None => selected.clear(),
            Some((i, true)) => {
                selected.insert(i);
            }
            Some((i, false)) => {
                selected.remove(&i);
            }
        }
        if let Some((range, _)) = GREP.matches(&args).pop() {
            args.drain(range);
        }
        if !selected.is_empty() {
            let patterns = self
                .items
                .iter()
                .enumerate()
                .filter(|(i, _)| selected.contains(i))
                .map(|(_, tag)| literal(tag))
                .collect::<Vec<_>>()
                .join("|");
            let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
            args.insert(end, format!("--grep={START}{patterns}{END}"));
        }
        format_args(&args)
    }
}

pub(super) struct Draft {
    args: Entity<TextareaState>,
    controls: Vec<(OptionSpec, Entity<InputState>)>,
    _subscriptions: Vec<Subscription>,
    tags: Tags,
}

fn update_option(
    args: &Entity<TextareaState>,
    spec: OptionSpec,
    value: &str,
    window: &mut Window,
    cx: &mut Context<TestudoApp>,
) {
    let raw = args.read(cx).value();
    if let Some(edited) = spec.edit(&raw, value)
        && edited != raw.as_ref()
    {
        args.update(cx, |state, cx| state.set_value(edited, window, cx));
        cx.notify();
    }
}

impl Draft {
    fn new(kind: SuiteKind, defaults: &[String], window: &mut Window, cx: &mut Context<TestudoApp>) -> Self {
        let args = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .placeholder("Additional runner flags or test paths")
                .default_value(format_args(defaults).unwrap_or_default())
        });
        let mut controls = Vec::new();
        let mut subscriptions = Vec::new();
        for &spec in fields(kind) {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if spec.label == "Workers" {
                        "Default · e.g. 4 or 50%"
                    } else {
                        "Default"
                    })
                    .default_value(spec.value(defaults).to_owned())
            });
            let target = args.clone();
            subscriptions.push(
                cx.subscribe_in(&input, window, move |_, source, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let value = source.read(cx).value();
                        update_option(&target, spec, &value, window, cx);
                    }
                }),
            );
            controls.push((spec, input));
        }
        let targets = controls.clone();
        subscriptions.push(
            cx.subscribe_in(&args, window, move |_, source, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    // Incomplete quotes are normal mid-edit. Wait for a complete command.
                    if let Some(words) = shlex::split(&source.read(cx).value()) {
                        for (spec, input) in &targets {
                            let value = spec.value(&words);
                            if input.read(cx).value().as_ref() != value {
                                input.update(cx, |state, cx| state.set_value(value.to_owned(), window, cx));
                            }
                        }
                    }
                    cx.notify();
                }
            }),
        );
        Self {
            args,
            controls,
            _subscriptions: subscriptions,
            tags: Tags::default(),
        }
    }
}

fn complete_args(raw: &str, kind: SuiteKind) -> Result<Vec<String>, String> {
    let args = shlex::split(raw).ok_or("Check quotes and escapes in extra arguments.")?;
    if let Some(runner) = kind.runner() {
        testudo_core::runner::options::validate_operands(&args, &runner)?;
    }
    Ok(args)
}

fn arguments(raw: &str, kind: SuiteKind) -> Result<Vec<String>, String> {
    let args = complete_args(raw, kind)?;
    for spec in fields(kind) {
        spec.validate(&args)?;
    }
    Ok(args)
}

fn matches_search(name: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
}

impl TestudoApp {
    pub(super) fn configure(&mut self, suite: &Suite, window: &mut Window, cx: &mut Context<Self>) {
        let id = suite.id.clone();
        self.configuring = Some(id.clone());
        self.tag_search.update(cx, |input, cx| input.set_value("", window, cx));
        let playwright = suite.kind == SuiteKind::Playwright;
        let draft = self
            .drafts
            .entry(id.clone())
            .or_insert_with(|| Draft::new(suite.kind, &self.default_args, window, cx));
        let tags = &mut draft.tags;
        if playwright && suite.runnable() && !tags.loaded && tags.loading.is_none() {
            tags.error = None;
            let job = self.orchestrator.playwright_tags(suite.clone());
            tags.loading = Some(cx.spawn(async move |this, cx| {
                let result = job.await.map_err(anyhow::Error::from).and_then(|r| r);
                let _ = this.update(cx, |app, cx| {
                    if let Some(draft) = app.drafts.get_mut(&id) {
                        let tags = &mut draft.tags;
                        tags.loading = None;
                        match result {
                            Ok(names) => tags.set_items(names),
                            Err(e) => tags.error = Some(format!("{e:#}")),
                        }
                        cx.notify();
                    }
                });
            }));
        }
        cx.notify();
    }

    pub(super) fn render_config(&self, suite: &Suite, cx: &mut Context<Self>) -> AnyElement {
        let draft = &self.drafts[&suite.id];
        let muted = cx.theme().muted_foreground;
        let queued = self.queue.contains(&suite.id);
        let parsed = arguments(&draft.args.read(cx).value(), suite.kind);
        let validation = parsed.as_ref().err().cloned();
        let target = suite.clone();
        let mut form =
            v_flex()
                .w_full()
                .max_w(px(760.))
                .p_6()
                .gap_4()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .child(format!("{} · Run configuration", suite.kind.label())),
                                )
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(suite.name.clone()),
                                ),
                        )
                        .child(button("close-config").ghost().label("Cancel").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.configuring = None;
                                cx.notify();
                            },
                        )))
                        .child(
                            button("start-config")
                                .primary()
                                .icon(media_icon("play"))
                                .label(if queued { "Queued" } else { "Start" })
                                .disabled(queued || !suite.runnable() || validation.is_some())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Ok(args) = &parsed {
                                        this.queue_suite(&target, args.clone(), cx);
                                    }
                                })),
                        ),
                )
                .child(Separator::horizontal())
                .child(div().text_sm().text_color(muted).child(suite.id.clone()));
        for issue in suite.problems.iter().chain(&suite.warnings) {
            form = form.child(div().text_sm().text_color(cx.theme().yellow).child(issue.clone()));
        }
        if let Some(command) = suite.browser_install.clone() {
            form = form
                .child(
                    h_flex()
                        .gap_3()
                        .child(div().flex_1().min_w_0().text_sm().child(command.clone()))
                        .child(
                            button("copy-browser-install")
                                .small()
                                .icon(IconName::Copy)
                                .label("Copy command")
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(command.clone()))
                                }),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Run this in a terminal, then click Scan to check again."),
                );
        }
        if suite.runnable() {
            let words = complete_args(&draft.args.read(cx).value(), suite.kind).ok();
            let stop = stop_option(suite.kind);
            let target = draft.args.clone();
            let mut controls = v_flex().gap_3();
            for pair in draft.controls.chunks(2) {
                let mut row = h_flex().gap_4();
                for (spec, input) in pair {
                    row = row.child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_sm().child(spec.label))
                            .child(Input::new(input).aria_label(spec.label).disabled(words.is_none())),
                    );
                }
                controls = controls.child(row);
            }
            form = form
                .child(controls)
                .child(
                    Checkbox::new("stop-early")
                        .cursor_pointer()
                        .label(stop.label)
                        .disabled(words.is_none())
                        .checked(words.as_ref().is_some_and(|args| stop.value(args) == "1"))
                        .on_click(cx.listener(move |_, checked: &bool, window, cx| {
                            update_option(&target, stop, if *checked { "1" } else { "" }, window, cx);
                        })),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Extra arguments"),
                        )
                        .child(Textarea::new(&draft.args).aria_label("Extra arguments"))
                        .when_some(validation, |d, message| {
                            d.child(div().text_sm().text_color(cx.theme().yellow).child(message))
                        }),
                );
            if suite.kind == SuiteKind::Playwright {
                form =
                    form.child(Separator::horizontal())
                        .child(self.tag_list(suite, &draft.tags, words.as_deref(), cx));
            }
        }
        div()
            .id("suite-configuration")
            .size_full()
            .child(form)
            .overflow_y_scrollbar()
            .into_any_element()
    }

    fn change_tags(&self, key: &str, change: Option<(usize, bool)>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get(key)
            && let Some(edited) = draft.tags.edit(&draft.args.read(cx).value(), change)
        {
            draft.args.update(cx, |input, cx| input.set_value(edited, window, cx));
            cx.notify();
        }
    }

    fn tag_list(&self, suite: &Suite, tags: &Tags, words: Option<&[String]>, cx: &mut Context<Self>) -> AnyElement {
        let key = suite.id.clone();
        let selection = words.and_then(|args| tags.selected(args));
        let disabled = selection.is_none();
        let selected = selection.unwrap_or_default();
        let count = selected.len();
        let mut list = v_flex().gap_2().child(
            h_flex()
                .gap_3()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Tags"))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(if words.is_none() {
                            "Finish editing Extra arguments".to_string()
                        } else if disabled && tags.loading.is_none() {
                            "Custom grep active · Remove the grep flag to select tags".to_string()
                        } else if count == 0 {
                            "All tests".to_string()
                        } else {
                            format!("{count} selected · Match any")
                        }),
                )
                .when(count > 0, |row| {
                    row.child(
                        button("clear-tags")
                            .small()
                            .ghost()
                            .label("Clear all")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.change_tags(&key, None, window, cx);
                            })),
                    )
                }),
        );
        if tags.loading.is_some() {
            list = list.child("Listing tags…");
        } else if let Some(error) = &tags.error {
            let target = suite.clone();
            list = list.child(div().text_sm().child(error.clone())).child(
                button("retry-tags")
                    .label("Retry")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| this.configure(&target, window, cx))),
            );
        } else if tags.items.is_empty() {
            list = list.child("No tags found");
        } else {
            let query = self.tag_search.read(cx).value().trim().to_lowercase();
            list = list.child(Input::new(&self.tag_search).aria_label("Search tags"));
            let mut rows = v_flex()
                .id("tag-results")
                .max_h(px(300.))
                .p_2()
                .gap_2()
                .border_1()
                .rounded_md()
                .border_color(cx.theme().border);
            let mut found = false;
            for (i, name) in tags.items.iter().enumerate() {
                if !matches_search(name, &query) {
                    continue;
                }
                found = true;
                let key = suite.id.clone();
                rows = rows.child(
                    Checkbox::new(("tag", i))
                        .when(!disabled, |c| c.cursor_pointer())
                        .disabled(disabled)
                        .label(name.clone())
                        .checked(selected.contains(&i))
                        .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                            this.change_tags(&key, Some((i, *checked)), window, cx);
                        })),
                );
            }
            list = list.child(
                rows.when(!found, |rows| rows.child("No matching tags"))
                    .overflow_y_scrollbar(),
            );
        }
        list.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{SuiteKind::Playwright, Tags, arguments, fields, matches_search};

    fn tags() -> Tags {
        let mut tags = Tags::default();
        tags.set_items(vec!["@Smoke".into(), "@slow".into(), "@a.b|x+y".into()]);
        tags
    }

    #[test]
    fn incomplete_option_cannot_consume_a_generated_filter() {
        let tags = tags();
        for raw in ["--grep-invert", "--project -- tests", "--reporter"] {
            assert!(arguments(raw, Playwright).is_err());
            assert!(tags.edit(raw, Some((0, true))).is_none());
        }
        let raw = tags.edit("--grep-invert '--ui'", Some((0, true))).unwrap();
        let args = arguments(&raw, Playwright).unwrap();
        assert_eq!(&args[..2], ["--grep-invert", "--ui"]);
        assert_eq!(tags.selected(&args).unwrap(), [0].into());
    }

    #[test]
    fn search_keeps_hidden_selections_in_the_filter() {
        let tags = tags();
        assert!(matches_search("@Smoke", "mok"));
        assert!(!matches_search("@slow", "mok"));
        let raw = tags.edit("--project 'Desktop Chrome'", Some((1, true))).unwrap();
        let raw = tags.edit(&raw, Some((0, true))).unwrap();
        let raw = fields(Playwright)[0].edit(&raw, "3").unwrap();
        let args = arguments(&raw, Playwright).unwrap();
        assert_eq!(
            args,
            [
                "--project",
                "Desktop Chrome",
                "--workers=3",
                r"--grep=/(?:^|\s)(?:@Smoke|@slow)(?=\s|$)/"
            ]
        );
        let edited = raw.replace("@Smoke|@slow", "@slow");
        assert_eq!(
            tags.selected(&arguments(&edited, Playwright).unwrap()).unwrap(),
            [1].into()
        );
        for change in [None, Some((1, false))] {
            let cleared = tags.edit(&edited, change).unwrap();
            assert_eq!(arguments(&cleared, Playwright).unwrap(), args[..3]);
        }
    }

    #[test]
    fn literal_tag_round_trip_handles_escaped_alternation_and_end_of_options() {
        let tags = tags();
        let raw = tags.edit("-- --grep=positional", Some((2, true))).unwrap();
        let args = arguments(&raw, Playwright).unwrap();
        assert_eq!(
            args,
            [r"--grep=/(?:^|\s)(?:@a\.b\|x\+y)(?=\s|$)/", "--", "--grep=positional"]
        );
        assert_eq!(tags.selected(&args).unwrap(), [2].into());
        assert_eq!(tags.edit(&raw, None).unwrap(), "-- --grep=positional");
    }

    #[test]
    fn custom_grep_is_never_replaced_by_a_checkbox() {
        let tags = tags();
        for raw in [
            "-g smoke",
            "-g@foo",
            "--grep='foo.*bar'",
            "--grep @Smoke --grep @slow",
            r"--grep='(?:^|\s)(?:@unknown)(?=\s|$)'",
        ] {
            assert!(tags.selected(&arguments(raw, Playwright).unwrap()).is_none());
            assert!(tags.edit(raw, Some((0, true))).is_none());
            assert!(tags.edit(raw, None).is_none());
        }
        assert!(tags.edit("--grep='unfinished", None).is_none());
        assert_eq!(arguments("--grep='foo.*bar'", Playwright).unwrap(), ["--grep=foo.*bar"]);
        assert_eq!(arguments("-g smoke", Playwright).unwrap(), ["-g", "smoke"]);
        assert!(arguments("'oops", Playwright).is_err());
    }
}
