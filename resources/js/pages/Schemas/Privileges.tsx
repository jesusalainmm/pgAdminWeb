import { Head } from '@inertiajs/react';
import PrivilegesEditor from '../../components/structure/PrivilegesEditor';
import { PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { Nav, Privileges } from '../../types';

export default function SchemaPrivileges({
    nav,
    privileges,
    roles,
}: {
    nav: Nav;
    privileges: Privileges;
    roles: string[];
}) {
    const schema = nav.schema ?? '';

    return (
        <>
            <Head title={`Privilegios · ${schema}`} />
            <PageHeader
                title={`Privilegios del esquema ${schema}`}
                subtitle="USAGE deja ver los objetos del esquema; CREATE deja crear objetos nuevos en él."
            />
            <PrivilegesEditor url={urls.schemaPrivileges(nav.database, schema)} privileges={privileges} roles={roles} />
        </>
    );
}
