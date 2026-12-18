const exact: Record<string, string> = {
  "Search query is empty": "errors.emptyQuery",
  "Index is empty. Add folders on the Indexing page and build the index, or switch to Live mode and choose folders.": "errors.indexEmpty",
  "Index is empty. Add folders on the Indexing page and build the index, or switch to Live mode.": "errors.indexEmpty",
  "Index is empty. Add folders on the Indexing page and build the index.": "errors.indexEmpty",
  "No folders selected. Choose folders or switch scope to Whole computer.": "errors.noFolders",
  "Indexing is already running": "errors.indexingRunning",
  "No folders configured for indexing. Add folders in Indexing.": "errors.noIndexFolders",
  "No folders configured for indexing. Add folders in Indexing or Settings.": "errors.noIndexFolders",
};

export function localizeError(raw: string | null | undefined, t: (key: string) => string): string {
  if (!raw) return "";
  const key = exact[raw.trim()];
  return key ? t(key) : raw;
}
