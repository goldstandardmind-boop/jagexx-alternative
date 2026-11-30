import { Check } from "lucide-react";
import type { ClientInfo } from "../api";

const BADGE: Record<string, string> = { rs3: "R3", osrs: "OS", runelite: "RL", hdos: "HD" };

interface Props {
  clients: ClientInfo[];
  selectedClient: string;
  onSelect: (key: string) => void;
  onPlay: () => void;
  canPlay: boolean;
  launching: boolean;
  onOpenSettings: () => void;
}

export default function ClientPanel(p: Props) {
  const current = p.clients.find((c) => c.key === p.selectedClient);
  return (
    <section className="panel clients">
      <h2 className="panel-title">Select Client</h2>
      <div className="client-list">
        {p.clients.map((c) => (
          <button
            key={c.key}
            className={`client ${c.key === p.selectedClient ? "active" : ""} ${c.installed ? "" : "missing"}`}
            onClick={() => p.onSelect(c.key)}
            title={c.path ?? "Not found. Set the location in Settings."}
          >
            <div className={`client-badge b-${c.key}`}>{BADGE[c.key]}</div>
            <div className="client-text">
              <span className="client-name">{c.name}</span>
              {c.installed ? <span className="ok">Installed</span> : <span className="muted">Not found</span>}
            </div>
            {c.key === p.selectedClient && <span className="check"><Check size={14} strokeWidth={3} /></span>}
          </button>
        ))}
      </div>
      {current && !current.installed && (
        <p className="hint">
          {current.name} wasn't found. <a onClick={p.onOpenSettings}>Set its location</a>
        </p>
      )}
      {current?.game === "rs3" && <p className="hint">RS3 needs an RS3 character on the selected account.</p>}
      <button className="btn primary play" disabled={!p.canPlay || p.launching || !current?.installed} onClick={p.onPlay}>
        {p.launching ? "Launching…" : "PLAY NOW"}
      </button>
    </section>
  );
}
