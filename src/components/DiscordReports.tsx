import { useState } from "react";
import TimePicker12 from "./TimePicker12";
import { Plus, Send, Trash2 } from "lucide-react";
import { api, errorText, type AppState, type ReportWindow, type Settings } from "../api";

interface Props {
  settings: Settings;
  onState: (s: AppState) => void;
}

export default function DiscordReports({ settings, onState }: Props) {
  const [webhook, setWebhook] = useState(settings.discordWebhook ?? "");
  const [enabled, setEnabled] = useState(settings.reportsEnabled);
  const [windows, setWindows] = useState<ReportWindow[]>(settings.reportWindows.map((w) => ({ ...w, worker: w.worker ?? "" })));
  const [workerName, setWorkerName] = useState(settings.workerName ?? "");
  const [msg, setMsg] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const dirty =
    webhook !== (settings.discordWebhook ?? "") ||
    enabled !== settings.reportsEnabled ||
    workerName !== (settings.workerName ?? "") ||
    JSON.stringify(windows) !== JSON.stringify(settings.reportWindows);

  const save = async () => {
    setMsg(null);
    try {
      onState(await api.setReports(webhook || null, enabled, windows, workerName));
      setMsg({ kind: "ok", text: enabled ? "Saved. Reports will be posted when each window ends." : "Saved." });
    } catch (e) {
      setMsg({ kind: "error", text: errorText(e) });
    }
  };

  const sendNow = async () => {
    setMsg(null);
    setBusy(true);
    try {
      if (dirty) onState(await api.setReports(webhook || null, enabled, windows, workerName));
      setMsg({ kind: "ok", text: await api.sendReportNow() });
    } catch (e) {
      setMsg({ kind: "error", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  const setWin = (i: number, key: keyof ReportWindow, v: string) =>
    setWindows(windows.map((w, j) => (j === i ? { ...w, [key]: v } : w)));

  return (
    <div className="reports">
      <h4>Discord XP reports</h4>
      <p className="muted">
        Posts how much XP each of your characters gained in each time window to a Discord channel. In Discord:
        channel <b>Settings → Integrations → Webhooks → New Webhook → Copy Webhook URL</b>, then paste it here.
      </p>
      <input
        className="link-input mono"
        placeholder="https://discord.com/api/webhooks/…"
        value={webhook}
        onChange={(e) => setWebhook(e.target.value)}
      />

      <label className="field-label">PC / worker name</label>
      <input
        className="link-input"
        placeholder="e.g. PC-3 or Ali"
        value={workerName}
        onChange={(e) => setWorkerName(e.target.value)}
      />
      <p className="muted small">Shown on every report from this PC. Give each of your PCs a different name.</p>

      <div className="windows">
        {windows.map((w, i) => (
          <div key={i} className="window-row">
            <span className="muted">From</span>
            <TimePicker12 value={w.start} onChange={(v) => setWin(i, "start", v)} />
            <span className="muted">to</span>
            <TimePicker12 value={w.end} onChange={(v) => setWin(i, "end", v)} />
            <input
              className="worker-input"
              placeholder="Worker (optional)"
              value={w.worker}
              onChange={(e) => setWin(i, "worker", e.target.value)}
            />
            <button className="icon-btn" title="Remove" onClick={() => setWindows(windows.filter((_, j) => j !== i))}>
              <Trash2 size={14} />
            </button>
          </div>
        ))}
        <button className="btn ghost small-btn" onClick={() => setWindows([...windows, { start: "09:00", end: "17:00", worker: "" }])}>
          <Plus size={14} /> Add time window
        </button>
      </div>

      <label className="toggle">
        <input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} />
        <span>Send reports automatically when each window ends</span>
      </label>
      <p className="muted small">
        Shahid Raza Official must be running (it can be minimized). It checks your stats every 15 minutes, using the OSRS hiscores.
      </p>

      {msg && <p className={msg.kind === "error" ? "error-text" : "ok-text"}>{msg.text}</p>}
      <div className="modal-actions">
        <button className="btn ghost" disabled={busy || !webhook} onClick={sendNow}>
          <Send size={14} /> {busy ? "Sending…" : "Send now"}
        </button>
        <button className="btn primary" disabled={!dirty} onClick={save}>Save</button>
      </div>
    </div>
  );
}
