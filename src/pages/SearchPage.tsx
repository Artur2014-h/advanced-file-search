import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/tauri";
import type { AppSettings, FilePreview, IndexStatus, SearchQuery, SearchResponse, SearchResultItem } from "../types";
import { useI18n } from "../i18n";
import { localizeError } from "../lib/errors";
import { formatBytes, formatDate } from "../lib/format";

function defaultQuery(settings: AppSettings): SearchQuery {
  return {
    text: "",
    mode: settings.search.defaultMode || "instant",
    scope: "selected_folders",
    folders: settings.indexing.watchedFolders || [],
    fileNameOnly: false,
    contentOnly: false,
    nameAndContent: true,
    caseSensitive: false,
    wholeWord: false,
    useRegex: false,
    extensions: [],
    excludeExtensions: [],
    excludeFolders: settings.indexing.excludedFolders || [],
    minSize: null,
    maxSize: null,
    modifiedFrom: null,
    modifiedTo: null,
    createdFrom: null,
    createdTo: null,
    maxResults: settings.search.maxResults || 500,
  };
}

export function SearchPage({ settings, status, pendingQuery, onPendingQueryConsumed }: {
  settings: AppSettings;
  status: IndexStatus;
  pendingQuery: SearchQuery | null;
  onPendingQueryConsumed: () => void;
}) {
  const { t, lang } = useI18n();
  const [q, setQ] = useState<SearchQuery>(() => defaultQuery(settings));
  const [resp, setResp] = useState<SearchResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<SearchResultItem | null>(null);
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const [sort, setSort] = useState<"relevance"|"name"|"size"|"modified">("relevance");
  const [showFilters, setShowFilters] = useState(true);
  const [extInput, setExtInput] = useState("");
  const [excludeExtInput, setExcludeExtInput] = useState("");
  const [contextMenu, setContextMenu] = useState<{x:number;y:number;item:SearchResultItem}|null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const requestSeq = useRef(0);
  const previewSeq = useRef(0);
  const consumedPending = useRef<SearchQuery | null>(null);

  useEffect(() => { inputRef.current?.focus(); }, []);
  useEffect(() => {
    // sync folder defaults when settings change but keep user query
    setQ(prev => ({...prev, folders: prev.folders.length ? prev.folders : (settings.indexing.watchedFolders || []), excludeFolders: prev.excludeFolders.length ? prev.excludeFolders : (settings.indexing.excludedFolders || [])}));
  }, [settings.indexing.watchedFolders, settings.indexing.excludedFolders]);

  useEffect(() => {
    if (!pendingQuery) { consumedPending.current = null; return; }
    // Runs once per queued query (guards React StrictMode double effects and
    // allows the same saved query object to be re-run later).
    if (consumedPending.current === pendingQuery) return;
    consumedPending.current = pendingQuery;
    setQ(pendingQuery);
    setExtInput((pendingQuery.extensions || []).join(", "));
    setExcludeExtInput((pendingQuery.excludeExtensions || []).join(", "));
    onPendingQueryConsumed();
    void doSearch(pendingQuery);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingQuery]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); inputRef.current?.focus(); inputRef.current?.select(); }
      if (e.key === "Escape") setContextMenu(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    const close = () => setContextMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  async function doSearch(override?: SearchQuery) {
    const queryBase = override ?? q;
    if (!queryBase.text.trim()) return;
    const query = {
      ...queryBase,
      folders: (queryBase.folders && queryBase.folders.length > 0) ? queryBase.folders : (settings.indexing.watchedFolders || []),
      excludeFolders: (queryBase.excludeFolders && queryBase.excludeFolders.length > 0) ? queryBase.excludeFolders : (settings.indexing.excludedFolders || []),
    };
    if (query.scope === "selected_folders" && (!query.folders || query.folders.length === 0)) {
      setError(t("errors.noSearchFolders"));
      return;
    }
    const seq = ++requestSeq.current;
    setLoading(true); setError(null);
    try {
      const normalized: SearchQuery = {
        ...query,
        // A queued/saved query already carries its normalized extension lists;
        // don't let stale text inputs override them.
        extensions: override ? (query.extensions || []) : parseList(extInput || (query.extensions || []).join(", ")),
        excludeExtensions: override ? (query.excludeExtensions || []) : parseList(excludeExtInput || (query.excludeExtensions || []).join(", ")),
      };
      const r = await api.searchFiles(normalized);
      if (seq !== requestSeq.current) return;
      setResp(r);
      const first = r.results[0] || null;
      previewSeq.current += 1;
      setSelected(first);
      setPreview(null);
      if (first && settings.search.showPreviews) void loadPreview(first);
    } catch (e: any) {
      if (seq !== requestSeq.current) return;
      setError(String(e?.message || e));
      setResp(null);
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  }

  async function onStop() {
    requestSeq.current += 1;
    setLoading(false);
    try { await api.cancelSearch(); } catch {}
  }

  async function pickFolders() {
    try {
      const picked = await api.pickFolders();
      if (picked.length) {
        setQ(prev => ({ ...prev, folders: Array.from(new Set([...(prev.folders||[]), ...picked])) , scope: "selected_folders"}));
      }
    } catch (e: any) { setError(String(e?.message || e)); }
  }

  async function openFile(p: string) { try { await api.openFile(p); } catch (e:any) { setError(String(e?.message||e)); } }
  async function openFolder(p: string) { try { await api.openFileLocation(p); } catch (e:any) { setError(String(e?.message||e)); } }
  async function copyPath(p: string) { try { await navigator.clipboard.writeText(p); } catch { /* fallback */ const ta = document.createElement('textarea'); ta.value=p; document.body.appendChild(ta); ta.select(); document.execCommand('copy'); ta.remove(); } }

  async function loadPreview(item: SearchResultItem) {
    const seq = ++previewSeq.current;
    setSelected(item);
    setPreview(null);
    try {
      const p = await api.readFilePreview(item.path, 30000);
      if (seq === previewSeq.current) setPreview(p);
    } catch (e: any) {
      if (seq === previewSeq.current) {
        setPreview({ path: item.path, name: item.name, extension: item.extension, size: item.size, modified: item.modified || null, isImage: false, text: String(e?.message||e), truncated: false });
      }
    }
  }

  function selectItem(item: SearchResultItem) {
    if (settings.search.showPreviews) {
      void loadPreview(item);
    } else {
      previewSeq.current += 1;
      setSelected(item);
      setPreview(null);
    }
  }

  async function saveCurrentSearch() {
    const name = window.prompt(t("search.savedNamePrompt"), q.text.slice(0, 60));
    if (!name) return;
    try {
      const toSave: SearchQuery = {
        ...q,
        extensions: parseList(extInput || (q.extensions || []).join(", ")),
        excludeExtensions: parseList(excludeExtInput || (q.excludeExtensions || []).join(", ")),
      };
      await api.saveSearch(name, toSave);
    } catch (e: any) { setError(String(e?.message||e)); }
  }

  const sorted = useMemo(() => {
    const items = [...(resp?.results || [])];
    if (sort === "name") items.sort((a,b)=>a.name.localeCompare(b.name, lang === "ru" ? "ru" : "en", {sensitivity:"base"}));
    if (sort === "size") items.sort((a,b)=>b.size-a.size);
    if (sort === "modified") items.sort((a,b)=>(b.modified||"").localeCompare(a.modified||""));
    // relevance: already sorted
    return items;
  }, [resp, sort, lang]);

  return (
    <div className="page" onClick={() => setContextMenu(null)}>
      <div className="page-header">
        <div>
          <h1 className="page-title">{t("search.title")}</h1>
          <p className="page-subtitle">{t("search.subtitle")}</p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={saveCurrentSearch} disabled={!q.text.trim()}>{t("search.saveSearch")}</button>
        </div>
      </div>

      <div className="search-bar-row">
        <div className="search-input-wrap">
          <span className="search-input-icon">s</span>
          <input ref={inputRef} className="search-input" placeholder={t("search.placeholder")} value={q.text}
            onChange={e => setQ({...q, text: e.target.value})}
            onKeyDown={e => { if (e.key === "Enter") void doSearch(); }} />
        </div>
        <button className="btn primary" onClick={() => void doSearch()} disabled={loading || !q.text.trim()}>{loading ? t("search.searching") : t("search.button")}</button>
        <button className="btn" onClick={() => void onStop()} disabled={!loading}>{t("search.stop")}</button>
      </div>

      <div className="filters-row">
        <div className="filter-group">
          <label>{t("search.mode")}</label>
          <select value={q.mode} onChange={e => setQ({...q, mode: e.target.value as any})}>
            <option value="instant">{t("search.mode.instant")}</option>
            <option value="live">{t("search.mode.live")}</option>
          </select>
        </div>
        <div className="filter-group" style={{minWidth:280}}>
          <label>{t("search.selectFolders")}</label>
          <select value={q.scope} onChange={e => setQ({...q, scope: e.target.value as any})}>
            <option value="selected_folders">{t("search.scope.selected")}</option>
            <option value="whole_computer">{t("search.scope.computer")}</option>
          </select>
          <button className="btn" onClick={() => void pickFolders()} disabled={q.scope !== "selected_folders"}>{t("search.pickFolders")}</button>
        </div>
        <div className="filter-divider" />
        <label className="toggle small"><input type="checkbox" checked={q.caseSensitive} onChange={e=>setQ({...q, caseSensitive:e.target.checked})} /><span className="toggle-track"></span><span className="toggle-label">{t("search.caseSensitive")}</span></label>
        <label className="toggle small"><input type="checkbox" checked={q.wholeWord} onChange={e=>setQ({...q, wholeWord:e.target.checked})} /><span className="toggle-track"></span><span className="toggle-label">{t("search.wholeWord")}</span></label>
        <label className="toggle small"><input type="checkbox" checked={q.useRegex} onChange={e=>setQ({...q, useRegex:e.target.checked})} /><span className="toggle-track"></span><span className="toggle-label">{t("search.regex")}</span></label>
        <div className="filter-divider" />
        <div className="filter-group">
          <label>{t("search.options")}</label>
          <select value={q.nameAndContent ? "name_content" : q.fileNameOnly ? "name" : "content"} onChange={e => {
            const v = e.target.value;
            setQ({...q, nameAndContent: v==="name_content", fileNameOnly: v==="name", contentOnly: v==="content"});
          }}>
            <option value="name_content">{t("search.nameAndContent")}</option>
            <option value="name">{t("search.nameOnly")}</option>
            <option value="content">{t("search.contentOnly")}</option>
          </select>
        </div>
        <button className="btn" onClick={() => setShowFilters(v=>!v)}>{t("search.filters")}</button>
      </div>

      {showFilters && (
        <div className="filters-row" style={{marginTop:-6}}>
          <div className="filter-group"><label>{t("search.extensions")}</label><input type="text" value={extInput} placeholder="txt, pdf, docx" onChange={e=>setExtInput(e.target.value)} style={{width:160}} /></div>
          <div className="filter-group"><label>{t("search.excludeExtensions")}</label><input type="text" value={excludeExtInput} placeholder="exe, dll" onChange={e=>setExcludeExtInput(e.target.value)} style={{width:140}} /></div>
          <div className="filter-group"><label>{t("search.minSize")}</label><input type="number" min={0} value={q.minSize != null ? Math.round(q.minSize / 1024) : ""} onChange={e=>setQ({...q, minSize: e.target.value ? Math.round(Number(e.target.value) * 1024) : null})} style={{width:90}} /></div>
          <div className="filter-group"><label>{t("search.maxSize")}</label><input type="number" min={0} value={q.maxSize != null ? Math.round(q.maxSize / 1024) : ""} onChange={e=>setQ({...q, maxSize: e.target.value ? Math.round(Number(e.target.value) * 1024) : null})} style={{width:90}} /></div>
          <div className="filter-group"><label>{t("search.modifiedFrom")}</label><input type="date" value={q.modifiedFrom || ""} onChange={e=>setQ({...q, modifiedFrom: e.target.value||null})} /></div>
          <div className="filter-group"><label>{t("search.modifiedTo")}</label><input type="date" value={q.modifiedTo || ""} onChange={e=>setQ({...q, modifiedTo: e.target.value||null})} /></div>
          <div className="spacer" />
          <button className="btn" onClick={() => { setQ(defaultQuery(settings)); setExtInput(""); setExcludeExtInput(""); }}>{t("search.clear")}</button>
        </div>
      )}

      <div className="panel" style={{padding:"10px 12px"}}>
        <div style={{display:"flex", justifyContent:"space-between", gap:12, alignItems:"center", marginBottom:8}}>
          <div style={{fontSize:12, fontWeight:600, color:"var(--muted)"}}>{t("search.selectedFolders")}</div>
          <div className="muted" style={{fontSize:11}}>{t("search.folderHint")}</div>
        </div>
        {q.scope === "whole_computer" ? (
          <div className="chip-row"><span className="chip">{t("search.scope.computer")}</span></div>
        ) : (
          <div className="folder-list">
            {(q.folders || []).length === 0 ? (
              <div className="muted" style={{fontSize:12}}>{t("search.noFolders")}</div>
            ) : (
              (q.folders || []).map((f) => (
                <div className="folder-item" key={f}>
                  <span className="path" title={f}>{f}</span>
                  <button className="remove" title={t("search.removeFolder")} onClick={() => setQ(prev => ({...prev, folders: (prev.folders || []).filter(x => x !== f)}))}>✕</button>
                </div>
              ))
            )}
          </div>
        )}
      </div>

      {error && <div className="panel" style={{padding:"10px 14px", borderColor:"#d89a9a", color:"var(--danger)"}}>{localizeError(error, t)}</div>}

      <div className="search-content">
        <div className="results-panel">
          <div className="results-header">
            <div className="results-meta">
              {resp ? (
                <span>{t("search.results")}: <strong style={{color:"var(--text)"}}>{resp.total}</strong> · {t("search.elapsed")}: {resp.elapsedMs} ms{resp.truncated ? ` · ${t("search.truncated")}` : ""}</span>
              ) : (
                <span>{t("search.readyTitle")}</span>
              )}
            </div>
            <div className="filter-group">
              <label>{t("search.sort")}</label>
              <select value={sort} onChange={e=>setSort(e.target.value as any)}>
                <option value="relevance">{t("search.sort.relevance")}</option>
                <option value="name">{t("search.sort.name")}</option>
                <option value="size">{t("search.sort.size")}</option>
                <option value="modified">{t("search.sort.modified")}</option>
              </select>
            </div>
          </div>

          {loading && <div className="progress indeterminate"><div className="progress-fill" /></div>}

          <div className="results-list">
            {!loading && resp && sorted.length === 0 && (
              <div className="empty-state">
                <div className="title">{t("search.noResults")}</div>
                <div>{t("search.noResultsHint")}</div>
              </div>
            )}
            {!resp && !loading && (
              <div className="empty-state">
                <div className="title">{t("search.readyTitle")}</div>
                <div>{t("search.readyHint")}</div>
              </div>
            )}
            {sorted.map((item) => (
              <div key={item.path} className={"result-row" + (selected?.path===item.path?" selected":"")}
                onClick={() => { selectItem(item); }}
                onDoubleClick={() => void openFile(item.path)}
                onContextMenu={(e) => { e.preventDefault(); setSelected(item); setContextMenu({x:e.clientX,y:e.clientY,item}); }}>
                <div className="result-top">
                  <div className="result-name" title={item.name}>{highlight(item.name, q.text, q.caseSensitive, q.useRegex)}</div>
                  {item.extension && <span className="result-ext">{item.extension}</span>}
                </div>
                <div className="result-path" title={item.path}>{item.path}</div>
                {item.snippet && <div className="result-snippet">{highlight(item.snippet, q.text, q.caseSensitive, q.useRegex)}</div>}
                <div className="result-meta">
                  <span>{formatBytes(item.size, t)}</span>
                  <span>{formatDate(item.modified, lang)}</span>
                  <span>{item.matchCount} {t("search.matches")}</span>
                  <span>{sourceLabel(item.source, t)}</span>
                </div>
              </div>
            ))}
          </div>
          <div className="status-bar">
            <span><span className={"status-dot " + (loading?"blue":"green")}></span>{loading ? t("search.searching") : t("search.idle")}</span>
            <span>{t("search.results")}: {resp?.total ?? 0}</span>
            <span>{t("indexing.status")}: {t(`indexing.state.${status.state}`)}</span>
          </div>
        </div>

        {settings.search.showPreviews && (
        <div className="preview-panel">
          <div className="panel-header">
            <span>{t("search.preview")}</span>
            {selected && <span className="muted" style={{fontSize:11}}>{selected.extension || ""}</span>}
          </div>
          <div className="preview-body">
            {!selected && <div className="preview-empty">{t("search.noPreview")}</div>}
            {selected && (
              <>
                <div className="preview-title">{selected.name}</div>
                <div className="preview-path">{selected.path}</div>
                <div className="preview-kv">
                  <div className="k">{t("search.size")}</div><div className="v">{formatBytes(selected.size, t)}</div>
                  <div className="k">{t("search.modified")}</div><div className="v">{formatDate(selected.modified, lang)}</div>
                  <div className="k">{t("search.path")}</div><div className="v mono">{selected.path}</div>
                </div>
                {preview?.isImage ? (
                  <div className="muted">{t("search.previewUnavailable")}</div>
                ) : (
                  <div className="preview-text">{preview ? highlight(preview.text || t("search.previewUnavailable"), q.text, q.caseSensitive, q.useRegex) : t("common.loading")}</div>
                )}
              </>
            )}
          </div>
          <div className="preview-actions">
            <button className="btn primary" disabled={!selected} onClick={() => selected && void openFile(selected.path)}>{t("search.openFile")}</button>
            <button className="btn" disabled={!selected} onClick={() => selected && void openFolder(selected.path)}>{t("search.openFolder")}</button>
            <button className="btn" disabled={!selected} onClick={() => selected && void copyPath(selected.path)}>{t("search.copyPath")}</button>
          </div>
        </div>
        )}
      </div>

      {contextMenu && (
        <div className="context-menu" style={{left: contextMenu.x, top: contextMenu.y}} onClick={e=>e.stopPropagation()}>
          <button onClick={() => { void openFile(contextMenu.item.path); setContextMenu(null); }}>{t("search.openFile")}</button>
          <button onClick={() => { void openFolder(contextMenu.item.path); setContextMenu(null); }}>{t("search.openFolder")}</button>
          <button onClick={() => { void copyPath(contextMenu.item.path); setContextMenu(null); }}>{t("search.copyPath")}</button>
          {settings.search.showPreviews && (
            <button onClick={() => { void loadPreview(contextMenu.item); setContextMenu(null); }}>{t("search.preview")}</button>
          )}
        </div>
      )}
    </div>
  );
}

function parseList(s: string): string[] {
  return s.split(",").map(x => x.trim().replace(/^\./, "")).filter(Boolean);
}

function sourceLabel(source: string, t: (key: string) => string): string {
  if (source === "name") return t("search.source.name");
  if (source === "content") return t("search.source.content");
  if (source === "name+content") return t("search.source.nameContent");
  return source;
}

function highlight(text: string, query: string, caseSensitive: boolean, useRegex = false) {
  if (!query.trim() || useRegex) return text;
  const raw = query.trim().replace(/^"/, "").replace(/"$/, "");
  const terms = raw.split(/\s+/).map(t => t.replace(/^["']|["']$/g, "")).filter(t => t.length >= 2).slice(0, 5);
  if (terms.length === 0) return text;
  const escaped = terms.map(t => {
    const base = t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    // Ё/Е equivalence for Russian search highlight.
    if (caseSensitive) {
      return base.replace(/[её]/g, "[её]").replace(/[ЕЁ]/g, "[ЕЁ]");
    }
    return base.replace(/[её]/gi, "[её]");
  });
  const splitRe = new RegExp(`(${escaped.join("|")})`, caseSensitive ? "g" : "gi");
  const testRe = new RegExp(`^(?:${escaped.join("|")})$`, caseSensitive ? "" : "i");
  const parts = text.split(splitRe);
  return parts.map((part, i) => testRe.test(part) ? <mark key={i} className="hl">{part}</mark> : <span key={i}>{part}</span>);
}

