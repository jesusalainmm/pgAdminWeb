import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { COLUMN_TYPES } from './columnTypes';
import type { TableColumn } from '../../types';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

/**
 * `ALTER TABLE … ADD COLUMN`, or, given a column, the changes to it: name, type, nullability, default and comment.
 * What is left as it was isn't sent to PostgreSQL.
 */
export default function ColumnDialog({
    database,
    schema,
    table,
    column,
    onClose,
}: {
    database: string;
    schema: string;
    table: string;
    column?: TableColumn;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState(column?.name ?? '');
    const [dataType, setDataType] = useState(column?.dataType ?? '');
    const [using, setUsing] = useState('');
    const [notNull, setNotNull] = useState(column?.notNull ?? false);
    const [defaultValue, setDefaultValue] = useState(column?.default ?? '');
    const [identity, setIdentity] = useState('');
    const [generated, setGenerated] = useState('');
    const [comment, setComment] = useState(column?.comment ?? '');

    // Where the value comes from is one choice: a default, an identity, or a computation.
    const computed = column ? column.identity !== null || column.generated !== null : false;
    const fixedBy =
        identity !== ''
            ? 'identity'
            : generated.trim() !== ''
              ? 'generated'
              : defaultValue.trim() !== ''
                ? 'default'
                : '';
    const retyped = column !== undefined && dataType.trim() !== column.dataType;

    const submit = (event: FormEvent) => {
        event.preventDefault();

        const common = {
            name: name.trim(),
            data_type: dataType.trim(),
            not_null: notNull,
            default: defaultValue,
            comment,
        };

        if (column) {
            send(
                'put',
                urls.relationColumn(database, schema, table, column.name),
                { ...common, using: retyped ? using : null },
                onClose,
            );
        } else {
            send(
                'post',
                urls.relationColumns(database, schema, 'tables', table),
                { ...common, identity: identity === '' ? null : identity, generated },
                onClose,
            );
        }
    };

    return (
        <Modal open onClose={onClose} title={column ? `Modificar la columna ${column.name}` : 'Añadir columna'}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Nombre" htmlFor="column-name" error={errors.name}>
                            <input
                                id="column-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Tipo" htmlFor="column-type" error={errors.data_type}>
                            <input
                                id="column-type"
                                className={inputClass}
                                value={dataType}
                                onChange={(event) => setDataType(event.target.value)}
                                list="column-types"
                                maxLength={200}
                                autoComplete="off"
                                spellCheck={false}
                            />
                            <datalist id="column-types">
                                {COLUMN_TYPES.map((type) => (
                                    <option key={type} value={type} />
                                ))}
                            </datalist>
                        </Field>
                    </div>

                    {retyped && (
                        <Field label="Conversión (USING)" htmlFor="column-using" hint="opcional" error={errors.using}>
                            <input
                                id="column-using"
                                className={`${inputClass} font-mono`}
                                value={using}
                                onChange={(event) => setUsing(event.target.value)}
                                placeholder={`${name.trim() || 'columna'}::${dataType.trim() || 'tipo'}`}
                                maxLength={2000}
                                autoComplete="off"
                                spellCheck={false}
                            />
                            <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">
                                Cómo convertir los valores que ya tiene. Sin esto, PostgreSQL solo cambia el tipo si
                                sabe convertirlos solo.
                            </p>
                        </Field>
                    )}

                    <Checkbox id="column-not-null" label="No admite NULL" checked={notNull} onChange={setNotNull} />

                    <Field
                        label="Valor predeterminado"
                        htmlFor="column-default"
                        hint={column ? 'en blanco, se quita' : "una expresión SQL, como now() o 'nuevo'"}
                        error={errors.default}
                    >
                        <input
                            id="column-default"
                            className={`${inputClass} font-mono`}
                            value={defaultValue}
                            onChange={(event) => setDefaultValue(event.target.value)}
                            disabled={computed || (!column && (identity !== '' || generated.trim() !== ''))}
                            maxLength={2000}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>

                    {!column && (
                        <div className="grid gap-4 sm:grid-cols-2">
                            <Field label="Identidad" htmlFor="column-identity" error={errors.identity}>
                                <select
                                    id="column-identity"
                                    className={inputClass}
                                    value={identity}
                                    onChange={(event) => setIdentity(event.target.value)}
                                    disabled={fixedBy === 'default' || fixedBy === 'generated'}
                                >
                                    <option value="">Ninguna</option>
                                    <option value="always">GENERATED ALWAYS AS IDENTITY</option>
                                    <option value="by_default">GENERATED BY DEFAULT AS IDENTITY</option>
                                </select>
                            </Field>
                            <Field
                                label="Columna generada"
                                htmlFor="column-generated"
                                hint="expresión"
                                error={errors.generated}
                            >
                                <input
                                    id="column-generated"
                                    className={`${inputClass} font-mono`}
                                    value={generated}
                                    onChange={(event) => setGenerated(event.target.value)}
                                    disabled={fixedBy === 'default' || fixedBy === 'identity'}
                                    placeholder="neto * 1.21"
                                    maxLength={2000}
                                    autoComplete="off"
                                    spellCheck={false}
                                />
                            </Field>
                        </div>
                    )}

                    {computed && (
                        <p className="text-xs text-gray-500 dark:text-gray-400">
                            Esta columna es {column?.identity ? 'de identidad' : 'generada'}: su valor no se define con
                            un valor predeterminado.
                        </p>
                    )}

                    <Field
                        label="Comentario"
                        htmlFor="column-comment"
                        hint={column ? 'en blanco, se quita' : undefined}
                        error={errors.comment}
                    >
                        <textarea
                            id="column-comment"
                            className={inputClass}
                            rows={2}
                            value={comment}
                            onChange={(event) => setComment(event.target.value)}
                            maxLength={2000}
                        />
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || dataType.trim() === ''}>
                        {processing ? 'Guardando…' : column ? 'Guardar cambios' : 'Añadir columna'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
