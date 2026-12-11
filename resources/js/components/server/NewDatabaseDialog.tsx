import { useState, type FormEvent } from 'react';
import type { DatabaseOptions } from '../../types';
import { Button, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { useVisit } from '../../lib/useVisit';

const blank = (value: string) => (value.trim() === '' ? null : value.trim());

/** `CREATE DATABASE`. What the person leaves empty is inherited from the template. */
export default function NewDatabaseDialog({ options, onClose }: { options: DatabaseOptions; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [form, setForm] = useState({
        name: '',
        owner: '',
        template: '',
        encoding: '',
        locale_provider: '',
        collation: '',
        ctype: '',
        locale: '',
        tablespace: '',
        connection_limit: '',
    });
    const set = (field: keyof typeof form) => (value: string) => setForm((current) => ({ ...current, [field]: value }));

    // The server only lets another encoding or locale through when the template is template0.
    const changesLocale = [form.encoding, form.locale_provider, form.collation, form.ctype, form.locale].some(
        (value) => value !== '',
    );
    const usesTemplate0 = changesLocale && form.template === '';
    const icuLike = form.locale_provider === 'icu' || form.locale_provider === 'builtin';

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            '/databases',
            {
                name: form.name.trim(),
                owner: blank(form.owner),
                template: usesTemplate0 ? 'template0' : blank(form.template),
                encoding: blank(form.encoding),
                locale_provider: blank(form.locale_provider),
                collation: blank(form.collation),
                ctype: blank(form.ctype),
                locale: icuLike ? blank(form.locale) : null,
                tablespace: blank(form.tablespace),
                connection_limit: form.connection_limit === '' ? null : Number(form.connection_limit),
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Nueva base de datos">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <Field label="Nombre" htmlFor="db-name" error={errors.name}>
                        <input
                            id="db-name"
                            className={inputClass}
                            value={form.name}
                            onChange={(event) => set('name')(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>

                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <Field label="Propietario" htmlFor="db-owner" error={errors.owner}>
                            <select
                                id="db-owner"
                                className={inputClass}
                                value={form.owner}
                                onChange={(event) => set('owner')(event.target.value)}
                            >
                                <option value="">Yo (el rol de esta sesión)</option>
                                {options.owners.map((owner) => (
                                    <option key={owner}>{owner}</option>
                                ))}
                            </select>
                        </Field>
                        <Field label="Plantilla" htmlFor="db-template" error={errors.template}>
                            <select
                                id="db-template"
                                className={inputClass}
                                value={usesTemplate0 ? 'template0' : form.template}
                                onChange={(event) => set('template')(event.target.value)}
                            >
                                <option value="">template1 (la de siempre)</option>
                                {options.templates.map((template) => (
                                    <option key={template}>{template}</option>
                                ))}
                            </select>
                        </Field>
                    </div>

                    {usesTemplate0 && (
                        <p className="rounded bg-blue-50 p-2 text-xs text-blue-900 dark:bg-blue-950 dark:text-blue-200">
                            Se usará template0: PostgreSQL solo permite otra codificación o locale con esa plantilla.
                        </p>
                    )}

                    <details className="rounded border border-gray-200 dark:border-gray-700" open={changesLocale}>
                        <summary className="cursor-pointer px-3 py-2 text-sm font-medium">
                            Codificación y locale
                        </summary>
                        <div className="space-y-4 border-t border-gray-200 p-3 dark:border-gray-700">
                            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                                <Field label="Codificación" htmlFor="db-encoding" error={errors.encoding}>
                                    <select
                                        id="db-encoding"
                                        className={inputClass}
                                        value={form.encoding}
                                        onChange={(event) => set('encoding')(event.target.value)}
                                    >
                                        <option value="">La de la plantilla</option>
                                        {options.encodings.map((encoding) => (
                                            <option key={encoding}>{encoding}</option>
                                        ))}
                                    </select>
                                </Field>
                                <Field label="Proveedor de locale" htmlFor="db-provider" error={errors.locale_provider}>
                                    <select
                                        id="db-provider"
                                        className={inputClass}
                                        value={form.locale_provider}
                                        onChange={(event) => set('locale_provider')(event.target.value)}
                                    >
                                        <option value="">El de la plantilla</option>
                                        <option value="libc">libc (del sistema operativo)</option>
                                        <option value="icu">icu</option>
                                        <option value="builtin">builtin</option>
                                    </select>
                                </Field>
                            </div>

                            {icuLike && (
                                <Field
                                    label={form.locale_provider === 'icu' ? 'Locale ICU' : 'Locale integrado'}
                                    hint={form.locale_provider === 'icu' ? '(ej. es-ES)' : '(C o C.UTF-8)'}
                                    htmlFor="db-locale"
                                    error={errors.locale}
                                >
                                    <input
                                        id="db-locale"
                                        className={inputClass}
                                        value={form.locale}
                                        onChange={(event) => set('locale')(event.target.value)}
                                        autoComplete="off"
                                    />
                                </Field>
                            )}

                            <datalist id="db-locales">
                                {options.locales.map((locale) => (
                                    <option key={locale} value={locale} />
                                ))}
                            </datalist>
                            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                                <Field
                                    label="LC_COLLATE"
                                    hint="(orden)"
                                    htmlFor="db-collation"
                                    error={errors.collation}
                                >
                                    <input
                                        id="db-collation"
                                        list="db-locales"
                                        className={inputClass}
                                        value={form.collation}
                                        onChange={(event) => set('collation')(event.target.value)}
                                        autoComplete="off"
                                    />
                                </Field>
                                <Field label="LC_CTYPE" hint="(clasificación)" htmlFor="db-ctype" error={errors.ctype}>
                                    <input
                                        id="db-ctype"
                                        list="db-locales"
                                        className={inputClass}
                                        value={form.ctype}
                                        onChange={(event) => set('ctype')(event.target.value)}
                                        autoComplete="off"
                                    />
                                </Field>
                            </div>
                        </div>
                    </details>

                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <Field label="Tablespace" htmlFor="db-tablespace" error={errors.tablespace}>
                            <select
                                id="db-tablespace"
                                className={inputClass}
                                value={form.tablespace}
                                onChange={(event) => set('tablespace')(event.target.value)}
                            >
                                <option value="">El de la plantilla</option>
                                {options.tablespaces.map((tablespace) => (
                                    <option key={tablespace}>{tablespace}</option>
                                ))}
                            </select>
                        </Field>
                        <Field
                            label="Límite de conexiones"
                            hint="(vacío: sin límite)"
                            htmlFor="db-limit"
                            error={errors.connection_limit}
                        >
                            <input
                                id="db-limit"
                                type="number"
                                min={-1}
                                className={inputClass}
                                value={form.connection_limit}
                                onChange={(event) => set('connection_limit')(event.target.value)}
                            />
                        </Field>
                    </div>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || form.name.trim() === ''}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
