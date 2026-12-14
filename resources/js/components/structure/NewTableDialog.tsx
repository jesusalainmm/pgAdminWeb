import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { COLUMN_TYPES } from './columnTypes';

interface ColumnDraft {
    name: string;
    dataType: string;
    notNull: boolean;
    defaultValue: string;
    identity: '' | 'always' | 'by_default';
    primary: boolean;
    /** Whether it is part of the partition key. */
    partition: boolean;
}

type Partitioning = '' | 'range' | 'list' | 'hash';

const blank = (): ColumnDraft => ({
    name: '',
    dataType: '',
    notNull: false,
    defaultValue: '',
    identity: '',
    primary: false,
    partition: false,
});

/**
 * `CREATE TABLE`. It starts with the column nearly every table has, a numbered key, which can be changed or removed
 * like any other. Whatever else a table needs (indexes, foreign keys, checks) is added from its own page.
 */
export default function NewTableDialog({
    database,
    schema,
    onClose,
}: {
    database: string;
    schema: string;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [comment, setComment] = useState('');
    const [partitioning, setPartitioning] = useState<Partitioning>('');
    const [columns, setColumns] = useState<ColumnDraft[]>(() => [
        { ...blank(), name: 'id', dataType: 'bigint', identity: 'by_default', primary: true },
    ]);

    const change = (position: number, patch: Partial<ColumnDraft>) =>
        setColumns((current) => current.map((column, at) => (at === position ? { ...column, ...patch } : column)));
    const usable =
        name.trim() !== '' &&
        columns.length > 0 &&
        columns.every((column) => column.name.trim() !== '' && column.dataType.trim() !== '') &&
        (partitioning === '' || columns.some((column) => column.partition));

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.schemaTables(database, schema),
            {
                name: name.trim(),
                comment,
                columns: columns.map((column) => ({
                    name: column.name.trim(),
                    data_type: column.dataType.trim(),
                    not_null: column.notNull,
                    default: column.defaultValue,
                    identity: column.identity === '' ? null : column.identity,
                })),
                primary_key: columns.filter((column) => column.primary).map((column) => column.name.trim()),
                partition_strategy: partitioning === '' ? null : partitioning,
                partition_columns:
                    partitioning === ''
                        ? []
                        : columns.filter((column) => column.partition).map((column) => column.name.trim()),
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Nueva tabla" size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Nombre de la tabla" htmlFor="table-name" error={errors.name}>
                            <input
                                id="table-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Comentario" htmlFor="table-comment" hint="opcional" error={errors.comment}>
                            <input
                                id="table-comment"
                                className={inputClass}
                                value={comment}
                                onChange={(event) => setComment(event.target.value)}
                                maxLength={2000}
                                autoComplete="off"
                            />
                        </Field>
                    </div>

                    <Field label="Particionar la tabla" htmlFor="table-partitioning">
                        <select
                            id="table-partitioning"
                            className={inputClass}
                            value={partitioning}
                            onChange={(event) => setPartitioning(event.target.value as Partitioning)}
                        >
                            <option value="">No</option>
                            <option value="range">Por rangos (RANGE)</option>
                            <option value="list">Por lista de valores (LIST)</option>
                            <option value="hash">Por hash (HASH)</option>
                        </select>
                        {partitioning !== '' && (
                            <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">
                                Marca las columnas de la clave de partición. Si hay clave primaria, debe incluirlas. Las
                                particiones se añaden después, desde la página de la tabla.
                            </p>
                        )}
                    </Field>

                    <fieldset className="space-y-3">
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">Columnas</legend>
                        <datalist id="new-table-types">
                            {COLUMN_TYPES.map((type) => (
                                <option key={type} value={type} />
                            ))}
                        </datalist>

                        {columns.map((column, position) => {
                            // Where a value comes from is one choice: a default, or a number PostgreSQL gives.
                            const numbered = column.identity !== '';

                            return (
                                <div
                                    key={position}
                                    className="space-y-3 rounded border border-gray-200 p-3 dark:border-gray-700"
                                >
                                    <div className="flex items-end gap-2">
                                        <Field
                                            label={`Nombre de la columna ${position + 1}`}
                                            htmlFor={`new-column-name-${position}`}
                                            className="min-w-0 flex-1"
                                        >
                                            <input
                                                id={`new-column-name-${position}`}
                                                className={inputClass}
                                                value={column.name}
                                                onChange={(event) => change(position, { name: event.target.value })}
                                                maxLength={63}
                                                autoComplete="off"
                                            />
                                        </Field>
                                        <Field
                                            label="Tipo"
                                            htmlFor={`new-column-type-${position}`}
                                            className="min-w-0 flex-1"
                                        >
                                            <input
                                                id={`new-column-type-${position}`}
                                                className={inputClass}
                                                value={column.dataType}
                                                onChange={(event) => change(position, { dataType: event.target.value })}
                                                list="new-table-types"
                                                maxLength={200}
                                                autoComplete="off"
                                                spellCheck={false}
                                            />
                                        </Field>
                                        <Button
                                            variant="secondary"
                                            aria-label={`Quitar la columna ${position + 1}`}
                                            title="Quitar la columna"
                                            disabled={columns.length === 1}
                                            onClick={() =>
                                                setColumns((current) => current.filter((_, at) => at !== position))
                                            }
                                        >
                                            <FontAwesomeIcon icon={faTrash} />
                                        </Button>
                                    </div>

                                    <div className="grid gap-3 sm:grid-cols-2">
                                        <Field
                                            label="Valor predeterminado"
                                            htmlFor={`new-column-default-${position}`}
                                            hint="expresión SQL"
                                        >
                                            <input
                                                id={`new-column-default-${position}`}
                                                className={`${inputClass} font-mono`}
                                                value={column.defaultValue}
                                                onChange={(event) =>
                                                    change(position, { defaultValue: event.target.value })
                                                }
                                                disabled={numbered}
                                                placeholder="now()"
                                                maxLength={2000}
                                                autoComplete="off"
                                                spellCheck={false}
                                            />
                                        </Field>
                                        <Field label="Identidad" htmlFor={`new-column-identity-${position}`}>
                                            <select
                                                id={`new-column-identity-${position}`}
                                                className={inputClass}
                                                value={column.identity}
                                                onChange={(event) =>
                                                    change(position, {
                                                        identity: event.target.value as ColumnDraft['identity'],
                                                        defaultValue:
                                                            event.target.value === '' ? column.defaultValue : '',
                                                    })
                                                }
                                                disabled={column.defaultValue.trim() !== ''}
                                            >
                                                <option value="">Ninguna</option>
                                                <option value="always">GENERATED ALWAYS AS IDENTITY</option>
                                                <option value="by_default">GENERATED BY DEFAULT AS IDENTITY</option>
                                            </select>
                                        </Field>
                                    </div>

                                    <div className="flex flex-wrap gap-x-6 gap-y-2">
                                        <Checkbox
                                            id={`new-column-primary-${position}`}
                                            label="Clave primaria"
                                            checked={column.primary}
                                            onChange={(primary) => change(position, { primary })}
                                        />
                                        <Checkbox
                                            id={`new-column-not-null-${position}`}
                                            label="No admite NULL"
                                            hint={column.primary ? 'Una clave primaria nunca es NULL.' : undefined}
                                            checked={column.notNull || column.primary}
                                            disabled={column.primary}
                                            onChange={(notNull) => change(position, { notNull })}
                                        />
                                        {partitioning !== '' && (
                                            <Checkbox
                                                id={`new-column-partition-${position}`}
                                                label="Clave de partición"
                                                checked={column.partition}
                                                onChange={(partition) => change(position, { partition })}
                                            />
                                        )}
                                    </div>
                                </div>
                            );
                        })}

                        <Button variant="secondary" onClick={() => setColumns((current) => [...current, blank()])}>
                            <FontAwesomeIcon icon={faPlus} />
                            Añadir columna
                        </Button>
                    </fieldset>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Creando…' : 'Crear tabla'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
