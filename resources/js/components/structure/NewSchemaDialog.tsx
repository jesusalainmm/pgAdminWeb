import { useState, type FormEvent } from 'react';
import { useVisit } from '../../lib/useVisit';
import { urls } from '../../lib/navigation';
import { Button, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

/** `CREATE SCHEMA`. Left without an owner, it belongs to the role of the session. */
export default function NewSchemaDialog({
    database,
    owners,
    onClose,
}: {
    database: string;
    owners: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [owner, setOwner] = useState('');

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', urls.schemas(database), { name: name.trim(), owner: owner === '' ? null : owner }, onClose);
    };

    return (
        <Modal open onClose={onClose} title="Nuevo esquema" size="sm">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <Field label="Nombre" htmlFor="schema-name" error={errors.name}>
                        <input
                            id="schema-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>

                    <Field label="Propietario" htmlFor="schema-owner" error={errors.owner}>
                        <select
                            id="schema-owner"
                            className={inputClass}
                            value={owner}
                            onChange={(event) => setOwner(event.target.value)}
                        >
                            <option value="">Yo (el rol de esta sesión)</option>
                            {owners.map((role) => (
                                <option key={role}>{role}</option>
                            ))}
                        </select>
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === ''}>
                        {processing ? 'Creando…' : 'Crear esquema'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
