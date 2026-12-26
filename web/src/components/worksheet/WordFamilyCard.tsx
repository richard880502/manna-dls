// Drafted with meta-models/Muse-Glimmer-1.5-30B for #687.
import { SheetText } from "./SheetText";

type WordFamilyCardProps = {
  content: string;
  disabled?: boolean;
  onChange?: (content: string) => void;
};

type Field = { label: string; value: string };

const PART_LABELS = ["Prefix", "Root", "Suffix"] as const;

export function WordFamilyCard({ content, disabled, onChange }: WordFamilyCardProps) {
  const fields: Field[] = [];

  for (const line of content.split(/\r?\n/)) {
    const sep = line.indexOf(": ");
    if (sep <= 0) continue;
    fields.push({ label: line.slice(0, sep), value: line.slice(sep + 2) });
  }

  const findField = (label: string): Field | undefined => fields.find((field) => field.label === label);

  const word = findField("Word");
  const family = findField("Family");
  const source = findField("Source");

  const parts: Field[] = [];
  for (const label of PART_LABELS) {
    const field = findField(label);
    if (field) parts.push(field);
  }

  const editing = typeof onChange === "function";

  const handleChange = (label: string, text: string) => {
    if (!onChange) return;
    const clean = text.replace(/[\r\n]+/g, "");
    let changed = false;
    const next = content.split(/\r?\n/).map((line) => {
      if (changed) return line;
      const sep = line.indexOf(": ");
      if (sep <= 0 || line.slice(0, sep) !== label) return line;
      changed = true;
      return `${label}: ${clean}`;
    });
    onChange(next.join("\n"));
  };

  const wiktionaryUrl =
    !editing && word && source && word.value.trim() !== "" && /wiktionary/i.test(source.value)
      ? `https://en.wiktionary.org/wiki/${encodeURIComponent(word.value.trim())}`
      : undefined;

  const value = (f: Field) =>
    editing ? (
      <SheetText
        label={f.label}
        value={f.value}
        disabled={!!disabled}
        onChange={(text) => handleChange(f.label, text)}
      />
    ) : (
      f.value
    );
  return (
    <section className="ws-family-card" aria-label="Word family">
      {word && <div className="ws-family-card__word">{value(word)}</div>}
      <div className="ws-family-card__parts">
        {parts.map((part) => (
          <div key={part.label} data-part={part.label} className="ws-family-card__part">
            <strong className="ws-family-card__part-label">{part.label}</strong>
            {value(part)}
          </div>
        ))}
      </div>
      {family && (
        <div className="ws-family-card__family">
          <strong>Family:</strong> {value(family)}
        </div>
      )}
      {source && (
        <p className="ws-family-card__source">
          Source: {source.value}
          {wiktionaryUrl && (
            <>
              {" "}
              <a href={wiktionaryUrl} target="_blank" rel="noreferrer">
                Wiktionary
              </a>
            </>
          )}
        </p>
      )}
    </section>
  );
}
