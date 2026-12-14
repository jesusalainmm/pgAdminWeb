import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { COLUMN_TYPES } from '../structure/columnTypes';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

type NewKind = 'enum' | 'composite' | 'domain';

/** `CREATE TYPE` (an enum or a composite) and `CREATE DOMAIN`. */
export default function NewTypeDialog({
    database,
    schemas,
    initialSchema,
    onClose,
}: {
    database: string;
    schemas: string[];
    initialSchema: string | null;
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [kind, setKind] = useState<NewKind>('enum');
    const [schema, setSchema] = useState(initialSchema ?? (schemas.includes('public') ? 'public' : (schemas[0] ?? '')));
    const [name, setName] = useState('');
    const [labels, setLabels] = useState('');
    const [attributes, setAttributes] = useState([{ name: '', dataType: '' }]);
    const [baseType, setBaseType] = useState('');
    const [notNull, setNotNull] = useState(false);
    const [defaultValue, setDefaultValue] = useState('');
    const [check, setCheck] = useState('');

    const change = (position: number, patch: Partial<{ name: string; dataType: string }>) =>
        setAttributes((current) => current.map((item, at) => (at === position ? { ...item, ...patch } : item)));
    const usable =
        name.trim() !== '' &&
        schema !== '' &&
        (kind !== 'domain' || baseType.trim() !== '') &&
        (kind !== 'composite' || attributes.every((item) => item.name.trim() !== '' && item.dataType.trim() !== ''));

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.types(database),
            {
                kind,
                schema,
                name: name.trim(),
                ...(kind === 'enum' ? { labels: labels.split('\n').filter((label) => label.trim() !== '') } : {}),
                ...(kind === 'composite'
                    ? {
                          attributes: attributes.map((item) => ({
                              name: item.name.trim(),
                              data_type: item.dataType.trim(),
                          })),
                      }
                    : {}),
                ...(kind === 'domain'
                    ? { base_type: baseType.trim(), not_null: notNull, default: defaultValue, check }
                    : {}),
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title="Nuevo tipo">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <datalist id="new-type-types">
                        {COLUMN_TYPES.map((type) => (
                            <option key={type} value={type} />
                        ))}
                    </datalist>

                    <Field label="Clase" htmlFor="type-kind" error={errors.kind}>
                        <select
                            id="type-kind"
                            className={inputClass}
                            value={kind}
                            onChange={(event) => setKind(event.target.value as NewKind)}
                        >
                            <option value="enum">Enumerado: una lista fija de valores</option>
                            <option value="composite">Compuesto: varios campos en un valor</option>
                            <option value="domain">Dominio: un tipo existente con sus propias reglas</option>
                        </select>
                    </Field>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Esquema" htmlFor="type-schema" error={errors.schema}>
                            <select
                                id="type-schema"
                                className={inputClass}
                                value={schema}
                                onChange={(event) => setSchema(event.target.value)}
                            >
                                {schemas.map((candidate) => (
                                    <option key={candidate}>{candidate}</option>
                                ))}
                            </select>
                        </Field>
                        <Field label="Nombre" htmlFor="type-name" error={errors.name}>
                            <input
                                id="type-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                    </div>

                    {kind === 'enum' && (
                        <Field label="Valores" htmlFor="type-labels" hint="uno por línea, en orden">
                            <textarea
                                id="type-labels"
                                className={inputClass}
                                rows={5}
                                value={labels}
                                onChange={(event) => setLabels(event.target.value)}
                                spellCheck={false}
                            />
                        </Field>
                    )}

                    {kind === 'composite' && (
                        <fieldset className="space-y-2">
                            <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                                Atributos
                            </legend>
                            {attributes.map((item, position) => (
                                <div key={position} className="flex items-end gap-2">
                                    <Field label="Nombre" htmlFor={`attribute-name-${position}`} className="flex-1">
                                        <input
                                            id={`attribute-name-${position}`}
                                            className={inputClass}
                                            value={item.name}
                                            onChange={(event) => change(position, { name: event.target.value })}
                                            maxLength={63}
                                            autoComplete="off"
                                        />
                                    </Field>
                                    <Field label="Tipo" htmlFor={`attribute-type-${position}`} className="flex-1">
                                        <input
                                            id={`attribute-type-${position}`}
                                            className={inputClass}
                                            value={item.dataType}
                                            onChange={(event) => change(position, { dataType: event.target.value })}
                                            list="new-type-types"
                                            maxLength={200}
                                            autoComplete="off"
                                            spellCheck={false}
                                        />
                                    </Field>
                                    <Button
                                        variant="secondary"
                                        aria-label={`Quitar el atributo ${position + 1}`}
                                        disabled={attributes.length === 1}
                                        onClick={() =>
                                            setAttributes((current) => current.filter((_, at) => at !== position))
                                        }
                                    >
                                        <FontAwesomeIcon icon={faTrash} />
                                    </Button>
                                </div>
                            ))}
                            <Button
                                variant="secondary"
                                onClick={() => setAttributes((current) => [...current, { name: '', dataType: '' }])}
                            >
                                <FontAwesomeIcon icon={faPlus} />
                                Añadir atributo
                            </Button>
                        </fieldset>
                    )}

                    {kind === 'domain' && (
                        <>
                            <Field label="Tipo base" htmlFor="domain-base">
                                <input
                                    id="domain-base"
                                    className={inputClass}
                                    value={baseType}
                                    onChange={(event) => setBaseType(event.target.value)}
                                    list="new-type-types"
                                    maxLength={200}
                                    autoComplete="off"
                                    spellCheck={false}
                                />
                            </Field>
                            <Field label="Valor predeterminado" htmlFor="domain-default" hint="expresión SQL, opcional">
                                <input
                                    id="domain-default"
                                    className={`${inputClass} font-mono`}
                                    value={defaultValue}
                                    onChange={(event) => setDefaultValue(event.target.value)}
                                    maxLength={2000}
                                    autoComplete="off"
                                    spellCheck={false}
                                />
                            </Field>
                            <Field label="Condición" htmlFor="domain-check" hint="el valor se llama VALUE, opcional">
                                <input
                                    id="domain-check"
                                    className={`${inputClass} font-mono`}
                                    value={check}
                                    onChange={(event) => setCheck(event.target.value)}
                                    placeholder="VALUE > 0"
                                    maxLength={2000}
                                    autoComplete="off"
                                    spellCheck={false}
                                />
                            </Field>
                            <Checkbox
                                id="domain-not-null"
                                label="No admite NULL"
                                checked={notNull}
                                onChange={setNotNull}
                            />
                        </>
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
