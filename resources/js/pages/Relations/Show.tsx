import { Head } from '@inertiajs/react';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { KIND_SINGULAR, type Nav, type RelationInfo } from '../../types';

export default function Show({ nav, relation }: { nav: Nav; relation: RelationInfo }) {
    return (
        <>
            <Head title={`${nav.object} · ${nav.schema}`} />
            <PageHeader
                title={`${KIND_SINGULAR[relation.kind]} ${nav.object}`}
                subtitle={`${nav.schema}, en la base de datos ${nav.database}`}
            />

            <Card className="max-w-4xl">
                <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-sm">
                    <dt className="text-gray-500 dark:text-gray-400">Tipo</dt>
                    <dd>{KIND_SINGULAR[relation.kind]}</dd>
                    <dt className="text-gray-500 dark:text-gray-400">Propietario</dt>
                    <dd>{relation.owner}</dd>
                    {relation.estimatedRows !== null && (
                        <>
                            <dt className="text-gray-500 dark:text-gray-400">Filas (estimadas)</dt>
                            <dd className="tabular-nums">{relation.estimatedRows.toLocaleString('es')}</dd>
                        </>
                    )}
                    {relation.comment && (
                        <>
                            <dt className="text-gray-500 dark:text-gray-400">Comentario</dt>
                            <dd className="break-words whitespace-pre-line">{relation.comment}</dd>
                        </>
                    )}
                </dl>
            </Card>

            <p className="mt-4 max-w-4xl text-sm text-gray-500 dark:text-gray-400">
                Examinar, estructura y operaciones llegan en las próximas fases.
            </p>
        </>
    );
}
