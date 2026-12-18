import { useEffect, useState } from "react";
import { api } from "../lib/tauri";
import type { SavedSearch, SearchHistoryItem, SearchQuery } from "../types";
import { useI18n } from "../i18n";
import { localizeError } from "../lib/errors";
import { formatDate } from "../lib/format";

export function QueriesPage({ onRun }: { onRun: (q: SearchQuery) => void }) {
  const { t, lang } = useI18n();
  const [history, setHistory] = useState<SearchHistoryItem[]>([]);
  const [saved, setSaved] = useState<SavedSearch[]>([]);
  const [err, setErr] = useState<string | null>(null);

  async function load() {
    try {
      const [h, s] = await Promise.all([api.getSearchHistory(100), api.getSavedSearches()]);
      setHistory(h);
      setSaved(s);
    } catch (e: any) {
      setErr(String(e?.message || e));
    }
  }

  useEffect(() => { void load(); }, []);

  async function clearHistory() {
    try { await api.clearSearchHistory(); await load(); } catch (e: any) { setErr(String(e?.message || e)); }
  }
  async function delHistory(id: number) {
    try { await api.deleteHistoryItem(id); await load(); } catch (e: any) { setErr(String(e?.message || e)); }
  }
  async function delSaved(id: number) {
    try { await api.deleteSavedSearch(id); await load(); } catch (e: any) { setErr(String(e?.message || e)); }
  }
  async function renameSaved(item: SavedSearch) {
    const name = window.prompt(t("saved.renamePrompt"), item.name);
    if (!name || name === item.name) return;
    try { await api.updateSavedSearch(item.id, name, item.query); await load(); } catch (e: any) { setErr(String(e?.message || e)); }
  }

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <h1 className="page-title">{t("queries.title")}</h1>
          <p className="page-subtitle">{t("queries.subtitle")}</p>
        </div>
        <div className="page-actions">
          <button className="btn" type="button" onClick={() => void clearHistory()} disabled={history.length === 0}>{t("history.clear")}</button>
        </div>
      </div>

      {err && <div className="panel" style={{ padding: "10px 14px", color: "var(--danger)" }}>{localizeError(err, t)}</div>}

      <div className="panel" style={{ minHeight: 0, display: "flex", flexDirection: "column" }}>
        <div className="panel-header"><span>{t("saved.title")}</span><span className="muted">{saved.length}</span></div>
        <div className="results-list">
          {saved.length === 0 ? (
            <div className="empty-state"><div className="title">{t("saved.empty")}</div></div>
          ) : (
            <table className="table">
              <thead><tr><th>{t("saved.name")}</th><th>{t("saved.query")}</th><th>{t("saved.updated")}</th><th>{t("saved.actions")}</th></tr></thead>
              <tbody>
                {saved.map(it => (
                  <tr key={it.id}>
                    <td style={{ fontWeight: 600 }}>{it.name}</td>
                    <td>
                      <div>{it.query.text}</div>
                      <div className="muted" style={{ fontSize: 11, marginTop: 3 }}>{describeQuery(it.query, lang, t)}</div>
                    </td>
                    <td className="muted">{formatDate(it.updatedAt, lang)}</td>
                    <td>
                      <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                        <button className="btn primary" type="button" onClick={() => onRun(it.query)}>{t("saved.run")}</button>
                        <button className="btn" type="button" onClick={() => void renameSaved(it)}>{t("saved.rename")}</button>
                        <button className="btn danger" type="button" onClick={() => void delSaved(it.id)}>{t("saved.delete")}</button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>

      <div className="panel" style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
        <div className="panel-header"><span>{t("history.title")}</span><span className="muted">{history.length}</span></div>
        <div className="results-list">
          {history.length === 0 ? (
            <div className="empty-state"><div className="title">{t("history.empty")}</div></div>
          ) : (
            <table className="table">
              <thead><tr><th>{t("history.query")}</th><th>{t("history.when")}</th><th>{t("history.results")}</th><th>{t("history.actions")}</th></tr></thead>
              <tbody>
                {history.map(it => (
                  <tr key={it.id}>
                    <td style={{ minWidth: 280 }}>
                      <div style={{ fontWeight: 600 }}>{it.query.text}</div>
                      <div className="muted" style={{ fontSize: 11, marginTop: 3 }}>{describeQuery(it.query, lang, t)}</div>
                    </td>
                    <td className="muted">{formatDate(it.createdAt, lang)}</td>
                    <td>{it.resultCount}</td>
                    <td>
                      <div style={{ display: "flex", gap: 6 }}>
                        <button className="btn" type="button" onClick={() => onRun(it.query)}>{t("history.run")}</button>
                        <button className="btn danger" type="button" onClick={() => void delHistory(it.id)}>{t("history.delete")}</button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}

export function describeQuery(q: SearchQuery, lang: "ru" | "en", t: (key: string) => string) {
  const parts: string[] = [];
  parts.push(t(q.mode === "instant" ? "search.mode.instant" : "search.mode.live"));
  if (q.useRegex) parts.push(t("search.regex"));
  if (q.caseSensitive) parts.push(t("search.caseSensitive"));
  if (q.wholeWord) parts.push(t("search.wholeWord"));
  if (q.fileNameOnly) parts.push(t("search.nameOnly"));
  if (q.contentOnly) parts.push(t("search.contentOnly"));
  if (q.extensions?.length) parts.push("." + q.extensions.join(", ."));
  return parts.join(" · ");
}
