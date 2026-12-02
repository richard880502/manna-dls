import { useId } from "react";
import { Icon } from "../Icon";
import type { SearchText } from "./useSearchText";

/** The big search field. Typing searches once it rests; Enter searches at once. */
export function SearchField({
  label,
  placeholder,
  search,
}: {
  label: string;
  placeholder: string;
  search: SearchText;
}) {
  const ids = useId();
  return (
    <form
      className="lib-search"
      role="search"
      onSubmit={(event) => {
        event.preventDefault();
        search.submit();
      }}
    >
      <label className="sr-only" htmlFor={`${ids}-q`}>
        {label}
      </label>
      <Icon name="search" className="lib-search-icon" />
      <input
        id={`${ids}-q`}
        className="lib-search-input"
        type="search"
        enterKeyHint="search"
        autoComplete="off"
        maxLength={200}
        value={search.text}
        placeholder={placeholder}
        onChange={(e) => search.setText(e.target.value)}
      />
      {search.text !== "" && (
        <button type="button" className="lib-search-clear" aria-label="清除搜尋" onClick={search.clear}>
          <Icon name="close" />
        </button>
      )}
    </form>
  );
}
