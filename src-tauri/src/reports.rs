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

pub struct SkillGain {
    pub name: String,
    pub xp: i64,
    pub from: i64,
    pub to: i64,
}

pub struct Gain {
    pub name: String,
    pub total_xp: i64,
    pub levels: i64,
    pub skills: Vec<SkillGain>,
    pub total_level: (i64, i64),
    /// When tracking for this window really began (first snapshot).
    pub from_ts: i64,
    pub end_ts: i64,
    /// True when the first snapshot is well after the window start (the app was off).
    pub late: bool,
    pub missing: bool,
}

impl Gain {
    pub fn missing(name: &str) -> Gain {
        Gain { name: name.into(), total_xp: 0, levels: 0, skills: vec![], total_level: (0, 0), from_ts: 0, end_ts: 0, late: false, missing: true }
    }
    fn hours(&self) -> f64 {
        ((self.end_ts - self.from_ts) as f64 / 3600.0).max(0.0)
    }
}

pub fn compute(hist: &History, name: &str, start_ts: i64, end: &Snap) -> Gain {
    let Some(first) = hist.at_or_after(name, start_ts).filter(|s| s.ts <= end.ts) else {
        return Gain::missing(name);
    };
    let before: HashMap<&str, (i64, i64)> = first.skills.iter().map(|(n, x, l)| (n.as_str(), (*x, *l))).collect();
    let mut g = Gain {
        name: name.into(),
        total_xp: 0,
        levels: 0,
        skills: vec![],
        total_level: (0, 0),
        from_ts: first.ts,
        end_ts: end.ts,
        late: first.ts > start_ts + 10 * 60,
        missing: false,
    };
    for (n, xp, lvl) in &end.skills {
        let Some(&(bx, bl)) = before.get(n.as_str()) else { continue };
        if n == "Overall" {
            g.total_xp = (xp - bx.max(0)).max(0);
            g.total_level = (bl, *lvl);
            continue;
        }
        let gained = xp - bx.max(0);
        if bx >= 0 && gained > 0 {
            g.skills.push(SkillGain { name: n.clone(), xp: gained, from: bl.max(1), to: *lvl });
        }
        if bl > 0 && *lvl > bl {
            g.levels += lvl - bl;
        }
    }
    g.skills.sort_by(|a, b| b.xp.cmp(&a.xp));
    g
}

fn fmt_xp(n: i64) -> String {
    let f = n as f64;
    if f >= 1e6 {
        format!("{:.2}M", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.1}K", f / 1e3)
    } else {
        n.to_string()
    }
}

fn fmt_int(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn fmt_time(ts: i64) -> String {
    Local.timestamp_opt(ts, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default()
}

const GOLD: u32 = 0xF5B544;
const GREEN: u32 = 0x3CCF6E;
const GREY: u32 = 0x5C6370;
const RED: u32 = 0xE05555;
/// Stay under Discord's 6000-character / 10-embed limits per message.
const MAX_CHARS_PER_MESSAGE: usize = 5200;
const SKILL_ROWS: usize = 8;

fn character_embed(g: &Gain) -> serde_json::Value {
    let url = format!(
        "https://secure.runescape.com/m=hiscore_oldschool/hiscorepersonal?user1={}",
        url::form_urlencoded::byte_serialize(g.name.as_bytes()).collect::<String>()
    );
    if g.missing {
        return serde_json::json!({
            "title": format!("\u{2694}\u{FE0F}  {}", g.name),
            "url": url,
            "description": "\u{2753} No hiscore data for this shift yet.\nThe character may be unranked, or the app wasn't running when the shift started.",
            "color": RED,
        });
    }
    if g.total_xp == 0 {
        return serde_json::json!({
            "title": format!("\u{2694}\u{FE0F}  {}", g.name),
            "url": url,
            "description": "\u{1F634} No XP gained this shift.",
            "color": GREY,
        });
    }

    let per_hour = if g.hours() >= 0.25 { format!("  \u{b7}  \u{26A1} **{}**/hr", fmt_xp((g.total_xp as f64 / g.hours()) as i64)) } else { String::new() };
    let lv = if g.levels > 0 { format!("  \u{b7}  \u{1F199} **+{}** level{}", g.levels, if g.levels == 1 { "" } else { "s" }) } else { String::new() };
    let total_lvl = if g.total_level.1 > 0 {
        if g.total_level.1 > g.total_level.0 {
            format!("\nTotal level **{}** \u{2192} **{}**", fmt_int(g.total_level.0), fmt_int(g.total_level.1))
        } else {
            format!("\nTotal level **{}**", fmt_int(g.total_level.1))
        }
    } else {
        String::new()
    };

    // Aligned table in a code block: reads cleanly on desktop and phone.
    let mut table = String::from("```\nSkill          Gained    Level\n");
    for s in g.skills.iter().take(SKILL_ROWS) {
        let level = if s.to > s.from { format!("{} \u{25B8} {}", s.from, s.to) } else { s.to.to_string() };
        table.push_str(&format!("{:<13} {:>8}    {}\n", s.name, format!("+{}", fmt_xp(s.xp)), level));
    }
    if g.skills.len() > SKILL_ROWS {
        let rest: i64 = g.skills.iter().skip(SKILL_ROWS).map(|s| s.xp).sum();
        table.push_str(&format!("{:<13} {:>8}\n", format!("+{} more", g.skills.len() - SKILL_ROWS), format!("+{}", fmt_xp(rest))));
    }
    table.push_str("```");

    let late = if g.late { format!("\n\u{26A0}\u{FE0F} Tracked from **{}** (app was off at shift start)", fmt_time(g.from_ts)) } else { String::new() };

    serde_json::json!({
        "title": format!("\u{2694}\u{FE0F}  {}", g.name),
        "url": url,
        "description": format!("\u{2B50} **+{} XP**{per_hour}{lv}{total_lvl}{late}\n{table}", fmt_xp(g.total_xp)),
        "color": GREEN,
    })
}

/// Posts the report: a summary card, then one card per character.
/// Split over several messages when there are many characters.
#[allow(clippy::too_many_arguments)]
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
    let grand: i64 = gains.iter().map(|g| g.total_xp).sum();
    let levels: i64 = gains.iter().map(|g| g.levels).sum();
    let active = gains.iter().filter(|g| g.total_xp > 0).count();
    let hours = ((end - start).num_minutes() as f64 / 60.0).max(0.0);
    let pc_label = if pc.trim().is_empty() { std::env::var("COMPUTERNAME").unwrap_or_default() } else { pc.trim().to_string() };
    let worker_label = if worker.trim().is_empty() { "\u{2014}".to_string() } else { format!("**{}**", worker.trim()) };

    let mut best = gains.iter().filter(|g| g.total_xp > 0).collect::<Vec<_>>();
    best.sort_by(|a, b| b.total_xp.cmp(&a.total_xp));
    let top_line = best
        .first()
        .map(|g| format!("\n\u{1F3C6} Top: **{}** with **+{} XP**", g.name, fmt_xp(g.total_xp)))
        .unwrap_or_default();

    let summary = serde_json::json!({
        "title": title,
        "description": format!(
            "\u{1F4C5} **{}**  \u{b7}  {} \u{2192} {}{top_line}",
            start.format("%A %d %B"),
            start.format("%H:%M"),
            end.format("%H:%M"),
        ),
        "color": if grand > 0 { GOLD } else { GREY },
        "fields": [
            { "name": "\u{1F477} Worker", "value": worker_label, "inline": true },
            { "name": "\u{1F5A5}\u{FE0F} PC", "value": if pc_label.is_empty() { "\u{2014}".to_string() } else { pc_label }, "inline": true },
            { "name": "\u{1F552} Shift", "value": format!("{:.1} h", hours), "inline": true },
            { "name": "\u{2B50} Total XP", "value": format!("**+{}**", fmt_xp(grand)), "inline": true },
            { "name": "\u{26A1} XP / hour", "value": if hours > 0.0 { fmt_xp((grand as f64 / hours) as i64) } else { "\u{2014}".into() }, "inline": true },
            { "name": "\u{1F199} Levels", "value": format!("+{levels}"), "inline": true },
            { "name": "\u{1F465} Characters", "value": format!("{active} active of {}", gains.len()), "inline": true },
        ],
    });

    // Characters with XP first, biggest gain on top.
    let mut ordered: Vec<&Gain> = gains.iter().collect();
    ordered.sort_by(|a, b| b.total_xp.cmp(&a.total_xp).then(a.missing.cmp(&b.missing)));
    let mut embeds = vec![summary];
    embeds.extend(ordered.iter().map(|g| character_embed(g)));

    // Pack embeds into messages within Discord's limits.
    let mut messages: Vec<Vec<serde_json::Value>> = vec![vec![]];
    let mut size = 0;
    for e in embeds {
        let len = e.to_string().len();
        let cur = messages.last_mut().unwrap();
        if !cur.is_empty() && (cur.len() >= 10 || size + len > MAX_CHARS_PER_MESSAGE) {
            messages.push(vec![]);
            size = 0;
        }
        size += len;
        messages.last_mut().unwrap().push(e);
    }
    if let Some(last) = messages.last_mut().and_then(|m| m.last_mut()) {
        last["footer"] = serde_json::json!({ "text": "Shahid Raza Official \u{b7} OSRS hiscores" });
        last["timestamp"] = serde_json::json!(end.to_rfc3339());
    }

    for embeds in messages {
        let body = serde_json::json!({ "username": "Shahid Raza Official", "embeds": embeds });
        let res = http.post(webhook).json(&body).send().await.map_err(|e| format!("Couldn't reach Discord: {e}"))?;
        if !res.status().is_success() {
            let code = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("Discord refused the message ({code}). Check the webhook link. {text}"));
        }
    }
    Ok(())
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
