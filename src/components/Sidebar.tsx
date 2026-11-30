import { useEffect, useState } from "react";
import { AlertTriangle, LogIn, MoreHorizontal, Pencil, RefreshCw, Trash2, UserRound } from "lucide-react";
import type { Account } from "../api";
import type { Busy } from "../App";

interface Props {
  accounts: Account[];
  selectedId: string | null;
  busy: Busy;
  onSelect: (characterId: string) => void;
  onAdd: () => void;
  onRelogin: (id: string) => void;
  onCheck: (id: string) => void;
  onRename: (id: string, label: string) => void;
  onRemove: (id: string) => void;
}

export default function Sidebar(p: Props) {
  const [menu, setMenu] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);

  useEffect(() => {
    const close = () => setMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  return (
    <section className="panel sidebar">
      <h2 className="panel-title">Accounts &amp; Characters</h2>
      <div className="account-list">
        {p.accounts.length === 0 && (
          <div className="empty">
            <UserRound size={28} />
            <p>Add your Jagex accounts to launch any character without signing in every day.</p>
          </div>
        )}
        {p.accounts.map((a) => {
          const checking = p.busy === `checking:${a.id}`;
          const relogging = p.busy === `relogin:${a.id}`;
          return (
            <div key={a.id} className="account">
              <div className="account-head">
                {editing === a.id ? (
                  <input
                    className="rename"
                    autoFocus
                    defaultValue={a.label}
                    onBlur={(e) => {
                      setEditing(null);
                      if (e.target.value.trim() && e.target.value !== a.label) p.onRename(a.id, e.target.value);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                      if (e.key === "Escape") setEditing(null);
                    }}
                  />
                ) : (
                  <span className="account-label" title={a.label}>{a.label}</span>
                )}
                {a.needsLogin && <AlertTriangle size={14} className="warn-icon" />}
                <button
                  className="icon-btn small"
                  onClick={(e) => {
                    e.stopPropagation();
                    setMenu(menu === a.id ? null : a.id);
                  }}
                >
                  <MoreHorizontal size={15} />
                </button>
                {menu === a.id && (
                  <div className="menu" onClick={(e) => e.stopPropagation()}>
                    <button onClick={() => { setMenu(null); p.onRelogin(a.id); }}><LogIn size={14} /> Sign in again</button>
                    <button onClick={() => { setMenu(null); p.onCheck(a.id); }}><RefreshCw size={14} /> Check session</button>
                    <button onClick={() => { setMenu(null); setEditing(a.id); }}><Pencil size={14} /> Rename</button>
                    <button className="danger" onClick={() => { setMenu(null); setConfirmRemove(a.id); }}><Trash2 size={14} /> Remove</button>
                  </div>
                )}
              </div>

              {confirmRemove === a.id && (
                <div className="confirm">
                  <span>Remove this account from Shahid Raza Official?</span>
                  <button className="btn ghost" onClick={() => setConfirmRemove(null)}>Cancel</button>
                  <button className="btn danger" onClick={() => { setConfirmRemove(null); p.onRemove(a.id); }}>Remove</button>
                </div>
              )}

              {a.needsLogin && (
                <button className="relogin" disabled={relogging} onClick={() => p.onRelogin(a.id)}>
                  <LogIn size={14} /> {relogging ? "Waiting for sign-in…" : "Login expired, sign in again"}
                </button>
              )}

              {a.characters.length === 0 && !a.needsLogin && <div className="muted small-pad">No characters on this account</div>}

              {a.characters.map((c) => (
                <button
                  key={c.accountId}
                  className={`character ${p.selectedId === c.accountId ? "active" : ""}`}
                  onClick={() => p.onSelect(c.accountId)}
                >
                  <div className="avatar"><UserRound size={18} /></div>
                  <div className="char-text">
                    <span className="char-name">{c.displayName ?? "Unnamed character"}</span>
                    {c.isMember === true && <span className="member">Member</span>}
                    {c.isMember === false && <span className="free">Free-to-play</span>}
                  </div>
                  {checking && p.selectedId === c.accountId && <RefreshCw size={15} className="spin accent" />}
                </button>
              ))}
            </div>
          );
        })}
      </div>
      <button className="btn primary wide" disabled={p.busy === "adding"} onClick={p.onAdd}>
        {p.busy === "adding" ? "Waiting for sign-in…" : "+ Add Jagex Account"}
      </button>
    </section>
  );
}
