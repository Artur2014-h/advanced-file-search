import { invoke } from "@tauri-apps/api/core";
import type { AppSettings, FilePreview, IndexStats, IndexStatus, SavedSearch, SearchHistoryItem, SearchQuery, SearchResponse } from "../types";

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_settings", { settings }),
  searchFiles: (query: SearchQuery) => invoke<SearchResponse>("search_files", { query }),
  cancelSearch: () => invoke<void>("cancel_search"),
  startIndexing: (folders?: string[], fullRebuild = false) => invoke<string>("start_indexing", { folders: folders ?? null, fullRebuild }),
  pauseIndexing: () => invoke<void>("pause_indexing"),
  resumeIndexing: () => invoke<void>("resume_indexing"),
  stopIndexing: () => invoke<void>("stop_indexing"),
  getIndexStatus: () => invoke<IndexStatus>("get_index_status"),
  getIndexStats: () => invoke<IndexStats>("get_index_stats"),
  getSearchHistory: (limit = 100) => invoke<SearchHistoryItem[]>("get_search_history", { limit }),
  clearSearchHistory: () => invoke<void>("clear_search_history"),
  deleteHistoryItem: (id: number) => invoke<void>("delete_history_item", { id }),
  getSavedSearches: () => invoke<SavedSearch[]>("get_saved_searches"),
  saveSearch: (name: string, query: SearchQuery) => invoke<SavedSearch>("save_search", { name, query }),
  deleteSavedSearch: (id: number) => invoke<void>("delete_saved_search", { id }),
  updateSavedSearch: (id: number, name: string, query: SearchQuery) => invoke<SavedSearch>("update_saved_search", { id, name, query }),
  openFile: (path: string) => invoke<void>("open_file", { path }),
  openFileLocation: (path: string) => invoke<void>("open_file_location", { path }),
  readFilePreview: (path: string, maxChars = 20000) => invoke<FilePreview>("read_file_preview", { path, maxChars }),
  pickFolders: () => invoke<string[]>("pick_folders"),
  getSystemTheme: () => invoke<string>("get_system_theme"),
  exportDiagnostics: () => invoke<string>("export_diagnostics"),
};
