import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Moon, Settings, Square, Sun, X } from "lucide-react";

export default function TitleBar(props: { theme: string; onToggleTheme: () => void; onSettings: () => void }) {
  const win = getCurrentWindow();
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <div className="logo">SR</div>
        <span data-tauri-drag-region>Shahid Raza Official</span>
      </div>
      <div className="title-actions">
        <button className="icon-btn" title="Toggle theme" onClick={props.onToggleTheme}>
          {props.theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
        </button>
        <button className="icon-btn" title="Settings" onClick={props.onSettings}>
          <Settings size={16} />
        </button>
        <span className="title-gap" />
        <button className="icon-btn" title="Minimize" onClick={() => win.minimize()}>
          <Minus size={16} />
        </button>
        <button className="icon-btn" title="Maximize" onClick={() => win.toggleMaximize()}>
          <Square size={13} />
        </button>
        <button className="icon-btn close" title="Close" onClick={() => win.close()}>
          <X size={16} />
        </button>
      </div>
    </header>
  );
}
