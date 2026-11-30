import { useEffect, useState } from "react";
import { ExternalLink, X } from "lucide-react";
import { api, errorText, type AppState } from "../api";

interface Props {
  /** Set when signing an existing account in again. */
  reloginId: string | null;
  onDone: (s: AppState) => void;
  onClose: () => void;
}

type Step = "paste" | "consent";

export default function LoginModal(p: Props) {
  const [step, setStep] = useState<Step>("paste");
  const [link, setLink] = useState("");
  const [consentLink, setConsentLink] = useState("");
  const [error, setError] = useState<string | null>(null);

  const open = () => {
    setError(null);
    setStep("paste");
    setLink("");
    api.browserLoginStart(p.reloginId).catch((e) => setError(errorText(e)));
  };

  useEffect(open, []); // open the browser as soon as the dialog appears

  const submit = async () => {
    if (!link.trim()) return;
    setError(null);
    setStep("consent");
    try {
      const s = await api.browserLoginFinish(link);
      p.onDone(s);
    } catch (e) {
      setError(errorText(e));
      setStep("paste");
    }
  };

  const submitConsent = () => {
    if (consentLink.trim()) api.submitConsentLink(consentLink).catch((e) => setError(errorText(e)));
  };

  const close = () => {
    api.browserLoginCancel();
    p.onClose();
  };

  return (
    <div className="modal-backdrop">
      <div className="modal login-modal">
        <div className="modal-head">
          <h3>{p.reloginId ? "Sign in again" : "Add Jagex account"}</h3>
          <button className="icon-btn" onClick={close}><X size={16} /></button>
        </div>

        {step === "paste" && (
          <>
            <ol className="steps">
              <li>The Jagex login has opened in your browser. Sign in there (including 2FA).</li>
              <li>
                Your browser may ask to <b>"Open Jagex Launcher"</b>. Click <b>Cancel</b>.
              </li>
              <li>
                Copy the address from the browser's address bar (it starts with
                <span className="mono"> https://secure.runescape.com/…</span>) and paste it below.
              </li>
            </ol>
            <input
              className="link-input mono"
              autoFocus
              placeholder="Paste the link here (Ctrl+V)"
              value={link}
              onChange={(e) => setLink(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && submit()}
            />
            {error && <p className="error-text">{error}</p>}
            <div className="modal-actions">
              <button className="btn ghost" onClick={open}><ExternalLink size={14} /> Open login page again</button>
              <button className="btn primary" disabled={!link.trim()} onClick={submit}>Continue</button>
            </div>
          </>
        )}

        {step === "consent" && (
          <>
            <div className="waiting">
              <div className="spinner" />
              <p>
                A second Jagex page has opened in your browser. If it asks, click <b>Allow</b>. Shahid Raza Official carries on
                automatically when that tab says <b>"Signed in!"</b>.
              </p>
            </div>
            <details className="fallback">
              <summary>Tab shows an error page instead?</summary>
              <p className="muted">Copy that tab's address (it starts with <span className="mono">http://localhost</span>) and paste it here:</p>
              <div className="row">
                <input
                  className="link-input mono"
                  placeholder="http://localhost/#…"
                  value={consentLink}
                  onChange={(e) => setConsentLink(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && submitConsent()}
                />
                <button className="btn primary" disabled={!consentLink.trim()} onClick={submitConsent}>Send</button>
              </div>
            </details>
            {error && <p className="error-text">{error}</p>}
          </>
        )}
      </div>
    </div>
  );
}
