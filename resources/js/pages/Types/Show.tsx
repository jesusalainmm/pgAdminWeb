import { faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import { COLUMN_TYPES } from '../../components/structure/columnTypes';
import { DropDialog } from '../../components/structure/DesignDialogs';
import PropertiesForm from '../../components/structure/PropertiesForm';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Nav, TypeDetail, TypeKind } from '../../types';

const TITLES: Record<TypeKind, string> = {
    enum: 'Tipo enumerado',
    composite: 'Tipo compuesto',
    domain: 'Dominio',
    range: 'Tipo de rango',
    multirange: 'Tipo multirrango',
};

const danger = 'text-sm text-red-700 hover:underline dark:text-red-400';
const action = 'text-sm text-blue-700 hover:underline dark:text-blue-300';

function RenameValueDialog({ url, value, onClose }: { url: string; value: string; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState(value);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('put', url, { from: value, to: name.trim() }, onClose);
    };

    return (
        <Modal open onClose={onClose} title="Renombrar valor" size="sm">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <p className="text-sm text-gray-600 dark:text-gray-300">
                        Las filas que ya tienen este valor pasan a mostrar el nombre nuevo.
                    </p>
                    <Field label="Nombre nuevo" htmlFor="value-name" error={errors.to}>
                        <input
                            id="value-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || name.trim() === value}>
                        Renombrar
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

function EnumSection({ database, type }: { database: string; type: TypeDetail }) {
    const url = urls.typeValues(database, type.oid);
    const { send, errors, processing } = useVisit();
    const [value, setValue] = useState('');
    const [before, setBefore] = useState('');
    const [renaming, setRenaming] = useState<string | null>(null);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', url, { value: value.trim(), before: before || null }, () => {
            setValue('');
            setBefore('');
        });
    };

    return (
        <section className="mt-6">
            <h2 className="mb-2 text-base font-semibold">Valores, en orden</h2>
            <Table>
                <Tbody>
                    {type.labels.length === 0 && <EmptyRow columns={2}>Sin valores.</EmptyRow>}
                    {type.labels.map((label) => (
                        <tr key={label}>
                            <Td className="font-mono text-xs break-all">{label}</Td>
                            <Td className="text-right">
                                <button type="button" className={action} onClick={() => setRenaming(label)}>
                                    Renombrar
                                </button>
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>
            <p className="mt-2 text-xs text-gray-500 dark:text-gray-400">
                PostgreSQL no permite quitar un valor de un enumerado.
            </p>

            <form onSubmit={submit} className="mt-3 flex flex-wrap items-end gap-2">
                <Field label="Añadir un valor" htmlFor="new-value" error={errors.value}>
                    <input
                        id="new-value"
                        className={inputClass}
                        value={value}
                        onChange={(event) => setValue(event.target.value)}
                        maxLength={63}
                        autoComplete="off"
                    />
                </Field>
                <Field label="Posición" htmlFor="new-value-before">
                    <select
                        id="new-value-before"
                        className={inputClass}
                        value={before}
                        onChange={(event) => setBefore(event.target.value)}
                    >
                        <option value="">Al final</option>
                        {type.labels.map((label) => (
                            <option key={label} value={label}>
                                Antes de {label}
                            </option>
                        ))}
                    </select>
                </Field>
                <Button type="submit" disabled={processing || value.trim() === ''}>
                    Añadir
                </Button>
            </form>

            {renaming !== null && <RenameValueDialog url={url} value={renaming} onClose={() => setRenaming(null)} />}
        </section>
    );
}

function CompositeSection({ database, type }: { database: string; type: TypeDetail }) {
    const url = urls.typeAttributes(database, type.oid);
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [dataType, setDataType] = useState('');
    const [dropping, setDropping] = useState<string | null>(null);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', url, { name: name.trim(), data_type: dataType.trim() }, () => {
            setName('');
            setDataType('');
        });
    };

    return (
        <section className="mt-6">
            <h2 className="mb-2 text-base font-semibold">Atributos</h2>
            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th>Tipo</Th>
                    <Th className="text-right">Acciones</Th>
                </Thead>
                <Tbody>
                    {type.attributes.length === 0 && <EmptyRow columns={3}>Sin atributos.</EmptyRow>}
                    {type.attributes.map((attribute) => (
                        <tr key={attribute.name}>
                            <Td className="font-medium break-all">{attribute.name}</Td>
                            <Td className="font-mono text-xs">{attribute.dataType}</Td>
                            <Td className="text-right">
                                <button type="button" className={danger} onClick={() => setDropping(attribute.name)}>
                                    Eliminar
                                </button>
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            <form onSubmit={submit} className="mt-3 space-y-2">
                <FormError message={errors.form} />
                <div className="flex flex-wrap items-end gap-2">
                    <Field label="Atributo nuevo" htmlFor="attribute-name" error={errors.name}>
                        <input
                            id="attribute-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoComplete="off"
                        />
                    </Field>
                    <Field label="Tipo" htmlFor="attribute-type" error={errors.data_type}>
                        <input
                            id="attribute-type"
                            className={inputClass}
                            value={dataType}
                            onChange={(event) => setDataType(event.target.value)}
                            list="attribute-types"
                            maxLength={200}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                    <Button type="submit" disabled={processing || name.trim() === '' || dataType.trim() === ''}>
                        Añadir
                    </Button>
                </div>
                <datalist id="attribute-types">
                    {COLUMN_TYPES.map((candidate) => (
                        <option key={candidate} value={candidate} />
                    ))}
                </datalist>
            </form>

            {dropping !== null && (
                <DropDialog
                    title="Eliminar atributo"
                    name={dropping}
                    url={url}
                    extra={{ name: dropping }}
                    warning={
                        <>
                            Se eliminará el atributo <strong>{dropping}</strong> de este tipo y de los valores
                            guardados.
                        </>
                    }
                    options={{ cascade: 'Eliminarlo también de las tablas tipadas que lo usen' }}
                    onClose={() => setDropping(null)}
                />
            )}
        </section>
    );
}

function DomainSection({ database, type }: { database: string; type: TypeDetail }) {
    const domain = type.domain!;
    const constraintsUrl = urls.domainConstraints(database, type.oid);
    const settings = useVisit();
    const checks = useVisit();
    const [defaultValue, setDefaultValue] = useState(domain.default ?? '');
    const [notNull, setNotNull] = useState(domain.notNull);
    const [name, setName] = useState('');
    const [check, setCheck] = useState('');
    const [notValid, setNotValid] = useState(false);
    const [dropping, setDropping] = useState<string | null>(null);

    const save = (event: FormEvent) => {
        event.preventDefault();
        settings.send('put', urls.domain(database, type.oid), { default: defaultValue, not_null: notNull });
    };

    const add = (event: FormEvent) => {
        event.preventDefault();
        checks.send('post', constraintsUrl, { name, check, not_valid: notValid }, () => {
            setName('');
            setCheck('');
            setNotValid(false);
        });
    };

    return (
        <>
            <Card className="mt-6 max-w-2xl">
                <h2 className="mb-3 text-base font-semibold">Reglas</h2>
                <form onSubmit={save} className="space-y-3">
                    <FormError message={settings.errors.form} />
                    <p className="text-sm">
                        Tipo base: <span className="font-mono text-xs">{domain.baseType}</span>
                    </p>
                    <Field label="Valor predeterminado" htmlFor="domain-default" error={settings.errors.default}>
                        <input
                            id="domain-default"
                            className={`${inputClass} font-mono`}
                            value={defaultValue}
                            onChange={(event) => setDefaultValue(event.target.value)}
                            maxLength={2000}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                    <Checkbox id="domain-not-null" label="No admite NULL" checked={notNull} onChange={setNotNull} />
                    <Button type="submit" disabled={settings.processing}>
                        Guardar reglas
                    </Button>
                </form>
            </Card>

            <section className="mt-6">
                <h2 className="mb-2 text-base font-semibold">Comprobaciones</h2>
                <Table>
                    <Thead>
                        <Th>Nombre</Th>
                        <Th>Definición</Th>
                        <Th className="text-right">Acciones</Th>
                    </Thead>
                    <Tbody>
                        {domain.constraints.length === 0 && <EmptyRow columns={3}>Sin comprobaciones.</EmptyRow>}
                        {domain.constraints.map((constraint) => (
                            <tr key={constraint.name}>
                                <Td className="font-medium whitespace-nowrap">
                                    {constraint.name}
                                    {!constraint.validated && (
                                        <>
                                            {' '}
                                            <Badge tone="amber">sin validar</Badge>
                                        </>
                                    )}
                                </Td>
                                <Td>
                                    <div className="min-w-56 font-mono text-xs break-words">
                                        {constraint.definition}
                                    </div>
                                </Td>
                                <Td className="text-right whitespace-nowrap">
                                    <span className="inline-flex gap-3">
                                        {!constraint.validated && (
                                            <button
                                                type="button"
                                                className={action}
                                                disabled={checks.processing}
                                                onClick={() =>
                                                    checks.send('put', constraintsUrl, { name: constraint.name })
                                                }
                                            >
                                                Validar
                                            </button>
                                        )}
                                        <button
                                            type="button"
                                            className={danger}
                                            onClick={() => setDropping(constraint.name)}
                                        >
                                            Eliminar
                                        </button>
                                    </span>
                                </Td>
                            </tr>
                        ))}
                    </Tbody>
                </Table>

                <form onSubmit={add} className="mt-3 space-y-2">
                    <FormError message={checks.errors.form} />
                    <div className="flex flex-wrap items-end gap-2">
                        <Field label="Nombre" htmlFor="check-name" hint="opcional" error={checks.errors.name}>
                            <input
                                id="check-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoComplete="off"
                            />
                        </Field>
                        <Field
                            label="Condición"
                            htmlFor="check-expression"
                            hint="el valor se llama VALUE"
                            error={checks.errors.check}
                            className="min-w-52 flex-1"
                        >
                            <input
                                id="check-expression"
                                className={`${inputClass} font-mono`}
                                value={check}
                                onChange={(event) => setCheck(event.target.value)}
                                placeholder="VALUE > 0"
                                maxLength={2000}
                                autoComplete="off"
                                spellCheck={false}
                            />
                        </Field>
                        <Button type="submit" disabled={checks.processing || check.trim() === ''}>
                            Añadir
                        </Button>
                    </div>
                    <Checkbox
                        id="check-not-valid"
                        label="No revisar los valores ya guardados (NOT VALID)"
                        checked={notValid}
                        onChange={setNotValid}
                    />
                </form>
            </section>

            {dropping !== null && (
                <DropDialog
                    title="Eliminar comprobación"
                    name={dropping}
                    url={constraintsUrl}
                    extra={{ name: dropping }}
                    warning={
                        <>
                            Se eliminará <strong>{dropping}</strong>: los valores dejarán de comprobarse contra ella.
                        </>
                    }
                    onClose={() => setDropping(null)}
                />
            )}
        </>
    );
}

function Detail({
    database,
    type,
    schemas,
    roles,
}: {
    database: string;
    type: TypeDetail;
    schemas: string[];
    roles: string[];
}) {
    const { send, errors, processing, clear } = useVisit();
    const [dropping, setDropping] = useState(false);
    const [cascade, setCascade] = useState(false);
    // A multirange belongs to its range: it is renamed and dropped with it.
    const own = type.kind !== 'multirange';
    const close = () => {
        setDropping(false);
        setCascade(false);
        clear();
    };

    return (
        <>
            <PageHeader
                title={`${TITLES[type.kind]} ${type.name}`}
                subtitle={`${type.schema}, en la base de datos ${database}`}
            >
                {own && (
                    <Button variant="danger" onClick={() => setDropping(true)}>
                        <FontAwesomeIcon icon={faTrash} />
                        Eliminar
                    </Button>
                )}
            </PageHeader>

            {type.extension && (
                <p className="text-sm text-amber-700 dark:text-amber-300">Pertenece a la extensión {type.extension}.</p>
            )}
            {type.subtype && (
                <p className="text-sm">
                    Rango de <span className="font-mono text-xs">{type.subtype}</span>.
                </p>
            )}

            {type.kind === 'enum' && <EnumSection database={database} type={type} />}
            {type.kind === 'composite' && <CompositeSection database={database} type={type} />}
            {/* What the server holds now; typing starts again when it changes. */}
            {type.domain && (
                <DomainSection key={`${type.domain.notNull}:${type.domain.default}`} database={database} type={type} />
            )}

            <section className="mt-6">
                <h2 className="mb-2 text-base font-semibold">Columnas que lo usan</h2>
                {type.usedBy.length === 0 ? (
                    <p className="text-sm text-gray-500 dark:text-gray-400">Ninguna.</p>
                ) : (
                    <ul className="font-mono text-xs">
                        {type.usedBy.map((usage) => (
                            <li key={`${usage.schema}.${usage.relation}.${usage.column}`} className="break-all">
                                {usage.schema}.{usage.relation}.{usage.column}
                            </li>
                        ))}
                    </ul>
                )}
            </section>

            {own && (
                <div className="mt-6">
                    <PropertiesForm
                        noun="este tipo"
                        url={urls.type(database, type.oid)}
                        initial={{ name: type.name, owner: type.owner, comment: type.comment, schema: type.schema }}
                        owners={roles}
                        schemas={schemas}
                    />
                </div>
            )}

            <ConfirmDialog
                open={dropping}
                title="Eliminar tipo"
                confirmLabel="Eliminar para siempre"
                requireText={type.name}
                error={errors.confirm}
                busy={processing}
                onClose={close}
                onConfirm={() => send('delete', urls.type(database, type.oid), { confirm: type.name, cascade })}
            >
                <p>
                    Se eliminará <strong className="break-all">{type.name}</strong> y no se puede deshacer.
                </p>
                <Checkbox
                    id="type-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también lo que dependa de él"
                    hint="Equivale a CASCADE: las columnas de este tipo se eliminan con sus datos."
                />
            </ConfirmDialog>
        </>
    );
}

export default function Show({
    nav,
    data_type: type,
    schemas,
    roles,
}: {
    nav: Nav;
    data_type: TypeDetail;
    schemas: string[];
    roles: string[];
}) {
    return (
        <>
            <Head title={`${type.name} · ${nav.database}`} />
            <Detail key={type.oid} database={nav.database} type={type} schemas={schemas} roles={roles} />
        </>
    );
}
