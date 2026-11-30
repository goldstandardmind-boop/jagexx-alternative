import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type AppState } from "./api";
import TitleBar from "./components/TitleBar";
import Sidebar from "./components/Sidebar";
import Dashboard from "./components/Dashboard";
import ClientPanel from "./components/ClientPanel";
import SettingsModal from "./components/SettingsModal";
import LoginModal from "./components/LoginModal";

export type Busy = null | "adding" | "launching" | `checking:${string}` | `relogin:${string}`;

export default function App() {
  const [state, setState] = useState<AppState | null>(null);
  const [busy, setBusy] = useState<Busy>(null);
  const [toast, setToast] = useState<{ kind: "error" | "ok"; text: string } | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  /** Open sign-in dialog: { id: null } adds a new account, { id } signs one in again. */
  const [login, setLogin] = useState<{ id: string | null } | null>(null);

  const refresh = useCallback(() => api.getState().then(setState).catch(() => {}), []);

  useEffect(() => {
    refresh();
    const un = listen("state-changed", refresh);
    const unErr = listen<string>("report-error", (e) => setToast({ kind: "error", text: `Discord report failed: ${e.payload}` }));
    return () => {
      un.then((f) => f());
      unErr.then((f) => f());
    };
  }, [refresh]);

  const theme = state?.settings.theme ?? "dark";
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.kind === "error" ? 8000 : 3500);
    return () => clearTimeout(t);
  }, [toast]);

  /** Runs a backend action, showing a spinner and any error. */
  const run = useCallback(async (b: Busy, fn: () => Promise<AppState | void>, okText?: string) => {
    setBusy(b);
    try {
      const s = await fn();
      if (s) setState(s);
      else await refresh();
      if (okText) setToast({ kind: "ok", text: okText });
    } catch (e) {
      setToast({ kind: "error", text: errorText(e) });
      await refresh();
    } finally {
      setBusy(null);
    }
  }, [refresh]);

  const selected = useMemo(() => {
    if (!state) return null;
    const id = state.settings.selectedCharacter;
    for (const a of state.accounts) {
      const c = a.characters.find((c) => c.accountId === id);
      if (c) return { account: a, character: c };
    }
    const a = state.accounts.find((a) => a.characters.length > 0);
    return a ? { account: a, character: a.characters[0] } : null;
  }, [state]);

  if (!state) return <div className="app loading">Loading…</div>;

  const selectCharacter = (id: string) => {
    setState({ ...state, settings: { ...state.settings, selectedCharacter: id } });
    api.setSelection({ character: id });
  };
  const selectClient = (key: string) => {
    setState({ ...state, settings: { ...state.settings, selectedClient: key } });
    api.setSelection({ client: key });
  };
  const toggleTheme = () => {
    const t = theme === "dark" ? "light" : "dark";
    setState({ ...state, settings: { ...state.settings, theme: t } });
    api.setSelection({ theme: t });
  };

  const play = () => {
    if (!selected) return;
    const client = state.clients.find((c) => c.key === state.settings.selectedClient);
    run("launching", () => api.launch(selected.account.id, selected.character.accountId, state.settings.selectedClient),
      `Launching ${client?.name ?? "game"} as ${selected.character.displayName ?? "character"}…`);
  };

  const anyNeedsLogin = state.accounts.some((a) => a.needsLogin);

  return (
    <div className="app">
      <TitleBar theme={theme} onToggleTheme={toggleTheme} onSettings={() => setShowSettings(true)} />
      <main className="layout">
        <Sidebar
          accounts={state.accounts}
          selectedId={selected?.character.accountId ?? null}
          busy={busy}
          onSelect={selectCharacter}
          onAdd={() => setLogin({ id: null })}
          onRelogin={(id) => setLogin({ id })}
          onCheck={(id) => run(`checking:${id}`, () => api.checkAccount(id), "Session is valid")}
          onRename={(id, label) => run(null, () => api.renameAccount(id, label))}
          onRemove={(id) => run(null, () => api.removeAccount(id), "Account removed")}
        />
        <Dashboard selected={selected} />
        <ClientPanel
          clients={state.clients}
          selectedClient={state.settings.selectedClient}
          onSelect={selectClient}
          onPlay={play}
          canPlay={!!selected && !selected.account.needsLogin}
          launching={busy === "launching"}
          onOpenSettings={() => setShowSettings(true)}
        />
      </main>
      <footer className="footer">
        <span>v0.1.0</span>
        <span className={`status ${anyNeedsLogin ? "warn" : ""}`}>
          <i />
          {state.accounts.length === 0
            ? "No accounts yet"
            : anyNeedsLogin
              ? "An account needs to sign in again"
              : "All accounts signed in"}
        </span>
        <span className="spacer" />
        <a onClick={() => openUrl("https://secure.runescape.com/m=news/archive?oldschool=1")}>OSRS News</a>
        <span className="sep">|</span>
        <a onClick={() => openUrl("https://wiseoldman.net")}>Wise Old Man</a>
      </footer>
      {toast && <div className={`toast ${toast.kind}`} onClick={() => setToast(null)}>{toast.text}</div>}
      {login && (
        <LoginModal
          reloginId={login.id}
          onClose={() => setLogin(null)}
          onDone={(s) => {
            setState(s);
            setLogin(null);
            setToast({ kind: "ok", text: login.id ? "Signed in again" : "Account added" });
          }}
        />
      )}
      {showSettings && (
        <SettingsModal
          clients={state.clients}
          settings={state.settings}
          onState={setState}
          onClose={() => setShowSettings(false)}
          onSetPath={(key, path) => run(null, () => api.setClientPath(key, path))}
        />
      )}
    </div>
  );
}
