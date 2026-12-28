import type { Named } from '@/lib/entries';

interface Props {
  label: string;
  value: Named | null;
  options: Named[];
  onSelect: (option: Named) => void;
}

/** A select that keeps showing its current value even if the options are not loaded. */
export function LookupSelect({ label, value, options, onSelect }: Props) {
  const missing = value && !options.some((o) => o.id === value.id);
  return (
    <select
      className="control"
      aria-label={label}
      title={value?.name}
      value={value?.id ?? ''}
      onChange={(e) => {
        const option = options.find((o) => String(o.id) === e.target.value);
        if (option) onSelect({ id: option.id, name: option.name });
      }}
    >
      <option value="" disabled>
        {label}
      </option>
      {missing && <option value={value.id}>{value.name}</option>}
      {options.map((o) => (
        <option key={o.id} value={o.id}>
          {o.name}
        </option>
      ))}
    </select>
  );
}
