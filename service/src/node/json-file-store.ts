// JSON-file LicenseStore for the Node adapter: an in-memory map persisted to disk after every
// write (write to a temp file, then rename, so a crash never leaves a torn file). Fine for a
// one-person shop's volume. One process per file: don't point two servers at the same path.

import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import { KeyValueLicenseStore, type KvBackend, MemoryKv } from '../core/store.ts';

interface FileShape {
  version: 1;
  entries: Record<string, { value: string; expiresAt: number | null }>;
}

export class JsonFileKv implements KvBackend {
  readonly path: string;
  readonly #mem: MemoryKv;
  readonly #now: () => number;
  #queue: Promise<void> = Promise.resolve();

  private constructor(path: string, mem: MemoryKv, now: () => number) {
    this.path = path;
    this.#mem = mem;
    this.#now = now;
  }

  static async open(path: string, now: () => number = Date.now): Promise<JsonFileKv> {
    const mem = new MemoryKv(now);
    let text: string | null = null;
    try {
      text = await readFile(path, 'utf8');
    } catch (err) {
      if ((err as NodeJS.ErrnoException).code !== 'ENOENT') throw err;
    }
    if (text !== null) {
      const data = JSON.parse(text) as FileShape;
      if (data.version !== 1 || typeof data.entries !== 'object') throw new Error(`${path}: not a sayzap store file`);
      for (const [key, entry] of Object.entries(data.entries)) mem.entries.set(key, entry);
    }
    return new JsonFileKv(path, mem, now);
  }

  get(key: string): Promise<string | null> {
    return this.#mem.get(key);
  }

  async put(key: string, value: string, ttlSeconds?: number): Promise<void> {
    await this.#mem.put(key, value, ttlSeconds);
    await this.#persist();
  }

  async putIfAbsent(key: string, value: string, ttlSeconds?: number): Promise<string | null> {
    const existing = await this.#mem.putIfAbsent(key, value, ttlSeconds);
    if (existing === null) await this.#persist();
    return existing;
  }

  list(prefix: string): Promise<string[]> {
    return this.#mem.list(prefix);
  }

  /** Serializes writes; resolves once this change is on disk. */
  #persist(): Promise<void> {
    const run = this.#queue.catch(() => {}).then(() => this.#write());
    this.#queue = run;
    return run;
  }

  async #write(): Promise<void> {
    const now = this.#now();
    const entries: FileShape['entries'] = {};
    for (const [key, entry] of this.#mem.entries) {
      if (entry.expiresAt === null || entry.expiresAt > now) entries[key] = entry;
    }
    const data: FileShape = { version: 1, entries };
    await mkdir(dirname(this.path), { recursive: true });
    const tmp = `${this.path}.${process.pid}.tmp`;
    // Holds license keys and emails: owner-only permissions.
    await writeFile(tmp, `${JSON.stringify(data, null, 1)}\n`, { mode: 0o600 });
    await rename(tmp, this.path);
  }
}

export class JsonFileLicenseStore extends KeyValueLicenseStore {
  static async open(path: string, now: () => number = Date.now): Promise<JsonFileLicenseStore> {
    return new JsonFileLicenseStore(await JsonFileKv.open(path, now), now);
  }
}
