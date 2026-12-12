import { faBars, faDatabase, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Dialog, DialogBackdrop, DialogPanel, DialogTitle } from '@headlessui/react';
import { Link, router, usePage } from '@inertiajs/react';
import clsx from 'clsx';
import { useEffect, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';
import { setEpoch } from '../../lib/api';
import { useMediaQuery } from '../../lib/useMediaQuery';
import type { Nav } from '../../types';
import SqlConsole from '../sql/SqlConsole';
import NavTree from '../tree/NavTree';
import { useNavTree } from '../tree/useNavTree';
import Breadcrumbs from './Breadcrumbs';
import ConnectionChip from './ConnectionChip';
import LevelTabs from './LevelTabs';
import ThemeToggle from './ThemeToggle';
import Toasts from './Toasts';

const SIDEBAR_KEY = 'sidebarWidth';
const SIDEBAR_MIN = 200;
const SIDEBAR_MAX = 480;
const SIDEBAR_DEFAULT = 256;
const clamp = (width: number) => Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, width));

function savedWidth(): number {
    try {
        const saved = Number(localStorage.getItem(SIDEBAR_KEY));

        return saved ? clamp(saved) : SIDEBAR_DEFAULT;
    } catch {
        return SIDEBAR_DEFAULT;
    }
}

function rememberWidth(width: number): void {
    try {
        localStorage.setItem(SIDEBAR_KEY, String(width));
    } catch {
        // Private mode: the width lasts until the page closes.
    }
}

/** The drag handle between the tree and the page; arrow keys do the same for those without a mouse. */
function Resizer({ width, onChange }: { width: number; onChange: (width: number) => void }) {
    const [dragging, setDragging] = useState(false);

    const move = (event: PointerEvent<HTMLDivElement>) => {
        if (dragging) {
            onChange(clamp(event.clientX));
        }
    };

    const key = (event: KeyboardEvent<HTMLDivElement>) => {
        const step = event.shiftKey ? 48 : 16;
        const next =
            event.key === 'ArrowLeft'
                ? width - step
                : event.key === 'ArrowRight'
                  ? width + step
                  : event.key === 'Home'
                    ? SIDEBAR_MIN
                    : event.key === 'End'
                      ? SIDEBAR_MAX
                      : null;

        if (next !== null) {
            event.preventDefault();
            onChange(clamp(next));
            rememberWidth(clamp(next));
        }
    };

    return (
        <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Ancho del panel de bases de datos"
            aria-valuenow={width}
            aria-valuemin={SIDEBAR_MIN}
            aria-valuemax={SIDEBAR_MAX}
            tabIndex={0}
            onKeyDown={key}
            onPointerDown={(event) => {
                event.currentTarget.setPointerCapture(event.pointerId);
                setDragging(true);
            }}
            onPointerMove={move}
            onPointerUp={() => {
                setDragging(false);
                rememberWidth(width);
            }}
            className={clsx(
                'hidden w-1.5 shrink-0 cursor-col-resize touch-none bg-gray-200 transition-colors hover:bg-blue-400 focus-visible:bg-blue-500 focus-visible:outline-none md:block dark:bg-gray-700 dark:hover:bg-blue-500',
                dragging && 'bg-blue-500 dark:bg-blue-500',
            )}
        />
    );
}

function Workspace({ children }: { children: ReactNode }) {
    const nav = (usePage().props as { nav?: Nav }).nav;
    const tree = useNavTree(nav);
    const desktop = useMediaQuery('(min-width: 768px)');
    const [drawer, setDrawer] = useState(false);
    const [width, setWidth] = useState(savedWidth);

    // The drawer closes when a link of the tree takes the page somewhere else.
    useEffect(() => router.on('navigate', () => setDrawer(false)), []);

    return (
        <div className="flex h-dvh flex-col">
            <header className="flex h-12 shrink-0 items-center gap-2 bg-blue-700 px-2 text-white sm:px-3 dark:bg-blue-900">
                {!desktop && (
                    <button
                        type="button"
                        onClick={() => setDrawer(true)}
                        aria-label="Abrir el panel de bases de datos"
                        className="flex size-9 shrink-0 items-center justify-center rounded hover:bg-white/15"
                    >
                        <FontAwesomeIcon icon={faBars} />
                    </button>
                )}

                <Link href="/" className="flex shrink-0 items-center gap-2 font-bold">
                    <FontAwesomeIcon icon={faDatabase} />
                    <span className="hidden sm:inline">PostgreAdmin</span>
                </Link>

                <div className="min-w-0 flex-1">
                    <ConnectionChip />
                </div>

                <ThemeToggle onBar />
            </header>

            <div className="flex min-h-0 flex-1">
                {desktop && (
                    <>
                        <aside
                            style={{ width }}
                            className="flex shrink-0 flex-col bg-white dark:bg-gray-800"
                            aria-label="Panel de navegación"
                        >
                            <NavTree tree={tree} nav={nav} />
                        </aside>
                        <Resizer width={width} onChange={setWidth} />
                    </>
                )}

                <div className="flex min-w-0 flex-1 flex-col">
                    <Breadcrumbs nav={nav} />
                    <LevelTabs nav={nav} />
                    <main className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">{children}</main>
                    <SqlConsole nav={nav} />
                </div>
            </div>

            <Dialog open={drawer && !desktop} onClose={setDrawer} className="relative z-40">
                <DialogBackdrop
                    transition
                    className="fixed inset-0 bg-black/50 transition-opacity duration-200 data-closed:opacity-0"
                />
                <div className="fixed inset-0 flex">
                    <DialogPanel
                        transition
                        className="flex w-80 max-w-[85vw] flex-col bg-white shadow-xl transition-transform duration-200 data-closed:-translate-x-full dark:bg-gray-800"
                    >
                        <div className="flex h-12 shrink-0 items-center justify-between bg-blue-700 pr-2 pl-4 text-white dark:bg-blue-900">
                            <DialogTitle className="font-bold">PostgreAdmin</DialogTitle>
                            <button
                                type="button"
                                onClick={() => setDrawer(false)}
                                aria-label="Cerrar el panel"
                                className="flex size-9 items-center justify-center rounded hover:bg-white/15"
                            >
                                <FontAwesomeIcon icon={faXmark} />
                            </button>
                        </div>
                        <NavTree tree={tree} nav={nav} />
                    </DialogPanel>
                </div>
            </Dialog>

            <Toasts />
        </div>
    );
}

/**
 * The frame of every signed-in page. Inertia keeps it mounted between visits, so the tree and
 * the sidebar width survive navigation; a new connection (a new epoch) starts the tree afresh.
 */
export default function AppShell({ children }: { children: ReactNode }) {
    const epoch = usePage().props.epoch;

    // The server refuses requests from a tab that was left on another connection.
    useEffect(() => {
        setEpoch(epoch);
    }, [epoch]);

    return <Workspace key={epoch}>{children}</Workspace>;
}
