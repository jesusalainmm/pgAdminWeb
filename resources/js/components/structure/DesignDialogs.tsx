import { useState, type FormEvent, type ReactNode } from 'react';
import { useVisit } from '../../lib/useVisit';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

/** Renames an index or a constraint; PostgreSQL says why when the name is taken. */
export function RenameDialog({
    title,
    url,
    current,
    onClose,
}: {
    title: string;
    url: string;
    current: string;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState(current);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('put', url, { name: name.trim() }, onClose);
    };

    return (
        <Modal open onClose={onClose} title={title} size="sm">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <Field label="Nombre nuevo" htmlFor="rename-name" error={errors.name}>
                        <input
                            id="rename-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || name.trim() === current}>
                        {processing ? 'Guardando…' : 'Renombrar'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export interface DropOptions {
    /** Offers to drop what depends on it too, with this as the label of the choice. */
    cascade?: string;
    /** For an index: drop it without blocking writes. Can't go with `cascade`. */
    concurrently?: boolean;
}

/** Asks for the object's name before dropping a column, an index or a constraint, as the project's rules require. */
export function DropDialog({
    title,
    url,
    name,
    warning,
    options = {},
    extra,
    onClose,
}: {
    title: string;
    url: string;
    name: string;
    warning: ReactNode;
    options?: DropOptions;
    /** What else the request has to say, when the address doesn't name the object. */
    extra?: Record<string, unknown>;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [cascade, setCascade] = useState(false);
    const [concurrently, setConcurrently] = useState(false);

    return (
        <ConfirmDialog
            open
            title={title}
            confirmLabel="Eliminar"
            requireText={name}
            busy={processing}
            error={errors.confirm ?? errors.form}
            onClose={onClose}
            onConfirm={() =>
                send(
                    'delete',
                    url,
                    {
                        ...extra,
                        confirm: name,
                        ...(options.cascade ? { cascade } : {}),
                        ...(options.concurrently ? { concurrently } : {}),
                    },
                    onClose,
                )
            }
        >
            <p>{warning}</p>
            {options.concurrently && (
                <Checkbox
                    id="drop-concurrently"
                    label="Sin bloquear la tabla (CONCURRENTLY)"
                    hint="Tarda más y no admite CASCADE."
                    checked={concurrently}
                    disabled={cascade}
                    onChange={setConcurrently}
                />
            )}
            {options.cascade && (
                <Checkbox
                    id="drop-cascade"
                    label={options.cascade}
                    hint="Sin esto, PostgreSQL se niega mientras algo dependa de él."
                    checked={cascade}
                    disabled={concurrently}
                    onChange={setCascade}
                />
            )}
        </ConfirmDialog>
    );
}

/** `VALIDATE CONSTRAINT`: checks the rows the constraint was added without looking at. */
export function ValidateDialog({ url, name, onClose }: { url: string; name: string; onClose: () => void }) {
    const { send, errors, processing } = useVisit();

    return (
        <ConfirmDialog
            open
            title="Validar restricción"
            confirmLabel="Validar"
            tone="primary"
            busy={processing}
            error={errors.form}
            onClose={onClose}
            onConfirm={() => send('post', url, {}, onClose)}
        >
            <p>
                PostgreSQL revisará todas las filas que ya tiene la tabla contra <strong>{name}</strong>. Si alguna no
                la cumple, la restricción seguirá sin validar y se dirá cuál.
            </p>
        </ConfirmDialog>
    );
}
