export function localizeIndexMessage(message: string | null | undefined, t: (key: string, vars?: Record<string, string | number>) => string): string {
  if (!message) return "—";
  const rules: Array<[RegExp, (...args: string[]) => string]> = [
    [/^Scanning folders|^Scanning files/, () => t("indexing.msg.scanning")],
    [/^Found (\d+) files/, (_m, n: string) => t("indexing.msg.found", { count: n })],
    [/^Indexing paused/, () => t("indexing.msg.paused")],
    [/^Indexing resumed/, () => t("indexing.msg.resumed")],
    [/^Stopping/, () => t("indexing.msg.stopping")],
    [/^Indexing started/, () => t("indexing.msg.started")],
    [/^Cleaning removed files/, () => t("indexing.msg.cleaning")],
    [/^Indexing stopped\. Processed (\d+), indexed (\d+), errors (\d+)\./, (_m, processed: string, indexed: string, errors: string) => t("indexing.msg.stopped", { processed, indexed, errors })],
    [/^Indexing complete\. Processed (\d+) files, indexed (\d+), errors (\d+), removed (\d+) missing\./, (_m, processed: string, indexed: string, errors: string, removed: string) => t("indexing.msg.complete", { processed, indexed, errors, removed })],
    [/^Indexing error: (.*)$/, (_m, detail: string) => t("indexing.msg.error", { detail })],
    [/^Watcher index error: (.*)$/, (_m, detail: string) => t("indexing.msg.watcherError", { detail })],
  ];
  for (const [re, make] of rules) {
    const match = message.match(re);
    if (match) return make(...(match.slice(1) as [string, ...string[]]));
  }
  return message;
}
