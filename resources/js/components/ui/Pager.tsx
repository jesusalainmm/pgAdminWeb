import { Button } from './form';

/** Previous and next for a list the server splits into pages. Nothing when it all fits in one. */
export default function Pager({
    page,
    pageSize,
    total,
    onPage,
}: {
    page: number;
    pageSize: number;
    total: number;
    onPage: (page: number) => void;
}) {
    if (total <= pageSize) {
        return null;
    }

    return (
        <nav aria-label="Paginación" className="mt-3 flex items-center justify-between gap-2">
            <Button variant="secondary" disabled={page <= 1} onClick={() => onPage(page - 1)}>
                Anterior
            </Button>
            <span className="text-sm text-gray-500 dark:text-gray-400">
                Página {page} de {Math.ceil(total / pageSize)}
            </span>
            <Button variant="secondary" disabled={page * pageSize >= total} onClick={() => onPage(page + 1)}>
                Siguiente
            </Button>
        </nav>
    );
}
