import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { ApiError, getJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { TREE_STALE } from '../../lib/sql';
import type { Kind, KindCount, Nav, ObjectEntry, ObjectPage, SchemaEntry } from '../../types';

export interface Branch<T> {
    /** `loading` with items already in place means "loading more". */
    status: 'loading' | 'ready' | 'error';
    items: T[];
    message?: string;
}

export interface ObjectBranch extends Branch<ObjectEntry> {
    total: number;
    filter: string;
}

interface TreeState {
    databases: Branch<string> | null;
    schemas: Record<string, Branch<SchemaEntry>>;
    counts: Record<string, Branch<KindCount>>;
    objects: Record<string, ObjectBranch>;
    expanded: Record<string, true>;
}

export const PAGE_SIZE = 100;

/** Names can hold any character, so a key is the JSON of its parts rather than a joined string. */
export const key = (...parts: string[]): string => JSON.stringify(parts);

const initial: TreeState = { databases: null, schemas: {}, counts: {}, objects: {}, expanded: {} };

type Outcome<T> = { data: T } | { message: string } | null;

function failure(error: unknown): { message: string } {
    return { message: error instanceof ApiError ? error.message : 'No se pudo cargar.' };
}

/**
 * The lazy navigation tree: databases, then schemas, then the folders of each kind, then objects.
 * Every level loads when it is first opened; the state outlives the sidebar being closed.
 */
export function useNavTree(nav: Nav | undefined) {
    const [state, setState] = useState<TreeState>(initial);
    // What was already asked for, so an open node is not fetched twice. Failures leave it so "Reintentar" works.
    const requested = useRef(new Set<string>());
    const inflight = useRef(new Map<string, AbortController>());

    /** Resolves to null when a newer request for the same id replaced this one, or the tree went away. */
    async function fetchJson<T>(id: string, url: string): Promise<Outcome<T>> {
        inflight.current.get(id)?.abort();

        const controller = new AbortController();

        inflight.current.set(id, controller);

        try {
            return { data: await getJson<T>(url, controller.signal) };
        } catch (error) {
            return controller.signal.aborted ? null : failure(error);
        } finally {
            if (inflight.current.get(id) === controller) {
                inflight.current.delete(id);
            }
        }
    }

    function once(id: string, load: () => Promise<boolean>): void {
        if (requested.current.has(id)) {
            return;
        }

        requested.current.add(id);
        void load().then((ok) => {
            if (!ok) {
                requested.current.delete(id);
            }
        });
    }

    async function loadDatabases(): Promise<boolean> {
        setState((s) => ({ ...s, databases: { status: 'loading', items: s.databases?.items ?? [] } }));

        const outcome = await fetchJson<string[]>('databases', urls.tree.databases());

        if (outcome) {
            setState((s) => ({
                ...s,
                databases:
                    'data' in outcome
                        ? { status: 'ready', items: outcome.data }
                        : { status: 'error', items: [], message: outcome.message },
            }));
        }

        return !!outcome && 'data' in outcome;
    }

    async function loadSchemas(database: string): Promise<boolean> {
        const id = key(database);

        setState((s) => ({ ...s, schemas: { ...s.schemas, [id]: { status: 'loading', items: [] } } }));

        const outcome = await fetchJson<SchemaEntry[]>(key('s', database), urls.tree.schemas(database));

        if (outcome) {
            setState((s) => ({
                ...s,
                schemas: {
                    ...s.schemas,
                    [id]:
                        'data' in outcome
                            ? { status: 'ready', items: outcome.data }
                            : { status: 'error', items: [], message: outcome.message },
                },
            }));
        }

        return !!outcome && 'data' in outcome;
    }

    async function loadCounts(database: string, schema: string): Promise<boolean> {
        const id = key(database, schema);

        setState((s) => ({ ...s, counts: { ...s.counts, [id]: { status: 'loading', items: [] } } }));

        const outcome = await fetchJson<KindCount[]>(key('c', database, schema), urls.tree.counts(database, schema));

        if (outcome) {
            setState((s) => ({
                ...s,
                counts: {
                    ...s.counts,
                    [id]:
                        'data' in outcome
                            ? { status: 'ready', items: outcome.data }
                            : { status: 'error', items: [], message: outcome.message },
                },
            }));
        }

        return !!outcome && 'data' in outcome;
    }

    async function loadObjects(
        database: string,
        schema: string,
        kind: Kind,
        filter: string,
        offset: number,
    ): Promise<boolean> {
        const id = key(database, schema, kind);
        const query = new URLSearchParams({ offset: String(offset), limit: String(PAGE_SIZE) });

        if (filter !== '') {
            query.set('filter', filter);
        }

        setState((s) => {
            const previous = s.objects[id];

            return {
                ...s,
                objects: {
                    ...s.objects,
                    [id]: {
                        status: 'loading',
                        items: offset > 0 ? (previous?.items ?? []) : [],
                        total: offset > 0 ? (previous?.total ?? 0) : 0,
                        filter,
                    },
                },
            };
        });

        const outcome = await fetchJson<ObjectPage>(
            key('o', database, schema, kind),
            urls.tree.objects(database, schema, kind, `?${query.toString()}`),
        );

        if (outcome) {
            setState((s) => {
                const previous = s.objects[id];
                const base = offset > 0 ? (previous?.items ?? []) : [];

                return {
                    ...s,
                    objects: {
                        ...s.objects,
                        [id]:
                            'data' in outcome
                                ? {
                                      status: 'ready',
                                      items: [...base, ...outcome.data.items],
                                      total: outcome.data.total,
                                      filter,
                                  }
                                : {
                                      status: 'error',
                                      items: base,
                                      total: previous?.total ?? 0,
                                      filter,
                                      message: outcome.message,
                                  },
                    },
                };
            });
        }

        return !!outcome && 'data' in outcome;
    }

    function open(...parts: string[]): void {
        const id = key(...parts);

        setState((s) => (s.expanded[id] ? s : { ...s, expanded: { ...s.expanded, [id]: true } }));
    }

    function ensureDatabases(): void {
        once('databases', loadDatabases);
    }

    function ensureSchemas(database: string): void {
        once(key('s', database), () => loadSchemas(database));
    }

    function ensureCounts(database: string, schema: string): void {
        once(key('c', database, schema), () => loadCounts(database, schema));
    }

    function ensureObjects(database: string, schema: string, kind: Kind): void {
        once(key('o', database, schema, kind), () => loadObjects(database, schema, kind, '', 0));
    }

    function toggle(parts: string[], load: () => void): void {
        const id = key(...parts);

        setState((s) => {
            const expanded = { ...s.expanded };

            if (expanded[id]) {
                delete expanded[id];
            } else {
                expanded[id] = true;
            }

            return { ...s, expanded };
        });
        load();
    }

    // What the render last saw, for the listener below, which outlives it.
    const latest = useRef(state);

    useEffect(() => {
        latest.current = state;
    });

    // Whatever was loaded may have changed: a database, schema or table was created, renamed or dropped.
    async function refreshLoaded(): Promise<void> {
        const loaded = latest.current;

        await loadDatabases();

        const parts = (id: string) => JSON.parse(id) as string[];

        Object.keys(loaded.schemas).forEach((id) => void loadSchemas(parts(id)[0]));
        Object.keys(loaded.counts).forEach((id) => {
            const [db, schema] = parts(id);

            void loadCounts(db, schema);
        });
        Object.entries(loaded.objects).forEach(([id, branch]) => {
            const [db, schema, kind] = parts(id);

            void loadObjects(db, schema, kind as Kind, branch.filter, 0);
        });
    }

    useEffect(() => {
        let wrote = false;
        const stopStart = router.on('start', (event) => {
            wrote = event.detail.visit.method !== 'get';
        });
        const stopSuccess = router.on('success', () => {
            if (wrote) {
                wrote = false;
                void refreshLoaded();
            }
        });
        // The SQL editor changes things without a visit.
        const stale = () => void refreshLoaded();

        window.addEventListener(TREE_STALE, stale);

        return () => {
            stopStart();
            stopSuccess();
            window.removeEventListener(TREE_STALE, stale);
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    const database = nav?.database;
    const schema = nav?.schema;
    const kind = nav?.kind;

    // Opens the path to the page being shown, so the tree follows the address bar.
    useEffect(() => {
        const running = inflight.current;
        const asked = requested.current;

        ensureDatabases();

        if (database) {
            open('d', database);
            ensureSchemas(database);

            if (schema) {
                open('s', database, schema);
                ensureCounts(database, schema);

                if (kind) {
                    open('k', database, schema, kind);
                    ensureObjects(database, schema, kind as Kind);
                }
            }
        }

        // Strict mode runs effects twice: the aborted requests have to be asked for again.
        return () => {
            running.forEach((controller) => controller.abort());
            running.clear();
            asked.clear();
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [database, schema, kind]);

    return {
        state,
        toggleDatabase: (name: string) => toggle(['d', name], () => ensureSchemas(name)),
        toggleSchema: (db: string, name: string) => toggle(['s', db, name], () => ensureCounts(db, name)),
        toggleKind: (db: string, name: string, folder: Kind) =>
            toggle(['k', db, name, folder], () => ensureObjects(db, name, folder)),
        retryDatabases: () => {
            requested.current.delete('databases');
            ensureDatabases();
        },
        retrySchemas: (db: string) => {
            requested.current.delete(key('s', db));
            ensureSchemas(db);
        },
        retryCounts: (db: string, name: string) => {
            requested.current.delete(key('c', db, name));
            ensureCounts(db, name);
        },
        filterObjects: (db: string, name: string, folder: Kind, filter: string) => {
            requested.current.add(key('o', db, name, folder));
            void loadObjects(db, name, folder, filter, 0);
        },
        moreObjects: (db: string, name: string, folder: Kind) => {
            const branch = state.objects[key(db, name, folder)];

            if (branch && branch.status !== 'loading') {
                void loadObjects(db, name, folder, branch.filter, branch.items.length);
            }
        },
    };
}

export type NavTreeController = ReturnType<typeof useNavTree>;
