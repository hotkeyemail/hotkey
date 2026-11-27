import { type KeyboardEvent, type Ref, useId, useState } from "react";
import { acceptRecipient, matchingPeople, type Person } from "./helpers/recipients";
import { slashMenuDirection } from "./helpers/slash-menu";

type RecipientFieldProps = {
  label: string;
  value: string;
  people: readonly Person[];
  disabled: boolean;
  inputRef?: Ref<HTMLInputElement>;
  onChange: (value: string) => void;
};

export function RecipientField({
  label,
  value,
  people,
  disabled,
  inputRef,
  onChange,
}: RecipientFieldProps) {
  const listId = useId();
  const [typing, setTyping] = useState(false);
  const [active, setActive] = useState(0);
  const matches = typing && !disabled ? matchingPeople(value, people) : [];
  const open = matches.length > 0;
  const highlighted = Math.min(active, matches.length - 1);

  function accept(person: Person) {
    setTyping(false);
    onChange(acceptRecipient(value, person));
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (!open || event.nativeEvent.isComposing) {
      return;
    }
    const direction = slashMenuDirection(event);
    if (direction) {
      event.preventDefault();
      setActive((highlighted + direction + matches.length) % matches.length);
      return;
    }
    const modified = event.ctrlKey || event.metaKey || event.altKey || event.shiftKey;
    if ((event.key === "Enter" || event.key === "Tab") && !modified) {
      const person = matches[highlighted];
      if (person) {
        event.preventDefault();
        accept(person);
      }
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      setTyping(false);
    }
  }

  return (
    <div className="compose-recipient-field">
      <label>
        {label}
        <input
          ref={inputRef}
          disabled={disabled}
          type="text"
          inputMode="email"
          autoComplete="off"
          spellCheck={false}
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={open}
          aria-controls={open ? listId : undefined}
          aria-activedescendant={open ? `${listId}-${highlighted}` : undefined}
          value={value}
          onChange={(event) => {
            setTyping(true);
            setActive(0);
            onChange(event.target.value);
          }}
          onBlur={() => setTyping(false)}
          onKeyDown={onKeyDown}
        />
      </label>
      {open && (
        <div className="compose-people" id={listId} role="listbox" aria-label={`${label} people`}>
          {matches.map((person, index) => (
            <button
              key={person.address}
              id={`${listId}-${index}`}
              type="button"
              tabIndex={-1}
              role="option"
              aria-selected={index === highlighted}
              onMouseDown={(event) => event.preventDefault()}
              onMouseMove={() => setActive(index)}
              onClick={() => accept(person)}
            >
              <span className="compose-person-initial" aria-hidden="true">
                {[...(person.name || person.address)][0]?.toLocaleUpperCase()}
              </span>
              <span className="compose-person">
                <strong>{person.name || person.address}</strong>
                {person.name && <span>{person.address}</span>}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
