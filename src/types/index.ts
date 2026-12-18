export type SearchMode = "instant" | "live";
export type SearchScope = "selected_folders" | "whole_computer";

export interface SearchQuery {
  text: string;
  mode: SearchMode;
  scope: SearchScope;
  folders: string[];
  fileNameOnly: boolean;
  contentOnly: boolean;
  nameAndContent: boolean;
  caseSensitive: boolean;
  wholeWord: boolean;
  useRegex: boolean;
  extensions: string[];
  excludeExtensions: string[];
  excludeFolders: string[];
  minSize?: number | null;
  maxSize?: number | null;
  modifiedFrom?: string | null;
  modifiedTo?: string | null;
  createdFrom?: string | null;
  createdTo?: string | null;
  maxResults?: number | null;
}

export interface SearchResultItem {
  path: string;
  name: string;
  extension: string;
  size: number;
  modified?: string | null;
  created?: string | null;
  matchCount: number;
  snippet: string;
  score: number;
  source: string;
}

export interface SearchResponse {
  results: SearchResultItem[];
  total: number;
  scanned: number;
  elapsedMs: number;
  truncated: boolean;
  error?: string | null;
}

export interface FilePreview {
  path: string;
  name: string;
  extension: string;
  size: number;
  modified?: string | null;
  isImage: boolean;
  text: string;
  truncated: boolean;
}

export interface IndexStatus {
  state: string;
  currentPath?: string | null;
  indexedFiles: number;
  pendingFiles: number;
  processedFiles: number;
  errors: number;
  lastUpdate?: string | null;
  progress: number;
  message?: string | null;
}

export interface IndexStats {
  totalIndexed: number;
  pending: number;
  errors: number;
  lastIndexedAt?: string | null;
  dbSizeBytes: number;
  watchedFolders: string[];
}

export interface SearchHistoryItem {
  id: number;
  query: SearchQuery;
  createdAt: string;
  resultCount: number;
}

export interface SavedSearch {
  id: number;
  name: string;
  query: SearchQuery;
  createdAt: string;
  updatedAt: string;
}

export interface AppSettings {
  general: { minimizeToTray: boolean; runOnStartup: boolean; showNotifications: boolean; };
  search: { maxResults: number; snippetLength: number; defaultMode: SearchMode; showPreviews: boolean; };
  indexing: { watchedFolders: string[]; excludedFolders: string[]; excludedExtensions: string[]; autoIndexEnabled: boolean; indexOnStartup: boolean; maxFileSizeMb: number; parseArchives: boolean; };
  ocr: { enabled: boolean; languages: string; tesseractPath?: string | null; maxImageSizeMb: number; ocrPdfs: boolean; };
  appearance: { theme: "dark" | "light" | "system"; accentColor: string; compactMode: boolean; language: "system" | "ru" | "en"; };
  performance: { maxThreads: number; indexingThrottleMs: number; maxTextChars: number; };
}

