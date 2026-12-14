import { faCopy, faPen, faPlug, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Dialog, DialogBackdrop, DialogPanel, DialogTitle } from '@headlessui/react';
import { Head, router, usePage } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';
import ConnectionDialog from '../../components/connections/ConnectionDialog';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Field, inputClass } from '../../components/ui/form';
import type { ProfileSummary } from '../../types';

interface Props {
    profiles: ProfileSummary[];
    principal: { host: string; port: number; user: string };
    /** `principal` or `profile:<id>`. */
    active: string;
}

function PasswordPrompt({ profile, onClose }: { profile: ProfileSummary; onClose: () => void }) {
    const [password, setPassword] = useState('');
    const [processing, setProcessing] = useState(false);
    const errors = usePage().props.errors as Record<string, string>;

    const submit = (event: FormEvent) => {
        event.preventDefault();
        setProcessing(true);
        router.post(
            '/active-connection',
            { connection: `profile:${profile.id}`, password },
            { onFinish: () => setProcessing(false) },
        );
    };

    return (
        <Dialog open onClose={onClose} className="relative z-40">
            <DialogBackdrop className="fixed inset-0 bg-black/40" />
            <div className="fixed inset-0 flex items-center justify-center p-4">
                <DialogPanel className="w-full max-w-sm rounded-lg bg-white p-6 shadow-xl dark:bg-gray-800">
                    <DialogTitle className="mb-4 text-lg font-semibold">Contraseña de «{profile.name}»</DialogTitle>
                    <form onSubmit={submit} className="space-y-4">
                        <Field
                            label={`Contraseña de ${profile.username}`}
                            htmlFor="open-password"
                            error={errors.password ?? errors.connection}
                        >
                            <input
                                id="open-password"
                                type="password"
                                className={inputClass}
                                value={password}
                                onChange={(e) => setPassword(e.target.value)}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <div className="flex justify-end gap-2">
                            <Button variant="secondary" onClick={onClose}>
                                Cancelar
                            </Button>
                            <Button type="submit" disabled={processing || password === ''}>
                                Conectar
                            </Button>
                        </div>
                    </form>
                </DialogPanel>
            </div>
        </Dialog>
    );
}

function Tile({
    title,
    subtitle,
    detail,
    via,
    color,
    active,
    actions,
    onOpen,
}: {
    title: string;
    subtitle: string;
    detail: string;
    /** The SSH server the profile goes through. */
    via?: string | null;
    color?: string | null;
    active: boolean;
    actions?: ReactNode;
    onOpen: () => void;
}) {
    return (
        <div
            className="flex flex-col rounded-lg border border-gray-200 bg-white p-4 shadow-sm dark:border-gray-700 dark:bg-gray-800"
            style={{ borderTop: `4px solid ${color ?? '#1d4ed8'}` }}
        >
            <div className="mb-1 flex items-start justify-between gap-2">
                <h2 className="font-semibold">{title}</h2>
                {active && <span className="rounded bg-green-100 px-2 py-0.5 text-xs text-green-800">Activa</span>}
            </div>
            <p className="text-sm break-words text-gray-600 dark:text-gray-300">{subtitle}</p>
            {via && <p className="text-xs break-words text-gray-500 dark:text-gray-400">vía SSH {via}</p>}
            <p className="mb-4 text-xs text-gray-400">{detail}</p>
            <div className="mt-auto flex items-center justify-between gap-2">
                <Button onClick={onOpen} disabled={active} className="px-3 py-1.5">
                    <FontAwesomeIcon icon={faPlug} />
                    {active ? 'En uso' : 'Abrir'}
                </Button>
                <div className="flex gap-1">{actions}</div>
            </div>
        </div>
    );
}

function IconButton({ label, icon, onClick }: { label: string; icon: typeof faPen; onClick: () => void }) {
    return (
        <button
            type="button"
            title={label}
            aria-label={label}
            onClick={onClick}
            className="rounded p-2 text-gray-500 hover:bg-gray-100 hover:text-gray-800 dark:hover:bg-gray-700"
        >
            <FontAwesomeIcon icon={icon} />
        </button>
    );
}

export default function Index({ profiles, principal, active }: Props) {
    const [editing, setEditing] = useState<ProfileSummary | null | 'new'>(null);
    const [removing, setRemoving] = useState<ProfileSummary | null>(null);
    const [asking, setAsking] = useState<ProfileSummary | null>(null);
    const errors = usePage().props.errors as Record<string, string>;

    const open = (profile: ProfileSummary) => {
        if (profile.hasPassword) {
            router.post('/active-connection', { connection: `profile:${profile.id}` });
        } else {
            setAsking(profile);
        }
    };

    return (
        <div className="max-w-6xl">
            <Head title="Conexiones" />
            <div className="mb-4 flex items-center justify-between gap-3">
                <h1 className="text-xl font-bold">Conexiones</h1>
                <Button onClick={() => setEditing('new')}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nueva conexión
                </Button>
            </div>

            {errors.connection && !asking && (
                <p
                    role="alert"
                    className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    {errors.connection}
                </p>
            )}

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
                <Tile
                    title="Principal"
                    subtitle={`${principal.user}@${principal.host}:${principal.port}`}
                    detail="Tu inicio de sesión (root)"
                    active={active === 'principal'}
                    onOpen={() => router.post('/active-connection', { connection: 'principal' })}
                />

                {profiles.map((profile) => (
                    <Tile
                        key={profile.id}
                        title={profile.name}
                        subtitle={`${profile.username}@${profile.host}:${profile.port}`}
                        detail={profile.lastVersion ? `PostgreSQL ${profile.lastVersion}` : 'Sin conectar todavía'}
                        via={profile.sshHost ? `${profile.sshUser}@${profile.sshHost}:${profile.sshPort}` : null}
                        color={profile.color}
                        active={active === `profile:${profile.id}`}
                        onOpen={() => open(profile)}
                        actions={
                            <>
                                <IconButton label="Editar" icon={faPen} onClick={() => setEditing(profile)} />
                                <IconButton
                                    label="Duplicar"
                                    icon={faCopy}
                                    onClick={() => router.post(`/connections/${profile.id}/copy`)}
                                />
                                <IconButton label="Eliminar" icon={faTrash} onClick={() => setRemoving(profile)} />
                            </>
                        }
                    />
                ))}
            </div>

            {editing && (
                <ConnectionDialog
                    key={editing === 'new' ? 'new' : editing.id}
                    profile={editing === 'new' ? null : editing}
                    onClose={() => setEditing(null)}
                />
            )}

            {asking && <PasswordPrompt profile={asking} onClose={() => setAsking(null)} />}

            <ConfirmDialog
                open={removing !== null}
                title="Eliminar conexión"
                confirmLabel="Eliminar"
                onClose={() => setRemoving(null)}
                onConfirm={() => {
                    if (removing) {
                        router.delete(`/connections/${removing.id}`);
                    }
                    setRemoving(null);
                }}
            >
                Se eliminará «{removing?.name}» y sus credenciales guardadas. Los servidores no se tocan.
            </ConfirmDialog>
        </div>
    );
}
