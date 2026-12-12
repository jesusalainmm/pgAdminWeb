import { useState, type FormEvent } from 'react';
import { useVisit } from '../../lib/useVisit';
import { Card } from '../ui/PageHeader';
import { Button, Field, inputClass } from '../ui/form';
import { FormError } from '../ui/Modal';

interface Props {
    /** What is being edited, with its article: `esta base de datos` or `este esquema`. */
    noun: string;
    url: string;
    initial: {
        name: string;
        owner: string;
        comment: string | null;
        schema?: string;
    };
    owners: string[];
    /** The schemas it can move to. Only a table, view or sequence has this field. */
    schemas?: string[];
    /** Why the name can't be changed, when it can't. */
    nameLocked?: string;
}

/** Rename, owner and comment of a database or a schema: one `PUT`, and the server applies what changed. */
export default function PropertiesForm({ noun, url, initial, owners, schemas, nameLocked }: Props) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState(initial.name);
    const [owner, setOwner] = useState(initial.owner);
    const [comment, setComment] = useState(initial.comment ?? '');
    const [schema, setSchema] = useState(initial.schema ?? '');

    // The current owner may be a role the list leaves out, such as `pg_database_owner` for `public`.
    const roles = owners.includes(initial.owner) ? owners : [initial.owner, ...owners];
    const changed =
        name.trim() !== initial.name ||
        owner !== initial.owner ||
        schema !== (initial.schema ?? '') ||
        comment.trim() !== (initial.comment ?? '').trim();

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('put', url, {
            name: name.trim(),
            owner,
            comment: comment.trim() === '' ? null : comment.trim(),
            ...(schemas ? { schema } : {}),
        });
    };

    return (
        <Card className="max-w-2xl">
            <h2 className="mb-4 text-base font-semibold">Propiedades</h2>
            <form onSubmit={submit} className="space-y-4">
                <FormError message={errors.form} />

                <Field
                    label="Nombre"
                    htmlFor="prop-name"
                    error={errors.name}
                    hint={nameLocked ? `(${nameLocked})` : undefined}
                >
                    <input
                        id="prop-name"
                        className={inputClass}
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        maxLength={63}
                        disabled={!!nameLocked}
                        autoComplete="off"
                    />
                </Field>

                {schemas && (
                    <Field label="Esquema" htmlFor="prop-schema" error={errors.schema}>
                        <select
                            id="prop-schema"
                            className={inputClass}
                            value={schema}
                            onChange={(event) => setSchema(event.target.value)}
                        >
                            {schemas.map((candidate) => (
                                <option key={candidate}>{candidate}</option>
                            ))}
                        </select>
                    </Field>
                )}

                <Field label="Propietario" htmlFor="prop-owner" error={errors.owner}>
                    <select
                        id="prop-owner"
                        className={inputClass}
                        value={owner}
                        onChange={(event) => setOwner(event.target.value)}
                    >
                        {roles.map((role) => (
                            <option key={role}>{role}</option>
                        ))}
                    </select>
                </Field>

                <Field label="Comentario" htmlFor="prop-comment" error={errors.comment}>
                    <textarea
                        id="prop-comment"
                        className={inputClass}
                        rows={3}
                        value={comment}
                        onChange={(event) => setComment(event.target.value)}
                        maxLength={2000}
                        placeholder={`Para qué sirve ${noun}`}
                    />
                </Field>

                <Button type="submit" disabled={processing || !changed || name.trim() === ''}>
                    {processing ? 'Guardando…' : 'Guardar cambios'}
                </Button>
            </form>
        </Card>
    );
}
