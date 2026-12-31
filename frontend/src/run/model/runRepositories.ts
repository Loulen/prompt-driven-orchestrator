/**
 * The repositories a Run of New Run is launched on, as its `run/new` sections
 * receive them (`RunNewContext.repositories`, CORE-760): the main one first,
 * then the others in the form's order, trimmed, without blank nor duplicate.
 * None for a Run without repository, whatever the form still holds.
 */
export function runRepositoriesOf(
  noRepo: boolean,
  primary: string,
  secondaries: readonly { path: string }[],
): string[] {
  if (noRepo) return [];
  const paths = [primary, ...secondaries.map((repo) => repo.path)].map((path) => path.trim());
  return [...new Set(paths.filter((path) => path !== ""))];
}
