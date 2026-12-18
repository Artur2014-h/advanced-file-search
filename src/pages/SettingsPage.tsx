import { useEffect, useState } from "react";
import type { AppSettings } from "../types";
import { useI18n } from "../i18n";
import { SettingsRow } from "../components/SettingsRow";
import { Toggle } from "../components/Toggle";
import { localizeError } from "../lib/errors";

export function SettingsPage({ settings, onSave, busy }: {
  settings: AppSettings;
  onSave: (s: AppSettings) => Promise<AppSettings>;
  busy: boolean;
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<AppSettings>(structuredClone(settings));
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    setDraft(structuredClone(settings));
  }, [settings]);

  function update<K extends keyof AppSettings>(section: K, patch: Partial<AppSettings[K]>) {
    setDraft(prev => ({ ...prev, [section]: { ...(prev as any)[section], ...patch } }));
  }

  // Theme and language must apply immediately, not only after pressing "Save".
  async function applyImmediately(next: AppSettings) {
    setDraft(next);
    setMsg(null); setErr(null);
    try {
      await onSave(next);
    } catch (e: any) {
      setDraft(structuredClone(settings));
      setErr(String(e?.message || e));
    }
  }

  async function save() {
    setMsg(null); setErr(null);
    try {
      const normalized: AppSettings = {
        ...draft,
        indexing: {
          ...draft.indexing,
          excludedExtensions: normalizeList(
            Array.isArray(draft.indexing.excludedExtensions)
              ? draft.indexing.excludedExtensions.join(",")
              : String(draft.indexing.excludedExtensions)
          ),
        },
      };
      await onSave(normalized);
      setDraft(normalized);
      setMsg(t("settings.saved"));
      setTimeout(() => setMsg(null), 2000);
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  function resetDefaults() {
    const watched = draft.indexing.watchedFolders;
    const fresh: AppSettings = {
      general: { minimizeToTray: true, runOnStartup: false, showNotifications: true },
      search: { maxResults: 500, snippetLength: 220, defaultMode: "instant", showPreviews: true },
      indexing: {
        watchedFolders: watched,
        excludedFolders: ["C:\\Windows", "C:\\$Recycle.Bin", "C:\\System Volume Information", "C:\\Program Files\\WindowsApps"],
        excludedExtensions: ["exe", "dll", "sys", "bin", "iso"],
        autoIndexEnabled: true,
        indexOnStartup: true,
        maxFileSizeMb: 50,
        parseArchives: false,
      },
      ocr: { enabled: false, languages: "eng+rus", tesseractPath: "", maxImageSizeMb: 20, ocrPdfs: true },
      appearance: { theme: "system", accentColor: "#0078D4", compactMode: false, language: "system" },
      performance: {
        maxThreads: Math.max(2, Math.min(8, navigator.hardwareConcurrency || 4)),
        indexingThrottleMs: 15,
        maxTextChars: 2_000_000,
      },
    };
    setDraft(fresh);
  }

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <h1 className="page-title">{t("settings.title")}</h1>
          <p className="page-subtitle">{t("settings.subtitle")}</p>
        </div>
        <div className="page-actions">
          <button className="btn" type="button" onClick={resetDefaults}>{t("settings.reset")}</button>
          <button className="btn primary" type="button" onClick={() => void save()} disabled={busy}>{t("settings.save")}</button>
        </div>
      </div>

      {msg && <div className="panel" style={{ padding: "10px 14px", color: "var(--success)" }}>{msg}</div>}
      {err && <div className="panel" style={{ padding: "10px 14px", color: "var(--danger)" }}>{localizeError(err, t)}</div>}

      <div className="settings-layout">
        <section className="settings-section">
          <div className="settings-section-header">{t("settings.general")}</div>
          <SettingsRow label={t("settings.language")} desc={t("settings.languageHint")}>
            <select
              value={draft.appearance.language}
              onChange={e => void applyImmediately({
                ...draft,
                appearance: { ...draft.appearance, language: e.target.value as AppSettings["appearance"]["language"] },
              })}
            >
              <option value="system">{t("settings.language.system")}</option>
              <option value="ru">{t("settings.language.ru")}</option>
              <option value="en">{t("settings.language.en")}</option>
            </select>
          </SettingsRow>
          <SettingsRow label={t("settings.minimizeToTray")}>
            <Toggle checked={draft.general.minimizeToTray} onChange={v => update("general", { minimizeToTray: v })} />
          </SettingsRow>
          <SettingsRow label={t("settings.runOnStartup")} desc={t("settings.autostartHint")}>
            <Toggle checked={draft.general.runOnStartup} onChange={v => update("general", { runOnStartup: v })} />
          </SettingsRow>
          <SettingsRow label={t("settings.showNotifications")}>
            <Toggle checked={draft.general.showNotifications} onChange={v => update("general", { showNotifications: v })} />
          </SettingsRow>
        </section>

        <section className="settings-section">
          <div className="settings-section-header">{t("settings.search")}</div>
          <SettingsRow label={t("settings.defaultMode")}>
            <select value={draft.search.defaultMode} onChange={e => update("search", { defaultMode: e.target.value as AppSettings["search"]["defaultMode"] })}>
              <option value="instant">{t("search.mode.instant")}</option>
              <option value="live">{t("search.mode.live")}</option>
            </select>
          </SettingsRow>
          <SettingsRow label={t("settings.maxResults")}>
            <input type="number" min={50} max={50000} value={draft.search.maxResults} onChange={e => update("search", { maxResults: Number(e.target.value || 500) })} />
          </SettingsRow>
          <SettingsRow label={t("settings.showPreviews")}>
            <Toggle checked={draft.search.showPreviews} onChange={v => update("search", { showPreviews: v })} />
          </SettingsRow>
        </section>

        <section className="settings-section">
          <div className="settings-section-header">{t("settings.ocr")}</div>
          <SettingsRow label={t("settings.ocrEnabled")}>
            <Toggle checked={draft.ocr.enabled} onChange={v => update("ocr", { enabled: v })} />
          </SettingsRow>
          <SettingsRow label={t("settings.ocrLanguages")} desc={t("settings.ocrLanguagesHint")}>
            <input type="text" value={draft.ocr.languages} onChange={e => update("ocr", { languages: e.target.value })} />
          </SettingsRow>
          <SettingsRow label={t("settings.ocrPath")} desc={t("settings.ocrPathHint")}>
            <input type="text" value={draft.ocr.tesseractPath || ""} onChange={e => update("ocr", { tesseractPath: e.target.value })} />
          </SettingsRow>
          <SettingsRow label={t("settings.ocrMaxSize")}>
            <input type="number" min={1} max={200} value={draft.ocr.maxImageSizeMb} onChange={e => update("ocr", { maxImageSizeMb: Number(e.target.value || 20) })} />
          </SettingsRow>
          <SettingsRow label={t("settings.ocrPdf")}>
            <Toggle checked={draft.ocr.ocrPdfs} onChange={v => update("ocr", { ocrPdfs: v })} />
          </SettingsRow>
        </section>

        <section className="settings-section">
          <div className="settings-section-header">{t("settings.appearance")}</div>
          <SettingsRow label={t("settings.theme")}>
            <select
              value={draft.appearance.theme}
              onChange={e => void applyImmediately({
                ...draft,
                appearance: { ...draft.appearance, theme: e.target.value as AppSettings["appearance"]["theme"] },
              })}
            >
              <option value="system">{t("settings.theme.system")}</option>
              <option value="light">{t("settings.theme.light")}</option>
              <option value="dark">{t("settings.theme.dark")}</option>
            </select>
          </SettingsRow>
          <SettingsRow label={t("settings.accentColor")}>
            <input type="text" value={draft.appearance.accentColor} onChange={e => update("appearance", { accentColor: e.target.value })} />
          </SettingsRow>
        </section>

        <section className="settings-section">
          <div className="settings-section-header">{t("settings.performance")}</div>
          <SettingsRow label={t("settings.threads")}>
            <input type="number" min={1} max={32} value={draft.performance.maxThreads} onChange={e => update("performance", { maxThreads: Number(e.target.value || 2) })} />
          </SettingsRow>
          <SettingsRow label={t("settings.throttle")}>
            <input type="number" min={0} max={5000} value={draft.performance.indexingThrottleMs} onChange={e => update("performance", { indexingThrottleMs: Number(e.target.value || 0) })} />
          </SettingsRow>
          <SettingsRow label={t("settings.maxTextChars")}>
            <input type="number" min={10000} max={20000000} value={draft.performance.maxTextChars} onChange={e => update("performance", { maxTextChars: Number(e.target.value || 2_000_000) })} />
          </SettingsRow>
        </section>
      </div>
    </div>
  );
}

function normalizeList(s: string): string[] {
  return s.split(",").map(x => x.trim().replace(/^\./, "").toLowerCase()).filter(Boolean);
}
