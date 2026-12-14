import { faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import type { Diagram } from '../../types';
import { Checkbox, inputClass } from '../ui/form';
import { Card } from '../ui/PageHeader';
import { aliases, joinOptions, nextId, tableName, without, type Choice, type Source } from './model';

const remove = 'rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 dark:hover:bg-red-950';

function Columns({
    source,
    title,
    choice,
    onChange,
}: {
    source: Source;
    title: string;
    choice: Choice;
    onChange: (choice: Choice) => void;
}) {
    const chosen = new Set(
        choice.outputs.filter((output) => output.source === source.id).map((output) => output.column),
    );

    const toggle = (column: string, checked: boolean) =>
        onChange({
            ...choice,
            outputs: checked
                ? [
                      ...choice.outputs,
                      {
                          id: nextId(choice.outputs),
                          source: source.id,
                          column,
                          aggregate: '',
                          alias: '',
                          sort: '',
                      },
                  ]
                : choice.outputs.filter((output) => output.source !== source.id || output.column !== column),
        });

    return (
        <fieldset className="mt-2 grid max-h-56 grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-x-3 gap-y-1 overflow-y-auto">
            <legend className="sr-only">Columnas de {title}</legend>
            {source.table.columns.map((column) => (
                <Checkbox
                    key={column.name}
                    id={`column-${source.id}-${column.name}`}
                    checked={chosen.has(column.name)}
                    onChange={(checked) => toggle(column.name, checked)}
                    label={<span className="break-all">{column.name}</span>}
                    hint={column.type}
                />
            ))}
        </fieldset>
    );
}

export default function Tables({
    diagram,
    choice,
    onChange,
}: {
    diagram: Diagram;
    choice: Choice;
    onChange: (choice: Choice) => void;
}) {
    const names = aliases(choice.sources);
    const options = joinOptions(diagram, choice.sources);

    const start = (value: string) => {
        const table = diagram.tables[Number(value)];

        if (table) {
            onChange({ ...choice, sources: [{ id: 1, table, join: null }] });
        }
    };

    const add = (key: string) => {
        const option = options.find((candidate) => candidate.key === key);

        if (option) {
            const { from, constraint, toParent, table } = option;

            onChange({
                ...choice,
                sources: [
                    ...choice.sources,
                    { id: nextId(choice.sources), table, join: { from, constraint, toParent, left: false } },
                ],
            });
        }
    };

    return (
        <Card>
            <h2 className="mb-3 font-semibold">Tablas y columnas</h2>

            {choice.sources.length === 0 ? (
                <select
                    aria-label="Tabla principal"
                    className={inputClass}
                    value=""
                    onChange={(event) => start(event.target.value)}
                >
                    <option value="">Elige la tabla principal…</option>
                    {diagram.tables.map((table, index) => (
                        <option key={tableName(table)} value={index}>
                            {tableName(table)}
                        </option>
                    ))}
                </select>
            ) : (
                <ul className="space-y-3">
                    {choice.sources.map((source) => {
                        const name = names.get(source.id) ?? source.table.name;
                        const title = tableName(source.table);
                        const { join } = source;

                        return (
                            <li key={source.id} className="rounded border border-gray-200 p-3 dark:border-gray-700">
                                <div className="flex items-start gap-2">
                                    <div className="min-w-0 flex-1">
                                        <strong className="break-all">{title}</strong>
                                        {name !== source.table.name && (
                                            <span className="text-sm text-gray-500"> como {name}</span>
                                        )}
                                        {join && (
                                            <p className="text-xs break-words text-gray-500 dark:text-gray-400">
                                                unida a {names.get(join.from)} por la clave {join.constraint}
                                            </p>
                                        )}
                                    </div>
                                    <button
                                        type="button"
                                        onClick={() => onChange(without(choice, source.id))}
                                        aria-label={`Quitar la tabla ${name} y las que dependen de ella`}
                                        title="Quitar"
                                        className={remove}
                                    >
                                        <FontAwesomeIcon icon={faTrash} />
                                    </button>
                                </div>
                                {join && (
                                    <Checkbox
                                        id={`left-${source.id}`}
                                        checked={join.left}
                                        onChange={(left) =>
                                            onChange({
                                                ...choice,
                                                sources: choice.sources.map((other) =>
                                                    other.id === source.id
                                                        ? { ...other, join: { ...join, left } }
                                                        : other,
                                                ),
                                            })
                                        }
                                        label="Conservar las filas sin pareja (LEFT JOIN)"
                                    />
                                )}
                                <Columns source={source} title={name} choice={choice} onChange={onChange} />
                            </li>
                        );
                    })}
                </ul>
            )}

            {choice.sources.length > 0 &&
                (options.length > 0 ? (
                    <select
                        aria-label="Añadir una tabla relacionada"
                        className={`${inputClass} mt-3`}
                        value=""
                        onChange={(event) => add(event.target.value)}
                    >
                        <option value="">Añadir una tabla relacionada…</option>
                        {options.map((option) => (
                            <option key={option.key} value={option.key}>
                                {option.label}
                            </option>
                        ))}
                    </select>
                ) : (
                    <p className="mt-3 text-xs text-gray-500 dark:text-gray-400">
                        No hay más tablas relacionadas por claves foráneas.
                    </p>
                ))}
        </Card>
    );
}
