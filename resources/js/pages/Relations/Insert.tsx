import { Head } from '@inertiajs/react';
import RowForm from '../../components/rows/RowForm';
import { PageHeader } from '../../components/ui/PageHeader';
import type { BrowseTable, FetchedRow, Nav, RelationInfo } from '../../types';

interface Props {
    nav: Nav;
    relation: RelationInfo;
    table: BrowseTable;
    /** The row this one is a copy of. */
    row: FetchedRow | null;
    /** Why that row couldn't be read. */
    error: string | null;
}

export default function Insert({ nav, table, row, error }: Props) {
    const name = nav.object ?? '';

    return (
        <>
            <Head title={`Insertar · ${name}`} />
            <PageHeader
                title={`${row ? 'Copiar una fila de' : 'Insertar una fila en'} ${name}`}
                subtitle={`${nav.schema}, en la base de datos ${nav.database}`}
            />
            {error && (
                <p
                    role="alert"
                    className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    No se pudo leer la fila que se quería copiar. {error}
                </p>
            )}
            <RowForm nav={nav} table={table} row={row} editing={null} />
        </>
    );
}
