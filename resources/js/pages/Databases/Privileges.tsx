import { Head } from '@inertiajs/react';
import PrivilegesEditor from '../../components/structure/PrivilegesEditor';
import { PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { Nav, Privileges } from '../../types';

export default function DatabasePrivileges({
    nav,
    privileges,
    roles,
}: {
    nav: Nav;
    privileges: Privileges;
    roles: string[];
}) {
    return (
        <>
            <Head title={`Privilegios · ${nav.database}`} />
            <PageHeader
                title={`Privilegios de ${nav.database}`}
                subtitle="Quién puede conectarse a la base de datos, crear esquemas en ella o usar tablas temporales."
            />
            <PrivilegesEditor url={urls.databasePrivileges(nav.database)} privileges={privileges} roles={roles} />
        </>
    );
}
