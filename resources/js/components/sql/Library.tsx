import { faCircleCheck, faCircleXmark, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useEffect, useEffectEvent, useState } from 'react';
import { getJson, sendJson } from '../../lib/api';
import { formatMoment } from '../../lib/format';
import { urls } from '../../lib/navigation';
import type { Bookmark, HistoryEntry } from '../../lib/sql';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { SearchBox } from '../ui/Table';

const scriptClass =
    'mt-1 max-h-24 overflow-auto rounded bg-gray-100 p-2 font-mono text-xs whitespace-pre-wrap break-all dark:bg-gray-900';

const reason = (error: unknown) => (error instanceof Error ? error.message : 'No se pudo completar.');

/** Loads a list every time a dialog is opened, so it shows what ran a moment ago. */
function useList<T>(url: string) {
    const [items, setItems] = useState<T[] | null>(null);
    const [error, setError] = useState('');
    const load = useEffectEvent((signal: AbortSignal) => {
        getJson<T[]>(url, signal)
            .then(setItems)
            .catch((failure: unknown) => {
                if (!signal.aborted) {
                    setError(reason(failure));
                }
            });
    });

    useEffect(() => {
        const controller = new AbortController();

        load(controller.signal);

        return () => controller.abort();
    }, [url]);

    return { items, setItems, error, setError };
}

const matches = (text: string, filter: string) => text.toLowerCase().includes(filter.trim().toLowerCase());

interface ListProps {
    onUse: (sql: string) => void;
    onClose: () => void;
}

function HistoryList({ onUse, onClose }: ListProps) {
    const { items, setItems, error, setError } = useList<HistoryEntry>(urls.sqlHistory());
    const [filter, setFilter] = useState('');
    const [clearing, setClearing] = useState(false);
    const shown = items?.filter((entry) => matches(`${entry.sql} ${entry.database}`, filter));

    const clear = async () => {
        try {
            await sendJson('DELETE', urls.sqlHistory());
            setItems([]);
        } catch (failure) {
            setError(reason(failure));
        }

        setClearing(false);
    };

    return (
        <>
            <ModalBody>
                <SearchBox value={filter} onChange={setFilter} label="Buscar en el historial" />
                <FormError message={error} />
                {!shown && !error && <p className="text-sm text-gray-500">Cargando…</p>}
                {shown?.length === 0 && <p className="text-sm text-gray-500">No hay nada que mostrar.</p>}
                <ul className="space-y-3">
                    {shown?.map((entry) => (
                        <li key={entry.id}>
                            <div className="flex flex-wrap items-center gap-x-2 text-xs text-gray-500 dark:text-gray-400">
                                <FontAwesomeIcon
                                    icon={entry.succeeded ? faCircleCheck : faCircleXmark}
                                    title={entry.succeeded ? 'Sin errores' : 'Con errores'}
                                    className={entry.succeeded ? 'text-green-600' : 'text-red-600'}
                                />
                                <span>{formatMoment(entry.at)}</span>
                                <span className="font-mono">{entry.database}</span>
                                <span>{entry.connection}</span>
                                <span>{entry.durationMs.toLocaleString('es')} ms</span>
                                <button
                                    type="button"
                                    onClick={() => onUse(entry.sql)}
                                    className="ml-auto font-medium text-blue-700 underline dark:text-blue-300"
                                >
                                    Usar
                                </button>
                            </div>
                            <pre className={scriptClass}>{entry.sql}</pre>
                        </li>
                    ))}
                </ul>
            </ModalBody>
            <ModalFooter>
                <Button variant="secondary" onClick={() => setClearing(true)} disabled={!items?.length}>
                    Vaciar historial
                </Button>
                <Button variant="secondary" onClick={onClose}>
                    Cerrar
                </Button>
            </ModalFooter>
            <ConfirmDialog
                open={clearing}
                title="¿Vaciar el historial?"
                confirmLabel="Vaciar"
                onClose={() => setClearing(false)}
                onConfirm={() => void clear()}
            >
                <p>Se borrará todo tu historial de consultas. No afecta a las bases de datos.</p>
            </ConfirmDialog>
        </>
    );
}

function BookmarkList({ onUse, onClose }: ListProps) {
    const { items, setItems, error, setError } = useList<Bookmark>(urls.sqlBookmarks());
    const [filter, setFilter] = useState('');
    const [removing, setRemoving] = useState<Bookmark | null>(null);
    const shown = items?.filter((bookmark) => matches(`${bookmark.name} ${bookmark.sql}`, filter));

    const remove = async (bookmark: Bookmark) => {
        try {
            await sendJson('DELETE', urls.sqlBookmark(bookmark.id));
            setItems((current) => current?.filter((other) => other.id !== bookmark.id) ?? null);
        } catch (failure) {
            setError(reason(failure));
        }

        setRemoving(null);
    };

    return (
        <>
            <ModalBody>
                <SearchBox value={filter} onChange={setFilter} label="Buscar en los marcadores" />
                <FormError message={error} />
                {!shown && !error && <p className="text-sm text-gray-500">Cargando…</p>}
                {shown?.length === 0 && <p className="text-sm text-gray-500">No hay marcadores que mostrar.</p>}
                <ul className="space-y-3">
                    {shown?.map((bookmark) => (
                        <li key={bookmark.id}>
                            <div className="flex flex-wrap items-center gap-x-2 text-sm">
                                <span className="font-medium break-all">{bookmark.name}</span>
                                <span className="font-mono text-xs text-gray-500 dark:text-gray-400">
                                    {bookmark.database}
                                </span>
                                <button
                                    type="button"
                                    onClick={() => onUse(bookmark.sql)}
                                    className="ml-auto text-xs font-medium text-blue-700 underline dark:text-blue-300"
                                >
                                    Usar
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setRemoving(bookmark)}
                                    aria-label={`Eliminar el marcador ${bookmark.name}`}
                                    className="flex size-8 items-center justify-center rounded text-red-600 hover:bg-red-50 dark:hover:bg-red-950"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </div>
                            <pre className={scriptClass}>{bookmark.sql}</pre>
                        </li>
                    ))}
                </ul>
            </ModalBody>
            <ModalFooter>
                <Button variant="secondary" onClick={onClose}>
                    Cerrar
                </Button>
            </ModalFooter>
            <ConfirmDialog
                open={removing !== null}
                title="¿Eliminar el marcador?"
                confirmLabel="Eliminar"
                onClose={() => setRemoving(null)}
                onConfirm={() => {
                    if (removing) {
                        void remove(removing);
                    }
                }}
            >
                <p>
                    Se eliminará <strong className="break-all">{removing?.name}</strong>.
                </p>
            </ConfirmDialog>
        </>
    );
}

function SaveForm({ sql, database, onClose }: { sql: string; database: string; onClose: () => void }) {
    const [name, setName] = useState('');
    const [error, setError] = useState('');
    const [busy, setBusy] = useState(false);

    const save = async () => {
        setBusy(true);

        try {
            await sendJson('POST', urls.sqlBookmarks(), { payload: JSON.stringify({ name, database, sql }) });
            onClose();
        } catch (failure) {
            setError(reason(failure));
            setBusy(false);
        }
    };

    return (
        <form
            className="contents"
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <ModalBody>
                <FormError message={error} />
                <label className="block text-xs font-medium text-gray-600 dark:text-gray-300">
                    Nombre
                    <input
                        className={`${inputClass} mt-1`}
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        maxLength={80}
                        autoFocus
                        required
                    />
                </label>
                <pre className={scriptClass}>{sql}</pre>
                <p className="text-xs text-gray-500 dark:text-gray-400">
                    Se guarda cifrado, tal como está escrito. No incluyas contraseñas que no quieras conservar.
                </p>
            </ModalBody>
            <ModalFooter>
                <Button variant="secondary" onClick={onClose}>
                    Cancelar
                </Button>
                <Button type="submit" disabled={busy || name.trim() === ''}>
                    Guardar
                </Button>
            </ModalFooter>
        </form>
    );
}

export type LibraryView = { view: 'history' } | { view: 'bookmarks' } | { view: 'save'; sql: string };

const TITLES = { history: 'Historial', bookmarks: 'Marcadores', save: 'Guardar como marcador' };

interface Props {
    open: LibraryView | null;
    database: string;
    onUse: (sql: string) => void;
    onClose: () => void;
}

/** The history of what ran, the saved scripts, and saving one. */
export default function Library({ open, database, onUse, onClose }: Props) {
    const use = (sql: string) => {
        onUse(sql);
        onClose();
    };

    return (
        <Modal open={open !== null} onClose={onClose} title={open ? TITLES[open.view] : ''} size="lg">
            {open?.view === 'history' && <HistoryList onUse={use} onClose={onClose} />}
            {open?.view === 'bookmarks' && <BookmarkList onUse={use} onClose={onClose} />}
            {open?.view === 'save' && <SaveForm sql={open.sql} database={database} onClose={onClose} />}
        </Modal>
    );
}
