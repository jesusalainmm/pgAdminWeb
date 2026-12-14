import { useState } from 'react';
import clsx from 'clsx';
import { ApiError, sendJson } from '../../lib/api';
import type { ProfileSummary, SshAuth } from '../../types';
import { Button, Field, inputClass } from '../ui/form';

export interface SshValues {
    ssh_host: string;
    ssh_port: number;
    ssh_user: string;
    ssh_auth: SshAuth;
    ssh_password: string;
    ssh_key: string;
    ssh_key_passphrase: string;
    ssh_host_key: string;
}

interface Props {
    values: SshValues;
    onChange: (changes: Partial<SshValues>) => void;
    errors: Record<string, string>;
    /** The profile being edited, or null. */
    saved: ProfileSummary | null;
}

interface Shown {
    ok: boolean;
    message: string | null;
    algorithm: string | null;
    fingerprint: string | null;
}

interface Offer {
    host: string;
    port: number;
    algorithm: string;
    fingerprint: string;
}

/** The file of the server that holds the key of this algorithm, to compare the fingerprint against. */
function keyFile(algorithm: string): string {
    const kind = algorithm.includes('ed25519') ? 'ed25519' : algorithm.includes('ecdsa') ? 'ecdsa' : 'rsa';

    return `/etc/ssh/ssh_host_${kind}_key.pub`;
}

export default function SshFields({ values, onChange, errors, saved }: Props) {
    const [reading, setReading] = useState(false);
    const [offer, setOffer] = useState<Offer | null>(null);
    const [failure, setFailure] = useState<string | null>(null);

    // Saved secrets only go to the server with the saved fingerprint, so the form only promises them then.
    const sameServer = saved !== null && saved.sshHostKey !== null && saved.sshHostKey === values.ssh_host_key;
    const keepsPassword = sameServer && saved.hasSshPassword;
    const keepsKey = sameServer && saved.hasSshKey;
    // What was read from another address says nothing about this one.
    const offered = offer && offer.host === values.ssh_host && offer.port === values.ssh_port ? offer : null;

    const read = async () => {
        const address = { host: values.ssh_host, port: values.ssh_port };

        setReading(true);
        setOffer(null);
        setFailure(null);

        try {
            const shown = await sendJson<Shown>('POST', '/ssh-host-keys', {
                ssh_host: address.host,
                ssh_port: address.port,
            });

            if (shown.ok && shown.fingerprint && shown.algorithm) {
                setOffer({ ...address, algorithm: shown.algorithm, fingerprint: shown.fingerprint });
            } else {
                setFailure(shown.message ?? 'No se pudo leer la huella.');
            }
        } catch (error) {
            setFailure(error instanceof ApiError ? error.message : 'No se pudo leer la huella.');
        } finally {
            setReading(false);
        }
    };

    return (
        <>
            <div className="grid grid-cols-3 gap-4">
                <Field label="Servidor SSH" htmlFor="ssh_host" error={errors.ssh_host} className="col-span-2">
                    <input
                        id="ssh_host"
                        className={inputClass}
                        value={values.ssh_host}
                        onChange={(e) => onChange({ ssh_host: e.target.value })}
                        autoComplete="off"
                    />
                </Field>
                <Field label="Puerto SSH" htmlFor="ssh_port" error={errors.ssh_port}>
                    <input
                        id="ssh_port"
                        type="number"
                        min={1}
                        max={65535}
                        className={inputClass}
                        value={values.ssh_port}
                        onChange={(e) => onChange({ ssh_port: Number(e.target.value) })}
                    />
                </Field>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <Field label="Usuario SSH" htmlFor="ssh_user" error={errors.ssh_user}>
                    <input
                        id="ssh_user"
                        className={inputClass}
                        value={values.ssh_user}
                        onChange={(e) => onChange({ ssh_user: e.target.value })}
                        autoComplete="off"
                    />
                </Field>
                <Field label="Identificación" htmlFor="ssh_auth" error={errors.ssh_auth}>
                    <select
                        id="ssh_auth"
                        className={inputClass}
                        value={values.ssh_auth}
                        onChange={(e) => onChange({ ssh_auth: e.target.value as SshAuth })}
                    >
                        <option value="password">Contraseña</option>
                        <option value="key">Clave privada</option>
                    </select>
                </Field>
            </div>

            {values.ssh_auth === 'password' ? (
                <Field
                    label="Contraseña SSH"
                    hint="(se guarda cifrada)"
                    htmlFor="ssh_password"
                    error={errors.ssh_password}
                >
                    <input
                        id="ssh_password"
                        type="password"
                        className={inputClass}
                        value={values.ssh_password}
                        onChange={(e) => onChange({ ssh_password: e.target.value })}
                        placeholder={keepsPassword ? '•••••• guardada (en blanco la conserva)' : ''}
                        autoComplete="new-password"
                    />
                </Field>
            ) : (
                <>
                    <Field
                        label="Clave privada SSH"
                        hint="(OpenSSH, PEM o PuTTY; se guarda cifrada)"
                        htmlFor="ssh_key"
                        error={errors.ssh_key}
                    >
                        <textarea
                            id="ssh_key"
                            rows={4}
                            className={clsx(inputClass, 'font-mono text-xs')}
                            value={values.ssh_key}
                            onChange={(e) => onChange({ ssh_key: e.target.value })}
                            placeholder={keepsKey ? 'Guardada (en blanco la conserva)' : ''}
                            spellCheck={false}
                            autoComplete="off"
                        />
                    </Field>
                    <Field
                        label="Frase de paso"
                        hint="(solo si la clave la tiene)"
                        htmlFor="ssh_key_passphrase"
                        error={errors.ssh_key_passphrase}
                    >
                        <input
                            id="ssh_key_passphrase"
                            type="password"
                            className={inputClass}
                            value={values.ssh_key_passphrase}
                            onChange={(e) => onChange({ ssh_key_passphrase: e.target.value })}
                            autoComplete="new-password"
                        />
                    </Field>
                </>
            )}

            <Field label="Huella del servidor SSH" htmlFor="ssh_host_key" error={errors.ssh_host_key}>
                <div className="flex flex-col gap-2 sm:flex-row">
                    <input
                        id="ssh_host_key"
                        className={clsx(inputClass, 'font-mono text-xs')}
                        value={values.ssh_host_key}
                        onChange={(e) => onChange({ ssh_host_key: e.target.value.trim() })}
                        placeholder="SHA256:…"
                        spellCheck={false}
                        autoComplete="off"
                    />
                    <Button
                        variant="secondary"
                        className="shrink-0"
                        onClick={() => void read()}
                        disabled={reading || values.ssh_host.trim() === ''}
                    >
                        {reading ? 'Leyendo…' : 'Leer del servidor'}
                    </Button>
                </div>
            </Field>

            {failure && (
                <p
                    role="alert"
                    className="rounded border border-red-300 bg-red-50 p-3 text-sm text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    {failure}
                </p>
            )}

            {offered && offered.fingerprint === values.ssh_host_key && (
                <p role="status" className="text-sm text-green-700 dark:text-green-400">
                    El servidor presenta la huella de este formulario.
                </p>
            )}

            {offered && offered.fingerprint !== values.ssh_host_key && (
                <div
                    role="status"
                    className="space-y-2 rounded border border-amber-300 bg-amber-50 p-3 text-sm text-amber-900 dark:border-amber-700 dark:bg-amber-950 dark:text-amber-100"
                >
                    {values.ssh_host_key !== '' && (
                        <p className="font-semibold">
                            Es distinta de la que tiene esta conexión. No la aceptes sin saber por qué cambió.
                        </p>
                    )}
                    <p>
                        El servidor presenta esta huella <span className="font-mono">{offered.algorithm}</span>:
                    </p>
                    <p className="font-mono text-xs break-all">{offered.fingerprint}</p>
                    <p>
                        Compárala con la del propio servidor antes de confiar en ella:{' '}
                        <code className="font-mono text-xs break-all">ssh-keygen -lf {keyFile(offered.algorithm)}</code>
                    </p>
                    <div className="flex gap-2">
                        <Button
                            onClick={() => {
                                onChange({ ssh_host_key: offered.fingerprint });
                                setOffer(null);
                            }}
                        >
                            Confiar en esta huella
                        </Button>
                        <Button variant="secondary" onClick={() => setOffer(null)}>
                            Descartar
                        </Button>
                    </div>
                </div>
            )}
        </>
    );
}
