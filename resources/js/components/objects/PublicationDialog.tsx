import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Publication, TableName } from '../../types';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

/** Names can hold any character, so a key is the JSON of both parts rather than a joined string. */
const keyOf = (table: TableName) => JSON.stringify([table.schema, table.name]);

const OPERATIONS = ['insert', 'update', 'delete', 'truncate'] as const;

/** `CREATE PUBLICATION`, or `ALTER PUBLICATION` when there is one to change. */
export default function PublicationDialog({
    database,
    publication,
    tables,
    schemas,
    onClose,
}: {
    database: string;
    publication?: Publication;
    tables: TableName[];
    schemas: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [allTables, setAllTables] = useState(publication?.allTables ?? false);
    const [chosenTables, setChosenTables] = useState<Set<string>>(
        () => new Set((publication?.tables ?? []).map(keyOf)),
    );
    const [chosenSchemas, setChosenSchemas] = useState<Set<string>>(() => new Set(publication?.schemas ?? []));
    const [filter, setFilter] = useState('');
    const [operations, setOperations] = useState({
        insert: publication?.insert ?? true,
        update: publication?.update ?? true,
        delete: publication?.delete ?? true,
        truncate: publication?.truncate ?? true,
    });
    const [viaRoot, setViaRoot] = useState(publication?.viaRoot ?? false);

    // What it already publishes stays listed even when it is a table the list leaves out, such as a partition.
    const listed = new Map([...(publication?.tables ?? []), ...tables].map((table) => [keyOf(table), table]));
    const needle = filter.trim().toLowerCase();
    const visible = [...listed].filter(([, table]) => `${table.schema}.${table.name}`.toLowerCase().includes(needle));
    const usable = (publication !== undefined || name.trim() !== '') && OPERATIONS.some((word) => operations[word]);

    const toggle = (set: Set<string>, value: string, on: boolean) => {
        const next = new Set(set);

        if (on) {
            next.add(value);
        } else {
            next.delete(value);
        }

        return next;
    };

    const submit = (event: FormEvent) => {
        event.preventDefault();

        const data = {
            name: publication ? null : name.trim(),
            all_tables: allTables,
            tables: allTables ? [] : [...chosenTables].map((key) => listed.get(key)),
            schemas: allTables ? [] : [...chosenSchemas],
            ...operations,
            via_root: viaRoot,
        };

        if (publication) {
            send('put', urls.publication(database, publication.name), data, onClose);
        } else {
            send('post', urls.publications(database), data, onClose);
        }
    };

    return (
        <Modal
            open
            onClose={onClose}
            title={publication ? `Modificar ${publication.name}` : 'Nueva publicación'}
            size="lg"
        >
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    {!publication && (
                        <>
                            <Field label="Nombre" htmlFor="publication-name" error={errors.name}>
                                <input
                                    id="publication-name"
                                    className={inputClass}
                                    value={name}
                                    onChange={(event) => setName(event.target.value)}
                                    maxLength={63}
                                    autoFocus
                                    autoComplete="off"
                                />
                            </Field>
                            <Checkbox
                                id="publication-all"
                                label="Todas las tablas, también las que se creen después"
                                hint="Solo un superusuario. No se puede cambiar más tarde."
                                checked={allTables}
                                onChange={setAllTables}
                            />
                        </>
                    )}

                    {!allTables && (
                        <>
                            <fieldset>
                                <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                    Tablas ({chosenTables.size})
                                </legend>
                                <input
                                    type="search"
                                    className={inputClass}
                                    value={filter}
                                    onChange={(event) => setFilter(event.target.value)}
                                    placeholder="Filtrar tablas…"
                                    aria-label="Filtrar tablas"
                                />
                                <div className="mt-2 max-h-48 space-y-1 overflow-y-auto">
                                    {visible.length === 0 && <p className="text-sm text-gray-500">Sin tablas.</p>}
                                    {visible.map(([key, table]) => (
                                        <Checkbox
                                            key={key}
                                            id={`publication-table-${key}`}
                                            label={
                                                <span className="font-mono text-xs break-all">
                                                    {table.schema}.{table.name}
                                                </span>
                                            }
                                            checked={chosenTables.has(key)}
                                            onChange={(on) => setChosenTables((set) => toggle(set, key, on))}
                                        />
                                    ))}
                                </div>
                            </fieldset>

                            <fieldset>
                                <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                    Esquemas enteros
                                </legend>
                                <div className="flex flex-wrap gap-x-4 gap-y-1">
                                    {schemas.map((schema) => (
                                        <Checkbox
                                            key={schema}
                                            id={`publication-schema-${schema}`}
                                            label={schema}
                                            checked={chosenSchemas.has(schema)}
                                            onChange={(on) => setChosenSchemas((set) => toggle(set, schema, on))}
                                        />
                                    ))}
                                </div>
                            </fieldset>
                        </>
                    )}

                    <fieldset>
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                            Cambios que se envían
                        </legend>
                        <div className="flex flex-wrap gap-x-4 gap-y-1">
                            {OPERATIONS.map((word) => (
                                <Checkbox
                                    key={word}
                                    id={`publication-${word}`}
                                    label={word.toUpperCase()}
                                    checked={operations[word]}
                                    onChange={(on) => setOperations((current) => ({ ...current, [word]: on }))}
                                />
                            ))}
                        </div>
                    </fieldset>

                    <Checkbox
                        id="publication-via-root"
                        label="Publicar las particiones como su tabla principal"
                        checked={viaRoot}
                        onChange={setViaRoot}
                    />
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Guardando…' : publication ? 'Guardar' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
