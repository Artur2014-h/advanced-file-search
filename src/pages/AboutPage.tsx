import { useState } from "react";
import { useI18n } from "../i18n";
import { api } from "../lib/tauri";

export function AboutPage() {
  const { t } = useI18n();
  const [msg, setMsg] = useState<string | null>(null);
  async function copyDiag() {
    try {
      const d = await api.exportDiagnostics();
      try {
        await navigator.clipboard.writeText(d);
      } catch {
        const ta = document.createElement("textarea");
        ta.value = d;
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        ta.remove();
      }
      setMsg(t("about.copied"));
      setTimeout(() => setMsg(null), 2000);
    } catch (e:any) { setMsg(String(e?.message||e)); }
  }
  return (
    <div className="page">
      <div className="page-header">
        <div>
          <h1 className="page-title">{t("about.title")}</h1>
          <p className="page-subtitle">{t("about.subtitle")}</p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={() => void copyDiag()}>{t("about.diagnostics")}</button>
        </div>
      </div>

      {msg && <div className="panel" style={{padding:"10px 14px"}}>{msg}</div>}

      <div className="settings-layout">
        <div className="settings-section">
          <div className="settings-section-header">Advanced File Search</div>
          <div className="settings-row">
            <div>
              <div className="settings-row-label">{t("about.version")}</div>
              <div className="settings-row-desc">0.1.0</div>
            </div>
          </div>
          <div className="settings-row">
            <div>
              <div className="settings-row-label">{t("about.description")}</div>
              <div className="settings-row-desc">{t("about.privacyText")}</div>
            </div>
          </div>
        </div>

        <div className="settings-section">
          <div className="settings-section-header">{t("about.features")}</div>
          <div className="settings-row"><div className="settings-row-label">• {t("about.feature1")}</div></div>
          <div className="settings-row"><div className="settings-row-label">• {t("about.feature2")}</div></div>
          <div className="settings-row"><div className="settings-row-label">• {t("about.feature3")}</div></div>
          <div className="settings-row"><div className="settings-row-label">• {t("about.feature4")}</div></div>
          <div className="settings-row"><div className="settings-row-label">• {t("about.feature5")}</div></div>
        </div>

        <div className="settings-section">
          <div className="settings-section-header">{t("about.howto")}</div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc1")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc2")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc3")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc4")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc5")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.doc6")}</div></div>
        </div>

        <div className="settings-section">
          <div className="settings-section-header">{t("about.docs")}</div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.docFormats")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.docPrivacy")}</div></div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.docTroubleshoot")}</div></div>
        </div>

        <div className="settings-section">
          <div className="settings-section-header">{t("about.privacy")}</div>
          <div className="settings-row"><div className="settings-row-desc">{t("about.privacyText")}</div></div>
        </div>
      </div>
    </div>
  );
}
