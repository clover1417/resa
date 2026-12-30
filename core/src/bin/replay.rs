use anyhow::{Result, ensure};
use resa_core::engine::{Builder, Request, destination};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{BufRead, BufReader, BufWriter, Write},
    time::Instant,
};

#[cfg(not(target_os = "linux"))]
fn counters() -> Result<(f64, f64, f64)> {
    Ok((f64::NAN, f64::NAN, f64::NAN))
}

#[cfg(target_os = "linux")]
fn counters() -> Result<(f64, f64, f64)> {
    let raw = fs::read_to_string("/proc/self/status")?;
    let mib = |key: &str| {
        raw.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
            .unwrap()
            / 1024.
    };
    let mut cpu = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // getrusage fills the entire structure on success.
    let cpu = unsafe {
        ensure!(libc::getrusage(libc::RUSAGE_SELF, cpu.as_mut_ptr()) == 0);
        cpu.assume_init()
    };
    let secs = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    Ok((
        secs(cpu.ru_utime) + secs(cpu.ru_stime),
        mib("VmRSS:"),
        mib("VmHWM:"),
    ))
}

fn main() -> Result<()> {
    let mut paths = fs::read_dir(env::var("FILTER_CACHE")?)?
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".cache.txt"))
        .collect::<Vec<_>>();
    paths.sort();
    ensure!(!paths.is_empty());
    let start = Instant::now();
    let mut b = Builder::new();
    let id = b.source("Replay", false);
    for path in paths {
        let data = fs::read(path)?;
        for raw in String::from_utf8_lossy(&data).lines() {
            let l = raw.trim();
            if !l.starts_with(['!', '#', '[']) && !l.contains("##") && !l.contains("#%#") {
                b.add(l, id);
            }
        }
    }
    for rule in [
        "||ads.guardian.test^",
        "@@||allowed.ads.guardian.test^",
        "0.0.0.0 hosts.guardian.test",
        "mail.guardian.test$image",
        "||files.guardian.test/path^$all",
        "||clean.guardian.test^$removeparam=track",
        "||clean.guardian.test^$removeparam=ref",
        "@@||keep.clean.guardian.test^$removeparam=ref",
    ] {
        b.add(rule, id);
    }
    let engine = b.finish();
    let load = start.elapsed().as_secs_f64() * 1e3;
    let mut output = BufWriter::new(fs::File::create(env::var("DECISION_OUTPUT")?)?);
    let mut times = Vec::with_capacity(100000);
    let mut hash = Sha256::new();
    let (mut blocks, mut redirects) = (0, 0);
    let input = BufReader::new(fs::File::open(env::var("RESA_CORPUS")?)?);
    let before = counters()?;
    for line in input.lines() {
        let line = line?;
        let mut f = line.split('\t');
        let (method, url, dest, user, referer) = (
            f.next().unwrap(),
            f.next().unwrap(),
            f.next().unwrap(),
            f.next().unwrap(),
            f.next().unwrap(),
        );
        hash.update(format!("{method} {url} {dest} {user} {referer}\n"));
        let now = Instant::now();
        let req = Request {
            url,
            method,
            kind: destination(dest),
            source: referer
                .split("://")
                .nth(1)
                .unwrap_or("")
                .split('/')
                .next()
                .unwrap(),
            activated: user == "?1",
            third: None,
            response: None,
        };
        let result = engine.decide(&req);
        times.push(now.elapsed().as_nanos() as u64);
        blocks += result.blocked as usize;
        redirects += (!result.redirect.is_empty()) as usize;
        writeln!(output, "{} {}", result.blocked, result.redirect)?;
    }
    output.flush()?;
    let after = counters()?;
    std::hint::black_box(&engine);
    ensure!(times.len() == 100000);
    times.sort_unstable();
    let pct = |p: usize| times[p * 1000 - 1] as f64 / 1e3;
    let v = json!({
        "input_sha256": format!("{:x}",hash.finalize()),
        "requests": times.len(),
        "blocks": blocks,
        "redirects": redirects,
        "load_ms": load,
        "cpu_seconds": after.0-before.0,
        "loaded_mib": before.1,
        "end_mib": after.1,
        "peak_mib": after.2,
        "mean_us": times.iter().sum::<u64>()as f64/1e8,
        "p50_us": pct(50),
        "p95_us": pct(95),
        "p99_us": pct(99),
    });
    fs::write(env::var("MATCH_METRICS")?, v.to_string())?;
    println!("{v}");
    Ok(())
}
