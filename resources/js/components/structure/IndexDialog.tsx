import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

interface KeyDraft {
    mode: 'column' | 'expression';
    column: string;
    expression: string;
    descending: boolean;
    nulls: '' | 'first' | 'last';
}

const METHOD_HINTS: Record<string, string> = {
    btree: 'el habitual: igualdad, rangos y orden',
    hash: 'solo igualdad',
    gin: 'arrays, jsonb y búsqueda de texto',
    gist: 'geometría, rangos y vecinos más cercanos',
    spgist: 'datos que se parten en zonas (puntos, textos)',
    brin: 'tablas enormes con valores en orden físico',
};

/** `CREATE INDEX`: each key is a column or an expression, and may carry its own order. */
export default function IndexDialog({
    database,
    schema,
    table,
    columns,
    methods,
    onClose,
}: {
    database: string;
    schema: string;
    table: string;
    columns: string[];
    methods: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const blankKey = (): KeyDraft => ({
        mode: 'column',
        column: columns[0] ?? '',
        expression: '',
        descending: false,
        nulls: '',
    });
    const [name, setName] = useState('');
    const [method, setMethod] = useState(methods.includes('btree') ? 'btree' : (methods[0] ?? 'btree'));
    const [unique, setUnique] = useState(false);
    const [keys, setKeys] = useState<KeyDraft[]>(() => [blankKey()]);
    const [include, setInclude] = useState<string[]>([]);
    const [predicate, setPredicate] = useState('');
    const [concurrently, setConcurrently] = useState(false);

    const change = (position: number, patch: Partial<KeyDraft>) =>
        setKeys((current) => current.map((key, at) => (at === position ? { ...key, ...patch } : key)));
    const usable = keys.every((key) => (key.mode === 'column' ? key.column !== '' : key.expression.trim() !== ''));

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.relationIndexes(database, schema, table),
            {
                name,
                method,
                unique,
                keys: keys.map((key) => ({
                    column: key.mode === 'column' ? key.column : null,
                    expression: key.mode === 'expression' ? key.expression : null,
                    descending: key.descending,
                    nulls: key.nulls === '' ? null : key.nulls,
                })),
                include,
                predicate,
                concurrently,
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Crear índice" size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field
                            label="Nombre"
                            htmlFor="index-name"
                            hint="en blanco, lo elige PostgreSQL"
                            error={errors.name}
                        >
                            <input
                                id="index-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Método" htmlFor="index-method" error={errors.method}>
                            <select
                                id="index-method"
                                className={inputClass}
                                value={method}
                                onChange={(event) => setMethod(event.target.value)}
                            >
                                {methods.map((candidate) => (
                                    <option key={candidate} value={candidate}>
                                        {candidate}
                                        {METHOD_HINTS[candidate] ? ` — ${METHOD_HINTS[candidate]}` : ''}
                                    </option>
                                ))}
                            </select>
                        </Field>
                    </div>

                    <fieldset className="space-y-2">
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">Claves</legend>
                        {keys.map((key, position) => (
                            <div
                                key={position}
                                className="flex flex-wrap items-end gap-2 rounded border border-gray-200 p-2 dark:border-gray-700"
                            >
                                <Field label="Es" htmlFor={`key-mode-${position}`} className="w-32">
                                    <select
                                        id={`key-mode-${position}`}
                                        className={inputClass}
                                        value={key.mode}
                                        onChange={(event) =>
                                            change(position, { mode: event.target.value as KeyDraft['mode'] })
                                        }
                                    >
                                        <option value="column">una columna</option>
                                        <option value="expression">una expresión</option>
                                    </select>
                                </Field>
                                <Field
                                    label={key.mode === 'column' ? 'Columna' : 'Expresión'}
                                    htmlFor={`key-value-${position}`}
                                    className="min-w-40 flex-1"
                                >
                                    {key.mode === 'column' ? (
                                        <select
                                            id={`key-value-${position}`}
                                            className={inputClass}
                                            value={key.column}
                                            onChange={(event) => change(position, { column: event.target.value })}
                                        >
                                            {columns.map((column) => (
                                                <option key={column}>{column}</option>
                                            ))}
                                        </select>
                                    ) : (
                                        <input
                                            id={`key-value-${position}`}
                                            className={`${inputClass} font-mono`}
                                            value={key.expression}
                                            onChange={(event) => change(position, { expression: event.target.value })}
                                            placeholder="lower(email)"
                                            maxLength={2000}
                                            autoComplete="off"
                                            spellCheck={false}
                                        />
                                    )}
                                </Field>
                                <Field label="Orden" htmlFor={`key-order-${position}`} className="w-32">
                                    <select
                                        id={`key-order-${position}`}
                                        className={inputClass}
                                        value={key.descending ? 'desc' : 'asc'}
                                        onChange={(event) =>
                                            change(position, { descending: event.target.value === 'desc' })
                                        }
                                    >
                                        <option value="asc">Ascendente</option>
                                        <option value="desc">Descendente</option>
                                    </select>
                                </Field>
                                <Field label="NULL" htmlFor={`key-nulls-${position}`} className="w-32">
                                    <select
                                        id={`key-nulls-${position}`}
                                        className={inputClass}
                                        value={key.nulls}
                                        onChange={(event) =>
                                            change(position, { nulls: event.target.value as KeyDraft['nulls'] })
                                        }
                                    >
                                        <option value="">Por defecto</option>
                                        <option value="first">Primero</option>
                                        <option value="last">Al final</option>
                                    </select>
                                </Field>
                                <Button
                                    variant="secondary"
                                    aria-label={`Quitar la clave ${position + 1}`}
                                    title="Quitar la clave"
                                    disabled={keys.length === 1}
                                    onClick={() => setKeys((current) => current.filter((_, at) => at !== position))}
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </Button>
                            </div>
                        ))}
                        <Button variant="secondary" onClick={() => setKeys((current) => [...current, blankKey()])}>
                            <FontAwesomeIcon icon={faPlus} />
                            Añadir clave
                        </Button>
                    </fieldset>

                    <fieldset>
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                            Columnas incluidas <span className="font-normal text-gray-400">(INCLUDE, opcional)</span>
                        </legend>
                        <div className="flex flex-wrap gap-x-4 gap-y-1">
                            {columns.map((column) => (
                                <Checkbox
                                    key={column}
                                    id={`include-${column}`}
                                    label={<span className="font-mono text-xs break-all">{column}</span>}
                                    checked={include.includes(column)}
                                    onChange={(checked) =>
                                        setInclude((current) =>
                                            checked ? [...current, column] : current.filter((item) => item !== column),
                                        )
                                    }
                                />
                            ))}
                        </div>
                    </fieldset>

                    <Field
                        label="Condición"
                        htmlFor="index-predicate"
                        hint="WHERE, para un índice parcial"
                        error={errors.predicate}
                    >
                        <input
                            id="index-predicate"
                            className={`${inputClass} font-mono`}
                            value={predicate}
                            onChange={(event) => setPredicate(event.target.value)}
                            placeholder="activo"
                            maxLength={2000}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>

                    <div className="space-y-2">
                        <Checkbox
                            id="index-unique"
                            label="Único"
                            hint="PostgreSQL rechazará dos filas con las mismas claves."
                            checked={unique}
                            onChange={setUnique}
                        />
                        <Checkbox
                            id="index-concurrently"
                            label="Sin bloquear la tabla (CONCURRENTLY)"
                            hint="Tarda más; si falla, deja un índice no válido que hay que eliminar."
                            checked={concurrently}
                            onChange={setConcurrently}
                        />
                    </div>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Creando…' : 'Crear índice'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
