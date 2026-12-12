import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useEffect, useState, type FormEvent } from 'react';
import { getJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { ObjectPage, SchemaEntry } from '../../types';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

type Kind = 'primary-key' | 'unique' | 'check' | 'foreign';

const KINDS: { value: Kind; label: string }[] = [
    { value: 'primary-key', label: 'Clave primaria' },
    { value: 'unique', label: 'Única' },
    { value: 'check', label: 'Comprobación (CHECK)' },
    { value: 'foreign', label: 'Clave foránea' },
];

const ACTIONS = [
    { value: 'no_action', label: 'NO ACTION' },
    { value: 'restrict', label: 'RESTRICT' },
    { value: 'cascade', label: 'CASCADE' },
    { value: 'set_null', label: 'SET NULL' },
    { value: 'set_default', label: 'SET DEFAULT' },
];

interface Pair {
    local: string;
    referenced: string;
}

interface Referenced {
    name: string;
    dataType: string;
}

/**
 * `ADD CONSTRAINT`. A foreign key asks the server what it can point at: the schemas of the database, the tables of
 * the schema chosen and the columns of the table chosen.
 */
export default function ConstraintDialog({
    database,
    schema,
    table,
    columns,
    onClose,
}: {
    database: string;
    schema: string;
    table: string;
    columns: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [kind, setKind] = useState<Kind>('primary-key');
    const [name, setName] = useState('');
    const [picked, setPicked] = useState<string[]>([]);
    const [nullsNotDistinct, setNullsNotDistinct] = useState(false);
    const [expression, setExpression] = useState('');
    const [referenceSchema, setReferenceSchema] = useState(schema);
    const [referenceTable, setReferenceTable] = useState('');
    const [pairs, setPairs] = useState<Pair[]>([{ local: columns[0] ?? '', referenced: '' }]);
    const [onDelete, setOnDelete] = useState('no_action');
    const [onUpdate, setOnUpdate] = useState('no_action');
    const [deferrable, setDeferrable] = useState(false);
    const [initiallyDeferred, setInitiallyDeferred] = useState(false);
    const [matchFull, setMatchFull] = useState(false);
    const [notValid, setNotValid] = useState(false);

    const [schemas, setSchemas] = useState<string[]>([schema]);
    const [tables, setTables] = useState<string[]>([]);
    const [targetColumns, setTargetColumns] = useState<Referenced[]>([]);
    const [lookupFailed, setLookupFailed] = useState(false);
    const foreign = kind === 'foreign';

    useEffect(() => {
        if (!foreign) {
            return;
        }

        let live = true;

        getJson<SchemaEntry[]>(urls.tree.schemas(database))
            .then(
                (found) =>
                    live &&
                    setSchemas(
                        found.filter((entry) => !entry.system || entry.name === schema).map((entry) => entry.name),
                    ),
            )
            .catch(() => live && setLookupFailed(true));

        return () => {
            live = false;
        };
    }, [foreign, database, schema]);

    useEffect(() => {
        if (!foreign) {
            return;
        }

        let live = true;

        getJson<ObjectPage>(urls.tree.objects(database, referenceSchema, 'tables', '?limit=500'))
            .then((found) => live && setTables(found.items.map((entry) => entry.name)))
            .catch(() => live && setLookupFailed(true));

        return () => {
            live = false;
        };
    }, [foreign, database, referenceSchema]);

    useEffect(() => {
        if (!foreign || referenceTable === '') {
            return;
        }

        let live = true;

        getJson<Referenced[]>(urls.relationColumns(database, referenceSchema, 'tables', referenceTable))
            .then((found) => live && setTargetColumns(found))
            .catch(() => live && setLookupFailed(true));

        return () => {
            live = false;
        };
    }, [foreign, database, referenceSchema, referenceTable]);

    const chooseSchema = (value: string) => {
        setReferenceSchema(value);
        setReferenceTable('');
        setTargetColumns([]);
        setPairs((current) => current.map((pair) => ({ ...pair, referenced: '' })));
    };

    const chooseTable = (value: string) => {
        setReferenceTable(value);
        setTargetColumns([]);
        setPairs((current) => current.map((pair) => ({ ...pair, referenced: '' })));
    };

    const changePair = (position: number, patch: Partial<Pair>) =>
        setPairs((current) => current.map((pair, at) => (at === position ? { ...pair, ...patch } : pair)));

    const usable =
        kind === 'check'
            ? expression.trim() !== ''
            : foreign
              ? referenceTable !== '' && pairs.every((pair) => pair.local !== '' && pair.referenced !== '')
              : picked.length > 0;

    const submit = (event: FormEvent) => {
        event.preventDefault();

        const url = urls.relationConstraints(database, schema, table);

        if (kind === 'check') {
            send('post', url, { name, kind, expression, not_valid: notValid }, onClose);
        } else if (foreign) {
            send(
                'post',
                url,
                {
                    name,
                    kind,
                    columns: pairs.map((pair) => pair.local),
                    reference_schema: referenceSchema,
                    reference_table: referenceTable,
                    referenced: pairs.map((pair) => pair.referenced),
                    on_delete: onDelete,
                    on_update: onUpdate,
                    deferrable,
                    initially_deferred: deferrable && initiallyDeferred,
                    match_full: matchFull,
                    not_valid: notValid,
                },
                onClose,
            );
        } else {
            send(
                'post',
                url,
                { name, kind, columns: picked, nulls_not_distinct: kind === 'unique' && nullsNotDistinct },
                onClose,
            );
        }
    };

    return (
        <Modal open onClose={onClose} title="Añadir restricción" size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    {lookupFailed && (
                        <FormError message="No se pudo consultar al servidor lo que la clave foránea puede referenciar." />
                    )}

                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Tipo" htmlFor="constraint-kind" error={errors.kind}>
                            <select
                                id="constraint-kind"
                                className={inputClass}
                                value={kind}
                                onChange={(event) => setKind(event.target.value as Kind)}
                            >
                                {KINDS.map((candidate) => (
                                    <option key={candidate.value} value={candidate.value}>
                                        {candidate.label}
                                    </option>
                                ))}
                            </select>
                        </Field>
                        <Field
                            label="Nombre"
                            htmlFor="constraint-name"
                            hint="en blanco, lo elige PostgreSQL"
                            error={errors.name}
                        >
                            <input
                                id="constraint-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoComplete="off"
                            />
                        </Field>
                    </div>

                    {(kind === 'primary-key' || kind === 'unique') && (
                        <>
                            <fieldset>
                                <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                    Columnas, en el orden en que las marques
                                </legend>
                                <div className="flex flex-wrap gap-x-4 gap-y-1">
                                    {columns.map((column) => (
                                        <Checkbox
                                            key={column}
                                            id={`constraint-column-${column}`}
                                            label={
                                                <span className="font-mono text-xs break-all">
                                                    {column}
                                                    {picked.includes(column) && (
                                                        <sup className="ml-1 text-blue-700 dark:text-blue-300">
                                                            {picked.indexOf(column) + 1}
                                                        </sup>
                                                    )}
                                                </span>
                                            }
                                            checked={picked.includes(column)}
                                            onChange={(checked) =>
                                                setPicked((current) =>
                                                    checked
                                                        ? [...current, column]
                                                        : current.filter((item) => item !== column),
                                                )
                                            }
                                        />
                                    ))}
                                </div>
                            </fieldset>
                            {kind === 'unique' && (
                                <Checkbox
                                    id="constraint-nulls"
                                    label="Los NULL cuentan como iguales (NULLS NOT DISTINCT)"
                                    hint="Hace falta PostgreSQL 15 o posterior."
                                    checked={nullsNotDistinct}
                                    onChange={setNullsNotDistinct}
                                />
                            )}
                            <p className="text-xs text-gray-500 dark:text-gray-400">
                                PostgreSQL crea el índice que la sostiene y revisa las filas que ya hay; en una tabla
                                grande puede tardar.
                            </p>
                        </>
                    )}

                    {kind === 'check' && (
                        <Field label="Condición" htmlFor="constraint-expression" error={errors.expression}>
                            <input
                                id="constraint-expression"
                                className={`${inputClass} font-mono`}
                                value={expression}
                                onChange={(event) => setExpression(event.target.value)}
                                placeholder="neto >= 0"
                                maxLength={2000}
                                autoComplete="off"
                                spellCheck={false}
                            />
                        </Field>
                    )}

                    {foreign && (
                        <>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <Field
                                    label="Esquema referenciado"
                                    htmlFor="constraint-ref-schema"
                                    error={errors.reference_schema}
                                >
                                    <select
                                        id="constraint-ref-schema"
                                        className={inputClass}
                                        value={referenceSchema}
                                        onChange={(event) => chooseSchema(event.target.value)}
                                    >
                                        {schemas.map((candidate) => (
                                            <option key={candidate}>{candidate}</option>
                                        ))}
                                    </select>
                                </Field>
                                <Field
                                    label="Tabla referenciada"
                                    htmlFor="constraint-ref-table"
                                    error={errors.reference_table}
                                >
                                    <select
                                        id="constraint-ref-table"
                                        className={inputClass}
                                        value={referenceTable}
                                        onChange={(event) => chooseTable(event.target.value)}
                                    >
                                        <option value="">Elige una tabla…</option>
                                        {tables.map((candidate) => (
                                            <option key={candidate}>{candidate}</option>
                                        ))}
                                    </select>
                                </Field>
                            </div>

                            <fieldset className="space-y-2">
                                <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                    Columnas
                                </legend>
                                {pairs.map((pair, position) => (
                                    <div key={position} className="flex flex-wrap items-end gap-2">
                                        <Field
                                            label="De esta tabla"
                                            htmlFor={`pair-local-${position}`}
                                            className="min-w-40 flex-1"
                                        >
                                            <select
                                                id={`pair-local-${position}`}
                                                className={inputClass}
                                                value={pair.local}
                                                onChange={(event) =>
                                                    changePair(position, { local: event.target.value })
                                                }
                                            >
                                                {columns.map((column) => (
                                                    <option key={column}>{column}</option>
                                                ))}
                                            </select>
                                        </Field>
                                        <Field
                                            label="Referencia a"
                                            htmlFor={`pair-referenced-${position}`}
                                            className="min-w-40 flex-1"
                                        >
                                            <select
                                                id={`pair-referenced-${position}`}
                                                className={inputClass}
                                                value={pair.referenced}
                                                onChange={(event) =>
                                                    changePair(position, { referenced: event.target.value })
                                                }
                                                disabled={referenceTable === ''}
                                            >
                                                <option value="">Elige una columna…</option>
                                                {targetColumns.map((column) => (
                                                    <option key={column.name} value={column.name}>
                                                        {column.name} ({column.dataType})
                                                    </option>
                                                ))}
                                            </select>
                                        </Field>
                                        <Button
                                            variant="secondary"
                                            aria-label={`Quitar el par ${position + 1}`}
                                            title="Quitar el par"
                                            disabled={pairs.length === 1}
                                            onClick={() =>
                                                setPairs((current) => current.filter((_, at) => at !== position))
                                            }
                                        >
                                            <FontAwesomeIcon icon={faTrash} />
                                        </Button>
                                    </div>
                                ))}
                                <Button
                                    variant="secondary"
                                    onClick={() =>
                                        setPairs((current) => [...current, { local: columns[0] ?? '', referenced: '' }])
                                    }
                                >
                                    <FontAwesomeIcon icon={faPlus} />
                                    Añadir otro par
                                </Button>
                            </fieldset>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <Field label="Al eliminar la fila referenciada" htmlFor="constraint-on-delete">
                                    <select
                                        id="constraint-on-delete"
                                        className={inputClass}
                                        value={onDelete}
                                        onChange={(event) => setOnDelete(event.target.value)}
                                    >
                                        {ACTIONS.map((action) => (
                                            <option key={action.value} value={action.value}>
                                                {action.label}
                                            </option>
                                        ))}
                                    </select>
                                </Field>
                                <Field label="Al cambiar su clave" htmlFor="constraint-on-update">
                                    <select
                                        id="constraint-on-update"
                                        className={inputClass}
                                        value={onUpdate}
                                        onChange={(event) => setOnUpdate(event.target.value)}
                                    >
                                        {ACTIONS.map((action) => (
                                            <option key={action.value} value={action.value}>
                                                {action.label}
                                            </option>
                                        ))}
                                    </select>
                                </Field>
                            </div>

                            <div className="space-y-2">
                                <Checkbox
                                    id="constraint-deferrable"
                                    label="Diferible (DEFERRABLE)"
                                    hint="Se puede comprobar al final de la transacción."
                                    checked={deferrable}
                                    onChange={setDeferrable}
                                />
                                {deferrable && (
                                    <Checkbox
                                        id="constraint-deferred"
                                        label="Diferida desde el principio (INITIALLY DEFERRED)"
                                        checked={initiallyDeferred}
                                        onChange={setInitiallyDeferred}
                                    />
                                )}
                                <Checkbox
                                    id="constraint-match-full"
                                    label="MATCH FULL"
                                    hint="Con varias columnas, o todas son NULL o ninguna lo es."
                                    checked={matchFull}
                                    onChange={setMatchFull}
                                />
                            </div>
                        </>
                    )}

                    {(kind === 'check' || foreign) && (
                        <Checkbox
                            id="constraint-not-valid"
                            label="No comprobar las filas que ya hay (NOT VALID)"
                            hint="Solo se aplica a las filas nuevas; se puede validar después sin bloquear las escrituras."
                            checked={notValid}
                            onChange={setNotValid}
                        />
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Añadiendo…' : 'Añadir restricción'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
