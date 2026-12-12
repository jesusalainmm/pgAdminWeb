import { faCheck } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import clsx from 'clsx';
import { useEffect, useId, useRef, useState, type KeyboardEvent, type RefObject } from 'react';
import { getJson } from '../../lib/api';
import type { ReferenceChoice, ReferenceChoices, ReferenceReply } from '../../types';

/** How long a person has to stop typing before the table is asked. */
const DEBOUNCE_MS = 250;

function fetchReply(endpoint: string, params: Record<string, string>, signal?: AbortSignal) {
    const query = new URLSearchParams(params).toString();

    return getJson<ReferenceReply>(query ? `${endpoint}?${query}` : endpoint, signal);
}

/** What the typed text came to when it was looked up in the table. */
type Verdict = { text: string; state: 'checking' | 'missing' | 'empty' };

interface Props {
    /** Where the values come from: the `references` URL of the column. */
    endpoint: string;
    /** What a screen reader calls the field. */
    label: string;
    id?: string;
    /** The text in the field. */
    value: string;
    /** What the cell held before this edit, so the table can say what it stands for. */
    held?: string | null;
    /** NULL is a value of its own, never typed: an empty field stands for it. */
    nullable?: boolean;
    disabled?: boolean;
    placeholder?: string;
    className?: string;
    inputRef?: RefObject<HTMLInputElement | null>;
    /** The text changed, by typing or by choosing a value. */
    onChange: (value: string) => void;
    /**
     * The inline editor: Enter asks to store the value, but only once the table has it. Without this (a form) a typed
     * value is only checked when the field is left, and the form's own button stores it.
     */
    onCommit?: (value: string | null) => void;
    onCancel?: () => void;
}

/**
 * The value of a foreign key column, chosen from the table it points at. A table of up to ten values is listed whole;
 * a larger one never is: a person types, and only what matches is brought. What is typed is looked up in the table
 * when Enter is pressed (or the field is left), so the answer to "does it exist there?" is the table's own. When the
 * table can't be read the field is a plain one, and PostgreSQL has the last word when the row is stored.
 */
export default function ReferencePicker({
    endpoint,
    label,
    id,
    value,
    held,
    nullable = false,
    disabled = false,
    placeholder,
    className,
    inputRef,
    onChange,
    onCommit,
    onCancel,
}: Props) {
    const listId = useId();
    // The first look: every value when there are few, else only what the cell holds.
    const [first, setFirst] = useState<ReferenceChoices | null>(null);
    // What came back for the text being searched, in a table too large to list.
    const [searched, setSearched] = useState<{ text: string; choices: ReferenceChoices } | null>(null);
    const [searching, setSearching] = useState(false);
    // Why the last search came to nothing (it took too long, say). Typing again, or Enter, still works.
    const [failure, setFailure] = useState<string | null>(null);
    // The server can't tell (no permission, say): the field is a plain one.
    const [plain, setPlain] = useState(false);
    const [open, setOpen] = useState(false);
    const [active, setActive] = useState(-1);
    const [verdict, setVerdict] = useState<Verdict | null>(null);
    const timer = useRef<number | undefined>(undefined);
    const request = useRef<AbortController | null>(null);
    // Counts what the person did to the text, so an answer that arrives after they went on is told apart.
    const generation = useRef(0);
    const wrapper = useRef<HTMLDivElement>(null);

    useEffect(() => {
        const controller = new AbortController();

        fetchReply(endpoint, held ? { current: held } : {}, controller.signal)
            .then((reply) => ('error' in reply ? setPlain(true) : setFirst(reply)))
            .catch(() => {
                if (!controller.signal.aborted) {
                    setPlain(true);
                }
            });

        return () => {
            controller.abort();
            window.clearTimeout(timer.current);
            request.current?.abort();
        };
    }, [endpoint, held]);

    const typed = value.trim();
    const whole = first?.complete ? first : null;
    // A value already chosen shouldn't hide the others: the list is for changing it.
    const chosen = whole?.items.some((item) => item.value === typed) ?? false;
    const needle = chosen ? '' : typed.toLowerCase();
    // In a table too large to list, nothing has been looked up for text that was never typed (the value the cell
    // holds): the value itself is what there is to show.
    const answered = searched !== null && searched.text === typed;
    const holding = first?.current && first.current.value === typed ? [first.current] : [];
    const items: ReferenceChoice[] = whole
        ? whole.items.filter(
              (item) =>
                  needle === '' ||
                  item.value.toLowerCase().includes(needle) ||
                  (item.label ?? '').toLowerCase().includes(needle),
          )
        : typed !== '' && searched && (answered || searching)
          ? searched.choices.items
          : holding;
    const more = !whole && answered && searched.choices.hasMore;
    const target = first?.target ?? searched?.choices.target ?? '';

    const known = (text: string): ReferenceChoice | undefined =>
        [...(first?.items ?? []), ...(searched?.choices.items ?? []), ...(first?.current ? [first.current] : [])].find(
            (choice) => choice.value === text,
        );

    useEffect(() => {
        if (active >= 0) {
            document.getElementById(`${listId}-${active}`)?.scrollIntoView({ block: 'nearest' });
        }
    }, [active, listId]);

    const search = (text: string) => {
        request.current?.abort();

        const controller = new AbortController();

        request.current = controller;
        fetchReply(endpoint, { filter: text }, controller.signal)
            .then((reply) => {
                if (controller.signal.aborted) {
                    return;
                }

                if ('error' in reply) {
                    setFailure(reply.error);
                } else {
                    setSearched({ text, choices: reply });
                    setActive(-1);
                }

                setSearching(false);
            })
            .catch(() => {
                if (!controller.signal.aborted) {
                    setFailure('No se pudo buscar.');
                    setSearching(false);
                }
            });
    };

    const type = (text: string) => {
        generation.current += 1;
        onChange(text);
        setOpen(true);
        setActive(-1);
        setVerdict(null);
        setFailure(null);
        window.clearTimeout(timer.current);

        if (whole || plain) {
            return;
        }

        if (text.trim() === '') {
            request.current?.abort();
            setSearching(false);

            return;
        }

        setSearching(true);
        timer.current = window.setTimeout(() => search(text.trim()), DEBOUNCE_MS);
    };

    /** The value as the table has it, `null` when it has none like it, `undefined` when the table can't be asked. */
    const verify = async (text: string): Promise<ReferenceChoice | null | undefined> => {
        const sure = known(text);

        if (sure) {
            return sure;
        }

        try {
            const reply = await fetchReply(endpoint, { exact: text });

            if ('error' in reply) {
                return undefined;
            }

            return reply.found;
        } catch {
            return undefined;
        }
    };

    const choose = (choice: ReferenceChoice) => {
        generation.current += 1;
        onChange(choice.value);
        setOpen(false);
        setActive(-1);
        setVerdict(null);
        onCommit?.(choice.value);
    };

    const enter = async () => {
        if (active >= 0 && items[active]) {
            choose(items[active]);

            return;
        }

        if (verdict?.state === 'checking') {
            return;
        }

        if (typed === '') {
            if (nullable) {
                onCommit?.(null);
            } else {
                setVerdict({ text: typed, state: 'empty' });
            }

            return;
        }

        if (plain) {
            onCommit?.(typed);

            return;
        }

        const mine = generation.current;

        setVerdict({ text: typed, state: 'checking' });

        const found = await verify(typed);

        // Typing went on while the table answered: that answer is for something else.
        if (generation.current !== mine) {
            return;
        }

        if (found === undefined) {
            setVerdict(null);
            onCommit?.(typed);
        } else if (found === null) {
            setVerdict({ text: typed, state: 'missing' });
        } else {
            setVerdict(null);
            onChange(found.value);
            onCommit?.(found.value);
        }
    };

    const keys = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.nativeEvent.isComposing) {
            return;
        }

        if (event.key === 'ArrowDown') {
            event.preventDefault();
            setOpen(true);
            setActive((at) => Math.min(at + 1, items.length - 1));
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            setActive((at) => Math.max(at - 1, -1));
        } else if (event.key === 'Enter') {
            // In a form with nothing to choose, Enter is the form's own: it stores the row.
            if (onCommit || (active >= 0 && items[active])) {
                event.preventDefault();
                void enter();
            }
        } else if (event.key === 'Escape') {
            if (onCancel) {
                event.preventDefault();
                event.stopPropagation();
                onCancel();
            } else if (open) {
                event.preventDefault();
                setOpen(false);
            }
        }
    };

    // Leaving the field: the list closes, and in a form what was typed is looked up, so the mistake shows before
    // the row is sent.
    const leave = () => {
        setOpen(false);
        setActive(-1);

        if (onCommit || plain || typed === '' || known(typed)) {
            return;
        }

        const mine = generation.current;

        void verify(typed).then((found) => {
            if (found === null && generation.current === mine) {
                setVerdict({ text: typed, state: 'missing' });
            }
        });
    };

    const meaning = typed !== '' ? known(typed)?.label : null;
    const listed = open && !plain;
    const hint = `${target} tiene más de 10 valores: escribe para buscar.`;
    const status = !listed
        ? null
        : first === null
          ? 'Cargando valores…'
          : whole
            ? items.length === 0
                ? typed === ''
                    ? `${target} no tiene valores.`
                    : `Ningún valor de ${target} coincide con «${typed}».`
                : null
            : searching
              ? 'Buscando…'
              : failure
                ? failure
                : !answered
                  ? items.length === 0
                      ? hint
                      : null
                  : items.length === 0
                    ? `Ningún valor de ${target} coincide con «${typed}».`
                    : more
                      ? 'Hay más coincidencias: sigue escribiendo para acotarlas.'
                      : null;

    return (
        <div
            ref={wrapper}
            className="min-w-0 flex-1"
            onBlur={(event) => {
                if (!wrapper.current?.contains(event.relatedTarget as Node | null)) {
                    leave();
                }
            }}
        >
            <input
                ref={inputRef}
                id={id}
                role="combobox"
                aria-label={label}
                aria-expanded={listed && items.length > 0}
                aria-controls={listId}
                aria-autocomplete="list"
                aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
                aria-invalid={verdict?.state === 'missing' || verdict?.state === 'empty' || undefined}
                type="text"
                value={value}
                disabled={disabled}
                placeholder={placeholder}
                spellCheck={false}
                autoComplete="off"
                onChange={(event) => type(event.target.value)}
                onFocus={() => setOpen(true)}
                onKeyDown={keys}
                className={className}
            />

            {listed && items.length > 0 && (
                <ul
                    id={listId}
                    role="listbox"
                    aria-label={`Valores de ${target}`}
                    className="mt-1 max-h-56 overflow-auto rounded border border-gray-200 bg-white text-sm shadow-sm dark:border-gray-600 dark:bg-gray-800"
                >
                    {items.map((item, index) => (
                        <li
                            key={item.value}
                            id={`${listId}-${index}`}
                            role="option"
                            aria-selected={index === active}
                            // The field keeps the focus: it is what Enter and the arrows belong to.
                            onMouseDown={(event) => event.preventDefault()}
                            onClick={() => choose(item)}
                            className={clsx(
                                'flex cursor-pointer items-baseline gap-2 px-2 py-1.5',
                                index === active
                                    ? 'bg-blue-100 text-blue-900 dark:bg-blue-900/50 dark:text-blue-100'
                                    : 'hover:bg-gray-100 dark:hover:bg-gray-700',
                            )}
                        >
                            <span className="font-mono text-xs font-semibold">{item.value}</span>
                            {item.label !== null && (
                                <span className="min-w-0 flex-1 truncate text-gray-600 dark:text-gray-300">
                                    {item.label}
                                </span>
                            )}
                            {item.value === typed && (
                                <FontAwesomeIcon icon={faCheck} className="ml-auto size-3 text-green-700" />
                            )}
                        </li>
                    ))}
                </ul>
            )}

            <div aria-live="polite">
                {status && <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">{status}</p>}

                {!listed && meaning && (
                    <p className="mt-1 truncate text-xs text-gray-500 dark:text-gray-400">{meaning}</p>
                )}

                {verdict?.state === 'checking' && (
                    <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">Comprobando en {target}…</p>
                )}
            </div>

            {verdict?.state === 'missing' && (
                <p role="alert" className="mt-1 text-xs break-words text-red-700 dark:text-red-400">
                    No existe «{verdict.text}» en {target}.{' '}
                    {onCommit ? 'Elige uno de la lista o corrígelo.' : 'PostgreSQL rechazará la fila.'}
                </p>
            )}

            {verdict?.state === 'empty' && (
                <p role="alert" className="mt-1 text-xs text-red-700 dark:text-red-400">
                    Escribe un valor o elige uno de la lista.
                </p>
            )}
        </div>
    );
}
