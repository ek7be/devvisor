import type { ReactNode } from "react";
import { TextField } from "./TextField";

interface Category {
  id: string;
  label: string;
}

interface Props<T> {
  items: T[];
  query: string;
  onQueryChange: (query: string) => void;
  categories?: Category[];
  activeCategory?: string;
  onCategoryChange?: (id: string) => void;
  sorts?: Category[];
  activeSort?: string;
  onSortChange?: (id: string) => void;
  searchPlaceholder?: string;
  empty?: ReactNode;
  children: (items: T[]) => ReactNode;
}

/** One filtering/sorting shell for the long lists in Activity and Ports.
 *  Chips are real buttons with `aria-pressed`, so the filter state is both
 *  visible and announced. */
export function SearchableList<T>({
  items,
  query,
  onQueryChange,
  categories = [],
  activeCategory = "all",
  onCategoryChange,
  sorts = [],
  activeSort,
  onSortChange,
  searchPlaceholder = "Filter…",
  empty,
  children,
}: Props<T>) {
  return (
    <div className="ui-searchable">
      <TextField
        className="ui-search"
        placeholder={searchPlaceholder}
        value={query}
        onChange={(event) => onQueryChange(event.target.value)}
        aria-label={searchPlaceholder}
      />
      <div className="ui-searchable-controls">
        {categories.length > 0 && (
          <div className="ui-chips" role="group" aria-label="Filter by kind">
            {[{ id: "all", label: "All" }, ...categories].map((category) => (
              <button
                key={category.id}
                type="button"
                className={`ui-chip${activeCategory === category.id ? " is-active" : ""}`}
                aria-pressed={activeCategory === category.id}
                onClick={() => onCategoryChange?.(category.id)}
              >
                {category.label}
              </button>
            ))}
          </div>
        )}
        {sorts.length > 0 && (
          <div className="ui-chips" role="group" aria-label="Sort order">
            {sorts.map((sort) => (
              <button
                key={sort.id}
                type="button"
                className={`ui-chip${activeSort === sort.id ? " is-active" : ""}`}
                aria-pressed={activeSort === sort.id}
                onClick={() => onSortChange?.(sort.id)}
              >
                {sort.label}
              </button>
            ))}
          </div>
        )}
      </div>
      {items.length === 0 ? (
        <div className="ui-note">{empty ?? "Nothing matches these filters."}</div>
      ) : (
        children(items)
      )}
    </div>
  );
}
