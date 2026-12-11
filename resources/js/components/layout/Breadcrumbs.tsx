import { faChevronRight } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Link, usePage } from '@inertiajs/react';
import { Fragment } from 'react';
import { urls } from '../../lib/navigation';
import { KIND_LABELS, type Kind, type Nav } from '../../types';

interface Crumb {
    label: string;
    href?: string;
}

function trail(server: string, nav: Nav | undefined): Crumb[] {
    const crumbs: Crumb[] = [{ label: server, href: urls.server() }];

    if (!nav) {
        return crumbs;
    }

    crumbs.push({ label: nav.database, href: urls.database(nav.database) });

    if (nav.schema) {
        crumbs.push({ label: nav.schema, href: urls.schema(nav.database, nav.schema) });
    }

    if (nav.kind) {
        crumbs.push({ label: KIND_LABELS[nav.kind as Kind] ?? nav.kind });
    }

    if (nav.object) {
        crumbs.push({ label: nav.object });
    }

    return crumbs;
}

/** Servidor » base de datos » esquema » tipo » objeto. The last crumb is the page being shown. */
export default function Breadcrumbs({ nav }: { nav: Nav | undefined }) {
    const connection = usePage().props.connection;
    const crumbs = trail(connection?.name ?? 'Servidor', nav);

    return (
        <nav aria-label="Ruta de navegación" className="min-w-0 px-4 pt-3 text-sm sm:px-6">
            <ol className="flex flex-wrap items-center gap-x-1.5 gap-y-1">
                {crumbs.map((crumb, index) => {
                    const last = index === crumbs.length - 1;

                    return (
                        <Fragment key={`${index}:${crumb.label}`}>
                            {index > 0 && (
                                <li aria-hidden className="text-gray-400">
                                    <FontAwesomeIcon icon={faChevronRight} className="size-2.5" />
                                </li>
                            )}
                            <li className="min-w-0">
                                {crumb.href && !last ? (
                                    <Link
                                        href={crumb.href}
                                        className="block max-w-[10rem] truncate text-blue-700 hover:underline sm:max-w-[16rem] dark:text-blue-300"
                                        title={crumb.label}
                                    >
                                        {crumb.label}
                                    </Link>
                                ) : (
                                    <span
                                        className="block max-w-[12rem] truncate font-medium sm:max-w-[20rem]"
                                        aria-current={last ? 'page' : undefined}
                                        title={crumb.label}
                                    >
                                        {crumb.label}
                                    </span>
                                )}
                            </li>
                        </Fragment>
                    );
                })}
            </ol>
        </nav>
    );
}
