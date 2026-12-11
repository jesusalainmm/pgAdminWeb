import { Head } from '@inertiajs/react';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { KIND_ICONS } from '../../components/tree/icons';
import { KIND_LABELS, type KindCount, type Nav } from '../../types';

export default function Show({ nav, counts }: { nav: Nav; counts: KindCount[] }) {
    return (
        <>
            <Head title={`${nav.schema} · ${nav.database}`} />
            <PageHeader
                title={`Esquema ${nav.schema}`}
                subtitle={`En la base de datos ${nav.database}. Abre una carpeta del panel de bases de datos para ver sus objetos.`}
            />

            <ul className="grid max-w-4xl grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                {counts.map((entry) => (
                    <li key={entry.kind}>
                        <Card className="flex items-center gap-3 !p-4">
                            <FontAwesomeIcon icon={KIND_ICONS[entry.kind]} className="size-4 text-gray-500" />
                            <span className="flex-1">{KIND_LABELS[entry.kind]}</span>
                            <span className="text-lg font-semibold tabular-nums">{entry.count}</span>
                        </Card>
                    </li>
                ))}
            </ul>
        </>
    );
}
