//! XP reports to Discord.
//!
//! Every 15 minutes (and at the start of each report window) Shahid Raza Official saves a
//! hiscores snapshot of every character. When a window ends (e.g. 17:00 for
//! 06:00-17:00) it compares a fresh snapshot with the one from the window's
//! start and posts the XP gained to the Discord webhook.

use crate::store::{now, ReportWindow};
use chrono::{DateTime, Duration as CDuration, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const SNAPSHOT_EVERY_SECS: i64 = 15 * 60;
const KEEP_SECS: i64 = 4 * 24 * 60 * 60;
/// Still send a report this long after the window ended (e.g. the PC was asleep).
pub const LATE_GRACE_SECS: i64 = 2 * 60 * 60;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snap {
    pub ts: i64,
    /// (skill name, xp, level). Includes "Overall".
    pub skills: Vec<(String, i64, i64)>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct History {
    pub by_name: HashMap<String, Vec<Snap>>,
    /// Window key -> end timestamp of the last report sent for it.
    pub last_sent: HashMap<String, i64>,
    pub last_snapshot: i64,
}

impl History {
    pub fn load(path: &Path) -> History {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Path) {
        if let Ok(b) = serde_json::to_vec(self) {
            let tmp: PathBuf = path.with_extension("tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
    fn prune(&mut self) {
        let cutoff = now() - KEEP_SECS;
        for v in self.by_name.values_mut() {
            v.retain(|s| s.ts >= cutoff);
        }
        self.by_name.retain(|_, v| !v.is_empty());
    }
    /// The first snapshot taken at or after `ts` (allowing a little slack before it).
    fn at_or_after(&self, name: &str, ts: i64) -> Option<&Snap> {
        self.by_name.get(name)?.iter().find(|s| s.ts >= ts - 5 * 60)
    }
}

pub fn window_key(w: &ReportWindow) -> String {
    format!("{}-{}", w.start, w.end)
}

fn parse_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

fn at(date: chrono::NaiveDate, t: NaiveTime) -> Option<DateTime<Local>> {
    Local.from_local_datetime(&date.and_time(t)).earliest()
}

/// Start and end of the most recently *finished* occurrence of the window.
pub fn last_finished(w: &ReportWindow, now: DateTime<Local>) -> Option<(DateTime<Local>, DateTime<Local>)> {
    let (st, et) = (parse_time(&w.start)?, parse_time(&w.end)?);
    let mut end = at(now.date_naive(), et)?;
    if end > now {
        end -= CDuration::days(1);
    }
    let mut start = at(end.date_naive(), st)?;
    if start >= end {
        start -= CDuration::days(1);
    }
    Some((start, end))
}

/// Start of the occurrence that is running right now, if `now` is inside the window.
pub fn current(w: &ReportWindow, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let (_, end) = last_finished(w, now)?;
    let st = parse_time(&w.start)?;
    let mut start = at(now.date_naive(), st)?;
    if start > now {
        start -= CDuration::days(1);
    }
    // Inside the window when its latest start is after the last finished end.
    (start >= end).then_some(start)
}

/// Fetches one hiscores snapshot. None if the character isn't on the hiscores.
pub async fn snapshot(http: &reqwest::Client, name: &str) -> Option<Snap> {
    let v = crate::stats::hiscores(http, name).await.ok()?;
    let skills = v
        .get("skills")?
        .as_array()?
        .iter()
        .filter_map(|s| {
            Some((
                s.get("name")?.as_str()?.to_string(),
                s.get("xp")?.as_i64()?,
                s.get("level")?.as_i64()?,
            ))
        })
        .collect::<Vec<_>>();
    (!skills.is_empty()).then(|| Snap { ts: now(), skills })
}

pub struct Gain {
    pub name: String,
    pub total_xp: i64,
    pub levels: i64,
    pub top: Vec<(String, i64)>,
    /// Set when the start snapshot is later than the window start (Shahid Raza Official wasn't running).
    pub since: Option<i64>,
    pub missing: bool,
}

pub fn compute(hist: &History, name: &str, start_ts: i64, end: &Snap) -> Gain {
    let Some(first) = hist.at_or_after(name, start_ts).filter(|s| s.ts <= end.ts) else {
        return Gain { name: name.into(), total_xp: 0, levels: 0, top: vec![], since: None, missing: true };
    };
    let before: HashMap<&str, (i64, i64)> = first.skills.iter().map(|(n, x, l)| (n.as_str(), (*x, *l))).collect();
    let mut total = 0;
    let mut levels = 0;
    let mut top = Vec::new();
    for (n, xp, lvl) in &end.skills {
        let Some((bx, bl)) = before.get(n.as_str()) else { continue };
        let gained = xp - bx.max(&0);
        if n == "Overall" {
            total = gained.max(0);
            continue;
        }
        if *bx >= 0 && gained > 0 {
            top.push((n.clone(), gained));
        }
        if *bl > 0 && lvl > bl {
            levels += lvl - bl;
        }
    }
    top.sort_by(|a, b| b.1.cmp(&a.1));
    let since = (first.ts > start_ts + 10 * 60).then_some(first.ts);
    Gain { name: name.into(), total_xp: total, levels, top, since, missing: false }
}

fn fmt_xp(n: i64) -> String {
    let f = n as f64;
    if f >= 1e6 {
        format!("{:.2}M", f / 1e6).replace(".00M", "M")
    } else if f >= 1e3 {
        format!("{:.1}K", f / 1e3).replace(".0K", "K")
    } else {
        n.to_string()
    }
}

fn fmt_time(ts: i64) -> String {
    Local.timestamp_opt(ts, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default()
}

/// Posts the report as a Discord embed.
pub async fn post_discord(
    http: &reqwest::Client,
    webhook: &str,
    title: &str,
    worker: &str,
    pc: &str,
    start: DateTime<Local>,
    end: DateTime<Local>,
    gains: &[Gain],
) -> Result<(), String> {
    let mut fields = Vec::new();
    let mut grand = 0;
    for g in gains {
        grand += g.total_xp;
        let value = if g.missing {
            "No stats yet (not on the hiscores, or Shahid Raza Official wasn't running).".to_string()
        } else if g.total_xp == 0 {
            "No XP gained".to_string()
        } else {
            let top = g.top.iter().take(5).map(|(n, x)| format!("{n} +{}", fmt_xp(*x))).collect::<Vec<_>>().join(" · ");
            let lv = if g.levels > 0 { format!(" · {} level{}", g.levels, if g.levels == 1 { "" } else { "s" }) } else { String::new() };
            let since = g.since.map(|t| format!("\n_since {} (Shahid Raza Official started late)_", fmt_time(t))).unwrap_or_default();
            format!("**+{} XP**{lv}\n{top}{since}", fmt_xp(g.total_xp))
        };
        fields.push(serde_json::json!({ "name": g.name, "value": value, "inline": false }));
    }
    let body = serde_json::json!({
        "username": "Shahid Raza Official",
        "embeds": [{
            "title": title,
            "description": format!(
                "{} {} – {}\nTotal: **+{} XP**",
                start.format("%a %d %b"),
                start.format("%H:%M"),
                end.format("%H:%M"),
                fmt_xp(grand)
            ),
            "author": { "name": who_line(worker, pc) },
            "color": 0xF5B544,
            "fields": fields.into_iter().take(25).collect::<Vec<_>>(),
            "footer": { "text": "Shahid Raza Official · OSRS hiscores" },
            "timestamp": end.to_rfc3339(),
        }]
    });
    let res = http.post(webhook).json(&body).send().await.map_err(|e| format!("Couldn't reach Discord: {e}"))?;
    if !res.status().is_success() {
        let code = res.status();
        let text = res.text().await.unwrap_or_default();
        return Err(format!("Discord refused the message ({code}). Check the webhook link. {text}"));
    }
    Ok(())
}

fn who_line(worker: &str, pc: &str) -> String {
    let pc_name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let pc_label = if pc.trim().is_empty() { pc_name.as_str() } else { pc.trim() };
    match (worker.trim(), pc_label) {
        ("", "") => "Worker: unknown".into(),
        ("", p) => format!("PC: {p}"),
        (w, p) if p.is_empty() || p.eq_ignore_ascii_case(w) => format!("Worker: {w}"),
        (w, p) => format!("Worker: {w}  \u{b7}  PC: {p}"),
    }
}

pub fn valid_webhook(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://discord.com/api/webhooks/")
        || u.starts_with("https://discordapp.com/api/webhooks/")
        || u.starts_with("https://ptb.discord.com/api/webhooks/")
        || u.starts_with("https://canary.discord.com/api/webhooks/")
}

pub fn due_snapshot(hist: &History, windows: &[ReportWindow], now: DateTime<Local>) -> bool {
    if now.timestamp() - hist.last_snapshot >= SNAPSHOT_EVERY_SECS {
        return true;
    }
    // Also snapshot right at each window start so the report starts exactly on time.
    let hm = now.format("%H:%M").to_string();
    windows.iter().any(|w| w.start.trim() == hm) && now.timestamp() - hist.last_snapshot >= 60
}

pub fn prune(hist: &mut History) {
    hist.prune();
}
