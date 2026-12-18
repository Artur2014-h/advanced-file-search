import { useEffect, useState } from "react";
import { api } from "../lib/tauri";
import type { AppSettings, IndexStats, IndexStatus } from "../types";
import { useI18n } from "../i18n";
import { Toggle } from "../components/Toggle";
import { SettingsRow } from "../components/SettingsRow";
import { localizeIndexMessage } from "../lib/statusMessage";
import { localizeError } from "../lib/errors";
import { formatBytes, formatDate } from "../lib/format";

const emptyStats: IndexStats = { totalIndexed: 0, pending: 0, errors: 0, lastIndexedAt: null, dbSizeBytes: 0, watchedFolders: [] };

export function IndexingPage({ settings, status, onSettingsChange }: {
  settings: AppSettings;
  status: IndexStatus;
  onSettingsChange: (s: AppSettings) => Promise<AppSettings>;
}) {
  const { t, lang } = useI18n();
  const [stats, setStats] = useState<IndexStats>(emptyStats);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [extDraft, setExtDraft] = useState((settings.indexing.excludedExtensions || []).join(", "));
  const [maxSizeDraft, setMaxSizeDraft] = useState(String(settings.indexing.maxFileSizeMb));

  const folders = settings.indexing.watchedFolders || [];
  const excludedFolders = settings.indexing.excludedFolders || [];
  const isRunning = status.state === "indexing" || status.state === "paused";

  useEffect(() => {
    setExtDraft((settings.indexing.excludedExtensions || []).join(", "));
  }, [settings.indexing.excludedExtensions]);

  useEffect(() => {
    setMaxSizeDraft(String(settings.indexing.maxFileSizeMb));
  }, [settings.indexing.maxFileSizeMb]);

  async function refresh() {
    try { setStats(await api.getIndexStats()); } catch { /* ignore refresh errors */ }
  }

  useEffect(() => {
    void refresh();
    const id = setInterval(refresh, 2500);
    return () => clearInterval(id);
  }, []);

  useEffect(() => { void refresh(); }, [status.state]);

  async function act(name: string, fn: () => Promise<unknown>) {
    setBusy(name);
    setErr(null);
    try {
      await fn();
      await refresh();
    } catch (e: any) {
      setErr(String(e?.message || e));
    } finally {
      setBusy(null);
    }
  }

  async function saveIndexing(patch: Partial<AppSettings["indexing"]>) {
    setErr(null);
    try {
      await onSettingsChange({ ...settings, indexing: { ...settings.indexing, ...patch } });
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  async function addFolder() {
    setErr(null);
    try {
      const picked = await api.pickFolders();
      if (!picked.length) return;
      const next = Array.from(new Set([...folders, ...picked]));
      await onSettingsChange({ ...settings, indexing: { ...settings.indexing, watchedFolders: next } });
      await refresh();
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  async function removeFolder(folder: string) {
    setErr(null);
    try {
      await onSettingsChange({
        ...settings,
        indexing: { ...settings.indexing, watchedFolders: folders.filter(f => f !== folder) },
      });
      await refresh();
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  async function addExcludedFolder() {
    setErr(null);
    try {
      const picked = await api.pickFolders();
      if (!picked.length) return;
      await saveIndexing({ excludedFolders: Array.from(new Set([...excludedFolders, ...picked])) });
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  function commitExcludedExtensions() {
    const list = extDraft
      .split(",")
      .map(x => x.trim().replace(/^\./, "").toLowerCase())
      .filter(Boolean);
    setExtDraft(list.join(", "));
    const current = settings.indexing.excludedExtensions || [];
    if (JSON.stringify(list) !== JSON.stringify(current)) {
      void saveIndexing({ excludedExtensions: list });
    }
  }

  function commitMaxFileSize() {
    const n = Math.max(1, Math.min(2048, Number(maxSizeDraft) || 50));
    setMaxSizeDraft(String(n));
    if (n !== settings.indexing.maxFileSizeMb) {
      void saveIndexing({ maxFileSizeMb: n });
    }
  }

  const stateLabel = (() => {
    const key = `indexing.state.${status.state}`;
    const translated = t(key);
    return translated === key ? status.state : translated;
  })();

  return (
    <div className="page page-scroll indexing-page">
      <div className="page-header">
        <div>
          <h1 className="page-title">{t("indexing.title")}</h1>
          <p className="page-subtitle">{t("indexing.subtitle")}</p>
        </div>
        <div className="page-actions indexing-actions">
          <button
            type="button"
            className="btn primary"
            onClick={() => void act("start", () => api.startIndexing(folders, false))}
            disabled={busy !== null || isRunning || folders.length === 0}
          >{t("indexing.start")}</button>
          <button
            type="button"
            className="btn"
            onClick={() => void act("rebuild", () => api.startIndexing(folders, true))}
            disabled={busy !== null || isRunning || folders.length === 0}
          >{t("indexing.rebuild")}</button>
          {status.state === "paused" ? (
            <button type="button" className="btn" onClick={() => void act("resume", () => api.resumeIndexing())} disabled={busy !== null}>{t("indexing.resume")}</button>
          ) : (
            <button type="button" className="btn" onClick={() => void act("pause", () => api.pauseIndexing())} disabled={busy !== null || status.state !== "indexing"}>{t("indexing.pause")}</button>
          )}
          <button
            type="button"
            className="btn"
            onClick={() => void act("stop", () => api.stopIndexing())}
            disabled={busy !== null || !isRunning}
          >{t("indexing.stop")}</button>
        </div>
      </div>

      {err && <div className="panel panel-message danger">{localizeError(err, t)}</div>}

      <div className="stats-grid">
        <div className="stat-card">
          <div className="stat-label">{t("indexing.indexedFiles")}</div>
          <div className="stat-value">{stats.totalIndexed}</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">{t("indexing.status")}</div>
          <div className="stat-value small">{stateLabel}</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">{t("indexing.errors")}</div>
          <div className="stat-value">{stats.errors || status.errors}</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">{t("indexing.dbSize")}</div>
          <div className="stat-value small">{formatBytes(stats.dbSizeBytes, t)}</div>
        </div>
      </div>

      <div className="indexing-columns">
        <section className="panel indexing-progress-panel">
          <div className="panel-header">
            <span>{t("indexing.progress")}</span>
            <span className="muted">{Math.round(status.progress || 0)}%</span>
          </div>
          <div className="panel-body">
            <div className="progress" style={{ marginBottom: 12 }}>
              <div className="progress-fill" style={{ width: `${Math.max(0, Math.min(100, status.progress || 0))}%` }} />
            </div>
            <div className="indexing-info-grid">
              <div className="muted">{t("indexing.processed")}</div><div>{status.processedFiles}</div>
              <div className="muted">{t("indexing.pending")}</div><div>{status.pendingFiles}</div>
              <div className="muted">{t("indexing.lastUpdate")}</div><div>{formatDate(status.lastUpdate, lang)}</div>
              <div className="muted">{t("indexing.currentPath")}</div>
              <div className="mono indexing-current-path" title={status.currentPath || ""}>{status.currentPath || "—"}</div>
              <div className="muted">{t("indexing.status")}</div>
              <div>{localizeIndexMessage(status.message, t)}</div>
            </div>
          </div>
        </section>

        <section className="panel indexing-folders-panel">
          <div className="panel-header">
            <span>{t("indexing.watchedFolders")} <span className="muted">({folders.length})</span></span>
            <button type="button" className="btn" onClick={() => void addFolder()}>{t("indexing.addFolder")}</button>
          </div>
          <div className="panel-body">
            {folders.length === 0 ? (
              <div className="muted">{t("indexing.noWatchedFolders")}</div>
            ) : (
              <div className="folder-list indexing-folder-list">
                {folders.map(folder => (
                  <div className="folder-item" key={folder}>
                    <span className="path" title={folder}>{folder}</span>
                    <button type="button" className="remove" title={t("indexing.remove")} aria-label={t("indexing.remove")} onClick={() => void removeFolder(folder)}>✕</button>
                  </div>
                ))}
              </div>
            )}
            <div className="inline-note" style={{ marginTop: 12 }}>{t("indexing.hint")}</div>
          </div>
        </section>
      </div>

      <section className="panel indexing-settings-panel">
        <div className="panel-header"><span>{t("settings.indexing")}</span></div>
        <div className="panel-body indexing-settings-body">
          <div className="indexing-settings-grid">
            <SettingsRow label={t("settings.autoIndex")}>
              <Toggle
                checked={settings.indexing.autoIndexEnabled}
                onChange={v => void saveIndexing({ autoIndexEnabled: v })}
              />
            </SettingsRow>
            <SettingsRow label={t("settings.indexOnStartup")}>
              <Toggle
                checked={settings.indexing.indexOnStartup}
                onChange={v => void saveIndexing({ indexOnStartup: v })}
              />
            </SettingsRow>
            <SettingsRow label={t("settings.maxFileSize")}>
              <input
                type="number"
                min={1}
                max={2048}
                value={maxSizeDraft}
                onChange={e => setMaxSizeDraft(e.target.value)}
                onBlur={commitMaxFileSize}
                onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }}
              />
            </SettingsRow>
            <SettingsRow label={t("settings.excludedExtensions")} desc="exe, dll, sys...">
              <input
                type="text"
                value={extDraft}
                onChange={e => setExtDraft(e.target.value)}
                onBlur={commitExcludedExtensions}
                onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }}
              />
            </SettingsRow>
          </div>

          <div className="indexing-excluded-block">
            <div className="indexing-excluded-header">
              <div>
                <div className="settings-row-label">{t("settings.excludedFolders")}</div>
                <div className="settings-row-desc">{excludedFolders.length}</div>
              </div>
              <button type="button" className="btn" onClick={() => void addExcludedFolder()}>{t("settings.addExcludedFolder")}</button>
            </div>
            {excludedFolders.length === 0 ? (
              <div className="muted" style={{ padding: "8px 0" }}>—</div>
            ) : (
              <div className="folder-list indexing-excluded-list">
                {excludedFolders.map(folder => (
                  <div className="folder-item" key={folder}>
                    <span className="path" title={folder}>{folder}</span>
                    <button
                      type="button"
                      className="remove"
                      title={t("indexing.remove")}
                      aria-label={t("indexing.remove")}
                      onClick={() => void saveIndexing({ excludedFolders: excludedFolders.filter(f => f !== folder) })}
                    >✕</button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
