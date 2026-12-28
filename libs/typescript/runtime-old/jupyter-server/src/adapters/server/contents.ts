// Default in-process ContentsService (ADR 0019), port of
// libs/rust/runtime/jupyter-server/src/adapters/server/contents.rs: an
// in-memory store of notebook/file content. It stores and passes notebook
// documents opaquely; it never interprets cells (ADR 0018).
//
// TS adaptations: the `Arc<Mutex<HashMap>>` pair collapses to plain `Map`
// fields (single-threaded TS), and Rust's `Clone`-shares-the-store becomes
// plain reference sharing. Notebook documents enter the store through the
// protocol crate's `JsonNotebookCodec` + `validateNotebook` (tests) and are
// cloned on the way in/out via `reflectClone` (Rust's `Clone` on the reflect
// tree).

import { Notebook, nb, newMsgId, systemDateIso8601 } from "@dyn-rt/jupyter-protocol";
import { reflectClone } from "@dyn-rt/reflect";
import { ServerError } from "../../error.ts";
import type { Checkpoint, Content, ContentModel } from "../../domain/server/models.ts";
import type { ContentsService } from "../../domain/server/ports.ts";

/** Checkpoint snapshots of one path. */
interface CheckpointEntry {
  checkpoint: Checkpoint;
  model: ContentModel;
}

/**
 * In-memory contents service: paths -> content models, plus checkpoint
 * snapshots per path. Sharing an instance shares the same store, so the
 * composed server and its session manager see the same files.
 */
export class InMemoryContentsService implements ContentsService {
  private readonly files = new Map<string, ContentModel>();
  private readonly checkpoints = new Map<string, CheckpointEntry[]>();

  private static notFound(path: string): ServerError {
    return ServerError.notFound("contents path", path);
  }

  get(path: string, content: boolean): ContentModel {
    const model = this.files.get(path);
    if (model === undefined) throw InMemoryContentsService.notFound(path);
    if (content) {
      return cloneContentModel(model);
    }
    const shallow = cloneContentModel(model);
    shallow.content = "Notebook" in model.content ? { Notebook: emptyNotebook() } : "Text" in model.content ? { Text: "" } : { Directory: [...model.content.Directory] };
    return shallow;
  }

  save(path: string, model: ContentModel): ContentModel {
    const stored = cloneContentModel(model);
    stored.path = path;
    stored.lastModified = systemDateIso8601();
    if (stored.created === "") {
      stored.created = stored.lastModified;
    }
    this.files.set(path, cloneContentModel(stored));
    return stored;
  }

  createUntitled(path: string, ext?: string, fileType?: string): ContentModel {
    const name = ext === "ipynb" ? "untitled.ipynb" : ext !== undefined ? `untitled.${ext}` : "untitled";
    const fullPath = path === "" || path.endsWith("/") ? `${path}${name}` : `${path}/${name}`;
    const content: Content = fileType === "notebook" || fileType === "ipynb" ? { Notebook: emptyNotebook() } : fileType === "directory" ? { Directory: [] } : { Text: "" };
    const now = systemDateIso8601();
    return this.save(fullPath, { path: fullPath, content, created: now, lastModified: now });
  }

  rename(oldPath: string, newPath: string): ContentModel {
    const model = this.files.get(oldPath);
    if (model === undefined) throw InMemoryContentsService.notFound(oldPath);
    this.files.delete(oldPath);
    const moved = cloneContentModel(model);
    moved.path = newPath;
    moved.lastModified = systemDateIso8601();
    this.files.set(newPath, cloneContentModel(moved));
    return moved;
  }

  delete(path: string): void {
    if (!this.files.delete(path)) throw InMemoryContentsService.notFound(path);
  }

  createCheckpoint(path: string): Checkpoint {
    const model = this.files.get(path);
    if (model === undefined) throw InMemoryContentsService.notFound(path);
    const checkpoint: Checkpoint = { id: newMsgId(), lastModified: systemDateIso8601() };
    const list = this.checkpoints.get(path) ?? [];
    list.push({ checkpoint: { ...checkpoint }, model: cloneContentModel(model) });
    this.checkpoints.set(path, list);
    return checkpoint;
  }

  restoreCheckpoint(path: string, checkpointId: string): void {
    const list = this.checkpoints.get(path);
    if (list === undefined) throw InMemoryContentsService.notFound(path);
    const entry = list.find((e) => e.checkpoint.id === checkpointId);
    if (entry === undefined) throw ServerError.notFound("checkpoint", checkpointId);
    this.files.set(path, cloneContentModel(entry.model));
  }
}

/** Builds an empty nbformat v4 notebook document. */
export function emptyNotebook(): Notebook {
  return Notebook.fromMap({
    [nb.CELLS]: [],
    [nb.METADATA]: {},
    [nb.NBFORMAT]: 4,
    [nb.NBFORMAT_MINOR]: 5,
  });
}

/** Deep clone of a `Content` (Rust `Clone` on the enum). */
export function cloneContent(content: Content): Content {
  if ("Notebook" in content) {
    return { Notebook: Notebook.fromMap(reflectClone(content.Notebook.map())) };
  }
  if ("Text" in content) {
    return { Text: content.Text };
  }
  return { Directory: [...content.Directory] };
}

/** Deep clone of a `ContentModel` (Rust `Clone` on the struct). */
export function cloneContentModel(model: ContentModel): ContentModel {
  return {
    path: model.path,
    content: cloneContent(model.content),
    created: model.created,
    lastModified: model.lastModified,
  };
}
