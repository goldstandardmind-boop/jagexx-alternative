import { useEffect, useState } from "react";
import { RefreshCw, UserRound } from "lucide-react";
import { api, errorText, type Account, type Character, type Hiscores } from "../api";
import { combatLevel, fmtNum, fmtXp, SkillIcon } from "../skills";

interface Gain {
  name: string;
  xp: number;
}

/** Non-boss hiscore entries, so the boss list shows only bosses. */
const NOT_BOSSES = /league|bounty|clue|last man|soul wars|rifts|colosseum glory|deadman|pvp arena|collections/i;

export default function Dashboard({ selected }: { selected: { account: Account; character: Character } | null }) {
  const name = selected?.character.displayName ?? null;
  const [hs, setHs] = useState<Hiscores | null>(null);
  const [hsError, setHsError] = useState<string | null>(null);
  const [gains, setGains] = useState<Gain[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [reload, setReload] = useState(0);

  useEffect(() => {
    setHs(null);
    setHsError(null);
    setGains(null);
    if (!name) return;
    let live = true;
    setLoading(true);
    api.getHiscores(name)
      .then((h) => live && setHs(h))
      .catch((e) => live && setHsError(errorText(e)))
      .finally(() => live && setLoading(false));
    api.getGains(name)
      .then((g) => {
        if (!live) return;
        const skills = g?.data?.skills ?? {};
        const list: Gain[] = Object.entries<any>(skills)
          .filter(([k]) => k !== "overall")
          .map(([k, v]) => ({ name: k[0].toUpperCase() + k.slice(1), xp: v?.experience?.gained ?? 0 }))
          .filter((x) => x.xp > 0)
          .sort((a, b) => b.xp - a.xp)
          .slice(0, 6);
        setGains(list);
      })
      .catch(() => live && setGains([]));
    return () => {
      live = false;
    };
  }, [name, reload]);

  if (!selected) {
    return (
      <section className="dashboard">
        <div className="panel welcome">
          <h1>Welcome to Shahid Raza Official</h1>
          <p>Add a Jagex account on the left. Your characters show up here with their stats, and you can launch any of them in one click.</p>
        </div>
      </section>
    );
  }

  const skills = hs?.skills.filter((s) => s.name !== "Overall") ?? [];
  const overall = hs?.skills.find((s) => s.name === "Overall");
  const ranked = skills.filter((s) => s.xp >= 0);
  const lowest = ranked.length ? ranked.reduce((a, b) => (b.xp < a.xp ? b : a)) : null;
  const highest = ranked.length ? ranked.reduce((a, b) => (b.xp > a.xp ? b : a)) : null;
  const acts = hs?.activities ?? [];
  const clues = acts.find((a) => /clue scrolls \(all\)/i.test(a.name));
  const bosses = acts.filter((a) => a.score > 0 && !NOT_BOSSES.test(a.name)).sort((a, b) => b.score - a.score);
  const bossKc = bosses.reduce((n, b) => n + b.score, 0);

  return (
    <section className="dashboard">
      <div className="profile">
        <div className="profile-avatar"><UserRound size={40} strokeWidth={1.5} /></div>
        <div>
          <div className="profile-name">{name ?? "Unnamed character"}</div>
          <div className="muted">{selected.account.label}{selected.character.isMember ? " · Member" : ""}</div>
        </div>
        <button className="icon-btn refresh" title="Reload stats" onClick={() => setReload((n) => n + 1)}>
          <RefreshCw size={15} className={loading ? "spin" : ""} />
        </button>
      </div>

      {hsError && <div className="panel notice">{hsError}</div>}

      <div className="grid-top">
        <div className="panel metrics">
          <h2 className="panel-title">Metrics</h2>
          <div className="metric-grid">
            <Metric label="Overall Rank" value={overall ? fmtNum(overall.rank) : "–"} />
            <Metric label="Combat Level" value={hs ? String(combatLevel(hs.skills)) : "–"} />
            <Metric label="Total Level" value={overall ? fmtNum(overall.level) : "–"} />
            <Metric label="Lowest Skill" value={lowest ? `${lowest.level} (${fmtXp(lowest.xp)})` : "–"} icon={lowest?.name} />
            <Metric label="Highest Skill" value={highest ? `${highest.level} (${fmtXp(highest.xp)})` : "–"} icon={highest?.name} />
            <Metric label="Total XP" value={overall ? fmtXp(overall.xp) : "–"} />
            <Metric label="Clue Scrolls" value={clues && clues.score > 0 ? fmtNum(clues.score) : "–"} />
            <Metric label="Boss Kills" value={hs ? fmtNum(bossKc) : "–"} />
            <Metric label="Bosses Ranked" value={hs ? String(bosses.length) : "–"} />
          </div>
        </div>

        <div className="panel bosses">
          <h2 className="panel-title">Top Bosses</h2>
          {bosses.length === 0 ? (
            <p className="muted pad">{hs ? "No ranked boss kills yet." : "–"}</p>
          ) : (
            <ul className="boss-list">
              {bosses.slice(0, 7).map((b) => (
                <li key={b.id}>
                  <span>{b.name}</span>
                  <span className="mono">{fmtNum(b.score)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <div className="grid-bottom">
        <div className="panel activity">
          <h2 className="panel-title">Gains · Last 7 Days</h2>
          {gains === null ? (
            <p className="muted pad">Loading…</p>
          ) : gains.length === 0 ? (
            <p className="muted pad">No tracked gains this week. Gains come from Wise Old Man; update the player there to start tracking.</p>
          ) : (
            <ul className="gain-list">
              {gains.map((g) => (
                <li key={g.name}>
                  <SkillIcon name={g.name} size={16} />
                  <span>{g.name}</span>
                  <span className="mono accent">+{fmtXp(g.xp)} XP</span>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="panel skills">
          <div className="panel-title-row">
            <h2 className="panel-title">Skill Summary</h2>
            {overall && <span className="muted small">Total Level: {fmtNum(overall.level)} · Total XP: {fmtXp(overall.xp)}</span>}
          </div>
          <div className="skill-grid">
            {skills.map((s) => (
              <div key={s.id} className="skill" title={`${s.name}: ${fmtNum(s.xp)} XP, rank ${fmtNum(s.rank)}`}>
                <SkillIcon name={s.name} />
                <div>
                  <div className={`lvl ${s.level >= 99 ? "max" : ""}`}>{s.level < 1 ? 1 : s.level}</div>
                  <div className="xp">{fmtXp(s.xp)}</div>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}

function Metric({ label, value, icon }: { label: string; value: string; icon?: string }) {
  return (
    <div className="metric">
      <span className="metric-label">{label}</span>
      <span className="metric-value">{value}</span>
      {icon && <span className="metric-icon"><SkillIcon name={icon} size={20} /></span>}
    </div>
  );
}
