// Pure attachment reading, validation, and draft-update helpers for the chat composer.
import type { DocumentInput, ImageInput } from "../../lib/types";
import type { AttachedMcpItem, Draft } from "../../store/drafts";
import { chipsInText } from "../MentionPicker";

export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];
export const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
export const MAX_IMAGES = 8;
/** Files that are not pictures in one message at most (the app refuses more). */
export const MAX_DOCUMENTS = 8;
export const MAX_DOCUMENT_BYTES = 32 * 1024 * 1024;
/** Text-like files and PDFs the composer accepts besides images. */
export const DOCUMENT_EXTENSIONS = [
  ".pdf", ".txt", ".md", ".markdown", ".csv", ".tsv", ".json", ".yaml", ".yml", ".toml", ".xml", ".html", ".log",
  ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".java", ".c", ".h", ".cpp", ".cs", ".rb", ".sh", ".ps1", ".sql",
];

/** The message of an error from the app or the browser. */
export function messageOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "object" && err !== null && "message" in err) return String(err.message);
  return String(err);
}

export function readDocument(file: File): Promise<DocumentInput> {
  return new Promise((resolve, reject) => {
    if (file.size > MAX_DOCUMENT_BYTES) {
      reject(new Error(`${file.name} is larger than 32 MB.`));
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`${file.name} could not be read.`));
    reader.onload = () => {
      const url = String(reader.result);
      resolve({ fileName: file.name || "document", data: url.slice(url.indexOf(",") + 1) });
    };
    reader.readAsDataURL(file);
  });
}

/** Reads an image file into the shape the backend expects. */
export function readImage(file: File): Promise<ImageInput> {
  return new Promise((resolve, reject) => {
    if (!IMAGE_TYPES.includes(file.type)) {
      reject(new Error(`${file.name} is not a PNG, JPEG, GIF or WebP image.`));
      return;
    }
    if (file.size > MAX_IMAGE_BYTES) {
      reject(new Error(`${file.name} is larger than 20 MB.`));
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`${file.name} could not be read.`));
    reader.onload = () => {
      const url = String(reader.result);
      const comma = url.indexOf(",");
      resolve({ mime: file.type, fileName: file.name || "image", data: url.slice(comma + 1) });
    };
    reader.readAsDataURL(file);
  });
}

/** `old` with `more` after its pictures, up to `MAX_IMAGES`. */
export function withPictures(old: Draft, more: ImageInput[]): Draft {
  const all = [...old.images, ...more];
  return { ...old, images: all.slice(0, MAX_IMAGES), cut: all.length > MAX_IMAGES };
}

/** [0.3.0 F3] `old` with `more` after its files, up to `MAX_DOCUMENTS`. */
export function withDocuments(old: Draft, more: DocumentInput[]): Draft {
  const all = [...old.documents, ...more];
  return { ...old, documents: all.slice(0, MAX_DOCUMENTS), filesCut: all.length > MAX_DOCUMENTS };
}

/** The files that were read, and why each of the others was not. */
export function readOnes<T>(results: PromiseSettledResult<T>[]): { read: T[]; failed: string[] } {
  const read: T[] = [];
  const failed: string[] = [];
  for (const r of results) {
    if (r.status === "fulfilled") read.push(r.value);
    else failed.push(messageOf(r.reason));
  }
  return { read, failed };
}

/** What a message took from the box when it was sent. */
export interface SentDraft {
  text: string;
  images: ImageInput[];
  documents: DocumentInput[];
  mcpItems: AttachedMcpItem[];
}

/**
 * [0.3.0 F3] `draft` once the app has taken the message `sent`: what was sent leaves the box,
 * and what was typed or attached after Enter, while the app was still checking the message,
 * stays for the next one.
 */
export function withoutSent(draft: Draft, sent: SentDraft): Draft {
  const text = draft.text.startsWith(sent.text) ? draft.text.slice(sent.text.length) : draft.text;
  const sentMcp = new Set(sent.mcpItems.map((m) => m.previewId));
  return {
    ...draft,
    text,
    images: draft.images.filter((i) => !sent.images.includes(i)),
    cut: false,
    documents: draft.documents.filter((d) => !sent.documents.includes(d)),
    filesCut: false,
    chips: chipsInText(draft.chips, text),
    mcpItems: draft.mcpItems.filter((m) => !sentMcp.has(m.previewId)),
    problem: null,
  };
}

/** Whether `value` is a picture as the box takes one: one of its types, with its bytes. */
export function isPicture(value: unknown): value is ImageInput {
  if (typeof value !== "object" || value === null) return false;
  const { mime, fileName, data } = value as Record<string, unknown>;
  return (
    typeof mime === "string" &&
    IMAGE_TYPES.includes(mime) &&
    typeof fileName === "string" &&
    typeof data === "string" &&
    data.length > 0
  );
}
