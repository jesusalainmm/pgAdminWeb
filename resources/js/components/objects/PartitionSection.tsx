import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Link } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import { formatBytes } from '../../lib/format';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Partitioning } from '../../types';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

interface Target {
    database: string;
    schema: string;
    name: string;
}

interface Edge {
    type: 'value' | 'minvalue' | 'maxvalue';
    text: string;
}

const edge = (value: Edge) => (value.type === 'value' ? { type: value.type, text: value.text } : { type: value.type });

/** A new partition, or a table of its own made into one. */
function PartitionDialog({
    database,
    schema,
    name: table,
    partitioning,
    onClose,
}: Target & { partitioning: Partitioning; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const { strategy, columns } = partitioning;
    const [attach, setAttach] = useState(false);
    const [partitionSchema, setPartitionSchema] = useState(schema);
    const [name, setName] = useState('');
    const [isDefault, setIsDefault] = useState(false);
    const [from, setFrom] = useState<Edge[]>(() =>
        Array.from({ length: columns }, () => ({ type: 'value', text: '' })),
    );
    const [to, setTo] = useState<Edge[]>(() => Array.from({ length: columns }, () => ({ type: 'value', text: '' })));
    const [values, setValues] = useState('');
    const [withNull, setWithNull] = useState(false);
    const [modulus, setModulus] = useState('4');
    const [remainder, setRemainder] = useState('0');

    // Each line is a value exactly as written, spaces included.
    const list = values.split('\n').filter((value) => value !== '');
    const complete =
        isDefault ||
        (strategy === 'list' && (list.length > 0 || withNull)) ||
        (strategy === 'hash' && modulus !== '' && remainder !== '') ||
        (strategy === 'range' && [...from, ...to].every((value) => value.type !== 'value' || value.text !== ''));

    const bound = () => {
        if (isDefault) {
            return { type: 'default' };
        }

        if (strategy === 'hash') {
            return { type: 'hash', modulus: Number(modulus), remainder: Number(remainder) };
        }

        if (strategy === 'list') {
            return {
                type: 'list',
                values: [...list.map((text) => ({ type: 'value', text })), ...(withNull ? [{ type: 'null' }] : [])],
            };
        }

        return { type: 'range', from: from.map(edge), to: to.map(edge) };
    };

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.partitions(database, schema, table),
            {
                payload: JSON.stringify({
                    attach,
                    schema: partitionSchema.trim(),
                    name: name.trim(),
                    bound: bound(),
                }),
            },
            onClose,
        );
    };

    const edges = (label: string, prefix: string, current: Edge[], set: (next: Edge[]) => void) => (
        <fieldset className="space-y-2">
            <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">{label}</legend>
            {current.map((value, position) => {
                const change = (patch: Partial<Edge>) =>
                    set(current.map((item, at) => (at === position ? { ...item, ...patch } : item)));

                return (
                    <div key={position} className="flex gap-2">
                        {/* The width goes on a wrapper: `inputClass` sets `w-full`, which wins over `w-36`. */}
                        <div className="w-36 shrink-0">
                            <select
                                aria-label={`${label}, clase del valor ${position + 1}`}
                                className={inputClass}
                                value={value.type}
                                onChange={(event) => change({ type: event.target.value as Edge['type'] })}
                            >
                                <option value="value">Valor</option>
                                <option value="minvalue">MINVALUE</option>
                                <option value="maxvalue">MAXVALUE</option>
                            </select>
                        </div>
                        <input
                            id={`${prefix}-${position}`}
                            aria-label={`${label}, valor ${position + 1}`}
                            className={`${inputClass} font-mono`}
                            value={value.text}
                            disabled={value.type !== 'value'}
                            onChange={(event) => change({ text: event.target.value })}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </div>
                );
            })}
        </fieldset>
    );

    return (
        <Modal open onClose={onClose} title={`Partición de ${table}`}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <p className="text-sm text-gray-500 dark:text-gray-400">
                        Clave: <span className="font-mono text-xs">{partitioning.key}</span>
                    </p>
                    <Checkbox
                        id="partition-attach"
                        label="Usar una tabla que ya existe (ATTACH)"
                        hint="PostgreSQL comprueba que sus filas cumplan el límite."
                        checked={attach}
                        onChange={setAttach}
                    />
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Esquema" htmlFor="partition-schema">
                            <input
                                id="partition-schema"
                                className={inputClass}
                                value={partitionSchema}
                                onChange={(event) => setPartitionSchema(event.target.value)}
                                maxLength={63}
                                autoComplete="off"
                            />
                        </Field>
                        <Field label={attach ? 'Tabla existente' : 'Nombre'} htmlFor="partition-name">
                            <input
                                id="partition-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                    </div>

                    {strategy !== 'hash' && (
                        <Checkbox
                            id="partition-default"
                            label="Partición por defecto"
                            hint="Recibe las filas que no van a ninguna otra."
                            checked={isDefault}
                            onChange={setIsDefault}
                        />
                    )}

                    {!isDefault && strategy === 'range' && (
                        <>
                            {edges('Desde (incluido)', 'partition-from', from, setFrom)}
                            {edges('Hasta (excluido)', 'partition-to', to, setTo)}
                        </>
                    )}
                    {!isDefault && strategy === 'list' && (
                        <>
                            <Field label="Valores" htmlFor="partition-values" hint="uno por línea, tal cual">
                                <textarea
                                    id="partition-values"
                                    className={`${inputClass} font-mono`}
                                    rows={4}
                                    value={values}
                                    onChange={(event) => setValues(event.target.value)}
                                    spellCheck={false}
                                />
                            </Field>
                            <Checkbox
                                id="partition-null"
                                label="También NULL"
                                checked={withNull}
                                onChange={setWithNull}
                            />
                        </>
                    )}
                    {strategy === 'hash' && (
                        <div className="grid gap-4 sm:grid-cols-2">
                            <Field label="Módulo" htmlFor="partition-modulus">
                                <input
                                    id="partition-modulus"
                                    type="number"
                                    min={1}
                                    className={inputClass}
                                    value={modulus}
                                    onChange={(event) => setModulus(event.target.value)}
                                />
                            </Field>
                            <Field label="Resto" htmlFor="partition-remainder" hint="de 0 al módulo menos 1">
                                <input
                                    id="partition-remainder"
                                    type="number"
                                    min={0}
                                    className={inputClass}
                                    value={remainder}
                                    onChange={(event) => setRemainder(event.target.value)}
                                />
                            </Field>
                        </div>
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || !complete}>
                        {processing ? 'Trabajando…' : attach ? 'Unir' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

function DetachDialog({
    database,
    schema,
    name: table,
    partition,
    onClose,
}: Target & { partition: { schema: string; name: string }; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [concurrently, setConcurrently] = useState(false);

    return (
        <ConfirmDialog
            open
            title="Separar partición"
            confirmLabel="Separar"
            requireText={partition.name}
            busy={processing}
            error={errors.confirm}
            onClose={onClose}
            onConfirm={() =>
                send(
                    'delete',
                    urls.partitions(database, schema, table),
                    { schema: partition.schema, name: partition.name, confirm: partition.name, concurrently },
                    onClose,
                )
            }
        >
            <p>
                <strong className="break-all">{partition.name}</strong> pasará a ser una tabla independiente con sus
                filas, que dejarán de verse en <strong className="break-all">{table}</strong>.
            </p>
            <Checkbox
                id="detach-concurrently"
                label="Sin bloquear la tabla (CONCURRENTLY)"
                hint="No se admite si hay una partición por defecto."
                checked={concurrently}
                onChange={setConcurrently}
            />
        </ConfirmDialog>
    );
}

export default function PartitionSection({ partitioning, ...target }: Target & { partitioning: Partitioning }) {
    const { database } = target;
    const [adding, setAdding] = useState(false);
    const [detaching, setDetaching] = useState<{ schema: string; name: string } | null>(null);

    return (
        <section className="mt-6">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-base font-semibold">
                    Particiones
                    <span className="ml-2 text-sm font-normal text-gray-500">{partitioning.partitions.length}</span>
                </h2>
                <Button variant="secondary" onClick={() => setAdding(true)}>
                    <FontAwesomeIcon icon={faPlus} />
                    Añadir partición
                </Button>
            </div>
            <Table>
                <Thead>
                    <Th>Tabla</Th>
                    <Th>Límite</Th>
                    <Th className="text-right">Filas (aprox.)</Th>
                    <Th className="text-right">Tamaño</Th>
                    <Th className="text-right">Acciones</Th>
                </Thead>
                <Tbody>
                    {partitioning.partitions.length === 0 && (
                        <EmptyRow columns={5}>Sin particiones: la tabla no admite filas todavía.</EmptyRow>
                    )}
                    {partitioning.partitions.map((partition) => (
                        <tr key={`${partition.schema}.${partition.name}`}>
                            <Td>
                                <Link
                                    href={urls.relation(database, partition.schema, 'tables', partition.name)}
                                    className="whitespace-nowrap text-blue-700 hover:underline dark:text-blue-300"
                                >
                                    {partition.schema}.{partition.name}
                                </Link>
                            </Td>
                            <Td>
                                <div className="min-w-56 font-mono text-xs break-words">{partition.bound}</div>
                            </Td>
                            <Td className="text-right tabular-nums">
                                {partition.estimatedRows === null ? '—' : partition.estimatedRows.toLocaleString('es')}
                            </Td>
                            <Td className="text-right whitespace-nowrap tabular-nums">{formatBytes(partition.size)}</Td>
                            <Td className="text-right">
                                <button
                                    type="button"
                                    className="text-sm text-red-700 hover:underline dark:text-red-400"
                                    onClick={() => setDetaching(partition)}
                                >
                                    Separar
                                </button>
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            {adding && <PartitionDialog {...target} partitioning={partitioning} onClose={() => setAdding(false)} />}
            {detaching && <DetachDialog {...target} partition={detaching} onClose={() => setDetaching(null)} />}
        </section>
    );
}
