import { Head, Link } from '@inertiajs/react';
import RowForm from '../../components/rows/RowForm';
import { PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { BrowseTable, FetchedRow, Nav, RelationInfo } from '../../types';

interface Props {
    nav: Nav;
    relation: RelationInfo;
    table: BrowseTable;
    /** The key of the row, as it was when the page opened. */
    original: string[];
    row: FetchedRow | null;
    /** Why the row couldn't be read. */
    error: string | null;
}

export default function Edit({ nav, table, original, row, error }: Props) {
    const name = nav.object ?? '';

    return (
        <>
            <Head title={`Editar · ${name}`} />
            <PageHeader
                title={`Editar una fila de ${name}`}
                subtitle={`${nav.schema}, en la base de datos ${nav.database}`}
            />
            {row ? (
                <RowForm nav={nav} table={table} row={row} editing={original} />
            ) : (
                <>
                    <p
                        role="alert"
                        className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                    >
                        No se pudo leer la fila. {error}
                    </p>
                    <Link
                        href={urls.relationRows(nav.database, nav.schema ?? '', nav.kind ?? '', name)}
                        className="text-blue-700 hover:underline dark:text-blue-300"
                    >
                        Volver a las filas
                    </Link>
                </>
            )}
        </>
    );
}
