export type Person = { name: string | null; address: string };

const shown = 6;

function splitEntry(value: string): { entered: string; typing: string } {
  let quoted = false;
  let boundary = 0;
  for (let index = 0; index < value.length; index += 1) {
    const character = value[index];
    if (character === '"') {
      quoted = !quoted;
    } else if (!quoted && (character === "," || character === ";")) {
      boundary = index + 1;
    }
  }
  return { entered: value.slice(0, boundary), typing: value.slice(boundary).trim() };
}

export function matchingPeople(value: string, people: readonly Person[]): Person[] {
  const { entered, typing } = splitEntry(value);
  const query = typing.toLocaleLowerCase();
  if (!query) {
    return [];
  }
  const already = entered.toLocaleLowerCase();
  return people
    .filter(({ name, address }) => {
      const email = address.toLocaleLowerCase();
      if (email === query || already.includes(email)) {
        return false;
      }
      const words = (name ?? "").toLocaleLowerCase();
      return (
        email.startsWith(query) ||
        words.startsWith(query) ||
        words.split(/\s+/).some((word) => word.startsWith(query)) ||
        email.includes(`@${query}`)
      );
    })
    .slice(0, shown);
}

export function recipientText({ name, address }: Person): string {
  if (!name) {
    return address;
  }
  const plain = /^[\p{L}\p{N} ]+$/u.test(name);
  const written = plain ? name : `"${name.replaceAll("\\", "\\\\").replaceAll('"', '\\"')}"`;
  return `${written} <${address}>`;
}

export function acceptRecipient(value: string, person: Person): string {
  const { entered } = splitEntry(value);
  return `${entered}${entered ? " " : ""}${recipientText(person)}, `;
}
