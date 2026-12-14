import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head } from '@inertiajs/react';
import { useState } from 'react';
import PublicationDialog from '../../components/objects/PublicationDialog';
import SubscriptionDialog from '../../components/objects/SubscriptionDialog';
import { DropDialog } from '../../components/structure/DesignDialogs';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Nav, Publication, Subscription, TableName } from '../../types';

interface Props {
    nav: Nav;
    publications: Publication[];
    subscriptions: Subscription[];
    tables: TableName[];
    schemas: string[];
}

const danger = 'text-sm text-red-700 hover:underline dark:text-red-400';
const action = 'text-sm text-blue-700 hover:underline disabled:opacity-60 dark:text-blue-300';

function published(publication: Publication): string {
    if (publication.allTables) {
        return 'Todas las tablas';
    }

    const parts = [
        ...publication.schemas.map((schema) => `esquema ${schema}`),
        ...publication.tables.map((table) => `${table.schema}.${table.name}`),
    ];

    return parts.length === 0 ? 'Nada todavía' : parts.join(', ');
}

function DropSubscription({ database, name, onClose }: { database: string; name: string; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [keepSlot, setKeepSlot] = useState(false);

    return (
        <ConfirmDialog
            open
            title="Eliminar suscripción"
            confirmLabel="Eliminar"
            requireText={name}
            busy={processing}
            error={errors.confirm}
            onClose={onClose}
            onConfirm={() =>
                send('delete', urls.subscription(database, name), { confirm: name, keep_slot: keepSlot }, onClose)
            }
        >
            <p>
                Se eliminará <strong className="break-all">{name}</strong>. Los datos ya copiados se quedan.
            </p>
            <Checkbox
                id="keep-slot"
                checked={keepSlot}
                onChange={setKeepSlot}
                label="No tocar el servidor de origen"
                hint="Para cuando no responde. Su ranura de replicación queda allí y hay que borrarla a mano."
            />
        </ConfirmDialog>
    );
}

export default function Index({ nav, publications, subscriptions, tables, schemas }: Props) {
    const database = nav.database;
    const [editing, setEditing] = useState<Publication | 'new' | null>(null);
    const [droppingPublication, setDroppingPublication] = useState<string | null>(null);
    const [subscribing, setSubscribing] = useState(false);
    const [droppingSubscription, setDroppingSubscription] = useState<string | null>(null);
    const actions = useVisit();

    const act = (name: string, what: 'enable' | 'disable' | 'refresh') =>
        actions.send('put', urls.subscription(database, name), { action: what });

    return (
        <>
            <Head title={`Replicación · ${database}`} />
            <PageHeader
                title="Replicación lógica"
                subtitle="Publicar desde una base y suscribirse desde otra. El origen necesita wal_level = logical."
            />

            <section>
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                    <h2 className="text-base font-semibold">Publicaciones</h2>
                    <Button onClick={() => setEditing('new')}>
                        <FontAwesomeIcon icon={faPlus} />
                        Nueva publicación
                    </Button>
                </div>
                <Table>
                    <Thead>
                        <Th>Nombre</Th>
                        <Th>Publica</Th>
                        <Th>Cambios</Th>
                        <Th className="hidden md:table-cell">Propietario</Th>
                        <Th className="text-right">Acciones</Th>
                    </Thead>
                    <Tbody>
                        {publications.length === 0 && <EmptyRow columns={5}>Sin publicaciones.</EmptyRow>}
                        {publications.map((publication) => (
                            <tr key={publication.name}>
                                <Td className="font-medium whitespace-nowrap">{publication.name}</Td>
                                <Td>
                                    <div className="min-w-40 break-words">{published(publication)}</div>
                                </Td>
                                <Td>
                                    <span className="inline-flex flex-wrap gap-1">
                                        {publication.insert && <Badge>INSERT</Badge>}
                                        {publication.update && <Badge>UPDATE</Badge>}
                                        {publication.delete && <Badge>DELETE</Badge>}
                                        {publication.truncate && <Badge>TRUNCATE</Badge>}
                                    </span>
                                </Td>
                                <Td className="hidden md:table-cell">{publication.owner}</Td>
                                <Td className="text-right whitespace-nowrap">
                                    <span className="inline-flex gap-3">
                                        <button
                                            type="button"
                                            className={action}
                                            onClick={() => setEditing(publication)}
                                        >
                                            Modificar
                                        </button>
                                        <button
                                            type="button"
                                            className={danger}
                                            onClick={() => setDroppingPublication(publication.name)}
                                        >
                                            Eliminar
                                        </button>
                                    </span>
                                </Td>
                            </tr>
                        ))}
                    </Tbody>
                </Table>
            </section>

            <section className="mt-6">
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                    <h2 className="text-base font-semibold">Suscripciones</h2>
                    <Button onClick={() => setSubscribing(true)}>
                        <FontAwesomeIcon icon={faPlus} />
                        Nueva suscripción
                    </Button>
                </div>
                <div className="mb-2">
                    <FormError message={actions.errors.action} />
                </div>
                <Table>
                    <Thead>
                        <Th>Nombre</Th>
                        <Th>Publicaciones</Th>
                        <Th>Origen</Th>
                        <Th>Estado</Th>
                        <Th className="text-right">Acciones</Th>
                    </Thead>
                    <Tbody>
                        {subscriptions.length === 0 && <EmptyRow columns={5}>Sin suscripciones.</EmptyRow>}
                        {subscriptions.map((subscription) => (
                            <tr key={subscription.name}>
                                <Td className="font-medium whitespace-nowrap">{subscription.name}</Td>
                                <Td>
                                    <div className="min-w-32 break-words">{subscription.publications.join(', ')}</div>
                                </Td>
                                <Td>
                                    <div className="min-w-56 font-mono text-xs break-words">
                                        {subscription.connection ?? 'Solo la ven los superusuarios'}
                                    </div>
                                </Td>
                                <Td>
                                    <Badge tone={subscription.enabled ? 'green' : 'amber'}>
                                        {subscription.enabled ? 'Activada' : 'Desactivada'}
                                    </Badge>
                                </Td>
                                <Td className="text-right whitespace-nowrap">
                                    <span className="inline-flex gap-3">
                                        <button
                                            type="button"
                                            className={action}
                                            disabled={actions.processing}
                                            onClick={() =>
                                                act(subscription.name, subscription.enabled ? 'disable' : 'enable')
                                            }
                                        >
                                            {subscription.enabled ? 'Desactivar' : 'Activar'}
                                        </button>
                                        {subscription.enabled && (
                                            <button
                                                type="button"
                                                className={action}
                                                disabled={actions.processing}
                                                onClick={() => act(subscription.name, 'refresh')}
                                                title="Incorpora las tablas añadidas a las publicaciones"
                                            >
                                                Refrescar
                                            </button>
                                        )}
                                        <button
                                            type="button"
                                            className={danger}
                                            onClick={() => setDroppingSubscription(subscription.name)}
                                        >
                                            Eliminar
                                        </button>
                                    </span>
                                </Td>
                            </tr>
                        ))}
                    </Tbody>
                </Table>
            </section>

            {editing !== null && (
                <PublicationDialog
                    database={database}
                    publication={editing === 'new' ? undefined : editing}
                    tables={tables}
                    schemas={schemas}
                    onClose={() => setEditing(null)}
                />
            )}
            {droppingPublication !== null && (
                <DropDialog
                    title="Eliminar publicación"
                    name={droppingPublication}
                    url={urls.publication(database, droppingPublication)}
                    warning={
                        <>
                            Se eliminará <strong>{droppingPublication}</strong>: quienes estén suscritos dejarán de
                            recibir sus cambios.
                        </>
                    }
                    onClose={() => setDroppingPublication(null)}
                />
            )}
            {subscribing && <SubscriptionDialog database={database} onClose={() => setSubscribing(false)} />}
            {droppingSubscription !== null && (
                <DropSubscription
                    database={database}
                    name={droppingSubscription}
                    onClose={() => setDroppingSubscription(null)}
                />
            )}
        </>
    );
}
