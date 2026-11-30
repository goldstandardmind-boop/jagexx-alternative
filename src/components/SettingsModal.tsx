import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, RotateCcw, X } from "lucide-react";
import type { AppState, ClientInfo, Settings } from "../api";
import DiscordReports from "./DiscordReports";

interface Props {
  clients: ClientInfo[];
  settings: Settings;
  onState: (s: AppState) => void;
  onClose: () => void;
  onSetPath: (key: string, path: string | null) => void;
}

export default function SettingsModal(p: Props) {
  const browse = async (c: ClientInfo) => {
    const file = await open({
      title: `Locate ${c.name}`,
      multiple: false,
      directory: false,
      filters: [{ name: "Program", extensions: ["exe"] }],
    });
    if (typeof file === "string") p.onSetPath(c.key, file);
  };

  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <h3>Settings</h3>
          <button className="icon-btn" onClick={p.onClose}><X size={16} /></button>
        </div>
        <h4>Game client locations</h4>
        <p className="muted">Shahid Raza Official looks in the usual install folders. Pick the .exe yourself if a client is somewhere else.</p>
        <div className="paths">
          {p.clients.map((c) => (
            <div key={c.key} className="path-row">
              <div className="path-text">
                <strong>{c.name}</strong>
                <span className={c.installed ? "mono" : "mono muted"}>{c.path ?? "Not found"}</span>
              </div>
              <button className="btn ghost" onClick={() => browse(c)}><FolderOpen size={14} /> Browse</button>
              {c.custom && (
                <button className="icon-btn" title="Use auto-detect" onClick={() => p.onSetPath(c.key, null)}>
                  <RotateCcw size={14} />
                </button>
              )}
            </div>
          ))}
        </div>
        <DiscordReports settings={p.settings} onState={p.onState} />
        <h4>Staying signed in</h4>
        <p className="muted">
          Your Jagex tokens are encrypted with your Windows login and stored only on this PC. While Shahid Raza Official is
          running it renews them every few hours, so you stay signed in. If it hasn't run for a long time, Jagex
          may ask you to sign in again.
        </p>
      </div>
    </div>
  );
}
