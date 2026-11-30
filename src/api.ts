import { invoke } from "@tauri-apps/api/core";

export interface Character {
  accountId: string;
  displayName: string | null;
  isMember: boolean | null;
}

export interface Account {
  id: string;
  label: string;
  characters: Character[];
  needsLogin: boolean;
  lastOk: number;
}

export interface ClientInfo {
  key: string;
  name: string;
  game: "rs3" | "osrs";
  path: string | null;
  installed: boolean;
  custom: boolean;
}

export interface Settings {
  clientPaths: Record<string, string>;
  selectedClient: string;
  selectedCharacter: string | null;
  theme: "dark" | "light";
  discordWebhook: string | null;
  reportsEnabled: boolean;
  reportWindows: ReportWindow[];
  workerName: string;
  autostart: boolean;
}

export interface ReportWindow {
  start: string;
  end: string;
  worker: string;
}

export interface AppState {
  accounts: Account[];
  settings: Settings;
  clients: ClientInfo[];
}

export interface HiscoreSkill {
  id: number;
  name: string;
  rank: number;
  level: number;
  xp: number;
}
export interface HiscoreActivity {
  id: number;
  name: string;
  rank: number;
  score: number;
}
export interface Hiscores {
  name: string;
  skills: HiscoreSkill[];
  activities: HiscoreActivity[];
}

export const api = {
  getState: () => invoke<AppState>("get_state"),
  browserLoginStart: (reloginId: string | null) => invoke<void>("browser_login_start", { reloginId }),
  browserLoginFinish: (link: string) => invoke<AppState>("browser_login_finish", { link }),
  submitConsentLink: (link: string) => invoke<void>("submit_consent_link", { link }),
  browserLoginCancel: () => invoke<void>("browser_login_cancel"),
  removeAccount: (id: string) => invoke<AppState>("remove_account", { id }),
  renameAccount: (id: string, label: string) => invoke<AppState>("rename_account", { id, label }),
  checkAccount: (id: string) => invoke<AppState>("check_account", { id }),
  launch: (accountId: string, characterId: string, client: string) =>
    invoke<AppState>("launch", { accountId, characterId, client }),
  setClientPath: (key: string, path: string | null) => invoke<AppState>("set_client_path", { key, path }),
  setSelection: (sel: { client?: string; character?: string; theme?: string }) =>
    invoke<void>("set_selection", {
      client: sel.client ?? null,
      character: sel.character ?? null,
      theme: sel.theme ?? null,
    }),
  setReports: (webhook: string | null, enabled: boolean, windows: ReportWindow[], workerName: string) =>
    invoke<AppState>("set_reports", { webhook, enabled, windows, workerName }),
  setAutostart: (on: boolean) => invoke<AppState>("set_autostart", { on }),
  sendReportNow: () => invoke<string>("send_report_now"),
  getHiscores: (name: string) => invoke<Hiscores>("get_hiscores", { name }),
  getGains: (name: string) => invoke<any>("get_gains", { name }),
};

export function errorText(e: unknown): string {
  const s = typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
  if (s === "NEEDS_LOGIN") return "This account's login expired. Click the account and choose Sign in again.";
  return s;
}
