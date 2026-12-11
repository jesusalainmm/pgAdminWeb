import { useState, type FormEvent } from 'react';
import { useVisit } from '../../lib/useVisit';
import type { Setting } from '../../types';
import { Button, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

const CONTEXTS: Record<string, string> = {
    internal: 'Fijo: se decide al compilar o al crear el clúster',
    postmaster: 'Necesita reiniciar el servidor',
    sighup: 'Basta con recargar la configuración',
    'superuser-backend': 'Solo para sesiones nuevas (superusuario)',
    backend: 'Solo para sesiones nuevas',
    superuser: 'Cambia en caliente (superusuario)',
    user: 'Cambia en caliente',
};

/** `ALTER SYSTEM SET` and `RESET`: writes postgresql.auto.conf, which wins over postgresql.conf. */
export default function SettingDialog({ setting, onClose }: { setting: Setting; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [value, setValue] = useState(setting.value ?? '');
    const fixed = setting.context === 'internal';
    const url = `/settings/${encodeURIComponent(setting.name)}`;

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('put', url, { value }, onClose);
    };

    const range = setting.min !== null && setting.max !== null ? `Entre ${setting.min} y ${setting.max}` : undefined;

    return (
        <Modal open onClose={onClose} title={<span className="font-mono break-all">{setting.name}</span>}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <p className="text-sm text-gray-600 dark:text-gray-300">{setting.description}</p>
                    {setting.details && <p className="text-xs text-gray-500 dark:text-gray-400">{setting.details}</p>}
                    <FormError message={errors.value} />

                    <Field
                        label="Valor"
                        htmlFor="setting-value"
                        hint={[setting.unit && `en ${setting.unit}`, range].filter(Boolean).join(' · ') || undefined}
                    >
                        {setting.kind === 'bool' ? (
                            <select
                                id="setting-value"
                                className={inputClass}
                                value={value}
                                onChange={(event) => setValue(event.target.value)}
                                disabled={fixed}
                            >
                                <option>on</option>
                                <option>off</option>
                            </select>
                        ) : setting.kind === 'enum' && setting.options ? (
                            <select
                                id="setting-value"
                                className={inputClass}
                                value={value}
                                onChange={(event) => setValue(event.target.value)}
                                disabled={fixed}
                            >
                                {setting.options.map((option) => (
                                    <option key={option}>{option}</option>
                                ))}
                            </select>
                        ) : (
                            <input
                                id="setting-value"
                                className={`${inputClass} font-mono`}
                                value={value}
                                onChange={(event) => setValue(event.target.value)}
                                readOnly={fixed}
                                autoComplete="off"
                                autoFocus
                            />
                        )}
                    </Field>

                    <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
                        <dt className="text-gray-500 dark:text-gray-400">Cuándo se aplica</dt>
                        <dd>{CONTEXTS[setting.context] ?? setting.context}</dd>
                        <dt className="text-gray-500 dark:text-gray-400">Viene de</dt>
                        <dd>
                            {setting.source}
                            {setting.file && (
                                <span className="font-mono break-all">
                                    {' '}
                                    ({setting.file}
                                    {setting.line ? `:${setting.line}` : ''})
                                </span>
                            )}
                        </dd>
                        <dt className="text-gray-500 dark:text-gray-400">De fábrica</dt>
                        <dd className="font-mono break-all">{setting.bootValue ?? '—'}</dd>
                        {setting.autoValue !== null && (
                            <>
                                <dt className="text-gray-500 dark:text-gray-400">En postgresql.auto.conf</dt>
                                <dd className="font-mono break-all">{setting.autoValue}</dd>
                            </>
                        )}
                    </dl>
                </ModalBody>
                <ModalFooter>
                    {setting.autoValue !== null && (
                        <Button
                            variant="secondary"
                            disabled={processing}
                            onClick={() => send('delete', url, {}, onClose)}
                            className="mr-auto"
                        >
                            Quitar el cambio (RESET)
                        </Button>
                    )}
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || fixed}>
                        {processing ? 'Guardando…' : 'Guardar'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
