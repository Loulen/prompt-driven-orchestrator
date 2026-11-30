/**
 * The harnesses whose transcript PDO said it does not read, learnt from the
 * Transcript's answers during this page's life (CORE-363): a node on one of
 * them opens its panel on the terminal at once, without first showing a
 * Conversation that the answer would take back.
 */
const unreadable = new Set<string>();

/** The transcript of `harness` is not read: remember it. */
export function rememberUnreadable(harness: string | null): void {
  if (harness) unreadable.add(harness);
}

/** `harness` when PDO is known not to read its transcript, else `undefined` (unknown or read). */
export function knownUnreadable(harness: string | null | undefined): string | undefined {
  return harness && unreadable.has(harness) ? harness : undefined;
}

/** Forget what was learnt (tests). */
export function resetUnreadable(): void {
  unreadable.clear();
}
