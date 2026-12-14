import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { SequenceFacts } from '../../types';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

const NUMBERS = [
    ['start', 'Inicio'],
    ['increment', 'Incremento'],
    ['min', 'Mínimo'],
    ['max', 'Máximo'],
    ['cache', 'Caché'],
] as const;

type Numbers = Record<(typeof NUMBERS)[number][0], string>;

interface Props {
    database: string;
    schema: string;
    /** The sequence to change. Without it, one is created. */
    existing?: { name: string; facts: SequenceFacts };
    onClose: () => void;
}

/**
 * `CREATE SEQUENCE` and `ALTER SEQUENCE`. The numbers are kept as text: a `bigint` doesn't fit in a JavaScript
 * number. Only what was filled in or changed is sent, so the rest is left to PostgreSQL.
 */
export default function SequenceDialog({ database, schema, existing, onClose }: Props) {
    const { send, errors, processing } = useVisit();
    const facts = existing?.facts;
    const initial: Numbers = {
        start: facts?.start ?? '',
        increment: facts?.increment ?? '',
        min: facts?.min ?? '',
        max: facts?.max ?? '',
        cache: facts?.cache ?? '',
    };
    const [name, setName] = useState('');
    const [dataType, setDataType] = useState(facts?.dataType ?? 'bigint');
    const [numbers, setNumbers] = useState(initial);
    const [cycle, setCycle] = useState(facts?.cycle ?? false);
    const [restart, setRestart] = useState('');

    const changed = (value: string, before: string) => (value.trim() === before ? null : value.trim());
    const submit = (event: FormEvent) => {
        event.preventDefault();

        const settings = {
            data_type: dataType === (facts?.dataType ?? '') ? null : dataType,
            cycle: cycle === (facts?.cycle ?? false) ? null : cycle,
            ...Object.fromEntries(NUMBERS.map(([key]) => [key, changed(numbers[key], initial[key])])),
        };

        if (existing) {
            send('put', urls.sequence(database, schema, existing.name), { settings, restart }, onClose);
        } else {
            send('post', urls.schemaSequences(database, schema), { name: name.trim(), settings }, onClose);
        }
    };

    return (
        <Modal open onClose={onClose} title={existing ? `Modificar ${existing.name}` : 'Nueva secuencia'}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    {!existing && (
                        <Field label="Nombre" htmlFor="sequence-name" error={errors.name}>
                            <input
                                id="sequence-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                    )}
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Tipo" htmlFor="sequence-type">
                            <select
                                id="sequence-type"
                                className={inputClass}
                                value={dataType}
                                onChange={(event) => setDataType(event.target.value)}
                            >
                                <option>smallint</option>
                                <option>integer</option>
                                <option>bigint</option>
                            </select>
                        </Field>
                        {NUMBERS.map(([key, label]) => (
                            <Field key={key} label={label} htmlFor={`sequence-${key}`} error={errors[key]}>
                                <input
                                    id={`sequence-${key}`}
                                    inputMode="numeric"
                                    className={inputClass}
                                    value={numbers[key]}
                                    onChange={(event) => setNumbers({ ...numbers, [key]: event.target.value })}
                                    placeholder={existing ? undefined : 'por defecto'}
                                    autoComplete="off"
                                />
                            </Field>
                        ))}
                        {existing && (
                            <Field
                                label="Reiniciar en"
                                htmlFor="sequence-restart"
                                hint="el próximo valor"
                                error={errors.restart}
                            >
                                <input
                                    id="sequence-restart"
                                    inputMode="numeric"
                                    className={inputClass}
                                    value={restart}
                                    onChange={(event) => setRestart(event.target.value)}
                                    placeholder="sin cambios"
                                    autoComplete="off"
                                />
                            </Field>
                        )}
                    </div>
                    <Checkbox
                        id="sequence-cycle"
                        label="Cíclica"
                        hint="Al llegar al final vuelve a empezar, en vez de dar error."
                        checked={cycle}
                        onChange={setCycle}
                    />
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || (!existing && name.trim() === '')}>
                        {processing ? 'Guardando…' : existing ? 'Guardar' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
