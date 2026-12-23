//! Lossless Storybook captures. The Vitest browser command awaits the worker
//! before returning to the story, so assertion failures use normal Vitest retries.
use std::fs;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

use crate::{pixels, run_dir, sanitize};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, RgbaImage};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;
use testudo_core::storybook::Comparison;

#[derive(Deserialize, Serialize)]
struct Capture {
    #[serde(default)]
    suite: String,
    #[serde(default)]
    baseline_key: String,
    #[serde(skip)]
    scratch: Option<PathBuf>,
    story: String,
    project: String,
    browser: String,
    environment: String,
    attempt: u32,
    artifact: String,
    design: Option<String>,
    previous: bool,
    comparison: Comparison,
    design_bytes: usize,
}

#[derive(Serialize, Deserialize)]
struct Pair {
    label: String,
    summary: String,
    image: String,
    mask: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u8,
    identity: String,
    capture: Capture,
    pairs: Vec<Pair>,
    messages: Vec<String>,
}

pub(crate) fn folder(data: &Path, run: &str, artifact: &str) -> PathBuf {
    run_dir(data, run)
        .join("frames")
        .join(format!("visual-{}", sanitize(artifact)))
}

struct Prior {
    run: String,
    artifact: String,
    status: String,
    time: f64,
}

/// Generate on the UI background executor. Reference PNGs by relative path so
/// deleting a recording also removes its images from exploratory comparisons.
pub fn report(data: &Path, run: &str, artifacts: &[(String, String)]) -> Result<PathBuf> {
    let store = super::Store::open(data)?;
    let base = run_dir(data, run).join("frames");
    let mut entries = vec![];
    for (index, (artifact, summary)) in artifacts.iter().enumerate() {
        if artifact.starts_with("error-") {
            entries.push(json!({"story":summary.split(" · ").next(),"attempt":index+1,"run":run,
                "recorded":[summary],"sources":[],"originals":0}));
            continue;
        }
        let dir = folder(data, run, artifact);
        let snap: Snapshot = serde_json::from_slice(
            &fs::read(dir.join("snapshot.json"))
                .context("Visual comparison unavailable: recording expired or missing")?,
        )?;
        let actual = decode(&fs::read(dir.join("actual.png"))?)?;
        let prefix = format!("visual-{}/", sanitize(artifact));
        let mut sources = vec![];
        for pair in &snap.pairs {
            let bytes = fs::read(dir.join(pair.mask.as_deref().context("missing category mask")?))?;
            sources.push(json!({"label":pair.label,"summary":pair.summary,
                "image":format!("{prefix}{}",pair.image),"mask":STANDARD.encode(bytes)}));
        }
        let originals = sources.len();
        // Bound the work and size of a self-contained file:// review.
        for p in history(&store.conn, &snap.identity, started(run)?)?
            .into_iter()
            .take(20)
        {
            let label = format!("{} · {} · {}×{}", p.run, p.status, actual.width(), actual.height());
            let file = folder(data, &p.run, &p.artifact).join("actual.png");
            let Some(reference) = fs::read(file).ok().and_then(|bytes| decode(&bytes).ok()) else {
                sources.push(json!({"label":format!("{label} · unavailable"),"time":p.time}));
                continue;
            };
            let diff = pixels::compare(&reference, &actual, snap.capture.comparison.previous)?;
            let mut mask = std::io::Cursor::new(Vec::new());
            diff.mask.write_to(&mut mask, ImageFormat::Png)?;
            let path = format!(
                "../../{}/frames/visual-{}/actual.png",
                sanitize(&p.run),
                sanitize(&p.artifact)
            );
            sources.push(json!({"label":label,"time":p.time,"summary":diff.summary,"image":path,
                "mask":STANDARD.encode(mask.into_inner())}));
        }
        entries.push(json!({"story":snap.capture.story,"attempt":snap.capture.attempt,
            "actual":format!("{prefix}actual.png"),"environment":snap.capture.environment,
            "recorded":snap.messages,"sources":sources,"originals":originals,"run":run}));
    }
    let path = base.join(format!(
        "review-{}.html",
        sanitize(&artifacts.last().context("No captures")?.0)
    ));
    // Never interpolate story titles or other project-controlled strings as HTML.
    let json = serde_json::to_string(&entries)?.replace('<', "\\u003c");
    fs::create_dir_all(&base)?;
    fs::write(&path, include_str!("visual.html").replace("/*CAPTURES*/", &json))?;
    Ok(path)
}

fn history(conn: &Connection, identity: &str, before: f64) -> Result<Vec<Prior>> {
    if !conn.table_exists(None, "visuals")? {
        return Ok(vec![]);
    }
    // Only the final captured attempt can supply an automatic baseline.
    let mut query = conn.prepare(
        "SELECT v.run_id,v.artifact,t.status,r.started_at
        FROM visuals v JOIN tests t USING(run_id,test_id) JOIN runs r ON r.id=v.run_id
        WHERE v.identity=?1 AND r.ended_at < ?2 AND r.status IN ('passed','failed')
          AND t.status IN ('passed','failed')
          AND v.rowid=(SELECT max(x.rowid) FROM visuals x
              WHERE x.run_id=v.run_id AND x.test_id=v.test_id)
        ORDER BY r.ended_at DESC",
    )?;
    Ok(query
        .query_map(rusqlite::params![identity, before], |row| {
            Ok(Prior {
                run: row.get(0)?,
                artifact: row.get(1)?,
                status: row.get(2)?,
                time: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().context("invalid PNG")?;
    ensure!(
        u64::from(image.width()) * u64::from(image.height()) <= 32_000_000,
        "PNG exceeds 32 megapixels"
    );
    Ok(image.into_rgba8())
}

fn started(run: &str) -> Result<f64> {
    Ok(run.split('-').next().context("missing run timestamp")?.parse()?)
}

/// Private stdin protocol: one JSON line, optional design PNG, story PNG.
pub fn worker() -> Result<()> {
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    input.read_line(&mut line)?;
    let mut capture: Capture = serde_json::from_str(&line)?;
    capture.scratch = std::env::var_os("TESTUDO_VISUAL_TEMP").map(PathBuf::from);
    capture.comparison.validate()?;
    let mut bytes = vec![];
    input.take(256 * 1024 * 1024).read_to_end(&mut bytes)?;
    ensure!(capture.design_bytes < bytes.len(), "missing capture");
    let (design, actual) = bytes.split_at(capture.design_bytes);
    let run = std::env::var("TESTUDO_RUN_ID")?;
    let record = std::env::var("TESTUDO_VISUAL_RECORD")? == "1";
    ensure!(!capture.suite.is_empty(), "missing effective Vitest configuration");
    let data = std::env::var_os("TESTUDO_VISUAL_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(super::default_data_dir);
    let result = evaluate(&data, &run, record, capture, design, actual)?;
    println!("{result}");
    Ok(())
}

/// Failed-only retention discards the review pair. Keep just the last
/// successful history input under the same run's frame budget.
pub(crate) fn discard_review(data: &Path, run: &str, artifact: &str, final_attempt: bool) -> Result<()> {
    let dir = folder(data, run, artifact);
    if !dir.exists() {
        return Ok(());
    }
    if final_attempt {
        let snapshot: Snapshot = serde_json::from_slice(&fs::read(dir.join("snapshot.json"))?)?;
        if snapshot.capture.previous {
            fs::rename(dir.join("actual.png"), dir.with_extension("baseline.png"))?;
        }
    }
    fs::remove_dir_all(dir)?;
    let _ = fs::remove_file(
        run_dir(data, run)
            .join("frames")
            .join(format!("review-{}.html", sanitize(artifact))),
    );
    Ok(())
}

// Cache even the absence of a baseline. The parent owns this private temporary
// directory and removes it when the runner exits, including on cancellation.
fn baseline(data: &Path, run: &str, identity: &str, capture: &Capture) -> Result<Option<(String, PathBuf)>> {
    let cache = capture
        .scratch
        .as_ref()
        .map(|root| root.join(format!("prior-{}", sanitize(&capture.baseline_key))));
    if let Some(dir) = &cache
        && dir.join("selection").exists()
    {
        let (key, prior): (String, Option<String>) = serde_json::from_slice(&fs::read(dir.join("selection"))?)?;
        ensure!(key == identity, "Story identity or viewport changed during retry");
        return Ok(prior.map(|id| (id, dir.join("baseline.png"))));
    }
    let prior = if data.join("testudo.db").exists() {
        let conn = Connection::open_with_flags(data.join("testudo.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        history(&conn, identity, started(run)?)?
            .into_iter()
            .find(|p| p.status == "passed")
    } else {
        None
    };
    let mut selected = prior.map(|p| {
        let dir = folder(data, &p.run, &p.artifact);
        let file = if dir.exists() {
            dir.join("actual.png")
        } else {
            dir.with_extension("baseline.png")
        };
        (p.run, file)
    });
    if let Some(dir) = cache {
        fs::create_dir_all(&dir)?;
        if let Some((_, path)) = &mut selected {
            let target = dir.join("baseline.png");
            if path.exists() {
                fs::copy(&*path, &target)?;
            }
            *path = target;
        }
        fs::write(
            dir.join("selection"),
            serde_json::to_vec(&(identity, selected.as_ref().map(|p| &p.0)))?,
        )?;
    }
    Ok(selected)
}

fn evaluate(
    data: &Path,
    run: &str,
    record: bool,
    capture: Capture,
    design: &[u8],
    actual: &[u8],
) -> Result<serde_json::Value> {
    let image = decode(actual)?;
    let identity = json!([
        std::env::current_dir()?,
        capture.suite,
        capture.project,
        capture.story,
        capture.browser,
        image.width(),
        image.height(),
        1
    ])
    .to_string();
    let dir = folder(data, run, &capture.artifact);
    if record {
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("actual.png"), actual)?;
    }
    let mut passed = true;
    let mut pairs = Vec::new();
    let mut messages = Vec::new();
    let mut check = |name: &str, label: String, bytes: &[u8], policy| -> Result<()> {
        let diff = pixels::compare(&decode(bytes)?, &image, policy)?;
        passed &= diff.passed;
        let file = format!("{name}.png");
        let mask = format!("{name}-mask.png");
        if record {
            fs::write(dir.join(&file), bytes)?;
            diff.mask.save(dir.join(&mask))?;
        }
        messages.push(format!("{label}: {}", diff.summary));
        pairs.push(Pair {
            label,
            summary: diff.summary,
            image: file,
            mask: Some(mask),
        });
        Ok(())
    };
    let mut errors = vec![];
    if let Some(path) = &capture.design
        && let Err(e) = check("design", path.clone(), design, capture.comparison.design)
    {
        errors.push(format!("{path}: {e:#}"));
    }
    if capture.previous {
        if let Some((prior, path)) = baseline(data, run, &identity, &capture)? {
            match fs::read(path) {
                Ok(bytes) => check("previous", format!("Run {prior}"), &bytes, capture.comparison.previous)?,
                Err(_) => errors.push(format!(
                    "Baseline {} unavailable; restore the recording or reset history",
                    prior
                )),
            }
        } else if record {
            messages.push("No baseline · first successful render will seed history".into());
        } else {
            errors.push("No baseline · run with recording enabled to seed history".into());
        }
    }
    passed &= errors.is_empty();
    messages.extend(errors.into_iter().map(|s| format!("Error: {s}")));
    let summary = format!(
        "{} · attempt {} · {}",
        capture.story,
        capture.attempt,
        messages.join(" | ")
    );
    let result = json!({"identity":identity,"summary":summary,"passed":passed,"artifact":capture.artifact});
    if record {
        let snapshot = Snapshot {
            version: 1,
            identity,
            capture,
            pairs,
            messages,
        };
        fs::write(dir.join("snapshot.json"), serde_json::to_vec(&snapshot)?)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_store_has_no_lossless_history() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA user_version=1; CREATE TABLE runs (id TEXT PRIMARY KEY);")
            .unwrap();
        assert!(history(&db, "old", 100.).unwrap().is_empty());
        assert!(!db.table_exists(None, "visuals").unwrap());
    }

    #[test]
    fn historical_pair_survives_pruning_and_expired_baseline_fails() {
        let data = std::env::temp_dir().join(format!("testudo-visual-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let store = crate::Store::open(&data).unwrap();
        let mut png = std::io::Cursor::new(vec![]);
        RgbaImage::new(5, 3).write_to(&mut png, ImageFormat::Png).unwrap();
        let evaluate_run = |run, record| {
            evaluate(
                &data,
                run,
                record,
                Capture {
                    suite: "suite".into(),
                    baseline_key: run.into(),
                    scratch: Some(data.clone()),
                    story: "</script> & test".into(),
                    project: "ui".into(),
                    browser: "chromium".into(),
                    environment: String::new(),
                    attempt: 1,
                    artifact: "capture".into(),
                    design: None,
                    previous: true,
                    comparison: Comparison::default(),
                    design_bytes: 0,
                },
                &[],
                png.get_ref(),
            )
            .unwrap()
        };
        assert_eq!(evaluate_run("10-a", false)["passed"], false);
        assert!(!folder(&data, "10-a", "capture").exists());
        let seed = evaluate_run("10-a", true);
        let identity = seed["identity"].as_str().unwrap();
        for (run, end, status) in [("10-a", 11, "passed"), ("12-b", 13, "failed"), ("14-c", 21, "passed")] {
            store
                .conn
                .execute(
                    "INSERT INTO runs(id,started_at,ended_at,status) VALUES (?,1,?,'passed')",
                    rusqlite::params![run, end],
                )
                .unwrap();
            store
                .conn
                .execute(
                    "INSERT INTO tests(run_id,test_id,title,status) VALUES (?,'t','Primary',?)",
                    [run, status],
                )
                .unwrap();
            store
                .conn
                .execute("INSERT INTO visuals VALUES (?,'t',?,'capture')", [run, identity])
                .unwrap();
        }
        let next = evaluate_run("20-d", true);
        assert!(next["summary"].as_str().unwrap().contains("Run 10-a: Pass"));
        fs::remove_dir_all(folder(&data, "10-a", "capture")).unwrap();
        assert_eq!(evaluate_run("20-e", false)["passed"], false);
        crate::delete_run(&store.conn, &data, "10-a").unwrap();
        assert!(
            evaluate_run("20-d", false)["summary"]
                .as_str()
                .unwrap()
                .contains("Run 10-a: Pass")
        );
        let file = report(&data, "20-d", &[("capture".into(), String::new())]).unwrap();
        let html = fs::read_to_string(file).unwrap();
        assert!(html.contains("Run 10-a"));
        assert!(!html.contains("</script> & test"));
        assert_eq!(
            fs::read(folder(&data, "20-d", "capture").join("previous.png")).unwrap(),
            *png.get_ref()
        );
        fs::remove_dir_all(data).unwrap();
    }
}
