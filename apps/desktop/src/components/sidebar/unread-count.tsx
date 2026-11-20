/** How many conversations are unread, as a count beside a sidebar entry. Nothing when none. */
export function UnreadCount({ count }: { count: number }) {
  if (count === 0) {
    return null;
  }
  return (
    <span className="nav-count">
      <span aria-hidden="true">{count}</span>
      <span className="sr-only">{`, ${count} unread`}</span>
    </span>
  );
}
