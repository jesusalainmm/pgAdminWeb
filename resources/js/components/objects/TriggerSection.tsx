import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Link } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { TableTrigger, TriggerFunction } from '../../types';
import { DropDialog } from '../structure/DesignDialogs';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

const STATES: Record<TableTrigger['state'], string> = {
    enabled: 'Activo',
    disabled: 'Desactivado',
    replica: 'Solo en réplica',
    always: 'Siempre',
};

interface Target {
    database: string;
    schema: string;
    kind: string;
    name: string;
}

/** `CREATE TRIGGER` with a function that already exists. */
function TriggerDialog({
    database,
    schema,
    kind,
    name: table,
    columns,
    functions,
    onClose,
}: Target & { columns: string[]; functions: TriggerFunction[]; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const view = kind === 'views';
    const [name, setName] = useState('');
    const [timing, setTiming] = useState(view ? 'instead_of' : 'before');
    const [events, setEvents] = useState({ insert: true, update: false, delete: false, truncate: false });
    const [updateColumns, setUpdateColumns] = useState<string[]>([]);
    const [forEachRow, setForEachRow] = useState(true);
    const [chosen, setChosen] = useState(0);
    const [args, setArgs] = useState('');
    const [when, setWhen] = useState('');
    const chosenFunction = functions[chosen];
    const usable = name.trim() !== '' && chosenFunction !== undefined && Object.values(events).some(Boolean);

    const submit = (event: FormEvent) => {
        event.preventDefault();

        const list = args === '' ? [] : args.split('\n');

        send(
            'post',
            urls.relationTriggers(database, schema, kind, table),
            {
                name: name.trim(),
                timing,
                ...events,
                update_columns: events.update ? updateColumns : [],
                for_each_row: forEachRow,
                function_schema: chosenFunction.schema,
                function_name: chosenFunction.name,
                // One text, so that an argument keeps its spaces and may be empty.
                arguments: JSON.stringify(list),
                when,
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Nuevo trigger" size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Nombre" htmlFor="trigger-name" error={errors.name}>
                            <input
                                id="trigger-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Momento" htmlFor="trigger-timing">
                            <select
                                id="trigger-timing"
                                className={inputClass}
                                value={timing}
                                onChange={(event) => setTiming(event.target.value)}
                            >
                                <option value="before">Antes (BEFORE)</option>
                                <option value="after">Después (AFTER)</option>
                                {view && <option value="instead_of">En lugar de (INSTEAD OF)</option>}
                            </select>
                        </Field>
                    </div>

                    <fieldset>
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">Eventos</legend>
                        <div className="flex flex-wrap gap-x-4 gap-y-1">
                            {(['insert', 'update', 'delete', 'truncate'] as const).map((word) => (
                                <Checkbox
                                    key={word}
                                    id={`trigger-${word}`}
                                    label={word.toUpperCase()}
                                    checked={events[word]}
                                    onChange={(on) => setEvents((current) => ({ ...current, [word]: on }))}
                                />
                            ))}
                        </div>
                    </fieldset>

                    {events.update && (
                        <fieldset>
                            <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                UPDATE solo de estas columnas{' '}
                                <span className="font-normal text-gray-400">(ninguna: cualquiera)</span>
                            </legend>
                            <div className="flex max-h-32 flex-wrap gap-x-4 gap-y-1 overflow-y-auto">
                                {columns.map((column) => (
                                    <Checkbox
                                        key={column}
                                        id={`trigger-column-${column}`}
                                        label={<span className="font-mono text-xs">{column}</span>}
                                        checked={updateColumns.includes(column)}
                                        onChange={(on) =>
                                            setUpdateColumns((current) =>
                                                on ? [...current, column] : current.filter((item) => item !== column),
                                            )
                                        }
                                    />
                                ))}
                            </div>
                        </fieldset>
                    )}

                    <Checkbox
                        id="trigger-row"
                        label="Una vez por cada fila"
                        hint="Sin esto, una vez por sentencia."
                        checked={forEachRow}
                        onChange={setForEachRow}
                    />

                    <Field label="Función" htmlFor="trigger-function" error={errors.function_name}>
                        {functions.length === 0 ? (
                            <p className="text-sm text-gray-600 dark:text-gray-300">
                                No hay funciones que devuelvan <code>trigger</code>.{' '}
                                <Link
                                    href={urls.newRoutine(database, 'function')}
                                    className="text-blue-700 underline dark:text-blue-300"
                                >
                                    Crear una
                                </Link>
                            </p>
                        ) : (
                            <select
                                id="trigger-function"
                                className={inputClass}
                                value={chosen}
                                onChange={(event) => setChosen(Number(event.target.value))}
                            >
                                {functions.map((candidate, position) => (
                                    <option key={`${candidate.schema}.${candidate.name}`} value={position}>
                                        {candidate.schema}.{candidate.name}
                                    </option>
                                ))}
                            </select>
                        )}
                    </Field>

                    <Field label="Argumentos" htmlFor="trigger-arguments" hint="uno por línea, llegan en TG_ARGV">
                        <textarea
                            id="trigger-arguments"
                            className={`${inputClass} font-mono`}
                            rows={2}
                            value={args}
                            onChange={(event) => setArgs(event.target.value)}
                            spellCheck={false}
                        />
                    </Field>

                    <Field label="Condición" htmlFor="trigger-when" hint="WHEN, opcional">
                        <input
                            id="trigger-when"
                            className={`${inputClass} font-mono`}
                            value={when}
                            onChange={(event) => setWhen(event.target.value)}
                            placeholder="OLD.* IS DISTINCT FROM NEW.*"
                            maxLength={2000}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Creando…' : 'Crear trigger'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export default function TriggerSection({
    triggers,
    columns,
    functions,
    ...target
}: Target & { triggers: TableTrigger[]; columns: string[]; functions: TriggerFunction[] }) {
    const { database, schema, kind, name } = target;
    const { send, errors, processing } = useVisit();
    const [creating, setCreating] = useState(false);
    const [dropping, setDropping] = useState<string | null>(null);
    // PostgreSQL can't switch off the trigger of a view.
    const switchable = kind !== 'views';

    return (
        <section className="mt-6">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-base font-semibold">
                    Triggers<span className="ml-2 text-sm font-normal text-gray-500">{triggers.length}</span>
                </h2>
                <Button variant="secondary" onClick={() => setCreating(true)}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nuevo trigger
                </Button>
            </div>
            <div className="mb-2">
                <FormError message={errors.state} />
            </div>
            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th>Estado</Th>
                    <Th>Definición</Th>
                    <Th className="text-right">Acciones</Th>
                </Thead>
                <Tbody>
                    {triggers.length === 0 && <EmptyRow columns={4}>Sin triggers.</EmptyRow>}
                    {triggers.map((trigger) => (
                        <tr key={trigger.name}>
                            <Td className="font-medium whitespace-nowrap">{trigger.name}</Td>
                            <Td>
                                {switchable ? (
                                    <select
                                        aria-label={`Estado de ${trigger.name}`}
                                        className="rounded border border-gray-300 bg-white px-2 py-1 text-xs dark:border-gray-600 dark:bg-gray-700"
                                        value={trigger.state}
                                        disabled={processing}
                                        onChange={(event) =>
                                            send(
                                                'put',
                                                urls.relationTrigger(database, schema, kind, name, trigger.name),
                                                { state: event.target.value },
                                            )
                                        }
                                    >
                                        {Object.entries(STATES).map(([state, label]) => (
                                            <option key={state} value={state}>
                                                {label}
                                            </option>
                                        ))}
                                    </select>
                                ) : (
                                    <Badge>{STATES[trigger.state]}</Badge>
                                )}
                            </Td>
                            <Td>
                                <div className="min-w-64 font-mono text-xs break-words">{trigger.definition}</div>
                            </Td>
                            <Td className="text-right">
                                <button
                                    type="button"
                                    className="text-sm text-red-700 hover:underline dark:text-red-400"
                                    onClick={() => setDropping(trigger.name)}
                                >
                                    Eliminar
                                </button>
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            {creating && (
                <TriggerDialog {...target} columns={columns} functions={functions} onClose={() => setCreating(false)} />
            )}
            {dropping !== null && (
                <DropDialog
                    title="Eliminar trigger"
                    name={dropping}
                    url={urls.relationTrigger(database, schema, kind, name, dropping)}
                    warning={
                        <>
                            Se eliminará el trigger <strong>{dropping}</strong>. La función que llama se conserva.
                        </>
                    }
                    options={{ cascade: 'Eliminar también lo que dependa de él' }}
                    onClose={() => setDropping(null)}
                />
            )}
        </section>
    );
}
