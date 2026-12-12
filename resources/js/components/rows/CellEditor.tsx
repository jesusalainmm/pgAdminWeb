import { faCheck, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import clsx from 'clsx';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { BrowseColumn } from '../../types';
import ReferencePicker from './ReferencePicker';

/** The types whose values are long or have lines: a box that grows, not a single line. */
const MULTILINE = ['text', 'json', 'jsonb', 'xml', 'bytea'];

const field =
    'w-full rounded border border-blue-500 bg-white px-2 py-1 text-sm text-gray-900 focus:ring-2 focus:ring-blue-300 focus:outline-none disabled:opacity-60 dark:border-blue-400 dark:bg-gray-700 dark:text-white dark:focus:ring-blue-800';

const iconButton =
    'rounded p-1.5 text-gray-500 hover:bg-gray-100 hover:text-gray-900 disabled:opacity-50 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-white';

interface Props {
    column: BrowseColumn;
    value: string | null;
    saving: boolean;
    /** Why the server refused the value; the editor stays open with what was typed. */
    error?: string;
    /** The `references` URL of a column that is a foreign key by itself: its values are chosen from the other table. */
    reference?: string;
    /** `null` stores NULL. */
    onSave: (value: string | null) => void;
    onCancel: () => void;
}

/**
 * A cell open for editing, as in phpMyAdmin: Enter stores the value, Esc drops it. A choice (boolean, enum) is
 * stored as soon as it is made. NULL is its own tick, because an empty text is not the same thing. A foreign key is
 * chosen from the table it points at, and what is typed has to be a value that table has.
 */
export default function CellEditor({ column, value, saving, error, reference, onSave, onCancel }: Props) {
    const [text, setText] = useState(value ?? '');
    const [isNull, setIsNull] = useState(value === null);
    const control = useRef<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>(null);
    const options = column.category === 'B' ? ['true', 'false'] : column.enumValues;
    const next = isNull ? null : text;

    useEffect(() => {
        control.current?.focus();

        if (control.current instanceof HTMLInputElement || control.current instanceof HTMLTextAreaElement) {
            control.current.select();
        }
    }, []);

    // A disabled field drops the focus while it saves, and without it Enter and Esc go nowhere: take it back.
    useEffect(() => {
        if (!saving) {
            control.current?.focus();
        }
    }, [saving]);

    // Nothing differs: there is nothing to tell the server.
    const commit = (stored: string | null) => (stored === value ? onCancel() : onSave(stored));

    const keys = (event: KeyboardEvent) => {
        if (event.key === 'Escape') {
            event.preventDefault();
            event.stopPropagation();
            onCancel();
        } else if (
            event.key === 'Enter' &&
            !event.nativeEvent.isComposing &&
            // In a box with lines, Shift+Enter is the newline.
            !(event.shiftKey && event.target instanceof HTMLTextAreaElement)
        ) {
            event.preventDefault();
            commit(next);
        }
    };

    const type = (typed: string) => {
        setText(typed);
        setIsNull(false);
    };

    return (
        <div className="flex min-w-56 flex-col gap-1" onDoubleClick={(event) => event.stopPropagation()}>
            <div className="flex items-start gap-1">
                {reference ? (
                    <ReferencePicker
                        endpoint={reference}
                        label={`Valor de ${column.name}`}
                        value={isNull ? '' : text}
                        held={value}
                        nullable={!column.notNull}
                        disabled={saving}
                        inputRef={control as React.RefObject<HTMLInputElement>}
                        onChange={type}
                        onCommit={commit}
                        onCancel={onCancel}
                        className={clsx(field, column.category === 'N' && 'font-mono text-xs', isNull && 'opacity-60')}
                    />
                ) : options ? (
                    <select
                        ref={control as React.RefObject<HTMLSelectElement>}
                        aria-label={`Valor de ${column.name}`}
                        value={isNull ? '' : text}
                        disabled={saving}
                        onChange={(event) => commit(event.target.value === '' ? null : event.target.value)}
                        onKeyDown={keys}
                        className={field}
                    >
                        {/* An enum label can't be empty, so an empty value is free to mean NULL. */}
                        {!column.notNull && <option value="">NULL</option>}
                        {options.map((option) => (
                            <option key={option}>{option}</option>
                        ))}
                        {value !== null && !options.includes(value) && <option>{value}</option>}
                    </select>
                ) : MULTILINE.includes(column.typeName) ? (
                    <textarea
                        ref={control as React.RefObject<HTMLTextAreaElement>}
                        aria-label={`Valor de ${column.name}`}
                        value={text}
                        rows={3}
                        disabled={saving}
                        spellCheck={false}
                        onChange={(event) => type(event.target.value)}
                        onKeyDown={keys}
                        className={clsx(field, 'font-mono text-xs', isNull && 'opacity-60')}
                    />
                ) : (
                    <input
                        ref={control as React.RefObject<HTMLInputElement>}
                        aria-label={`Valor de ${column.name}`}
                        value={text}
                        type="text"
                        inputMode={column.category === 'N' ? 'decimal' : undefined}
                        disabled={saving}
                        spellCheck={false}
                        autoComplete="off"
                        onChange={(event) => type(event.target.value)}
                        onKeyDown={keys}
                        className={clsx(field, column.category === 'N' && 'font-mono text-xs', isNull && 'opacity-60')}
                    />
                )}
                <button
                    type="button"
                    aria-label="Guardar el valor (Enter)"
                    title="Guardar (Enter)"
                    disabled={saving}
                    onClick={() => commit(next)}
                    className={clsx(iconButton, 'text-green-700 dark:text-green-400')}
                >
                    <FontAwesomeIcon icon={faCheck} />
                </button>
                <button
                    type="button"
                    aria-label="Cancelar (Esc)"
                    title="Cancelar (Esc)"
                    disabled={saving}
                    onClick={onCancel}
                    className={iconButton}
                >
                    <FontAwesomeIcon icon={faXmark} />
                </button>
            </div>

            {(reference || !options) && !column.notNull && (
                <label className="flex items-center gap-1.5 text-xs text-gray-600 dark:text-gray-300">
                    <input
                        type="checkbox"
                        checked={isNull}
                        disabled={saving}
                        onChange={(event) => setIsNull(event.target.checked)}
                        className="size-3.5 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                    />
                    NULL
                </label>
            )}

            {error && (
                <p role="alert" className="text-xs break-words text-red-700 dark:text-red-400">
                    {error}
                </p>
            )}
        </div>
    );
}
