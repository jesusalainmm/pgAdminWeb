import { faPen, faRotate } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head } from '@inertiajs/react';
import { useMemo, useState } from 'react';
import SettingDialog from '../../components/server/SettingDialog';
import { Button, inputClass } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { useVisit } from '../../lib/useVisit';
import type { Setting } from '../../types';

// Rendering every one of the ~400 rows at once is slow on a phone, so they come in steps.
const STEP = 100;

export default function SettingsIndex({ settings }: { settings: Setting[] }) {
    const [filter, setFilter] = useState('');
    const [category, setCategory] = useState('');
    const [modified, setModified] = useState(false);
    const [limit, setLimit] = useState(STEP);
    const [editing, setEditing] = useState<Setting | null>(null);
    const reload = useVisit();

    const categories = useMemo(() => [...new Set(settings.map((setting) => setting.category))].sort(), [settings]);
    const needle = filter.trim().toLowerCase();
    const matching = settings.filter(
        (setting) =>
            (category === '' || setting.category === category) &&
            (!modified || setting.source !== 'default') &&
            (setting.name.toLowerCase().includes(needle) || setting.description.toLowerCase().includes(needle)),
    );
    const pending = settings.filter((setting) => setting.pendingRestart).length;

    return (
        <>
            <Head title="Configuración" />
            <PageHeader
                title="Configuración del servidor"
                subtitle="Parámetros de pg_settings. Los cambios se guardan con ALTER SYSTEM en postgresql.auto.conf."
            >
                <Button
                    variant="secondary"
                    disabled={reload.processing}
                    onClick={() => reload.send('post', '/settings/reload', {})}
                >
                    <FontAwesomeIcon icon={faRotate} />
                    Recargar configuración
                </Button>
            </PageHeader>

            {pending > 0 && (
                <p className="mb-3 rounded border border-amber-300 bg-amber-50 p-3 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-200">
                    {pending === 1 ? 'Hay 1 parámetro' : `Hay ${pending} parámetros`} que solo tendrán efecto al
                    reiniciar el servidor.
                </p>
            )}

            <div className="mb-3 flex flex-wrap items-center gap-3">
                <SearchBox
                    value={filter}
                    onChange={(value) => {
                        setFilter(value);
                        setLimit(STEP);
                    }}
                    label="Buscar por nombre o descripción"
                />
                <select
                    aria-label="Categoría"
                    className={`${inputClass} sm:w-72`}
                    value={category}
                    onChange={(event) => {
                        setCategory(event.target.value);
                        setLimit(STEP);
                    }}
                >
                    <option value="">Todas las categorías</option>
                    {categories.map((name) => (
                        <option key={name}>{name}</option>
                    ))}
                </select>
                <label className="flex items-center gap-2 text-sm">
                    <input
                        type="checkbox"
                        checked={modified}
                        onChange={(event) => {
                            setModified(event.target.checked);
                            setLimit(STEP);
                        }}
                        className="size-4 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                    />
                    Solo los que no son de fábrica
                </label>
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {Math.min(limit, matching.length)} de {matching.length}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Parámetro</Th>
                    <Th>Valor</Th>
                    <Th className="hidden md:table-cell">Descripción</Th>
                    <Th className="hidden sm:table-cell">Cuándo</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {matching.slice(0, limit).map((setting) => (
                        <tr key={setting.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <span className="font-mono text-xs break-all">{setting.name}</span>
                                {setting.pendingRestart && (
                                    <>
                                        {' '}
                                        <Badge tone="amber">reinicio pendiente</Badge>
                                    </>
                                )}
                                {setting.autoValue !== null && (
                                    <>
                                        {' '}
                                        <Badge tone="blue">ALTER SYSTEM</Badge>
                                    </>
                                )}
                            </Td>
                            <Td className="font-mono text-xs break-all">
                                {setting.value === '' ? <span className="text-gray-400">(vacío)</span> : setting.value}
                                {setting.unit && <span className="text-gray-500"> {setting.unit}</span>}
                            </Td>
                            <Td className="hidden max-w-md text-gray-600 md:table-cell dark:text-gray-300">
                                {setting.description}
                            </Td>
                            <Td className="hidden sm:table-cell">
                                <Badge tone={setting.context === 'postmaster' ? 'amber' : 'gray'}>
                                    {setting.context}
                                </Badge>
                            </Td>
                            <Td className="text-right">
                                <button
                                    type="button"
                                    onClick={() => setEditing(setting)}
                                    aria-label={`Editar ${setting.name}`}
                                    title={setting.context === 'internal' ? 'Ver' : 'Editar'}
                                    className="rounded p-2 text-gray-500 hover:bg-gray-100 hover:text-gray-900 dark:hover:bg-gray-700 dark:hover:text-white"
                                >
                                    <FontAwesomeIcon icon={faPen} />
                                </button>
                            </Td>
                        </tr>
                    ))}
                    {matching.length === 0 && <EmptyRow columns={5}>Ningún parámetro coincide.</EmptyRow>}
                </Tbody>
            </Table>

            {matching.length > limit && (
                <div className="mt-3 text-center">
                    <Button variant="secondary" onClick={() => setLimit((current) => current + STEP)}>
                        Mostrar {Math.min(STEP, matching.length - limit)} más
                    </Button>
                </div>
            )}

            {editing && <SettingDialog key={editing.name} setting={editing} onClose={() => setEditing(null)} />}
        </>
    );
}
