import { faArrowUp, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Button, Checkbox, inputClass } from '../ui/form';
import { Card } from '../ui/PageHeader';
import { aliases, nextId, type Aggregate, type Choice, type Filter, type Operator, type Output } from './model';

const AGGREGATES: [Aggregate | '', string][] = [
    ['', 'Tal cual'],
    ['count', 'Contar'],
    ['countDistinct', 'Contar distintos'],
    ['sum', 'Sumar'],
    ['average', 'Promedio'],
    ['minimum', 'Mínimo'],
    ['maximum', 'Máximo'],
];

const OPERATORS: [Operator, string][] = [
    ['equal', '='],
    ['notEqual', '≠'],
    ['less', '<'],
    ['lessOrEqual', '≤'],
    ['greater', '>'],
    ['greaterOrEqual', '≥'],
    ['like', 'LIKE'],
    ['ilike', 'ILIKE (sin mayúsculas)'],
    ['in', 'en la lista (a, b, c)'],
    ['isNull', 'es NULL'],
    ['isNotNull', 'no es NULL'],
];

const icon = 'rounded p-2 text-gray-500 hover:bg-gray-100 disabled:opacity-30 dark:hover:bg-gray-700';

export default function Results({ choice, onChange }: { choice: Choice; onChange: (choice: Choice) => void }) {
    const names = aliases(choice.sources);
    const label = (source: number, column: string | null) =>
        column === null ? 'count(*)' : `${names.get(source)}.${column}`;

    const change = (id: number, changes: Partial<Output>) =>
        onChange({
            ...choice,
            outputs: choice.outputs.map((output) => (output.id === id ? { ...output, ...changes } : output)),
        });
    const changeFilter = (id: number, changes: Partial<Filter>) =>
        onChange({
            ...choice,
            filters: choice.filters.map((filter) => (filter.id === id ? { ...filter, ...changes } : filter)),
        });

    const raise = (index: number) => {
        const outputs = [...choice.outputs];

        [outputs[index - 1], outputs[index]] = [outputs[index], outputs[index - 1]];
        onChange({ ...choice, outputs });
    };

    const countAll = () =>
        onChange({
            ...choice,
            outputs: [
                ...choice.outputs,
                {
                    id: nextId(choice.outputs),
                    source: choice.sources[0].id,
                    column: null,
                    aggregate: 'count',
                    alias: '',
                    sort: '',
                },
            ],
        });

    const addFilter = () => {
        const [first] = choice.sources;

        onChange({
            ...choice,
            filters: [
                ...choice.filters,
                {
                    id: nextId(choice.filters),
                    source: first.id,
                    column: first.table.columns[0]?.name ?? '',
                    operator: 'equal',
                    value: '',
                },
            ],
        });
    };

    const empty = choice.sources.length === 0;

    return (
        <div className="space-y-4">
            <Card>
                <h2 className="mb-3 font-semibold">Columnas del resultado</h2>

                {choice.outputs.length === 0 ? (
                    <p className="text-sm text-gray-500 dark:text-gray-400">Marca columnas en las tablas elegidas.</p>
                ) : (
                    <ol className="space-y-2">
                        {choice.outputs.map((output, index) => (
                            <li key={output.id} className="flex flex-wrap items-center gap-2">
                                <span className="min-w-32 flex-1 font-mono text-xs break-all">
                                    {label(output.source, output.column)}
                                </span>
                                <div className="w-36">
                                    <select
                                        aria-label={`Cálculo sobre ${label(output.source, output.column)}`}
                                        className={inputClass}
                                        value={output.aggregate}
                                        disabled={output.column === null}
                                        onChange={(event) =>
                                            change(output.id, { aggregate: event.target.value as Aggregate | '' })
                                        }
                                    >
                                        {AGGREGATES.map(([value, text]) => (
                                            <option key={value} value={value}>
                                                {text}
                                            </option>
                                        ))}
                                    </select>
                                </div>
                                <div className="w-32">
                                    <input
                                        aria-label={`Nombre de ${label(output.source, output.column)}`}
                                        placeholder="Nombre…"
                                        maxLength={63}
                                        className={inputClass}
                                        value={output.alias}
                                        onChange={(event) => change(output.id, { alias: event.target.value })}
                                    />
                                </div>
                                <div className="w-32">
                                    <select
                                        aria-label={`Orden por ${label(output.source, output.column)}`}
                                        className={inputClass}
                                        value={output.sort}
                                        onChange={(event) =>
                                            change(output.id, { sort: event.target.value as Output['sort'] })
                                        }
                                    >
                                        <option value="">Sin ordenar</option>
                                        <option value="ascending">Ascendente</option>
                                        <option value="descending">Descendente</option>
                                    </select>
                                </div>
                                <button
                                    type="button"
                                    className={icon}
                                    disabled={index === 0}
                                    onClick={() => raise(index)}
                                    aria-label={`Subir ${label(output.source, output.column)}`}
                                    title="Subir"
                                >
                                    <FontAwesomeIcon icon={faArrowUp} />
                                </button>
                                <button
                                    type="button"
                                    className={icon}
                                    onClick={() =>
                                        onChange({
                                            ...choice,
                                            outputs: choice.outputs.filter((other) => other.id !== output.id),
                                        })
                                    }
                                    aria-label={`Quitar ${label(output.source, output.column)}`}
                                    title="Quitar"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </li>
                        ))}
                    </ol>
                )}

                <div className="mt-3 flex flex-wrap items-center gap-4">
                    <Button variant="secondary" disabled={empty} onClick={countAll}>
                        <FontAwesomeIcon icon={faPlus} />
                        count(*)
                    </Button>
                    <Checkbox
                        id="builder-distinct"
                        checked={choice.distinct}
                        onChange={(distinct) => onChange({ ...choice, distinct })}
                        label="Sin filas repetidas"
                    />
                    <label className="flex items-center gap-2 text-sm">
                        Límite
                        <div className="w-32">
                            <input
                                type="number"
                                min={1}
                                max={1000000}
                                placeholder="sin límite"
                                className={inputClass}
                                value={choice.limit}
                                onChange={(event) => onChange({ ...choice, limit: event.target.value })}
                            />
                        </div>
                    </label>
                </div>
                {choice.outputs.some((output) => output.aggregate !== '') && (
                    <p className="mt-2 text-xs text-gray-500 dark:text-gray-400">
                        Las columnas sin cálculo agrupan las filas (GROUP BY).
                    </p>
                )}
            </Card>

            <Card>
                <h2 className="mb-3 font-semibold">Filtros</h2>

                {choice.filters.length > 1 && (
                    <div className="mb-3 w-64">
                        <select
                            aria-label="Cómo se combinan los filtros"
                            className={inputClass}
                            value={choice.matchAny ? 'any' : 'all'}
                            onChange={(event) => onChange({ ...choice, matchAny: event.target.value === 'any' })}
                        >
                            <option value="all">Que cumplan todos (AND)</option>
                            <option value="any">Que cumplan alguno (OR)</option>
                        </select>
                    </div>
                )}

                <ul className="space-y-2">
                    {choice.filters.map((filter, index) => {
                        const unary = filter.operator === 'isNull' || filter.operator === 'isNotNull';

                        return (
                            <li key={filter.id} className="flex flex-wrap items-center gap-2">
                                <div className="min-w-40 flex-1">
                                    <select
                                        aria-label={`Columna del filtro ${index + 1}`}
                                        className={inputClass}
                                        value={JSON.stringify([filter.source, filter.column])}
                                        onChange={(event) => {
                                            const [source, column] = JSON.parse(event.target.value) as [number, string];

                                            changeFilter(filter.id, { source, column });
                                        }}
                                    >
                                        {choice.sources.map((source) => (
                                            <optgroup key={source.id} label={names.get(source.id)}>
                                                {source.table.columns.map((column) => (
                                                    <option
                                                        key={column.name}
                                                        value={JSON.stringify([source.id, column.name])}
                                                    >
                                                        {names.get(source.id)}.{column.name}
                                                    </option>
                                                ))}
                                            </optgroup>
                                        ))}
                                    </select>
                                </div>
                                <div className="w-40">
                                    <select
                                        aria-label={`Comparación del filtro ${index + 1}`}
                                        className={inputClass}
                                        value={filter.operator}
                                        onChange={(event) =>
                                            changeFilter(filter.id, { operator: event.target.value as Operator })
                                        }
                                    >
                                        {OPERATORS.map(([value, text]) => (
                                            <option key={value} value={value}>
                                                {text}
                                            </option>
                                        ))}
                                    </select>
                                </div>
                                {!unary && (
                                    <div className="min-w-32 flex-1">
                                        <input
                                            aria-label={`Valor del filtro ${index + 1}`}
                                            placeholder="Valor…"
                                            className={inputClass}
                                            value={filter.value}
                                            onChange={(event) => changeFilter(filter.id, { value: event.target.value })}
                                        />
                                    </div>
                                )}
                                <button
                                    type="button"
                                    className={icon}
                                    onClick={() =>
                                        onChange({
                                            ...choice,
                                            filters: choice.filters.filter((other) => other.id !== filter.id),
                                        })
                                    }
                                    aria-label={`Quitar el filtro ${index + 1}`}
                                    title="Quitar"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </li>
                        );
                    })}
                </ul>

                <Button variant="secondary" className="mt-3" disabled={empty} onClick={addFilter}>
                    <FontAwesomeIcon icon={faPlus} />
                    Añadir filtro
                </Button>
            </Card>
        </div>
    );
}
