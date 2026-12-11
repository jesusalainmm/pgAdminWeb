import { faArrowUp, faDownload, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, router } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../../components/ui/Modal';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { useVisit } from '../../lib/useVisit';
import type { ExtensionEntry } from '../../types';

interface Props {
    database: string;
    databases: string[];
    schemas: string[];
    extensions: ExtensionEntry[];
}

type Show = 'all' | 'installed' | 'available';

const withDatabase = (path: string, database: string) => `${path}?database=${encodeURIComponent(database)}`;

function InstallDialog({
    extension,
    database,
    schemas,
    onClose,
}: {
    extension: ExtensionEntry;
    database: string;
    schemas: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [schema, setSchema] = useState('');
    const [version, setVersion] = useState('');
    const [cascade, setCascade] = useState(false);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            withDatabase('/extensions', database),
            { name: extension.name, schema: schema || null, version: version || null, cascade },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title={`Instalar ${extension.name}`} size="sm">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <p className="text-sm text-gray-600 dark:text-gray-300">
                        Se instalará en la base de datos <strong className="break-all">{database}</strong>.
                        {extension.comment && <span className="mt-1 block">{extension.comment}</span>}
                    </p>
                    <FormError message={errors.form} />
                    <Field
                        label="Esquema"
                        htmlFor="ext-schema"
                        error={errors.schema}
                        hint={extension.relocatable ? undefined : '(la extensión fija el suyo)'}
                    >
                        <select
                            id="ext-schema"
                            className={inputClass}
                            value={schema}
                            onChange={(event) => setSchema(event.target.value)}
                            disabled={!extension.relocatable}
                        >
                            <option value="">El primero de search_path</option>
                            {schemas.map((name) => (
                                <option key={name}>{name}</option>
                            ))}
                        </select>
                    </Field>
                    <Field label="Versión" htmlFor="ext-version" error={errors.version}>
                        <select
                            id="ext-version"
                            className={inputClass}
                            value={version}
                            onChange={(event) => setVersion(event.target.value)}
                        >
                            <option value="">La predeterminada ({extension.defaultVersion})</option>
                            {extension.versions.map((available) => (
                                <option key={available}>{available}</option>
                            ))}
                        </select>
                    </Field>
                    {extension.requires.length > 0 && (
                        <Checkbox
                            id="ext-cascade"
                            checked={cascade}
                            onChange={setCascade}
                            label="Instalar también lo que necesita"
                            hint={extension.requires.join(', ')}
                        />
                    )}
                    {extension.superuser && !extension.trusted && (
                        <p className="rounded bg-amber-50 p-2 text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                            Esta extensión solo la puede instalar un superusuario.
                        </p>
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing}>
                        {processing ? 'Instalando…' : 'Instalar'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export default function ExtensionsIndex({ database, databases, schemas, extensions }: Props) {
    const [filter, setFilter] = useState('');
    const [show, setShow] = useState<Show>('all');
    const [installing, setInstalling] = useState<ExtensionEntry | null>(null);
    const [removing, setRemoving] = useState<ExtensionEntry | null>(null);
    const remove = useVisit();
    const update = useVisit();

    const needle = filter.trim().toLowerCase();
    const shown = extensions.filter(
        (extension) =>
            (show === 'all' || (show === 'installed') === (extension.installedVersion !== null)) &&
            (extension.name.toLowerCase().includes(needle) || (extension.comment ?? '').toLowerCase().includes(needle)),
    );

    const closeRemove = () => {
        setRemoving(null);
        remove.clear();
    };

    return (
        <>
            <Head title="Extensiones" />
            <PageHeader title="Extensiones" subtitle="Cada base de datos tiene las suyas: elige en cuál instalar.">
                <div>
                    <label
                        htmlFor="ext-database"
                        className="mb-1 block text-xs font-medium text-gray-600 dark:text-gray-300"
                    >
                        Base de datos
                    </label>
                    <select
                        id="ext-database"
                        className={`${inputClass} sm:w-64`}
                        value={database}
                        onChange={(event) => router.get('/extensions', { database: event.target.value })}
                    >
                        {databases.map((name) => (
                            <option key={name}>{name}</option>
                        ))}
                    </select>
                </div>
            </PageHeader>

            {update.errors.form && (
                <div className="mb-3">
                    <FormError message={update.errors.form} />
                </div>
            )}

            <div className="mb-3 flex flex-wrap items-center gap-3">
                <SearchBox value={filter} onChange={setFilter} label="Filtrar extensiones" />
                <select
                    aria-label="Mostrar"
                    className={`${inputClass} sm:w-48`}
                    value={show}
                    onChange={(event) => setShow(event.target.value as Show)}
                >
                    <option value="all">Todas</option>
                    <option value="installed">Instaladas</option>
                    <option value="available">Sin instalar</option>
                </select>
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {shown.length} de {extensions.length}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Extensión</Th>
                    <Th>Versión</Th>
                    <Th className="hidden sm:table-cell">Esquema</Th>
                    <Th className="hidden md:table-cell">Descripción</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((extension) => {
                        const installed = extension.installedVersion !== null;

                        return (
                            <tr key={extension.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                                <Td>
                                    <span className="font-medium break-all">{extension.name}</span>{' '}
                                    {installed ? <Badge tone="green">instalada</Badge> : null}{' '}
                                    {extension.trusted && <Badge tone="blue">de confianza</Badge>}{' '}
                                    {extension.superuser && !extension.trusted && (
                                        <Badge tone="amber">superusuario</Badge>
                                    )}
                                </Td>
                                <Td className="tabular-nums">
                                    {installed ? extension.installedVersion : (extension.defaultVersion ?? '—')}
                                    {extension.updateAvailable && (
                                        <span className="block text-xs text-amber-700 dark:text-amber-300">
                                            hay la {extension.defaultVersion}
                                        </span>
                                    )}
                                </Td>
                                <Td className="hidden sm:table-cell">{extension.schema ?? '—'}</Td>
                                <Td className="hidden max-w-md text-gray-600 md:table-cell dark:text-gray-300">
                                    {extension.comment}
                                </Td>
                                <Td className="text-right whitespace-nowrap">
                                    {!installed && (
                                        <Button variant="secondary" onClick={() => setInstalling(extension)}>
                                            <FontAwesomeIcon icon={faDownload} />
                                            Instalar
                                        </Button>
                                    )}
                                    {installed && extension.updateAvailable && (
                                        <Button
                                            variant="secondary"
                                            disabled={update.processing}
                                            onClick={() =>
                                                update.send(
                                                    'put',
                                                    withDatabase(
                                                        `/extensions/${encodeURIComponent(extension.name)}`,
                                                        database,
                                                    ),
                                                    {},
                                                )
                                            }
                                        >
                                            <FontAwesomeIcon icon={faArrowUp} />
                                            Actualizar
                                        </Button>
                                    )}
                                    {installed && (
                                        <button
                                            type="button"
                                            onClick={() => setRemoving(extension)}
                                            aria-label={`Quitar la extensión ${extension.name}`}
                                            title="Quitar"
                                            className="rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 dark:hover:bg-red-950"
                                        >
                                            <FontAwesomeIcon icon={faTrash} />
                                        </button>
                                    )}
                                </Td>
                            </tr>
                        );
                    })}
                    {shown.length === 0 && <EmptyRow columns={5}>Ninguna extensión coincide.</EmptyRow>}
                </Tbody>
            </Table>

            {installing && (
                <InstallDialog
                    extension={installing}
                    database={database}
                    schemas={schemas}
                    onClose={() => setInstalling(null)}
                />
            )}

            <ConfirmDialog
                open={removing !== null}
                title="Quitar extensión"
                confirmLabel="Quitar la extensión"
                requireText={removing?.name}
                error={remove.errors.confirm}
                busy={remove.processing}
                onClose={closeRemove}
                onConfirm={() => {
                    if (removing) {
                        remove.send(
                            'delete',
                            withDatabase(`/extensions/${encodeURIComponent(removing.name)}`, database),
                            { confirm: removing.name },
                            closeRemove,
                        );
                    }
                }}
            >
                <p>
                    Se quitará <strong className="break-all">{removing?.name}</strong> de la base de datos{' '}
                    <strong className="break-all">{database}</strong>, con los objetos que creó. Si algo más depende de
                    ella, PostgreSQL se negará.
                </p>
            </ConfirmDialog>
        </>
    );
}
