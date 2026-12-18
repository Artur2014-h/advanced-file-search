import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./lib/tauri";
import type { AppSettings, IndexStatus, SearchQuery } from "./types";
import { I18nProvider, detectLangFromSystemLocale, useI18n } from "./i18n";
import { NavItem } from "./components/NavItem";
import { SearchPage } from "./pages/SearchPage";
import { IndexingPage } from "./pages/IndexingPage";
import { QueriesPage } from "./pages/QueriesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { AboutPage } from "./pages/AboutPage";

export type Page = "search" | "indexing" | "queries" | "settings" | "about";

const defaultStatus: IndexStatus = {
  state: "idle",
  indexedFiles: 0,
  pendingFiles: 0,
  processedFiles: 0,
  errors: 0,
  progress: 0,
};

function detectBootLang() {
  return detectLangFromSystemLocale(navigator.language || (navigator.languages && navigator.languages[0]));
}

export default function App() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [systemTheme, setSystemTheme] = useState<"light" | "dark">("light");
  const [status, setStatus] = useState<IndexStatus>(defaultStatus);

  useEffect(() => {
    (async () => {
      try {
        setSettings(await api.getSettings());
      } catch (e) {
        console.error(e);
      }
      try { setSystemTheme((await api.getSystemTheme()) as "light" | "dark"); } catch { /* keep default */ }
      try { setStatus(await api.getIndexStatus()); } catch { /* keep default */ }
    })();

    let stopped = false;
    void listen<IndexStatus>("index-status", (e) => {
      if (!stopped) setStatus(e.payload);
    }).then(unlisten => { if (stopped) unlisten(); });
    return () => { stopped = true; };
  }, []);

  // Keep "system" theme in sync when Windows switches between light and dark.
  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return;
    const onChange = () => setSystemTheme(mq.matches ? "dark" : "light");
    onChange();
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const lang = useMemo<"ru" | "en">(() => {
    if (!settings) return detectBootLang();
    const configured = settings.appearance.language;
    if (configured === "ru" || configured === "en") return configured;
    return detectBootLang();
  }, [settings]);

  const updateSettings = useCallback(async (next: AppSettings) => {
    const saved = await api.saveSettings(next);
    setSettings(saved);
    return saved;
  }, []);

  if (!settings) {
    return (
      <I18nProvider lang={lang}>
        <BootLoadingScreen />
      </I18nProvider>
    );
  }

  return (
    <I18nProvider lang={lang}>
      <AppShell
        settings={settings}
        status={status}
        systemTheme={systemTheme}
        updateSettings={updateSettings}
      />
    </I18nProvider>
  );
}

function BootLoadingScreen() {
  const { t } = useI18n();
  return <div style={{ padding: 24, fontFamily: "Segoe UI, sans-serif" }}>{t("common.loading")}</div>;
}

function AppShell({
  settings,
  status,
  systemTheme,
  updateSettings,
}: {
  settings: AppSettings;
  status: IndexStatus;
  systemTheme: "light" | "dark";
  updateSettings: (s: AppSettings) => Promise<AppSettings>;
}) {
  const { t, lang } = useI18n();
  const [page, setPage] = useState<Page>("search");
  const [pendingQuery, setPendingQuery] = useState<SearchQuery | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const resolved = settings.appearance.theme === "system" ? systemTheme : settings.appearance.theme;
    document.documentElement.setAttribute("data-theme", resolved);
    document.documentElement.setAttribute("lang", lang);
    document.documentElement.style.setProperty("--accent", settings.appearance.accentColor || "#0078D4");
  }, [settings.appearance.theme, settings.appearance.accentColor, systemTheme, lang]);

  const saveSettings = useCallback(async (next: AppSettings) => {
    setBusy(true);
    try {
      return await updateSettings(next);
    } finally {
      setBusy(false);
    }
  }, [updateSettings]);

  function runQuery(q: SearchQuery) {
    setPendingQuery(q);
    setPage("search");
  }

  const statusKey = `indexing.state.${status.state}`;
  const statusTranslated = t(statusKey);
  const statusText = statusTranslated === statusKey ? t("indexing.state.idle") : statusTranslated;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <div className="brand-icon" aria-label="S">s</div>
          <div>
            <div className="brand-title">{t("app.name")}</div>
            <div className="brand-sub">{t("app.tagline")}</div>
          </div>
        </div>
        <nav className="nav-items">
          <NavItem active={page === "search"} icon="⌕" label={t("nav.search")} onClick={() => setPage("search")} />
          <NavItem active={page === "indexing"} icon="≡" label={t("nav.indexing")} onClick={() => setPage("indexing")} />
          <NavItem active={page === "queries"} icon="★" label={t("nav.queries")} onClick={() => setPage("queries")} />
          <NavItem active={page === "settings"} icon="⚙" label={t("nav.settings")} onClick={() => setPage("settings")} />
          <NavItem active={page === "about"} icon="i" label={t("nav.about")} onClick={() => setPage("about")} />
        </nav>
        <div className="sidebar-footer">
          <div>
            <span className={"status-dot " + (status.state === "indexing" ? "blue" : status.state === "error" ? "orange" : "green")}></span>
            {statusText}
          </div>
        </div>
      </aside>
      <main className="main">
        {page === "search" && (
          <SearchPage
            settings={settings}
            status={status}
            pendingQuery={pendingQuery}
            onPendingQueryConsumed={() => setPendingQuery(null)}
          />
        )}
        {page === "indexing" && <IndexingPage settings={settings} status={status} onSettingsChange={saveSettings} />}
        {page === "queries" && <QueriesPage onRun={runQuery} />}
        {page === "settings" && <SettingsPage settings={settings} onSave={saveSettings} busy={busy} />}
        {page === "about" && <AboutPage />}
      </main>
    </div>
  );
}
