import { faChevronDown, faChevronUp, faTerminal } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { router, usePage } from '@inertiajs/react';
import { lazy, Suspense, useState, type PointerEvent, type KeyboardEvent } from 'react';
import type { Nav } from '../../types';

// The editor and what it needs weigh more than the rest of the app: they are only fetched once it is opened.
const SqlWorkspace = lazy(() => import('./SqlWorkspace'));

const OPEN_KEY = 'console:open';
const HEIGHT_KEY = 'console:height';
const MIN = 160;
const clamp = (height: number) => Math.max(MIN, Math.min(height, Math.round(window.innerHeight * 0.8)));

function remember(key: string, value: string): void {
    try {
        localStorage.setItem(key, value);
    } catch {
        // Private mode: the choice lasts until the page closes.
    }
}

function remembered(key: string): string | null {
    try {
        return localStorage.getItem(key);
    } catch {
        return null;
    }
}

/**
 * phpMyAdmin's console: an editor at the foot of every page, on the database being looked at. It shares the tab's
 * connection with the SQL page, so a transaction opened in one is the same in the other.
 */
export default function SqlConsole({ nav }: { nav: Nav | undefined }) {
    const { component, props } = usePage();
    const [open, setOpen] = useState(() => remembered(OPEN_KEY) === '1');
    const [height, setHeight] = useState(() => clamp(Number(remembered(HEIGHT_KEY)) || 360));
    const [dragging, setDragging] = useState(false);
    const database = nav?.database || props.connection?.database;

    // The SQL page is already an editor; a second one below it would only confuse.
    // Those pages have an editor of their own.
    if (!database || component === 'Sql/Editor' || component === 'QueryBuilder/Index') {
        return null;
    }

    const resize = (next: number) => {
        setHeight(clamp(next));
        remember(HEIGHT_KEY, String(clamp(next)));
    };

    const toggle = () => {
        setOpen(!open);
        remember(OPEN_KEY, open ? '0' : '1');
    };

    return (
        <section aria-label="Consola SQL" className="shrink-0 border-t border-gray-200 dark:border-gray-700">
            {open && (
                <div
                    role="separator"
                    aria-orientation="horizontal"
                    aria-label="Alto de la consola"
                    aria-valuenow={height}
                    aria-valuemin={MIN}
                    tabIndex={0}
                    onKeyDown={(event: KeyboardEvent) => {
                        if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
                            event.preventDefault();
                            resize(height + (event.key === 'ArrowUp' ? 32 : -32));
                        }
                    }}
                    onPointerDown={(event: PointerEvent<HTMLDivElement>) => {
                        event.currentTarget.setPointerCapture(event.pointerId);
                        setDragging(true);
                    }}
                    onPointerMove={(event) => {
                        if (dragging) {
                            resize(window.innerHeight - event.clientY);
                        }
                    }}
                    onPointerUp={() => setDragging(false)}
                    className="h-1.5 cursor-row-resize touch-none bg-gray-200 hover:bg-blue-400 focus-visible:bg-blue-500 focus-visible:outline-none dark:bg-gray-700 dark:hover:bg-blue-500"
                />
            )}
            <button
                type="button"
                onClick={toggle}
                aria-expanded={open}
                className="flex w-full items-center gap-2 bg-white px-4 py-1.5 text-left text-sm font-medium dark:bg-gray-800"
            >
                <FontAwesomeIcon icon={faTerminal} />
                Consola SQL
                <span className="truncate font-mono text-xs font-normal text-gray-500 dark:text-gray-400">
                    {database}
                </span>
                <FontAwesomeIcon icon={open ? faChevronDown : faChevronUp} className="ml-auto" />
            </button>
            {open && (
                <div style={{ height }} className="max-h-[80dvh] overflow-y-auto p-3">
                    <Suspense
                        fallback={<p className="text-sm text-gray-500 dark:text-gray-400">Cargando el editor…</p>}
                    >
                        <SqlWorkspace
                            key={database}
                            place={`console:${database}`}
                            database={database}
                            initial=""
                            compact
                            // What is on screen may be what the script just changed.
                            onWrite={() => router.reload()}
                        />
                    </Suspense>
                </div>
            )}
        </section>
    );
}
