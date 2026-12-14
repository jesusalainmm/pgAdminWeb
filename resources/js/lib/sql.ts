import { useSyncExternalStore } from 'react';
import type { BrowseColumn, ForeignKeyLink } from '../types';

export type TransactionState = 'idle' | 'active' | 'failed';

export interface DbError {
    message: string;
    code: string;
    detail: string | null;
    hint: string | null;
    /** In characters of the script that was run, from 1. */
    position: number | null;
}

export interface Notice {
    severity: string;
    message: string;
    detail: string | null;
}

export interface StatementResult {
    sql: string;
    verb: string;
    columns: { name: string; dataType: string | null }[];
    rows: (string | null)[][];
    /** The `[row, column]` cells whose value was cut. */
    truncated: [number, number][];
    hasMore: boolean;
    total: number | null;
    affected: number | null;
    durationMs: number;
    notices: Notice[];
    error: DbError | null;
    /** Set when the rows can be edited where they are shown. */
    editable: Editable | null;
}

/** The table a result shows, when its rows are rows of one table and carry its key. */
export interface Editable {
    schema: string;
    table: string;
    /** For each column of the result, the column of the table it shows; null for a computed one. */
    columns: (BrowseColumn | null)[];
    /** Where in a row the key's columns are, in the key's order. */
    key: number[];
    foreignKeys: ForeignKeyLink[];
}

export type ChangeReply =
    | {
          status: 'saved';
          /** What the columns asked for hold now. */
          values: (string | null)[];
          truncated: number[];
          transaction: TransactionState;
      }
    | { status: 'busy' }
    | { status: 'refused'; error: string };

export type Risk = 'drop' | 'truncate' | 'alter_drop' | 'delete_all' | 'update_all';

/** What a statement that needs a yes does. */
export const RISK_LABELS: Record<Risk, string> = {
    drop: 'DROP: elimina un objeto y lo que contiene.',
    truncate: 'TRUNCATE: borra todas las filas.',
    alter_drop: 'ALTER … DROP: elimina una columna, restricción u otra parte.',
    delete_all: 'DELETE sin WHERE: borra todas las filas.',
    update_all: 'UPDATE sin WHERE: cambia todas las filas.',
};

export interface RiskyStatement {
    number: number;
    sql: string;
    reasons: Risk[];
}

export interface DoneReply {
    status: 'done';
    results: StatementResult[];
    skipped: number;
    transaction: TransactionState;
    lostTransaction: boolean;
}

export interface PlanReply {
    status: 'plan';
    /** PostgreSQL's plan as JSON text; null when it refused. */
    plan: string | null;
    analyzed: boolean;
    notices: Notice[];
    error: DbError | null;
    transaction: TransactionState;
    lostTransaction: boolean;
}

export type ExplainReply = PlanReply | { status: 'busy' } | { status: 'refused'; error: string };

export type RunReply =
    | DoneReply
    | { status: 'confirm'; statements: RiskyStatement[] }
    | { status: 'busy' }
    | { status: 'refused'; error: string };

export interface HistoryEntry {
    id: number;
    connection: string;
    database: string;
    sql: string;
    succeeded: boolean;
    durationMs: number;
    at: string;
}

export interface Bookmark {
    id: number;
    name: string;
    database: string;
    sql: string;
}

/** Told to whatever lists databases, schemas and tables, after a script that may have changed them. */
export const TREE_STALE = 'pgweb:tree-stale';

/** Statements that can create, rename or drop something, or make another transaction's creations visible. */
const STRUCTURAL = new Set(['CREATE', 'DROP', 'ALTER', 'DO', 'CALL', 'IMPORT', 'COMMIT', 'END', 'ROLLBACK', 'ABORT']);
/** Statements that leave data and structure as they were. */
const READS = new Set(['SELECT', 'SHOW', 'VALUES', 'TABLE', 'EXPLAIN', 'BEGIN', 'START', 'SET', 'RESET', 'SAVEPOINT']);

/** What the statements that worked may have changed. */
export function changed(results: StatementResult[]): { structure: boolean; data: boolean } {
    const worked = results.filter((result) => !result.error);

    return {
        structure: worked.some((result) => STRUCTURAL.has(result.verb)),
        data: worked.some((result) => !READS.has(result.verb)),
    };
}

export interface Completion {
    defaultSchema: string | null;
    tables: { schema: string; name: string; columns: string[] }[];
    truncated: boolean;
}

/** What an editor page holds: it outlives visits to other pages, and a run that ends after one of them. */
export interface Workspace {
    draft: string;
    running: boolean;
    reply: DoneReply | ExplainReply | null;
    /** The script behind `reply`, and where it starts in the editor, to take the person to an error. */
    ran: { sql: string; from: number } | null;
}

const DRAFT = 'sql:draft:';
const TAB = 'sql:tab';
const workspaces = new Map<string, Workspace>();
const transactions = new Map<string, TransactionState>();
const listeners = new Set<() => void>();
let tab: string | null = null;

function subscribe(listener: () => void): () => void {
    listeners.add(listener);

    return () => listeners.delete(listener);
}

function notify(): void {
    listeners.forEach((listener) => listener());
}

/** Storage is a convenience: in private mode, or when full, things last as long as the page. */
function stored(action: () => void): void {
    try {
        action();
    } catch {
        // Nothing to do: the value stays in memory.
    }
}

/**
 * The id of this browser tab's editor connection. It is taken out of storage while the page is open and put back when
 * it closes: a reload finds it (and its open transaction), but a duplicated tab gets one of its own.
 */
export function tabId(): string {
    if (tab) {
        return tab;
    }

    stored(() => {
        tab = sessionStorage.getItem(TAB);
        sessionStorage.removeItem(TAB);
    });
    tab ??= Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, '0')).join(
        '',
    );

    window.addEventListener('pagehide', () => stored(() => sessionStorage.setItem(TAB, tab ?? '')));
    window.addEventListener('pageshow', () => stored(() => sessionStorage.removeItem(TAB)));

    return tab;
}

/** The workspace under `key`, made with `initial` as its script the first time. */
export function workspace(key: string, initial: string): Workspace {
    let found = workspaces.get(key);

    if (!found) {
        let draft: string | null = null;

        stored(() => {
            draft = sessionStorage.getItem(DRAFT + key);
        });
        found = { draft: draft ?? initial, running: false, reply: null, ran: null };
        workspaces.set(key, found);
    }

    return found;
}

export function useWorkspace(key: string, initial: string): Workspace {
    return useSyncExternalStore(subscribe, () => workspace(key, initial));
}

export function updateWorkspace(key: string, changes: Partial<Workspace>): void {
    const current = workspaces.get(key);

    if (current) {
        workspaces.set(key, { ...current, ...changes });
        notify();
    }
}

/** Keeps what is being typed. It doesn't notify: the editor already shows it. */
export function saveDraft(key: string, draft: string): void {
    const current = workspaces.get(key);

    if (!current) {
        return;
    }

    current.draft = draft;
    stored(() => {
        // A script that sets a password is not written to the browser's storage.
        if (/password/i.test(draft)) {
            sessionStorage.removeItem(DRAFT + key);
        } else {
            sessionStorage.setItem(DRAFT + key, draft);
        }
    });
}

export function useTransaction(key: string): TransactionState {
    return useSyncExternalStore(subscribe, () => transactions.get(key) ?? 'idle');
}

export function setTransaction(key: string, state: TransactionState): void {
    transactions.set(key, state);
    notify();
}

/** Drops every script and result, on the way to the login. */
export function forgetSql(): void {
    workspaces.clear();
    transactions.clear();
    stored(() => {
        Object.keys(sessionStorage)
            .filter((key) => key.startsWith(DRAFT))
            .forEach((key) => sessionStorage.removeItem(key));
    });
}
