// Ask my folder (Library) DTOs.

// ---- Ask my folder / Library (0.6.5 C1) --------------------------------------

export type LibraryState = "idle" | "reading" | "waitingForReply" | "paused" | "needsModel";

export type LibraryModel =
  | { state: "notOffered" }
  | { state: "offered"; name: string; size: number }
  | { state: "downloading"; pct: number }
  | { state: "ready"; name: string; size: number; dev: boolean };

export interface FolderRow {
  id: number;
  name: string;
  path: string;
  ready: number;
  skipped: number;
  failed: number;
  missing: boolean;
}

export interface LibraryStatus {
  libraryId: number;
  model: LibraryModel;
  reranker: LibraryModel;
  folders: FolderRow[];
  state: LibraryState;
  done: number;
  total: number;
  passages: number;
  lastCheckedAt: number | null;
  /** With `needsModel`: the model is there, but its engine could not start. */
  cannotStart?: boolean;
}

export interface LibraryFile {
  docId: number;
  folderName: string;
  relPath: string;
  kind: string;
  state: "skipped" | "failed";
  reason: string | null;
}

export interface AddFolderResult {
  added: boolean;
  refused: "broad" | "own" | "overlap" | null;
}

export interface LibraryChangedEvent {
  state: LibraryState;
  done: number;
  total: number;
  cannotStart?: boolean;
}

export interface CreatedLibrary {
  id: number;
}

/** [0.6.5 E3.6] Global OS terminal confinement state. */
