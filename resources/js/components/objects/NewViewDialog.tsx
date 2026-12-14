import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

/** `CREATE VIEW` and `CREATE MATERIALIZED VIEW`. */
export default function NewViewDialog({
    database,
    schema,
    onClose,
}: {
    database: string;
    schema: string;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [query, setQuery] = useState('');
    const [materialized, setMaterialized] = useState(false);
    const [withData, setWithData] = useState(true);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.schemaViews(database, schema),
            { name: name.trim(), query, materialized, with_data: materialized && withData },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Nueva vista" size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <Field label="Nombre" htmlFor="view-name" error={errors.name}>
                        <input
                            id="view-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>
                    {/* A plain box: the editor's completions would open outside the dialog and close it. */}
                    <Field label="Consulta" htmlFor="view-query" error={errors.query}>
                        <textarea
                            id="view-query"
                            className={`${inputClass} font-mono`}
                            rows={10}
                            value={query}
                            onChange={(event) => setQuery(event.target.value)}
                            placeholder="SELECT …"
                            spellCheck={false}
                        />
                    </Field>
                    <Checkbox
                        id="view-materialized"
                        label="Materializada"
                        hint="Guarda el resultado; hay que actualizarla para ver los cambios."
                        checked={materialized}
                        onChange={setMaterialized}
                    />
                    {materialized && (
                        <Checkbox
                            id="view-with-data"
                            label="Llenarla ahora"
                            checked={withData}
                            onChange={setWithData}
                        />
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || query.trim() === ''}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
