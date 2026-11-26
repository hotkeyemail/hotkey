import { Button } from "@hotkey/ui";
import { webImageUrl } from "./helpers/images";

type WebImageFormProps = {
  onInsert: (image: { src: string; alt: string }) => void;
  onCancel: () => void;
};

function focusAddress(input: HTMLInputElement | null): void {
  input?.focus();
}

export function WebImageForm({ onInsert, onCancel }: WebImageFormProps) {
  return (
    <form
      className="compose-link-form"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.nativeEvent.isComposing) {
          event.preventDefault();
          onCancel();
        }
      }}
      onSubmit={(event) => {
        event.preventDefault();
        const values = new FormData(event.currentTarget);
        const src = webImageUrl(String(values.get("url") ?? "").trim());
        if (!src) {
          const input = event.currentTarget.elements.namedItem("url");
          if (input instanceof HTMLInputElement) {
            input.setCustomValidity("Enter a link that starts with https://");
            input.reportValidity();
          }
          return;
        }
        onInsert({ src, alt: String(values.get("alt") ?? "").trim() });
      }}
    >
      <label>
        Image URL
        <input
          name="url"
          placeholder="https://"
          ref={focusAddress}
          onInput={(event) => event.currentTarget.setCustomValidity("")}
        />
      </label>
      <label>
        Description
        <input name="alt" />
      </label>
      <Button size="sm" type="submit">
        Insert
      </Button>
      <Button variant="ghost" size="sm" type="button" onClick={onCancel}>
        Cancel
      </Button>
    </form>
  );
}
