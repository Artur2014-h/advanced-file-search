export function formatBytes(bytes: number, t: (key: string) => string): string {
  if (!bytes) return `0 ${t("common.bytes")}`;
  if (bytes < 1024) return `${bytes} ${t("common.bytes")}`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} ${t("common.kb")}`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} ${t("common.mb")}`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} ${t("common.gb")}`;
}

export function formatDate(iso: string | null | undefined, lang: string): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
}
