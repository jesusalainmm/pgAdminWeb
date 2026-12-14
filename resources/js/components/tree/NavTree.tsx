import {
    faChevronDown,
    faChevronRight,
    faCircleExclamation,
    faDatabase,
    faFolder,
    faFolderOpen,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Link } from '@inertiajs/react';
import clsx from 'clsx';
import { useEffect, useState, type ReactNode } from 'react';
import { urls } from '../../lib/navigation';
import { KIND_LABELS, RELATION_KINDS, type Kind, type Nav, type ObjectEntry } from '../../types';
import { KIND_ICONS } from './icons';
import { key, type Branch, type NavTreeController } from './useNavTree';

/** Indentation of each level, in rem. */
const INDENT = 0.875;

interface RowProps {
    level: number;
    open?: boolean;
    expandable: boolean;
    onToggle?: () => void;
    toggleLabel?: string;
    current?: boolean;
    dim?: boolean;
    children: ReactNode;
    aside?: ReactNode;
}

/** One line of the tree: a chevron that opens it, and the label, which is a link where the object has a page. */
function Row({ level, open, expandable, onToggle, toggleLabel, current, dim, children, aside }: RowProps) {
    return (
        <div
            className={clsx(
                'group flex items-center gap-1 rounded pr-2 text-sm',
                current
                    ? 'bg-blue-100 font-medium text-blue-900 dark:bg-blue-900/40 dark:text-blue-100'
                    : 'hover:bg-gray-100 dark:hover:bg-gray-700/60',
                dim && !current && 'text-gray-500 dark:text-gray-400',
            )}
            style={{ paddingLeft: `${level * INDENT}rem` }}
        >
            {expandable ? (
                <button
                    type="button"
                    onClick={onToggle}
                    aria-expanded={open}
                    aria-label={toggleLabel}
                    className="flex h-7 w-6 shrink-0 items-center justify-center rounded text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-white"
                >
                    <FontAwesomeIcon icon={open ? faChevronDown : faChevronRight} className="size-3" />
                </button>
            ) : (
                <span className="w-6 shrink-0" />
            )}
            {children}
            {aside}
        </div>
    );
}

function Count({ value }: { value: number }) {
    return (
        <span className="ml-auto shrink-0 rounded-full bg-gray-200 px-1.5 text-xs text-gray-600 tabular-nums dark:bg-gray-700 dark:text-gray-300">
            {value}
        </span>
    );
}

function Note({ level, children }: { level: number; children: ReactNode }) {
    return (
        <p
            className="py-1 pr-2 text-xs text-gray-500 dark:text-gray-400"
            style={{ paddingLeft: `${level * INDENT + 1.5}rem` }}
        >
            {children}
        </p>
    );
}

/** What stands in for a level that is loading, failed or empty. Null when the branch has items to show. */
function Status<T>({
    branch,
    level,
    empty,
    onRetry,
}: {
    branch: Branch<T> | undefined;
    level: number;
    empty: string;
    onRetry: () => void;
}) {
    if (!branch || (branch.status === 'loading' && branch.items.length === 0)) {
        return (
            <Note level={level}>
                <span role="status">Cargando…</span>
            </Note>
        );
    }

    if (branch.status === 'error') {
        return (
            <Note level={level}>
                <FontAwesomeIcon icon={faCircleExclamation} className="mr-1 text-red-500" />
                {branch.message}{' '}
                <button type="button" onClick={onRetry} className="text-blue-700 underline dark:text-blue-300">
                    Reintentar
                </button>
            </Note>
        );
    }

    return branch.items.length === 0 ? <Note level={level}>{empty}</Note> : null;
}

/** Where a click on an object of the tree goes: routines and types are addressed by their OID. */
function objectUrl(database: string, schema: string, kind: Kind, entry: ObjectEntry): string {
    if (kind === 'functions' || kind === 'procedures') {
        return urls.routine(database, entry.id ?? 0);
    }

    if (kind === 'types' || kind === 'domains') {
        return urls.type(database, entry.id ?? 0);
    }

    return urls.relationHome(database, schema, kind, entry.name);
}

function Folder({
    tree,
    nav,
    database,
    schema,
    kind,
    count,
}: {
    tree: NavTreeController;
    nav: Nav | undefined;
    database: string;
    schema: string;
    kind: Kind;
    count: number;
}) {
    const id = key(database, schema, kind);
    const open = !!tree.state.expanded[key('k', database, schema, kind)];
    const branch = tree.state.objects[id];
    const [text, setText] = useState('');
    const isRelation = RELATION_KINDS.includes(kind);
    const showFilter = open && (count > 15 || text !== '');

    // Asks the server once typing pauses; the folder holds thousands of names in a big schema.
    useEffect(() => {
        if (text === (branch?.filter ?? '')) {
            return;
        }

        const timer = setTimeout(() => tree.filterObjects(database, schema, kind, text), 250);

        return () => clearTimeout(timer);
    }, [text, branch?.filter, tree, database, schema, kind]);

    return (
        <li>
            <Row
                level={3}
                open={open}
                expandable
                onToggle={() => tree.toggleKind(database, schema, kind)}
                toggleLabel={`${open ? 'Contraer' : 'Expandir'} ${KIND_LABELS[kind]}`}
            >
                <button
                    type="button"
                    onClick={() => tree.toggleKind(database, schema, kind)}
                    className="flex min-w-0 flex-1 items-center gap-2 py-1 text-left"
                >
                    <FontAwesomeIcon icon={KIND_ICONS[kind]} className="size-3.5 shrink-0 text-gray-500" />
                    <span className="truncate">{KIND_LABELS[kind]}</span>
                </button>
                <Count value={count} />
            </Row>

            {open && (
                <div>
                    {showFilter && (
                        <div className="py-1 pr-2" style={{ paddingLeft: `${4 * INDENT + 0.5}rem` }}>
                            <input
                                type="search"
                                value={text}
                                onChange={(event) => setText(event.target.value)}
                                placeholder="Filtrar…"
                                aria-label={`Filtrar ${KIND_LABELS[kind].toLowerCase()}`}
                                className="w-full rounded border border-gray-300 bg-white px-2 py-1 text-xs dark:border-gray-600 dark:bg-gray-900"
                            />
                        </div>
                    )}

                    <Status
                        branch={branch}
                        level={4}
                        empty={text === '' ? 'Vacío' : 'Sin coincidencias'}
                        onRetry={() => tree.filterObjects(database, schema, kind, text)}
                    />

                    <ul>
                        {branch?.items.map((entry) => {
                            const current =
                                nav?.database === database &&
                                nav.schema === schema &&
                                nav.kind === kind &&
                                nav.object === entry.name;

                            return (
                                <li key={`${entry.name}\u0000${entry.detail ?? ''}\u0000${entry.id ?? ''}`}>
                                    <Row level={4} expandable={false} current={current}>
                                        {isRelation || entry.id !== null ? (
                                            <Link
                                                href={objectUrl(database, schema, kind, entry)}
                                                aria-current={current ? 'page' : undefined}
                                                className="min-w-0 flex-1 truncate py-1"
                                                title={`${entry.name}${entry.detail ?? ''}`}
                                            >
                                                {entry.name}
                                                {entry.detail && (
                                                    <span className="text-gray-500 dark:text-gray-400">
                                                        {entry.detail}
                                                    </span>
                                                )}
                                            </Link>
                                        ) : (
                                            <span className="min-w-0 flex-1 truncate py-1" title={entry.name}>
                                                {entry.name}
                                            </span>
                                        )}
                                    </Row>
                                </li>
                            );
                        })}
                    </ul>

                    {branch && branch.status !== 'error' && branch.items.length < branch.total && (
                        <div style={{ paddingLeft: `${4 * INDENT + 1.5}rem` }} className="py-1">
                            <button
                                type="button"
                                disabled={branch.status === 'loading'}
                                onClick={() => tree.moreObjects(database, schema, kind)}
                                className="text-xs text-blue-700 underline disabled:opacity-60 dark:text-blue-300"
                            >
                                {branch.status === 'loading'
                                    ? 'Cargando…'
                                    : `Cargar más (${branch.total - branch.items.length} restantes)`}
                            </button>
                        </div>
                    )}
                </div>
            )}
        </li>
    );
}

function SchemaNode({
    tree,
    nav,
    database,
    name,
    system,
}: {
    tree: NavTreeController;
    nav: Nav | undefined;
    database: string;
    name: string;
    system: boolean;
}) {
    const open = !!tree.state.expanded[key('s', database, name)];
    const counts = tree.state.counts[key(database, name)];
    const current = nav?.database === database && nav.schema === name && !nav.kind;

    return (
        <li>
            <Row
                level={2}
                open={open}
                expandable
                onToggle={() => tree.toggleSchema(database, name)}
                toggleLabel={`${open ? 'Contraer' : 'Expandir'} el esquema ${name}`}
                current={current}
                dim={system}
            >
                <Link
                    href={urls.schema(database, name)}
                    aria-current={current ? 'page' : undefined}
                    className="flex min-w-0 flex-1 items-center gap-2 py-1"
                    title={name}
                >
                    <FontAwesomeIcon
                        icon={open ? faFolderOpen : faFolder}
                        className="size-3.5 shrink-0 text-amber-500"
                    />
                    <span className="truncate">{name}</span>
                </Link>
            </Row>

            {open && (
                <div>
                    <Status branch={counts} level={3} empty="Vacío" onRetry={() => tree.retryCounts(database, name)} />
                    <ul>
                        {counts?.items
                            .filter((entry) => entry.count > 0)
                            .map((entry) => (
                                <Folder
                                    key={entry.kind}
                                    tree={tree}
                                    nav={nav}
                                    database={database}
                                    schema={name}
                                    kind={entry.kind}
                                    count={entry.count}
                                />
                            ))}
                    </ul>
                    {counts?.status === 'ready' && counts.items.every((entry) => entry.count === 0) && (
                        <Note level={3}>Sin objetos</Note>
                    )}
                </div>
            )}
        </li>
    );
}

function DatabaseNode({ tree, nav, name }: { tree: NavTreeController; nav: Nav | undefined; name: string }) {
    const open = !!tree.state.expanded[key('d', name)];
    const schemas = tree.state.schemas[key(name)];
    const current = nav?.database === name && !nav.schema;

    return (
        <li>
            <Row
                level={0}
                open={open}
                expandable
                onToggle={() => tree.toggleDatabase(name)}
                toggleLabel={`${open ? 'Contraer' : 'Expandir'} la base de datos ${name}`}
                current={current}
            >
                <Link
                    href={urls.database(name)}
                    aria-current={current ? 'page' : undefined}
                    className="flex min-w-0 flex-1 items-center gap-2 py-1"
                    title={name}
                >
                    <FontAwesomeIcon icon={faDatabase} className="size-3.5 shrink-0 text-blue-600 dark:text-blue-400" />
                    <span className="truncate">{name}</span>
                </Link>
            </Row>

            {open && (
                <div>
                    <Status
                        branch={schemas}
                        level={1}
                        empty="Sin esquemas visibles"
                        onRetry={() => tree.retrySchemas(name)}
                    />
                    <ul>
                        {schemas?.items.map((schema) => (
                            <SchemaNode
                                key={schema.name}
                                tree={tree}
                                nav={nav}
                                database={name}
                                name={schema.name}
                                system={schema.system}
                            />
                        ))}
                    </ul>
                </div>
            )}
        </li>
    );
}

export default function NavTree({ tree, nav }: { tree: NavTreeController; nav: Nav | undefined }) {
    const [filter, setFilter] = useState('');
    const databases = tree.state.databases;
    const needle = filter.trim().toLowerCase();
    const visible = databases?.items.filter((name) => name.toLowerCase().includes(needle)) ?? [];

    return (
        <nav aria-label="Bases de datos" className="flex min-h-0 flex-1 flex-col">
            <div className="shrink-0 border-b border-gray-200 p-2 dark:border-gray-700">
                <h2 className="mb-1.5 px-1 text-xs font-semibold tracking-wide text-gray-500 uppercase dark:text-gray-400">
                    Bases de datos
                </h2>
                <input
                    type="search"
                    value={filter}
                    onChange={(event) => setFilter(event.target.value)}
                    placeholder="Filtrar bases de datos…"
                    aria-label="Filtrar bases de datos"
                    className="w-full rounded border border-gray-300 bg-white px-2 py-1.5 text-sm dark:border-gray-600 dark:bg-gray-900"
                />
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
                <Status
                    branch={databases ?? undefined}
                    level={0}
                    empty="Sin bases de datos"
                    onRetry={tree.retryDatabases}
                />
                {databases?.status === 'ready' && needle !== '' && visible.length === 0 && (
                    <Note level={0}>Sin coincidencias</Note>
                )}
                <ul>
                    {visible.map((name) => (
                        <DatabaseNode key={name} tree={tree} nav={nav} name={name} />
                    ))}
                </ul>
            </div>
        </nav>
    );
}
